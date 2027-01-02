//! IPC server on localhost:27777 for SDK bridge.
//!
//! This server allows the @flowsta/holochain SDK (running in a browser)
//! to detect whether Flowsta Vault is running and request signing operations.
//!
//! Endpoints:
//! - GET  /status           → { unlocked, agent_pub_key, did, version }
//! - POST /sign             → signs bytes or actions with the device Ed25519 key
//! - POST /sign-node-manifest → signs a Flowsta node manifest (the dialog names what is signed)
//! - POST /sign-release-manifest → signs an app's release manifest (the dialog names every file)
//! - POST /authenticate     → identity proof via challenge-response with user approval
//! - POST /link-identity    → agent-linking signature for third-party Holochain apps (with approval)
//! - POST /sign-document    → Sign It: sign a file hash and commit to signing DNA (with approval)
//! - POST /revoke-identity  → notification from third-party app that identity link was revoked
//! - GET  /link-status      → check if a third-party app is still linked
//! - POST /backup           → store encrypted app data backup
//! - GET  /backup/list      → list all app backups
//! - POST /backup/retrieve  → retrieve a specific app's backup
//! - POST /backup/delete    → delete a specific app's backup

use crate::commands::{AppState, AuthRequestInfo, ConnectedSite};
use crate::requests::RequestKind;
use crate::key_derivation::{
    base64_standard_encode, build_sorted_agent_pair_payload, construct_agent_pub_key_bytes,
    construct_agent_pub_key_string, decode_agent_pub_key_string, sign_with_device_seed,
};
use axum::{
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, Method, StatusCode},
    response::Json,
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::{Emitter, Manager};

/// What the Vault window looked like before a consent request raised it, so we
/// can put it back afterwards (see `restore_window`).
#[derive(Clone, Copy)]
pub(crate) struct PriorWindowState {
    /// Was Vault the focused/foreground app when the request arrived? If so the
    /// user was actively in Vault and we leave it where it is. Otherwise Vault
    /// only came forward FOR this consent, so we tuck it away afterwards.
    was_focused: bool,
    was_visible: bool,
}

/// Bring the Vault window to the foreground so a freshly-emitted consent dialog
/// isn't hidden behind the third-party app the user just clicked. Returns the
/// window's prior state so the caller can restore it once the user has
/// responded. Best-effort: no-ops if the main window can't be resolved.
///
/// NOTE: on Wayland the compositor will NOT let a background app raise itself
/// in response to a non-user-initiated request - it shows a "<app> is ready"
/// notification instead. There's no API workaround; this is by design.
pub(crate) fn raise_window(app: &tauri::AppHandle) -> Option<PriorWindowState> {
    let win = app.get_webview_window("main")?;
    let prior = PriorWindowState {
        was_focused: win.is_focused().unwrap_or(false),
        was_visible: win.is_visible().unwrap_or(true),
    };
    let _ = win.unminimize();
    let _ = win.show();
    // set_focus() alone does NOT raise the window on Linux/Wayland (and is
    // unreliable on macOS for a background app). Briefly toggling
    // always-on-top forces it forward where the OS allows it - same trick the
    // tray "Open" handler uses.
    let _ = win.set_always_on_top(true);
    let _ = win.set_focus();
    let _ = win.set_always_on_top(false);
    Some(prior)
}

/// `raise_window` for a request that came from another app's click (a
/// flowsta:// link, a request held behind the lock screen): the person was in
/// that app, whatever the focus reads now. macOS activates the Vault before a
/// link reaches it, so the focus check alone would always say "already here"
/// and leave the Vault in front of the browser that asked.
pub(crate) fn raise_window_for_caller(app: &tauri::AppHandle) -> Option<PriorWindowState> {
    raise_window(app).map(|p| PriorWindowState { was_focused: false, ..p })
}

/// Restores the window when dropped - for a path with many exits.
pub(crate) struct RestoreWindowOnDrop {
    pub(crate) app: tauri::AppHandle,
    pub(crate) prior: Option<PriorWindowState>,
}

impl Drop for RestoreWindowOnDrop {
    fn drop(&mut self) {
        restore_window(&self.app, self.prior.take());
    }
}

/// Put Vault back the way it was before `raise_window` - so that approving (or
/// denying) a request from another app returns focus to THAT app instead of
/// leaving Vault parked in front. If Vault was already the focused app the user
/// was using, we leave it. Otherwise we minimize (or re-hide) it; minimizing
/// the foreground window hands focus to the app behind it (the caller).
pub(crate) fn restore_window(app: &tauri::AppHandle, prior: Option<PriorWindowState>) {
    let Some(prior) = prior else { return };
    if prior.was_focused {
        return;
    }
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    if !prior.was_visible {
        let _ = win.hide();
    } else {
        let _ = win.minimize();
    }
}
use tower_http::cors::CorsLayer;

/// Shared state for the IPC server (references the main AppState).
pub struct IpcState {
    pub app_state: Arc<AppState>,
    pub app_handle: tauri::AppHandle,
    pub op_jobs: OpJobs,
    /// Random per-process id, minted at start. A client that keeps
    /// polling `/status` can tell "the same Vault, still here" from "a
    /// different Vault process now answers this port" (a restart, or
    /// another copy that took the port) without comparing anything else.
    pub instance_id: String,
}

/// The instance id a caller is given. A local program gets the process's
/// own id (the Vault's second launch looks for exactly it, and the port
/// file holds it). A web origin gets one made from that id and its own
/// origin: steady for that origin while the process lives, so "the same
/// Vault, still here" still works, and different for every other origin,
/// so two sites cannot use it to recognise the same visitor.
fn instance_id_for(process_id: &str, origin: Option<&str>) -> String {
    use sha2::{Digest, Sha256};
    match origin.filter(|o| !o.is_empty()) {
        None => process_id.to_string(),
        Some(o) => {
            let mut h = Sha256::new();
            h.update(b"flowsta-vault-instance\0");
            h.update(process_id.as_bytes());
            h.update([0u8]);
            h.update(o.as_bytes());
            hex::encode(&h.finalize()[..8])
        }
    }
}

fn mint_instance_id() -> String {
    use rand::RngCore;
    let mut b = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut b);
    hex::encode(b)
}

/// Dev-only: auto-approve all bridge dialogs so the full operation matrix
/// can run headlessly. Compile-gated OUT of release builds; additionally
/// requires the env flag, so a dev build behaves normally by default.
fn auto_approve_enabled() -> bool {
    #[cfg(debug_assertions)]
    {
        std::env::var("FLOWSTA_VAULT_AUTO_APPROVE").as_deref() == Ok("1")
    }
    #[cfg(not(debug_assertions))]
    {
        false
    }
}

/// Dev-only companion to auto-approve: a request carrying
/// `x-flowsta-test-deny: 1` is auto-DENIED instead of approved, so the
/// harness can exercise the user_denied paths. Inert unless the
/// auto-approve flag is active (and therefore inert in release builds).
/// Dev harness only: `x-flowsta-test-dialog: 1` makes this request show its
/// real approval dialog even in an auto-approve run, so UI tests can drive
/// the dialogs themselves (one at a time, after unlock, remembered apps).
fn test_dialog_requested(headers: &HeaderMap) -> bool {
    auto_approve_enabled()
        && headers
            .get("x-flowsta-test-dialog")
            .and_then(|v| v.to_str().ok())
            == Some("1")
}

/// Test runs only: the harness is a Node program that plays the pages of a
/// browser, so what it says of itself stands, unless the request carries
/// `x-flowsta-test-program: 1`.
fn stands_in_for_a_page(headers: &HeaderMap) -> bool {
    auto_approve_enabled() && headers.get("x-flowsta-test-program").and_then(|v| v.to_str().ok()) != Some("1")
}

/// A test run answers "don't ask for an hour" where a person would.
fn test_stand_requested(headers: &HeaderMap) -> bool {
    auto_approve_enabled() && headers.get("x-flowsta-test-stand").and_then(|v| v.to_str().ok()) == Some("1")
}

fn test_deny_requested(headers: &HeaderMap) -> bool {
    auto_approve_enabled()
        && headers
            .get("x-flowsta-test-deny")
            .and_then(|v| v.to_str().ok())
            == Some("1")
}

/// Tell the Vault UI how a bridge operation ended, so the window the user
/// just approved in never goes silent. `op-progress` fires the moment an
/// approval resolves; this event closes the story (success, failure, or
/// the user's own denial). The UI shows a card + keeps a recent list.
fn emit_op_outcome(
    state: &Arc<IpcState>,
    op: &str,
    origin: &Option<String>,
    label: Option<&str>,
    ok: bool,
    error: Option<&str>,
    description: Option<&str>,
) {
    let _ = state.app_handle.emit(
        "op-outcome",
        serde_json::json!({
            "op": op,
            "origin": origin,
            "label": label,
            "ok": ok,
            "error": error,
            "description": description,
        }),
    );
}

/// Report a job's stage (no-op for synchronous callers).
fn set_job_stage(state: &Arc<IpcState>, job_id: &Option<String>, stage: &str) {
    if let Some(id) = job_id {
        state.op_jobs.set_stage(id, stage);
    }
}

// ── Origin tracking helper ──────────────────────────────────────────

/// Stands in for the origin of a request a BROWSER sent without one (an
/// image, a script tag, a `no-cors` fetch, a typed address): a page of
/// unknown origin, never a local program. Linked to nothing, remembered
/// nowhere, so every origin rule treats it as an unapproved site.
const BROWSER_WITHOUT_ORIGIN: &str = "browser://no-origin";

/// Who is asking, as far as headers can say: the `Origin` a browser or an
/// app sent; else, when the request carries a `Sec-Fetch-*` header only a
/// browser adds, the stand-in above; else `None`, a local program. Absence
/// of those headers proves nothing (older webviews send none), so `None` is
/// granted nothing it was not granted before.
///
/// `Sec-Fetch-Mode` by itself is not a browser's mark: Node's built-in
/// `fetch` sends `sec-fetch-mode: cors` on every request and nothing else
/// of the family, and a Node program is a local program. A browser sends
/// `Sec-Fetch-Site` and `Sec-Fetch-Dest` with every request it marks, and
/// a page can neither set nor remove them.
fn extract_origin(headers: &HeaderMap) -> Option<String> {
    if let Some(o) = headers.get(axum::http::header::ORIGIN).and_then(|h| h.to_str().ok()) {
        return Some(o.to_string());
    }
    headers
        .keys()
        .any(|k| matches!(k.as_str(), "sec-fetch-site" | "sec-fetch-dest" | "sec-fetch-user"))
        .then(|| BROWSER_WITHOUT_ORIGIN.to_string())
}

/// The key under which a sign-in joins one already waiting: everything the
/// dialog shows the person. Two requests share an answer only when every
/// part is the same; the request's own id and its challenge are not shown
/// and are left out.
fn sign_in_join_key(info: &AuthRequestInfo) -> String {
    serde_json::json!([
        info.origin,
        info.client_id,
        info.app_name,
        info.reason,
        info.scopes,
        info.share_email,
        info.email_unverified,
        info.email_missing,
        info.known_name,
        info.bound,
        info.can_remember,
    ])
    .to_string()
}

#[cfg(test)]
mod sign_in_join_tests {
    use super::*;
    use crate::requests::{NewRequest, RequestQueue};

    fn info() -> AuthRequestInfo {
        AuthRequestInfo {
            id: String::new(),
            app_name: "An App".into(),
            origin: Some("https://app.example".into()),
            reason: Some("Sign in".into()),
            client_id: Some("fsk_0000".into()),
            scopes: vec![],
            share_email: None,
            email_unverified: false,
            email_missing: false,
            known_name: None,
            bound: false,
            can_remember: false,
        }
    }

    fn new(i: &AuthRequestInfo) -> NewRequest {
        NewRequest {
            kind: RequestKind::SignIn,
            who: i.app_name.clone(),
            origin: i.origin.clone(),
            summary: serde_json::to_value(i).unwrap(),
            asker: None,
            prove: false,
            join_key: Some(sign_in_join_key(i)),
            keep: false,
            keep_ms: 0,
        }
    }

    /// The same sign-in sent twice shares a key, whatever its id.
    #[test]
    fn the_same_question_has_the_same_key() {
        let mut again = info();
        again.id = "another".into();
        assert_eq!(sign_in_join_key(&info()), sign_in_join_key(&again));
    }

    /// Anything the dialog shows makes it another question.
    #[test]
    fn anything_shown_differently_is_another_key() {
        let base = sign_in_join_key(&info());
        let changes: [fn(&mut AuthRequestInfo); 12] = [
            |i| i.email_missing = true,
            |i| i.known_name = Some("Registered".into()),
            |i| i.bound = true,
            |i| i.can_remember = true,
            |i| i.scopes = vec!["email".into()],
            |i| i.share_email = Some("person@example.invalid".into()),
            |i| i.email_unverified = true,
            |i| i.reason = Some("Something else".into()),
            |i| i.reason = None,
            |i| i.origin = Some("https://elsewhere.example".into()),
            |i| i.client_id = None,
            |i| i.app_name = "Another".into(),
        ];
        for change in changes {
            let mut other = info();
            change(&mut other);
            assert_ne!(base, sign_in_join_key(&other));
        }
        // Parts cannot run into each other.
        let mut a = info();
        a.app_name = "A".into();
        a.reason = Some("B\nC".into());
        let mut b = info();
        b.app_name = "A\nB".into();
        b.reason = Some("C".into());
        assert_ne!(sign_in_join_key(&a), sign_in_join_key(&b));
    }

    /// On the queue: the same sign-in joins; the same app asking for the
    /// email address while that dialog waits gets a request of its own,
    /// and Allow on the first does not answer it.
    #[test]
    fn a_sign_in_asking_for_more_never_takes_the_open_dialogs_answer() {
        let q = RequestQueue::new();
        let first = q.push(new(&info()), 1_000);
        let again = q.push(new(&info()), 1_001);
        assert!(again.joined && again.id == first.id);

        let mut with_email = info();
        with_email.scopes = vec!["email".into()];
        with_email.share_email = Some("person@example.invalid".into());
        let mut more = q.push(new(&with_email), 1_002);
        assert!(!more.joined && more.id != first.id);
        assert_eq!(q.head(1_003).unwrap().id, first.id, "the dialog on screen is still the first");

        q.answer(&first.id, true, 1_004).unwrap();
        let (mut a, mut b) = (first.answer, again.answer);
        assert_eq!((a.try_recv(), b.try_recv()), (Ok(true), Ok(true)));
        assert!(more.answer.try_recv().is_err(), "the request for the address is still unanswered");
        let head = q.head(1_005).unwrap();
        assert_eq!(head.id, more.id);
        assert_eq!(head.summary["share_email"], "person@example.invalid", "its own dialog shows the address");
    }
}

/// Puts a request in front of the person: on the queue (requests.rs), and
/// on screen if it is the oldest of its kind. One behind another of its kind
/// is shown when that one is answered or its asker stops waiting.
/// `payload` is what the dialog shows; the queue's id is added to it as "id".
/// The caller waits on the returned `answer`; dropping it is how a request
/// stops waiting (a timeout, or a headless run that answers by itself).
fn ask_person(
    state: &IpcState,
    kind: RequestKind,
    who: &str,
    origin: &Option<String>,
    payload: serde_json::Value,
    join_key: Option<String>,
) -> crate::requests::Pushed {
    ask_person_for(state, kind, who, origin, payload, join_key, None)
}

/// How long a kept request waits for the person, and how long its answer
/// is held for the program that asked: a day. Long enough for a request
/// made in the evening to be answered the next morning; short enough that
/// nothing old is ever signed by surprise.
pub(crate) const KEEP_SECS: u64 = 24 * 60 * 60;

/// May this caller leave a request waiting after it stops listening? A
/// program on this computer may (the command-line tool, an AI working
/// alone). A web page may not: it is there while its tab is, and a page
/// that could park requests for a day could fill "Waiting for you".
fn may_keep(origin: Option<&str>) -> bool {
    origin.is_some_and(|o| !o.is_empty() && o != BROWSER_WITHOUT_ORIGIN && !is_browser_origin(o))
}

/// A kept request is signed only when the identity that answers is the one
/// it was put to, and both are known.
fn same_identity_as_asked(asked: Option<&str>, now: Option<&str>) -> bool {
    matches!((asked, now), (Some(a), Some(b)) if a == b)
}

/// What kind of asker a request comes from, as far as the Vault can tell.
/// Settled in the gate, from what the request shows and not from what it
/// says of itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Asker {
    /// A page in a browser: the browser puts the site's address on it.
    Page,
    /// A connected app that showed the link token it was given.
    App,
    /// Any other program on this device: the `flowsta` tool, by any name or
    /// none, and whatever names a site or an app it cannot show to be.
    #[default]
    Program,
}

/// Which kind of asker this is. `app` is whether the request's own link
/// token led to a connected app; `browser` whether a browser is at the
/// other end, None where it could not be told. A site's address counts only
/// from a browser: a link token shows which connection it is, and anything
/// can have connected under a site's address. Not told is not a browser: a
/// program can keep itself from being looked at. An app may run its window
/// from this device's own address, or from a file: there its token makes it
/// the app it connected as, and never the page a remembered yes is for.
fn asker_of(origin: Option<&str>, app: bool, browser: Option<bool>) -> Asker {
    match origin {
        Some(crate::programs::TOOL_ORIGIN) => Asker::Program,
        Some(o) if says_page(o) => {
            if browser == Some(true) {
                Asker::Page
            } else if app && is_this_devices_own(o) {
                Asker::App
            } else {
                Asker::Program
            }
        }
        _ if app => Asker::App,
        _ => Asker::Program,
    }
}

/// What the gate settled of the request being answered. For one that waited
/// through the first unlock, who asks is told now, when the connections are
/// known.
fn facts_now(state: &AppState) -> ExpectedIdentity {
    let mut facts = captured_expectation();
    let Some(seen) = facts.before_unlock.as_ref() else { return facts };
    let link_key = link_key_of(state, seen.origin.as_deref(), facts.link_token.as_deref());
    let asker = asker_of(seen.origin.as_deref(), link_key.is_some(), seen.browser);
    facts.link_key = link_key;
    facts.asker = asker;
    facts
}

/// The key of the connection this link token was given to, from this origin.
fn link_key_of(state: &AppState, origin: Option<&str>, token: Option<&str>) -> Option<String> {
    let (origin, hash) = (origin.filter(|o| !o.is_empty())?, link_token_hash(token.filter(|t| !t.is_empty())?));
    state.linked_third_party_apps.lock().unwrap().iter().find(|a| a.origin.as_deref() == Some(origin) && a.link_token_hash.as_deref() == Some(hash.as_str())).map(|a| a.app_agent_pub_key.clone())
}

/// Whether a request with this origin says it is from a page in a browser.
fn says_page(origin: &str) -> bool {
    is_browser_origin(origin) || hides_its_address(origin)
}

/// Whether this is no site on the internet: this device's own address, or
/// none at all.
fn is_this_devices_own(origin: &str) -> bool {
    hides_its_address(origin)
        || url::Url::parse(origin).ok().is_some_and(|url| match url.host() {
            Some(url::Host::Domain(name)) => name == "localhost" || name.ends_with(".localhost"),
            Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
            Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
            None => false,
        })
}

/// Whether what the person allowed a connection before counts for this
/// request: it is from a page, or it showed the link token of the
/// connection. A program that only names an app's address is asked about.
fn speaks_for_its_link(state: &AppState, origin: Option<&str>) -> bool {
    let facts = facts_now(state);
    facts.asker != Asker::Program || (facts.link_key.is_some() && origin == Some(crate::programs::TOOL_ORIGIN))
}

/// Who asks, as part of a job's key: two askers never share a job. A
/// program that shows no connection cannot be told from the next one, so
/// what it asks for is its own each time.
fn asked_by(state: &AppState, origin: Option<&str>) -> serde_json::Value {
    let facts = captured_expectation();
    // By the token it showed: before the first unlock that is all there is.
    let only_once = (facts.asker == Asker::Program && facts.link_token.is_none()).then(|| format!("{:032x}", rand::random::<u128>()));
    serde_json::json!([origin, origin_to_client_id(state, origin), facts.client_id, facts.link_token.as_deref().map(link_token_hash), format!("{:?}", facts.asker), only_once])
}

/// A signature's job key: everything that is shown, signed or published,
/// and who asks. Two requests that differ in any of it are two questions.
fn sign_job_key(req: &SignDocumentRequest, by: serde_json::Value) -> String {
    serde_json::json!([
        "sign",
        req.file_hash,
        req.commit,
        req.supersedes,
        req.app_name,
        req.client_id,
        req.label,
        req.intent,
        req.comment,
        req.ai_generation,
        req.content_rights,
        req.perceptual_hash,
        short_of(req.thumbnail.as_deref()),
        by,
    ])
    .to_string()
}

/// The one connection an address leads to, when there is one: for taking a
/// question away with the connection it names. It allows nothing.
fn link_it_names(state: &AppState, origin: Option<&str>) -> Option<String> {
    let origin = origin?;
    let linked = state.linked_third_party_apps.lock().unwrap();
    let mut from_there = linked.iter().filter(|a| a.program.is_none() && a.origin.as_deref() == Some(origin));
    let only = from_there.next().filter(|_| from_there.next().is_none());
    only.map(|link| link.app_agent_pub_key.clone())
}

/// A picture or any other long text, in a job's key.
fn short_of(text: Option<&str>) -> Option<String> {
    use sha2::Digest;
    text.map(|text| hex::encode(sha2::Sha256::digest(text.as_bytes())))
}

/// Whether a yes needs the Vault's password as well: for everything that
/// acts as the person, when a program asked. An AI can start a program
/// under any name, and one that controls the screen could press the button
/// itself. What a page or a connected app asks for is started by the
/// person there.
fn needs_the_person(kind: RequestKind, asker: Asker, payload: &serde_json::Value) -> bool {
    asker == Asker::Program
        && match kind {
            // Connecting gives nothing yet: what is asked for next is asked
            // about. Under a site's address it does: the site's own pages
            // are answered as the connection.
            RequestKind::Link => payload.get("origin").and_then(|o| o.as_str()).is_some_and(says_page),
            // Seeing the teams changes nothing; a change to one does.
            RequestKind::TeamAccess => payload.get("change").is_some_and(|change| !change.is_null()),
            _ => true,
        }
}

/// Whether the connection this request came with is no longer one that may
/// ask: removed, ended or paused since the request arrived.
fn connection_is_over(state: &AppState) -> bool {
    let facts = captured_expectation();
    let key = match facts.link_key {
        Some(key) => key,
        // It waited through the first unlock with a token: that connection is there now, or it is over.
        None if facts.link_token.is_some() && facts.before_unlock.is_some_and(|seen| seen.origin.is_some()) && state.connections_known() => match facts_now(state).link_key {
            Some(key) => key,
            None => return true,
        },
        None => return false,
    };
    let linked = state.linked_third_party_apps.lock().unwrap();
    match linked.iter().find(|link| link.app_agent_pub_key == key) {
        Some(link) => link.program.as_ref().is_some_and(|program| program.paused),
        None => true,
    }
}

/// [`ask_person`], with `keep_secs` for a request that stays in "Waiting
/// for you" through a lock and after its asker stops listening.
fn ask_person_for(
    state: &IpcState,
    kind: RequestKind,
    who: &str,
    origin: &Option<String>,
    payload: serde_json::Value,
    join_key: Option<String>,
    keep_secs: Option<u64>,
) -> crate::requests::Pushed {
    // Removed or paused while this request was being made ready: the person
    // is not asked.
    if connection_is_over(&state.app_state) {
        return crate::requests::Pushed::refused();
    }
    // A program is named by its own name in everything it asks for. No
    // asker shares a question with another: not a page with a program that
    // names it, nor two apps that come from one address.
    let facts = facts_now(&state.app_state);
    let (mut who, mut payload) = (who.to_string(), payload);
    let join_key = join_key.map(|same| format!("{same} {:?} {}", facts.asker, facts.link_key.as_deref().unwrap_or_default()));
    let asker = asking_program(&state.app_state).map(|(key, program)| {
        for name in ["app_name", "known_name"] {
            if let Some(shown) = payload.get_mut(name) {
                *shown = serde_json::Value::String(program.name.clone());
            }
        }
        who = program.name;
        key
    });
    // A program that asks to connect has no token yet: its key says which it is.
    let asker = asker.or_else(|| payload.get("program")?.get("key")?.as_str().map(String::from)).or(facts.link_key).or_else(|| link_it_names(&state.app_state, origin.as_deref()));
    let prove = needs_the_person(kind, facts.asker, &payload);
    let pushed = state.app_state.requests.push(
        crate::requests::NewRequest {
            kind,
            who,
            asker,
            prove,
            origin: origin.clone(),
            summary: payload,
            join_key,
            keep: keep_secs.is_some(),
            keep_ms: keep_secs.unwrap_or(0) * 1000,
        },
        crate::devices::now_ms(),
    );
    if !pushed.joined {
        if let Some(head) = crate::commands::request_waiting(&state.app_state, kind) {
            if head.get("id").and_then(|v| v.as_str()) == Some(pushed.id.as_str()) {
                let _ = state.app_handle.emit(kind.event(), head);
            }
        }
        crate::commands::requests_changed(&state.app_handle);
    }
    pushed
}

/// A request stopped waiting without an answer: the next of its kind, if
/// any, takes the screen.
fn show_next(state: &IpcState, kind: RequestKind) {
    crate::commands::show_request_waiting(&state.app_handle, &state.app_state, kind);
    crate::commands::requests_changed(&state.app_handle);
}

pub(crate) fn unix_now() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn track_request(state: &AppState, origin: Option<&str>, action: &str) {
    let origin = match origin {
        Some(o) if !o.is_empty() => o,
        _ => return, // No origin header - e.g. curl without -H Origin
    };

    let now = unix_now();
    let mut sites = state.connected_sites.lock().unwrap();
    sites
        .entry(origin.to_string())
        .and_modify(|s| {
            s.last_request = now;
            s.request_count += 1;
            s.last_action = action.to_string();
        })
        .or_insert(ConnectedSite {
            origin: origin.to_string(),
            first_seen: now,
            last_request: now,
            request_count: 1,
            last_action: action.to_string(),
            has_authenticated: false, // set by note_signed_in, once a sign-in was given
            last_sign_in: None,
            trusted: false, // populated at query time by get_connected_sites
            client_id: None,
        });
}

/// This origin was signed in to. Asking is not enough: a sign-in the person
/// refused leaves no website among their connections. `client_id` is given
/// only when the origin is entitled to act for that app.
fn note_signed_in(state: &AppState, origin: Option<&str>, client_id: Option<&str>) {
    let Some(origin) = origin.filter(|o| !o.is_empty()) else { return };
    if let Some(site) = state.connected_sites.lock().unwrap().get_mut(origin) {
        site.has_authenticated = true;
        site.last_sign_in = Some(unix_now());
        if let Some(client_id) = client_id.filter(|c| !c.is_empty()) {
            site.client_id = Some(client_id.to_string());
        }
    }
}

/// An origin's request named the app it belongs to.
fn note_site_app(state: &AppState, origin: Option<&str>, client_id: &str) {
    let Some(origin) = origin.filter(|o| !o.is_empty()) else { return };
    if client_id.is_empty() {
        return;
    }
    if let Some(site) = state.connected_sites.lock().unwrap().get_mut(origin) {
        site.client_id = Some(client_id.to_string());
    }
}

// ── GET /status ─────────────────────────────────────────────────────

#[derive(Serialize)]
struct StatusResponse {
    unlocked: bool,
    /// The identity this Vault holds, unlocked OR locked: the unlocked
    /// key, else the identity marker in the device root (public material,
    /// written when an identity is partitioned; absent on a legacy layout
    /// that has never unlocked on 1.4.0+). Lets an app tell "locked, but
    /// still my identity" from "locked, someone else" before any unlock.
    /// `agent_pub_key` stays null while locked for older clients.
    active_identity: Option<String>,
    /// Locked, with the identity's devices still syncing: app backups keep
    /// passing between them, and `/backup/list` and `/devices` answer. False
    /// on a Vault that is unlocked, or locked with syncing stopped. Only
    /// for a caller that may see the identity.
    #[serde(skip_serializing_if = "Option::is_none")]
    syncing_while_locked: Option<bool>,
    /// Per-process id, see `IpcState::instance_id`.
    instance_id: String,
    /// Bumped on every identity change on this device (setup, restore,
    /// reset, relocation, switch); 0 on an install that never changed.
    /// A poller compares epochs, not keys: A→B→A between two polls still
    /// shows as +2.
    identity_epoch: u64,
    /// Nonces this Vault received through `flowsta://claim/v1` in the last
    /// two minutes. A page that opened that link with a nonce it made
    /// finds THIS user's Vault among the loopback ports by it.
    claims: Vec<String>,
    /// Whether a vault (an identity) exists on this device at all. A fresh
    /// install answers on this port before setup - without this flag,
    /// "installed but no identity yet" is indistinguishable from "locked",
    /// and the login page would tell a brand-new user to unlock instead of
    /// walking them through creating their identity.
    initialized: bool,
    agent_pub_key: Option<String>,
    did: Option<String>,
    version: String,
    /// Only populated when the requesting app has the "display_name" scope.
    display_name: Option<String>,
    /// Only populated when the requesting app has the "profile_picture" scope.
    profile_picture: Option<String>,
    /// Only populated when the requesting app has the "username" scope.
    web_username: Option<String>,
    /// Only populated for Flowsta first-party origins (https://*.flowsta.com)
    /// - the OAuth consent page uses it to pre-fill the email the user may
    /// choose to share with an app. Never served to third-party origins:
    /// apps only ever receive the email through the server AFTER the user
    /// consents (and the server hash-verifies it).
    web_email: Option<String>,
    /// The user's email - present only for a linked app the user allowed
    /// `email` for in a Vault dialog, and only while that email is verified.
    #[serde(skip_serializing_if = "Option::is_none")]
    email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    email_verified: Option<bool>,
    /// The Holochain lines this Vault runs, for the SDK and the sites: the
    /// 0.6 line (the conductor every app talks to today) and, from 1.7.0,
    /// the 0.7 line beside it. Not identity information, so every origin
    /// may read it.
    holochain_lines: Vec<HolochainLine>,
    /// Which line this identity's records are read and written on.
    records_on: &'static str,
}

#[derive(Serialize)]
struct HolochainLine {
    /// `holochain-0.6` or `holochain-0.7` (the network generation names).
    generation: &'static str,
    /// `serving`, `starting` or `off`.
    state: &'static str,
}

fn holochain_lines(app_state: &AppState) -> Vec<HolochainLine> {
    // The 0.6 line is the primary of an identity that has not moved (its
    // state is the conductor's), a background line of one that has
    // (serving when attached, off otherwise), and never there for a born one.
    let primary_06 = !crate::move_07::moved(&app_state.identity_root());
    let running_06 = crate::conductor::supervisor().has(crate::hc::Line::V06);
    let line_06 = match *app_state.conductor_status.lock().unwrap() {
        _ if running_06 => "serving",
        crate::conductor::ConductorStatus::Starting { .. } if primary_06 => "starting",
        _ => "off",
    };
    let line_07 = match crate::conductor::supervisor().state(crate::hc::Line::V07) {
        flowsta_hc_lines::supervisor::LineState::Serving => "serving",
        flowsta_hc_lines::supervisor::LineState::Starting => "starting",
        flowsta_hc_lines::supervisor::LineState::Off => "off",
    };
    vec![
        HolochainLine { generation: "holochain-0.6", state: line_06 },
        HolochainLine { generation: "holochain-0.7", state: line_07 },
    ]
}

/// Resolve the caller's origin to the `client_id` of a linked third-party app.
/// Returns `None` if the origin is missing, empty, or hasn't been linked.
///
/// Use this to gate sensitive operations (signing, backup retrieve/delete) so
/// that an unlinked / hostile local process can't impersonate a linked app.
fn origin_to_client_id(state: &AppState, origin: Option<&str>) -> Option<String> {
    let facts = captured_expectation();
    let linked = state.linked_third_party_apps.lock().unwrap();
    match resolve_app(&linked, origin, facts.client_id.as_deref(), facts.link_token.as_deref()) {
        AppResolution::App { client_id, .. } => Some(client_id),
        _ => None,
    }
}

/// The program that holds this link token, and its key.
fn program_of_token(linked: &[crate::commands::LinkedThirdPartyApp], origin: Option<&str>, token: Option<&str>) -> Option<(String, crate::programs::Program)> {
    let hash = link_token_hash(token.filter(|t| !t.is_empty())?);
    let link = linked.iter().find(|a| a.origin.as_deref() == origin && a.link_token_hash.as_deref() == Some(hash.as_str()))?;
    Some((link.app_agent_pub_key.clone(), link.program.clone()?))
}

/// Whether this is the link token of a program that connected by name.
fn token_is_a_programs(state: &AppState, token: &str) -> bool {
    let hash = link_token_hash(token);
    state.linked_third_party_apps.lock().unwrap().iter().any(|a| a.program.is_some() && a.link_token_hash.as_deref() == Some(hash.as_str()))
}

/// The program the request being answered is from, where it is from one
/// that connected under a name of its own (programs.rs).
fn asking_program(state: &AppState) -> Option<(String, crate::programs::Program)> {
    let token = captured_expectation().link_token?;
    program_of_token(&state.linked_third_party_apps.lock().unwrap(), Some(crate::programs::TOOL_ORIGIN), Some(&token))
}

/// What is remembered of whoever asks is kept under this: the app's id, and
/// a program's own key with it.
fn asker_id(state: &AppState, client_id: &str) -> String {
    crate::programs::asker_key(client_id, asking_program(state).as_ref().map(|(key, _)| key.as_str()))
}

/// Whether any app is linked from this origin (it may be several).
fn origin_is_linked(state: &AppState, origin: Option<&str>) -> bool {
    let Some(o) = origin.filter(|o| !o.is_empty()) else { return false };
    state.linked_third_party_apps.lock().unwrap().iter().any(|a| a.origin.as_deref() == Some(o))
}

/// Which linked app a request is from.
#[derive(Clone, Debug, PartialEq)]
enum AppResolution {
    /// No link was made from this origin.
    Unlinked,
    App { client_id: String },
    /// Several apps are linked from this origin and the request does not
    /// say which it is.
    Ambiguous,
    /// The request presented a link token no link from this origin holds.
    InvalidToken,
    /// The app's link is reachable only with its token, and none came.
    TokenRequired,
}

fn link_token_hash(token: &str) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// From what a request presents to ONE linked app, or to a refusal; never
/// "the first link that matches". The origin is where the request says it
/// is from (a browser enforces it; a desktop app chooses it). A link token
/// (handed to the app's install at /link-identity) names that install's
/// app outright. Without one: an origin linked for one app is that app, as
/// it always was; an origin linked for several (every desktop app built
/// on the SDK presents the same one) needs the request's `client_id` to
/// say which, and gets no app's data otherwise.
fn resolve_app(
    linked: &[crate::commands::LinkedThirdPartyApp],
    origin: Option<&str>,
    client_hint: Option<&str>,
    token: Option<&str>,
) -> AppResolution {
    let Some(o) = origin.filter(|o| !o.is_empty()) else { return AppResolution::Unlinked };
    let from_here: Vec<&crate::commands::LinkedThirdPartyApp> =
        linked.iter().filter(|a| a.origin.as_deref() == Some(o) && a.client_id.is_some()).collect();
    if let Some(t) = token.filter(|t| !t.is_empty()) {
        let hash = link_token_hash(t);
        return match from_here.iter().find(|a| a.link_token_hash.as_deref() == Some(hash.as_str())) {
            Some(a) => AppResolution::App { client_id: a.client_id.clone().unwrap_or_default() },
            None => AppResolution::InvalidToken,
        };
    }
    if from_here.is_empty() {
        return AppResolution::Unlinked;
    }
    let mut clients: Vec<&str> = from_here.iter().filter_map(|a| a.client_id.as_deref()).collect();
    clients.sort_unstable();
    clients.dedup();
    let chosen = match client_hint.filter(|c| clients.contains(c)) {
        Some(c) => c,
        None if clients.len() == 1 => clients[0],
        None => return AppResolution::Ambiguous,
    };
    if from_here.iter().any(|a| a.client_id.as_deref() == Some(chosen) && a.token_required) {
        return AppResolution::TokenRequired;
    }
    AppResolution::App { client_id: chosen.to_string() }
}

/// Look up the scopes granted to the app at the given origin.
///
/// Resolves the request to its linked app (`origin_to_client_id`), then
/// looks up the scopes stored in `linked_app_scopes`. Returns an empty vec
/// if the request resolves to no app or the app has no stored scopes.
fn get_scopes_for_origin(state: &AppState, origin: Option<&str>) -> Vec<String> {
    let client_id = origin_to_client_id(state, origin);
    match client_id {
        Some(cid) => state
            .linked_app_scopes
            .lock()
            .unwrap()
            .get(&cid)
            .cloned()
            .unwrap_or_default(),
        None => vec![],
    }
}

async fn status_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
) -> Json<StatusResponse> {
    // Phase 1: extract vault fields, then drop the lock before any other locks.
    let (unlocked, agent_pub_key, did, display_name_raw, profile_picture_raw, web_username_raw, web_email_raw, email_verified_raw) = {
        let config = state.app_state.vault_config.lock().unwrap();
        (
            config.is_some(),
            config.as_ref().map(|c| c.agent_pub_key.clone()),
            config.as_ref().map(|c| c.did.clone()),
            config.as_ref().and_then(|c| c.display_name.clone()),
            config.as_ref().and_then(|c| c.profile_picture.clone()),
            config.as_ref().and_then(|c| c.web_username.clone()),
            config.as_ref().and_then(|c| c.web_email.clone()),
            config.as_ref().and_then(|c| c.email_verified),
        )
    };

    // A vault file on disk = an identity exists (locked or not).
    let initialized = {
        let vault_path = state.app_state.vault_path.lock().unwrap();
        crate::vault::vault_exists(&vault_path)
    };

    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "status");

    // Phase 2: look up granted scopes for this origin (vault_config lock released).
    let scopes = get_scopes_for_origin(&state.app_state, origin.as_deref());
    // Email goes only to an app the user allowed it for, in a Vault dialog
    // (email-grants.json, keyed by client_id; the origin is just how the
    // linked app is recognised locally). CORS is open on this endpoint -
    // this filter IS the boundary.
    let email_granted = origin_to_client_id(&state.app_state, origin.as_deref())
        .map(|cid| state.app_state.email_grants.lock().unwrap().contains_key(&cid))
        .unwrap_or(false)
        && email_verified_raw == Some(true);

    let active_identity = agent_pub_key
        .clone()
        .or_else(|| crate::paths::read_active_identity(&state.app_state.data_dir));

    // Who may learn WHICH identity this Vault holds: Flowsta's own sites,
    // sites the person remembered, apps the person linked, and local callers
    // that are not web pages (no Origin). Any other web page learns only
    // that a Vault is here, unlocked or not. CORS is open on this endpoint;
    // this filter is the boundary (found 2026-10-23: any origin could read
    // the identity).
    let may_see_identity = origin_may_see_identity(&state.app_state, origin.as_deref());
    let (active_identity, agent_pub_key, did) = if may_see_identity {
        (active_identity, agent_pub_key, did)
    } else {
        (None, None, None)
    };

    // Phase 3: return only fields the app was granted at link time.
    Json(StatusResponse {
        unlocked,
        active_identity,
        syncing_while_locked: may_see_identity.then(|| crate::commands::apps_sync_while_locked(&state.app_state)),
        instance_id: instance_id_for(&state.instance_id, origin.as_deref()),
        identity_epoch: crate::paths::read_identity_epoch(&state.app_state.data_dir),
        claims: {
            let mut c = state.app_state.recent_claims.lock().unwrap();
            c.retain(|(_, at)| at.elapsed() < crate::relay_login::CLAIM_TTL);
            // The nonces Flowsta's own sign-in page left to find this
            // person's Vault: for that page and for local programs only.
            if origin.is_none() || is_flowsta_origin(origin.as_deref()) {
                c.iter().map(|(n, _)| n.clone()).collect()
            } else {
                Vec::new()
            }
        },
        initialized,
        agent_pub_key,
        did,
        version: env!("CARGO_PKG_VERSION").to_string(),
        display_name: scopes.contains(&"display_name".to_string()).then_some(display_name_raw).flatten(),
        profile_picture: scopes.contains(&"profile_picture".to_string()).then_some(profile_picture_raw).flatten(),
        web_username: scopes.contains(&"username".to_string()).then_some(web_username_raw).flatten(),
        // First-party only (consent-page pre-fill) - see field doc.
        web_email: (is_flowsta_origin(origin.as_deref()) && facts_now(&state.app_state).asker == Asker::Page).then_some(web_email_raw.clone()).flatten(),
        email: email_granted.then_some(web_email_raw).flatten(),
        email_verified: email_granted.then_some(true),
        holochain_lines: holochain_lines(&state.app_state),
        records_on: crate::hc::active_line(&state.app_state).generation(),
    })
}

// ── POST /sign ──────────────────────────────────────────────────────

#[derive(Deserialize)]
struct SignRequest {
    /// "bytes" or "action"
    #[serde(rename = "type")]
    sign_type: String,
    /// Base64-encoded bytes to sign (when type = "bytes")
    bytes: Option<String>,
    /// Holochain action object to sign (when type = "action")
    action: Option<serde_json::Value>,
    /// Human-readable reason for the signing request (for audit)
    #[allow(dead_code)]
    reason: Option<String>,
}

#[derive(Serialize)]
struct SignBytesResponse {
    success: bool,
    signature: String,
    agent_pub_key: String,
}

#[derive(Serialize)]
struct SignActionResponse {
    success: bool,
    signed_action: serde_json::Value,
    signature: String,
    agent_pub_key: String,
    did: String,
    signed_at: String,
}

#[derive(Serialize)]
struct IpcError {
    error: String,
    description: Option<String>,
}

async fn sign_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
    Json(req): Json<SignRequest>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "sign");

    // SECURITY: only linked third-party apps may request signatures with the
    // user's device key. Without this check, ANY local process could hit
    // localhost:27777/sign and forge Holochain signatures as the user.
    if origin_to_client_id(&state.app_state, origin.as_deref()).is_none() {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "not_linked".into(),
                description: Some(
                    "This origin is not a linked third-party app. Call /link-identity and obtain user approval first.".into(),
                ),
            }),
        ));
    }

    // Record MAU for linked third-party apps making sign requests
    crate::mau::record_mau_for_origin(&state.app_state, origin.as_deref());

    // Get signing material in a scoped block - the config guard must not
    // live across the approval await below (non-Send).
    let (seed_arr, agent_pub_key, did) = {
        let config_guard = state.app_state.vault_config.lock().unwrap();
        let config = config_guard.as_ref().ok_or_else(|| {
            (
                StatusCode::FORBIDDEN,
                Json(IpcError {
                    error: "vault_locked".into(),
                    description: Some("Vault is locked. Unlock it first.".into()),
                }),
            )
        })?;
        let device_seed = config.device_seed.as_ref().ok_or_else(|| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(IpcError {
                    error: "no_device_seed".into(),
                    description: Some(
                        "Vault was created before signing support. Please re-create it.".into(),
                    ),
                }),
            )
        })?;
        let mut seed_arr = [0u8; 32];
        seed_arr.copy_from_slice(device_seed);
        (seed_arr, config.agent_pub_key.clone(), config.did.clone())
    };

    // Per-action approval: signing with the person's identity key is never
    // silent, a moment after connecting included. Connecting answers with
    // the link's own signature, so the link flow asks nothing of this route.
    {
        let app_name = origin_to_client_id(&state.app_state, origin.as_deref())
            .and_then(|cid| {
                let apps = state.app_state.linked_third_party_apps.lock().unwrap();
                apps.iter().find(|a| a.client_id.as_deref() == Some(cid.as_str())).map(|a| a.app_name.clone())
            })
            .or_else(|| origin.clone())
            .unwrap_or_else(|| "Unknown app".to_string());
        let payload_bytes = req
            .bytes
            .as_ref()
            .map(|b| b.len() * 3 / 4)
            .unwrap_or_default();

        let event_payload = serde_json::json!({
            "app_name": app_name,
            "origin": origin,
            "sign_type": req.sign_type,
            "payload_bytes": payload_bytes,
        });
        let prior = raise_window(&state.app_handle);
        let rx = ask_person(&state, RequestKind::RawSign, &app_name, &origin, event_payload, None).answer;

        let waited = tokio::time::timeout(std::time::Duration::from_secs(60), rx).await;
        restore_window(&state.app_handle, prior);
        let approved = match waited {
            Ok(Ok(result)) => {
                if result {
                    recheck_expected_identity_after_consent(&state)?;
                }
                result
            }
            Ok(Err(_)) => false,
            Err(_) => {
                show_next(&state, RequestKind::RawSign);
                // No answer is a timeout, as on every other dialog route; a
                // denial is the person's answer. (Until 1.7.0 both were 403.)
                return Err((
                    StatusCode::REQUEST_TIMEOUT,
                    Json(IpcError {
                        error: "timeout".into(),
                        description: Some(
                            "No response in Flowsta Vault - request timed out. Please try again.".into(),
                        ),
                    }),
                ));
            }
        };
        if !approved {
            return Err((
                StatusCode::FORBIDDEN,
                Json(IpcError {
                    error: "user_denied".into(),
                    description: Some("The user did not approve this signing request.".into()),
                }),
            ));
        }
    }

    match req.sign_type.as_str() {
        "bytes" => {
            let b64 = req.bytes.ok_or_else(|| {
                (
                    StatusCode::BAD_REQUEST,
                    Json(IpcError {
                        error: "missing_bytes".into(),
                        description: Some(
                            "Request type is 'bytes' but no 'bytes' field provided.".into(),
                        ),
                    }),
                )
            })?;

            // Decode base64 payload
            let payload = base64_standard_decode(&b64).map_err(|_| {
                (
                    StatusCode::BAD_REQUEST,
                    Json(IpcError {
                        error: "invalid_base64".into(),
                        description: Some("Could not decode 'bytes' as base64.".into()),
                    }),
                )
            })?;

            // Reserved-prefix refusal: Flowsta auth protocols (vault-grant
            // login, relay login, identity registration) verify raw Ed25519
            // signatures over `flowsta-…`-prefixed canonical strings. If this
            // generic surface signed such a payload, a linked app could mint
            // a REAL session as the vault owner. Only the dedicated native
            // flows (which show their own approval UI) may sign these.
            if payload.starts_with(b"flowsta-") {
                return Err((
                    StatusCode::FORBIDDEN,
                    Json(IpcError {
                        error: "reserved_prefix".into(),
                        description: Some(
                            "Payloads with the reserved 'flowsta-' prefix cannot be signed via /sign.".into(),
                        ),
                    }),
                ));
            }

            // Sign
            let signature = sign_with_device_seed(&seed_arr, &payload);

            let resp = SignBytesResponse {
                success: true,
                signature: base64_standard_encode(&signature),
                agent_pub_key,
            };

            Ok(axum::response::IntoResponse::into_response(Json(resp)))
        }
        "action" => {
            let action = req.action.ok_or_else(|| {
                (
                    StatusCode::BAD_REQUEST,
                    Json(IpcError {
                        error: "missing_action".into(),
                        description: Some(
                            "Request type is 'action' but no 'action' field provided.".into(),
                        ),
                    }),
                )
            })?;

            // Serialize the action to canonical JSON bytes for signing
            let action_bytes = serde_json::to_vec(&action).map_err(|e| {
                (
                    StatusCode::BAD_REQUEST,
                    Json(IpcError {
                        error: "invalid_action".into(),
                        description: Some(format!("Could not serialize action: {}", e)),
                    }),
                )
            })?;

            // Sign the serialized action
            let signature = sign_with_device_seed(&seed_arr, &action_bytes);

            let resp = SignActionResponse {
                success: true,
                signed_action: action,
                signature: base64_standard_encode(&signature),
                agent_pub_key,
                did,
                signed_at: chrono_now_iso(),
            };

            Ok(axum::response::IntoResponse::into_response(Json(resp)))
        }
        other => Err((
            StatusCode::BAD_REQUEST,
            Json(IpcError {
                error: "unknown_type".into(),
                description: Some(format!(
                    "Unknown sign type '{}'. Expected 'bytes' or 'action'.",
                    other
                )),
            }),
        )),
    }
}

// ── POST /authenticate ──────────────────────────────────────────────

#[derive(Deserialize)]
struct AuthenticateRequest {
    /// Human-readable app name shown in the approval dialog.
    app_name: String,
    /// Base64-encoded challenge nonce to sign (optional).
    challenge: Option<String>,
    /// Human-readable reason shown in the approval dialog.
    reason: Option<String>,
    /// Developer client_id for MAU tracking and, with `scopes`, for the
    /// email grant (optional).
    client_id: Option<String>,
    /// Scopes the app wants for this sign-in. Only `email` changes anything
    /// today: with a registered `client_id` whose allowed scopes include it,
    /// the dialog offers the user's (verified) email and, on Allow, the
    /// address comes back in the response and a grant is filed for the app.
    #[serde(default)]
    scopes: Vec<String>,
    /// For a linked desktop app: the install key it linked with
    /// (`app_agent_pub_key` at /link-identity). A silent (remembered)
    /// signature for a non-browser origin requires it, because any local
    /// process can send an `Origin` header; browsers set theirs themselves.
    #[serde(default)]
    app_agent_pub_key: Option<String>,
}

/// An origin only a browser can have put on the request: http or https,
/// except the one a desktop shell presents for its own window on Windows
/// (`http://tauri.localhost`), which any program can claim as easily as
/// `tauri://localhost`.
fn is_browser_origin(origin: &str) -> bool {
    let rest = match origin.strip_prefix("https://").or_else(|| origin.strip_prefix("http://")) {
        Some(r) => r,
        None => return false,
    };
    let host = rest.split(['/', ':']).next().unwrap_or("").to_ascii_lowercase();
    host != "tauri.localhost"
}

/// May a remembered origin be signed for WITHOUT a dialog? Browser origins
/// (http/https) are trusted on the Origin header the browser enforces, so
/// only when a browser sent it; any other origin is a native process, which
/// must show the link token it was given and name its own link key (the key
/// alone is public, so it shows nothing). A mismatch is not a refusal: the
/// dialog shows instead.
fn silent_signature_allowed(remembered: bool, email_grant_needed: bool, origin: &str, asker: Asker, linked_key: Option<&str>, presented_key: Option<&str>) -> bool {
    if !remembered || email_grant_needed || origin == crate::programs::TOOL_ORIGIN {
        return false;
    }
    if is_browser_origin(origin) {
        // A program that names a site is not that site.
        return asker == Asker::Page;
    }
    asker == Asker::App && matches!((linked_key, presented_key), (Some(l), Some(p)) if !l.is_empty() && l == p)
}

#[derive(Serialize)]
struct AuthenticateResponse {
    success: bool,
    did: String,
    agent_pub_key: String,
    /// Ed25519 signature of the challenge (only if challenge was provided).
    signature: Option<String>,
    signed_at: String,
    /// The user's email, when they allowed the app's `email` scope.
    #[serde(skip_serializing_if = "Option::is_none")]
    email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    email_verified: Option<bool>,
    /// For Flowsta's own sign-in challenge only: this device's key and its
    /// signature over the challenge under the device prefix, which the
    /// sign-in page sends on with the signature above.
    #[serde(skip_serializing_if = "Option::is_none")]
    device_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    device_signature: Option<String>,
}

/// What the API says of a registered app now.
pub(crate) enum Registered {
    Is(Box<crate::commands::VerifiedAppInfo>),
    /// The API answered, and knows no such app in use.
    Not,
    /// The API could not be asked.
    Unreachable,
}

/// A client id as the API issues them. Anything else is not sent anywhere.
fn client_id_shaped(client_id: &str) -> bool {
    !client_id.is_empty() && client_id.len() <= 128 && client_id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

pub(crate) async fn registered_app(client_id: &str) -> Registered {
    if !client_id_shaped(client_id) {
        return Registered::Not;
    }
    let api_url = option_env!("FLOWSTA_API_URL").unwrap_or("https://auth-api.flowsta.com");
    let url = format!("{}/api/v1/apps/verify?client_id={}", api_url.trim_end_matches('/'), client_id);
    let Ok(client) = reqwest::Client::builder().timeout(std::time::Duration::from_secs(5)).build() else { return Registered::Unreachable };
    let Ok(answer) = client.get(&url).send().await else { return Registered::Unreachable };
    // A server in trouble says nothing of the app either way.
    if answer.status().is_server_error() || answer.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Registered::Unreachable;
    }
    let Ok(body) = answer.json::<serde_json::Value>().await else { return Registered::Unreachable };
    let Some(valid) = body.get("valid").and_then(|v| v.as_bool()) else { return Registered::Unreachable };
    let Some(app) = body.get("app").filter(|_| valid) else { return Registered::Not };
    Registered::Is(Box::new(crate::commands::VerifiedAppInfo {
        name: app.get("name").and_then(|v| v.as_str()).unwrap_or(client_id).to_string(),
        description: app.get("description").and_then(|v| v.as_str()).map(String::from),
        app_type: app.get("app_type").and_then(|v| v.as_str()).unwrap_or("oauth").to_string(),
        logo_url: app.get("logo_url").and_then(|v| v.as_str()).map(String::from),
        scopes: app.get("scopes").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
        organization_name: app.get("organization_name").and_then(|v| v.as_str()).map(String::from),
        companion_client_id: app.get("companion_client_id").and_then(|v| v.as_str()).filter(|c| !c.is_empty()).map(String::from),
        team_powers: app.get("team_powers").filter(|v| v.is_object()).cloned(),
        allowed_origins: app.get("allowed_origins").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
    }))
}

/// What the API says of a registered app now. `None` when the API cannot
/// be reached or does not know the app.
pub(crate) async fn fetch_verified_app(client_id: &str) -> Option<crate::commands::VerifiedAppInfo> {
    match registered_app(client_id).await {
        Registered::Is(info) => Some(*info),
        _ => None,
    }
}

/// Reads a connected app's registration again and keeps what it says of
/// teams: the new declaration, or none once the API says the app is no
/// longer registered. What is kept stands when the API cannot be asked.
pub(crate) async fn refresh_team_powers(state: &AppState, client_id: &str) {
    match registered_app(client_id).await {
        Registered::Is(info) => {
            state.verified_apps.lock().unwrap().insert(client_id.to_string(), *info);
        }
        Registered::Not => {
            if let Some(kept) = state.verified_apps.lock().unwrap().get_mut(client_id) {
                kept.team_powers = None;
            }
        }
        Registered::Unreachable => return,
    }
    state.save_verified_apps();
}

/// When each connected app's registration was last read for `/teams`, and
/// when the person last said no to it: a read is good for five minutes,
/// and a no is not asked about again for five.
static TEAMS_READ: std::sync::Mutex<Option<std::collections::HashMap<String, std::time::Instant>>> = std::sync::Mutex::new(None);
static SEALS_DENIED: std::sync::Mutex<Option<std::collections::HashMap<String, std::time::Instant>>> = std::sync::Mutex::new(None);
/// The programs the person said no to lately, by name: an AI that tries
/// again at once does not bring the window back.
static PROGRAMS_DENIED: std::sync::Mutex<Option<std::collections::HashMap<String, std::time::Instant>>> = std::sync::Mutex::new(None);
static TEAMS_DENIED: std::sync::Mutex<Option<std::collections::HashMap<String, std::time::Instant>>> = std::sync::Mutex::new(None);
const TEAMS_QUIET: std::time::Duration = std::time::Duration::from_secs(300);

/// True when `key` was marked in `marks` within the quiet time.
fn marked_lately(marks: &std::sync::Mutex<Option<std::collections::HashMap<String, std::time::Instant>>>, key: &str) -> bool {
    marks.lock().unwrap().as_ref().and_then(|all| all.get(key)).is_some_and(|at| at.elapsed() < TEAMS_QUIET)
}

fn mark_now(marks: &std::sync::Mutex<Option<std::collections::HashMap<String, std::time::Instant>>>, key: &str) {
    marks.lock().unwrap().get_or_insert_with(Default::default).insert(key.to_string(), std::time::Instant::now());
}

/// Resolve what an /authenticate caller may ask for: the registered app's
/// allowed scopes (fresh from the API, or the offline cache) ∩ requested.
async fn resolve_requested_scopes(
    state: &AppState,
    client_id: &str,
    requested: &[String],
) -> Vec<String> {
    if requested.is_empty() {
        return vec![];
    }
    let fetched = fetch_verified_app(client_id).await;
    let allowed: Vec<String> = match fetched {
        Some(info) => {
            state.verified_apps.lock().unwrap().insert(client_id.to_string(), info.clone());
            state.save_verified_apps();
            info.scopes
        }
        None => state
            .verified_apps
            .lock()
            .unwrap()
            .get(client_id)
            .map(|i| i.scopes.clone())
            .unwrap_or_default(),
    };
    requested.iter().filter(|s| allowed.contains(s)).cloned().collect()
}

/// The name an app is registered or connected under, for a request that is
/// known to come from it: `bound` (a Flowsta page, or an origin linked to
/// that app), or an origin its maker registered. A page can send any
/// `client_id`, so from anywhere else the name is not given. A website that
/// is connected for one app is that app without saying so; a program is not,
/// since every desktop app built on the SDK presents the same origin.
fn known_app_name(state: &AppState, client_id: Option<&str>, origin: Option<&str>, bound: bool) -> Option<String> {
    let registered = client_id.and_then(|cid| {
        let apps = state.verified_apps.lock().unwrap();
        let app = apps.get(cid)?;
        (bound || registered_origin(&app.allowed_origins, origin) == Some(true)).then(|| app.name.clone())
    });
    registered.or_else(|| {
        let linked = state.linked_third_party_apps.lock().unwrap();
        connected_name(&linked, client_id.filter(|_| bound), origin)
    })
}

/// The name an app was connected under from this origin: the app `known`
/// names, else the only one a website's address is connected for.
fn connected_name(linked: &[crate::commands::LinkedThirdPartyApp], known: Option<&str>, origin: Option<&str>) -> Option<String> {
    let origin = origin?;
    let mut from_here = linked.iter().filter(|a| a.origin.as_deref() == Some(origin));
    if let Some(client) = known {
        return from_here.find(|a| a.client_id.as_deref() == Some(client)).map(|a| a.app_name.clone());
    }
    if !is_browser_origin(origin) {
        return None;
    }
    let first = from_here.next()?;
    from_here.all(|a| a.client_id == first.client_id).then(|| first.app_name.clone())
}

/// A page in a browser whose origin says nothing of which page it is (a
/// frame shut off from its site, a file): every such page shares it, so
/// nothing is ever remembered for it or told to it.
pub(crate) fn hides_its_address(origin: &str) -> bool {
    origin == "null" || origin == BROWSER_WITHOUT_ORIGIN || ["file:", "data:", "blob:", "about:"].iter().any(|scheme| origin.starts_with(scheme))
}

/// Every sign-in request leaves one log line with its outcome, so a field
/// report ("it failed twice, then worked") can be read from the log.
async fn authenticate_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
    Json(req): Json<AuthenticateRequest>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers).unwrap_or_else(|| "-".into());
    let client = req.client_id.clone().unwrap_or_else(|| "-".into());
    let (origin, client) = (crate::logged::mark(&origin), crate::logged::mark(&client));
    let started = std::time::Instant::now();
    let out = authenticate_inner(State(state), headers, Json(req)).await;
    match &out {
        Ok(r) => log::info!("[auth] sign-in from {origin} (client {client}): {} in {} ms", r.status().as_u16(), started.elapsed().as_millis()),
        Err((code, Json(e))) => log::warn!("[auth] sign-in from {origin} (client {client}): {} {} in {} ms{}", code.as_u16(), e.error, started.elapsed().as_millis(), e.description.as_deref().map(|d| format!(" - {d}")).unwrap_or_default()),
    }
    out
}

async fn authenticate_inner(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
    Json(req): Json<AuthenticateRequest>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "authenticate");

    // Vault must be unlocked. If it isn't, bring the unlock screen forward
    // and HOLD the request for a while: the person just clicked "sign in"
    // somewhere, so the natural next step is to unlock - and then this same
    // request carries straight on into approval (or auto-approval) without
    // them having to go back and click again. Same pattern as relay codes,
    // which are queued through unlock. If they don't unlock in time we answer
    // vault_locked exactly as before; the page keeps watching for the unlock.
    let _restore_after_unlock = if state.app_state.vault_config.lock().unwrap().is_none() {
        // The notice leads with what the person recognises (the page's own
        // label, e.g. "Sign in to Website-dev") and carries the origin as
        // the part the Vault can vouch for.
        // A linked app is named as the person knows it, not by its origin.
        let linked_as = origin_to_client_id(&state.app_state, origin.as_deref());
        let app_name = connected_name(&state.app_state.linked_third_party_apps.lock().unwrap(), linked_as.as_deref(), origin.as_deref());
        let _ = state.app_handle.emit(
            "unlock-attention",
            serde_json::json!({ "reason": "sign-in", "origin": origin, "label": req.reason, "app_name": app_name }),
        );
        let locked_prior = raise_window_for_caller(&state.app_handle);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(55);
        loop {
            if state.app_state.vault_config.lock().unwrap().is_some() {
                break;
            }
            if std::time::Instant::now() >= deadline {
                // The notice stays: the page keeps watching for the unlock
                // (up to ten minutes) and sends the sign-in again the moment
                // it happens. The unlock itself takes the screen away.
                return Err((
                    StatusCode::FORBIDDEN,
                    Json(IpcError {
                        error: "vault_locked".into(),
                        description: Some("Vault is locked. Unlock it first.".into()),
                    }),
                ));
            }
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        }
        let _ = state.app_handle.emit("unlock-attention-clear", serde_json::json!({}));
        // Unlocked for this request: once it is answered (silently or in a
        // dialog), the app that asked comes back in front.
        Some(RestoreWindowOnDrop { app: state.app_handle.clone(), prior: locked_prior })
    } else {
        None
    };

    // The unlock may have brought a different identity than the request
    // named - check again before the dialog.
    recheck_expected_identity(&state)?;
    check_connection_after_unlock(&state.app_state, origin.as_deref())?;

    // What the app is asking for beyond the identity proof. `email` is the
    // one scope that changes the dialog and the response.
    let scopes = match req.client_id.as_deref() {
        Some(cid) if !req.scopes.is_empty() => {
            resolve_requested_scopes(&state.app_state, cid, &req.scopes).await
        }
        _ => vec![],
    };
    let wants_email = scopes.iter().any(|s| s == "email");
    if wants_email {
        // The person may have opened the link since: asked now, or they
        // would be told to open it again.
        crate::commands::learn_of_email(&state.app_state, &state.app_handle).await;
    }
    let vault_email = state.app_state.vault_config.lock().unwrap().as_ref().and_then(|c| c.web_email.clone());
    // A fresh identity may not know its verified state yet (learned from a
    // vault-grant; none has happened before the first relock) - ask now
    // rather than tell the user "not verified" for the whole first session.
    let vault_email_verified = if wants_email && vault_email.is_some() {
        crate::commands::ensure_email_verified_known(&state.app_state).await == Some(true)
    } else {
        false
    };
    // `client_id` is caller-supplied. A grant is only THIS caller's when the
    // origin is entitled to act for that app: a Flowsta page (the consent
    // page runs the OAuth flow) or an origin linked to that client_id. Any
    // other origin gets no ride on an existing grant and files none.
    let origin_bound_to_client = match req.client_id.as_deref() {
        Some(cid) => {
            is_flowsta_origin(origin.as_deref())
                || origin_to_client_id(&state.app_state, origin.as_deref()).as_deref() == Some(cid)
        }
        None => false,
    };
    let already_granted = match req.client_id.as_deref() {
        Some(cid) if origin_bound_to_client => {
            state.app_state.email_grants.lock().unwrap().contains_key(cid)
        }
        _ => false,
    };
    // The address that WILL be shared if the user allows: requested, held,
    // verified. Unverified → the dialog says so and nothing is shared.
    let share_email = if wants_email && vault_email_verified { vault_email.clone() } else { None };
    let email_unverified = wants_email && vault_email.is_some() && !vault_email_verified;
    let email_missing = wants_email && vault_email.is_none();
    let known_name = known_app_name(&state.app_state, req.client_id.as_deref(), origin.as_deref(), origin_bound_to_client);
    // The dialog is shown for every email share that no grant of this
    // caller's covers; a grant is recorded on Allow only for a bound origin.
    let email_grant_needed = share_email.is_some() && !already_granted;
    let email_grant_recordable = email_grant_needed && origin_bound_to_client;

    // Check if this origin is already auto-approved. A remembered site does
    // NOT cover a first request for the email: that is a new thing being
    // shared, so the dialog shows once more.
    let facts = facts_now(&state.app_state);
    let asker = facts.asker;
    let mut can_remember = false;
    let auto_approved = if let Some(ref orig) = origin {
        let remembered = state.app_state.approved_apps.lock().unwrap().contains(orig);
        // The link whose token this request showed.
        let linked_key = facts.link_key.clone();
        let ok = !hides_its_address(orig) && silent_signature_allowed(remembered, email_grant_needed, orig, asker, linked_key.as_deref(), req.app_agent_pub_key.as_deref());
        // Offered only where a yes would be kept to: the email of an app
        // that is not connected from here is asked about each time.
        can_remember = !hides_its_address(orig)
            && silent_signature_allowed(true, email_grant_needed && !email_grant_recordable, orig, asker, linked_key.as_deref(), req.app_agent_pub_key.as_deref());
        if remembered && !email_grant_needed && !ok {
            log::info!("[ipc] /authenticate from remembered origin {} without its link key - asking instead of signing silently", crate::logged::mark(orig));
        }
        ok
    } else {
        false
    };

    let approved = if auto_approve_enabled() && !test_dialog_requested(&headers) {
        // Headless dev runs resolve the dialog automatically, matching
        // /sign, /sign-document and /link-identity - without this the
        // login-challenge signing path can't be exercised by the matrix.
        let deny = test_deny_requested(&headers);
        log::warn!(
            "AUTO-{} (dev): authenticate resolved headlessly",
            if deny { "DENY" } else { "APPROVE" }
        );
        !deny
    } else if auto_approved {
        // Surface auto-approved authentications so they are visible, not
        // silent - the user chose "remember" (or linked the app), but a
        // sign-in as them should never happen invisibly.
        let _ = state.app_handle.emit(
            "auth-auto-approved",
            serde_json::json!({ "app_name": req.app_name, "origin": origin }),
        );
        true
    } else {
        let info = AuthRequestInfo {
            id: String::new(), // the queue's id, set where the request is read
            app_name: req.app_name.clone(),
            origin: origin.clone(),
            reason: req.reason.clone(),
            client_id: req.client_id.clone(),
            scopes: scopes.clone(),
            share_email: share_email.clone(),
            email_unverified,
            email_missing,
            known_name,
            bound: origin_bound_to_client,
            can_remember,
        };
        // A sign-in already waiting that asks exactly what this one asks
        // (a page that sent its sign-in twice) is the same question: this
        // request takes that answer. A sign-in for anything else, the same
        // app asking for more included, waits its turn behind the one on
        // screen and is shown by itself; it never takes an answer given to
        // a dialog that did not show it.
        let prior = raise_window(&state.app_handle);
        let pushed = ask_person(
            &state,
            RequestKind::SignIn,
            &req.app_name,
            &origin,
            serde_json::to_value(&info).unwrap_or(serde_json::json!({})),
            // Two programs without a name look alike here. What they have
            // signed tells them apart: a yes to one is never another's.
            Some(if asker == Asker::Program { format!("{} {}", sign_in_join_key(&info), req.challenge.as_deref().unwrap_or_default()) } else { sign_in_join_key(&info) }),
        );
        if pushed.joined {
            log::info!("[auth] the same sign-in again from {} - waiting on the dialog already open", crate::logged::mark(origin.as_deref().unwrap_or("-")));
        }
        let asked = pushed.id.clone();
        let rx = pushed.answer;

        // Wait for the answer, a minute as a rule; two where an email is
        // to be added or confirmed first (the asker itself gives up a
        // little after that). Whatever the answer, the
        // window goes back where it was: the person is returning to the app
        // that asked (fix 7, VAULT_CONNECTION_UX.md).
        let patience = std::time::Duration::from_secs(if email_missing || email_unverified { 120 } else { 60 });
        let waited = tokio::time::timeout(patience, rx).await;
        restore_window(&state.app_handle, prior);
        match waited {
            Ok(Ok(result)) => {
                if result {
                    recheck_expected_identity_after_consent(&state)?;
                } else if crate::commands::email_comes_first(&asked) {
                    // Not a no: they are off to open a link in their mail.
                    return Err((
                        StatusCode::FORBIDDEN,
                        Json(IpcError {
                            error: "email_needed".into(),
                            description: Some("A link was sent to confirm the email this app asked for. Sign in again once it is opened.".into()),
                        }),
                    ));
                }
                result
            }
            Ok(Err(_)) => {
                // Channel closed (sender dropped)
                return Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(IpcError {
                        error: "internal_error".into(),
                        description: Some("Approval channel closed unexpectedly.".into()),
                    }),
                ));
            }
            Err(_) => {
                // Timeout: this request is no longer waiting (the queue
                // drops it once nobody waits on it). If another sign-in is
                // waiting behind it, that one's dialog takes the screen.
                show_next(&state, RequestKind::SignIn);
                return Err((
                    StatusCode::REQUEST_TIMEOUT,
                    Json(IpcError {
                        error: "timeout".into(),
                        description: Some(
                            "No response in Flowsta Vault - request timed out. Please try again.".into(),
                        ),
                    }),
                ));
            }
        }
    };

    // Approved without a dialog (a headless dev run): the same check the
    // dialog's approval is followed by.
    if approved {
        recheck_expected_identity_after_consent(&state)?;
    }
    if !approved {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "user_denied".into(),
                description: Some("User rejected the authentication request.".into()),
            }),
        ));
    }

    // User approved - build response
    // Extract identity + seed, then RELEASE the vault_config lock before
    // any further work. record_mau_event_if_needed (below) re-locks
    // vault_config, and std::sync::Mutex is non-reentrant - holding the
    // guard across that call self-deadlocks the handler. This bit: an
    // /authenticate carrying a client_id hung forever (handler entered,
    // never returned, the request thread stuck on the second lock).
    let (agent_pub_key, did, device_seed) = {
        let config = state.app_state.vault_config.lock().unwrap();
        let config = config.as_ref().ok_or_else(|| {
            (
                StatusCode::FORBIDDEN,
                Json(IpcError {
                    error: "vault_locked".into(),
                    description: Some("Vault was locked during approval.".into()),
                }),
            )
        })?;
        (
            config.agent_pub_key.clone(),
            config.did.clone(),
            config.device_seed.clone(),
        )
    };

    // Sign the challenge if provided
    let mut device_cosign: Option<(String, String)> = None;
    let signature = if let Some(ref challenge_b64) = req.challenge {
        let device_seed = device_seed.as_ref().ok_or_else(|| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(IpcError {
                    error: "no_device_seed".into(),
                    description: Some(
                        "Vault was created before signing support. Please re-create it.".into(),
                    ),
                }),
            )
        })?;

        let challenge_bytes = base64_standard_decode(challenge_b64).map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                Json(IpcError {
                    error: "invalid_challenge".into(),
                    description: Some("Could not decode 'challenge' as base64.".into()),
                }),
            )
        })?;

        // Reserved-prefix refusal: Flowsta's own auth protocols (relay login,
        // migration, device registration) are raw-Ed25519 over `flowsta-…`
        // canonical strings. Without this, an approved app could get a generic
        // "sign in" dialog accepted and actually mint a real Flowsta session
        // signature elsewhere (cross-protocol signing).
        //
        // ONE carve-out, and it is the reason this endpoint exists: the
        // vault-grant WEB LOGIN challenge (`flowsta-auth-challenge:v1:…`,
        // issued by auth-api) is signed HERE, and only for a first-party
        // Flowsta origin. Refusing it outright broke desktop web sign-in
        // entirely - the browser sends exactly this string. Third-party apps
        // authenticate with their own non-reserved challenges (e.g. the Your
        // Own AI proxy's random nonce), so they are unaffected by the
        // carve-out and still cannot have a login challenge signed.
        if challenge_bytes.starts_with(b"flowsta-") {
            let is_web_login_challenge =
                challenge_bytes.starts_with(b"flowsta-auth-challenge:v1:");
            // A LINKED app may have the web-login challenge for its own
            // client, or its companion web client, signed too: that is the
            // desktop-to-web hand-off (its web app opens signed in, the
            // browser never has to reach this Vault). The link consent is
            // the consent; the per-app trust setting decides the dialog.
            let linked_app_allows = is_web_login_challenge && {
                let linked = state.app_state.linked_third_party_apps.lock().unwrap();
                origin
                    .as_deref()
                    .and_then(|o| linked.iter().find(|a| a.origin.as_deref() == Some(o)))
                    .map(|a| linked_app_may_sign_web_login(a.client_id.as_deref(), a.companion_client_id.as_deref(), &challenge_bytes))
                    .unwrap_or(false)
            };
            if !(is_web_login_challenge && (is_flowsta_origin(origin.as_deref()) || linked_app_allows)) {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(IpcError {
                        error: "reserved_prefix".into(),
                        description: Some(
                            "Challenges with the reserved 'flowsta-' prefix cannot be signed via /authenticate.".into(),
                        ),
                    }),
                ));
            }
        }

        let mut seed_arr = [0u8; 32];
        seed_arr.copy_from_slice(device_seed);
        let sig = sign_with_device_seed(&seed_arr, &challenge_bytes);
        if challenge_bytes.starts_with(b"flowsta-auth-challenge:v1:") {
            if let Ok(challenge) = std::str::from_utf8(&challenge_bytes) {
                device_cosign = crate::device_registry::cosign(challenge);
            }
        }
        Some(base64_standard_encode(&sig))
    } else {
        None
    };
    let (device_key, device_signature) = match device_cosign {
        Some((key, signature)) => (Some(key), Some(signature)),
        None => (None, None),
    };

    // Record MAU event if client_id was provided (vault_config lock released)
    if let Some(ref client_id) = req.client_id {
        crate::mau::record_mau_event_if_needed(&state.app_state, client_id);
    }

    // The user allowed the email: file the grant (local store + server),
    // then hand the address to the app. Already-granted apps get it again
    // without a new record.
    let (email, email_verified) = match (share_email, req.client_id.as_deref()) {
        (Some(addr), Some(cid)) => {
            if email_grant_recordable {
                // The grant carries the app's REGISTERED name (fetched with
                // its scopes), never the requesting page's own label - the
                // login page calls itself "Flowsta", a harness "Matrix".
                let registered = state.app_state.verified_apps.lock().unwrap().get(cid).map(|a| a.name.clone());
                let grant_name = registered.unwrap_or_else(|| req.app_name.clone());
                crate::commands::record_email_grant(&state.app_state, cid, &grant_name).await;
            } else if email_grant_needed {
                log::info!(
                    "email shared with {} for {} on the user's say-so; no grant filed (origin not linked to that app)",
                    crate::logged::mark(origin.as_deref().unwrap_or("-")), crate::logged::mark(cid)
                );
            }
            (Some(addr), Some(true))
        }
        _ => (None, None),
    };

    // The log line for this sign-in: the page's own wording when it gave
    // one ("Sign in to Website-dev"), else the app's name.
    {
        let label = match req.reason.as_deref() {
            Some(r) if r.starts_with("Sign in to ") => r.replacen("Sign in", "Signed in", 1),
            _ => format!("Signed in to {}", req.app_name),
        };
        let detail = if auto_approved {
            Some("Remembered site - no dialog".to_string())
        } else if email.is_some() {
            Some("Your email was shared".to_string())
        } else {
            None
        };
        state.app_state.activity.record("sign_in", label, detail, origin.clone(), Some(req.app_name.clone()));
        // A Flowsta page signs in for many apps: its address belongs to none of them.
        let theirs = req.client_id.as_deref().filter(|_| origin_bound_to_client && !is_flowsta_origin(origin.as_deref()));
        note_signed_in(&state.app_state, origin.as_deref(), theirs);
    }

    let resp = AuthenticateResponse {
        success: true,
        did,
        agent_pub_key,
        signature,
        signed_at: chrono_now_iso(),
        email,
        email_verified,
        device_key,
        device_signature,
    };

    Ok(axum::response::IntoResponse::into_response(Json(resp)))
}

// ── POST /link-identity ────────────────────────────────────────────
//
// Purpose-specific endpoint for third-party Holochain apps to request
// an agent-linking signature from the Vault. Unlike /sign, this endpoint:
// 1. Computes the payload itself (the 78-byte sorted key pair)
// 2. Always requires user approval via a dialog
// 3. Returns the Vault's agent public key alongside the signature

#[derive(Deserialize)]
struct LinkIdentityRequest {
    /// Human-readable app name (fallback; API-verified name used when available).
    app_name: String,
    /// Developer client_id from dev.flowsta.com (required).
    client_id: String,
    /// The third-party app's agent public key in uhCAk... format.
    app_agent_pub_key: String,
    /// The app keeps the link token this answer carries and will send it
    /// on every call: its link is then reachable only with the token.
    #[serde(default)]
    require_link_token: bool,
    /// Only from the `flowsta` tool: the program that uses it, by the name
    /// it gives itself. It becomes a connection of its own.
    #[serde(default)]
    program_name: Option<String>,
}

#[derive(Serialize)]
struct LinkIdentityResponse {
    success: bool,
    vault_agent_pub_key: String,
    /// Base64 standard encoded Ed25519 signature (64 bytes).
    vault_signature: String,
    /// This install's link token (43 characters). The app keeps it and
    /// sends it as `link_token` on its calls; the Vault keeps only its hash.
    link_token: String,
}

/// What a program that asks to connect with no origin is told.
const LINK_NEEDS_AN_ORIGIN: &str = "A connection is kept under the origin a request carries, and this request carried none. Send the request from your app's window, or have your program send the origin you registered for your app in its Origin header.";

async fn link_identity_handler(
    State(state): State<Arc<IpcState>>,
    axum::extract::ConnectInfo(peer): axum::extract::ConnectInfo<crate::peer_owner::Peer>,
    headers: HeaderMap,
    Json(req): Json<LinkIdentityRequest>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "link-identity");
    // A link is kept under the origin its request carried, and found again
    // by the origin of each later request. A link made with none could
    // never be found: the person would approve a connection no call could
    // use, and the app could not remove it. Refused before any dialog.
    if origin.as_deref().map_or(true, str::is_empty) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "origin_required".into(),
                description: Some(LINK_NEEDS_AN_ORIGIN.into()),
            }),
        ));
    }
    note_site_app(&state.app_state, origin.as_deref(), &req.client_id);

    // Vault must be unlocked
    {
        let config = state.app_state.vault_config.lock().unwrap();
        if config.is_none() {
            return Err((
                StatusCode::FORBIDDEN,
                Json(IpcError {
                    error: "vault_locked".into(),
                    description: Some("Vault is locked. Unlock it first.".into()),
                }),
            ));
        }
    }

    // A program that connects by name: what it calls itself, where it runs
    // from as the Vault finds it, and what is known of it already.
    let before = state.app_state.linked_third_party_apps.lock().unwrap().iter().find(|a| a.app_agent_pub_key == req.app_agent_pub_key).cloned();
    if before.as_ref().and_then(|a| a.program.as_ref()).is_some_and(|p| p.paused) {
        return Err(program_paused());
    }
    let program = match req.program_name.as_deref() {
        None => None,
        Some(_) if origin.as_deref() != Some(crate::programs::TOOL_ORIGIN) => {
            return Err((StatusCode::BAD_REQUEST, Json(IpcError { error: "not_for_apps".into(), description: Some("Only the flowsta tool connects a program by name. An app connects as itself.".into()) })));
        }
        Some(given) => match crate::programs::name_of(given) {
            Ok(name) => Some(crate::programs::Program { name, runs_from: peer.program().await, used_at: unix_now(), paused: false }),
            Err(why) => return Err((StatusCode::BAD_REQUEST, Json(IpcError { error: "program_name".into(), description: Some(why.into()) }))),
        },
    };
    let declined = program.as_ref().map(|p| p.name.to_lowercase());
    if declined.as_ref().is_some_and(|name| marked_lately(&PROGRAMS_DENIED, name)) {
        return Err((StatusCode::FORBIDDEN, Json(IpcError { error: "user_denied".into(), description: Some("The person did not connect this program a moment ago.".into()) })));
    }
    let program_before = before.as_ref().filter(|_| program.is_some()).and_then(|a| a.program.clone());
    let ran_from = match (&program_before, &program) {
        (Some(was), Some(is)) if crate::programs::moved(was.runs_from.as_deref(), is.runs_from.as_deref()) => was.runs_from.clone(),
        _ => None,
    };
    let namesake = program.as_ref().is_some_and(|p| {
        state.app_state.linked_third_party_apps.lock().unwrap().iter().any(|a| a.app_agent_pub_key != req.app_agent_pub_key && a.program.as_ref().is_some_and(|other| other.name.eq_ignore_ascii_case(&p.name)))
    });

    // Parse the third-party app's agent public key
    let app_agent_39 = decode_agent_pub_key_string(&req.app_agent_pub_key).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            Json(IpcError {
                error: "invalid_agent_pub_key".into(),
                description: Some(
                    "Could not decode app_agent_pub_key. Expected uhCAk... format.".into(),
                ),
            }),
        )
    })?;

    // One app agent, one Flowsta identity: refuse an app agent that another
    // identity on this device already links (identities.rs explains why).
    // Checked before the API call and the dialog; the same agent under the
    // CURRENT identity passes (reinstall, restore, changed client_id).
    {
        let device_root = state.app_state.data_dir.clone();
        let current_root = state.app_state.identity_root();
        if let Some(hit) = crate::identities::app_agent_linked_elsewhere(&device_root, &current_root, &req.app_agent_pub_key) {
            log::warn!("[link-identity] refused: app agent already linked under another identity on this device");
            return Err((
                StatusCode::CONFLICT,
                Json(IpcError {
                    error: "agent_linked_elsewhere".into(),
                    description: Some(format!(
                        "This app is already connected to {} in this Vault. Open the app as that identity, or disconnect it there first.",
                        hit.identity_name
                    )),
                }),
            ));
        }
    }

    // Validate client_id: check cache first, then API
    if req.client_id.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(IpcError {
                error: "missing_client_id".into(),
                description: Some(
                    "client_id is required. Register your app at dev.flowsta.com to get one."
                        .into(),
                ),
            }),
        ));
    }

    // Always fetch fresh app info from the API so changes made in Website-dev
    // (scopes, org name, description) are reflected immediately. Fall back to
    // the local cache only if the API is unreachable (offline re-linking).
    let api_url = option_env!("FLOWSTA_API_URL")
        .unwrap_or("https://auth-api.flowsta.com");
    let verify_url = format!(
        "{}/api/v1/apps/verify?client_id={}",
        api_url.trim_end_matches('/'),
        req.client_id
    );

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap_or_default();

    // "Reachable" means a 2xx with a JSON body. A 5xx, a 429 or a proxy
    // error page is server trouble, not a verdict on the app - those fall
    // back to the offline cache exactly like a network failure does.
    let api_result: Result<serde_json::Value, String> = match client.get(&verify_url).send().await {
        Ok(resp) if resp.status().is_success() => {
            resp.json::<serde_json::Value>().await.map_err(|e| format!("bad JSON: {}", e.without_url()))
        }
        Ok(resp) => Err(format!("HTTP {}", resp.status().as_u16())),
        Err(e) => Err(e.without_url().to_string()),
    };

    let app_info = match api_result {
      Ok(body) => {
        // API reachable - use fresh data
        let valid = body.get("valid").and_then(|v| v.as_bool()).unwrap_or(false);
        if !valid {
            let error_code = body
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("app_not_found");
            let message = body
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("App not registered. Developers: register at dev.flowsta.com");
            return Err((
                StatusCode::FORBIDDEN,
                Json(IpcError {
                    error: error_code.into(),
                    description: Some(message.into()),
                }),
            ));
        }

        let app_obj = body.get("app").ok_or_else(|| {
            (
                StatusCode::BAD_GATEWAY,
                Json(IpcError {
                    error: "api_unreachable".into(),
                    description: Some("Invalid response from Flowsta API.".into()),
                }),
            )
        })?;

        let info = crate::commands::VerifiedAppInfo {
            name: app_obj
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(&req.app_name)
                .to_string(),
            description: app_obj
                .get("description")
                .and_then(|v| v.as_str())
                .map(String::from),
            app_type: app_obj
                .get("app_type")
                .and_then(|v| v.as_str())
                .unwrap_or("holochain")
                .to_string(),
            logo_url: app_obj
                .get("logo_url")
                .and_then(|v| v.as_str())
                .map(String::from),
            scopes: app_obj
                .get("scopes")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|s| s.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
            team_powers: app_obj.get("team_powers").filter(|v| v.is_object()).cloned(),
            organization_name: app_obj
                .get("organization_name")
                .and_then(|v| v.as_str())
                .map(String::from),
            companion_client_id: app_obj.get("companion_client_id").and_then(|v| v.as_str()).filter(|c| !c.is_empty()).map(String::from),
            allowed_origins: app_obj
                .get("allowed_origins")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|o| o.as_str().map(String::from)).collect())
                .unwrap_or_default(),
        };

        // Update cache with fresh data
        {
            let mut cache = state.app_state.verified_apps.lock().unwrap();
            cache.insert(req.client_id.clone(), info.clone());
        }
        state.app_state.save_verified_apps();

        info
      }
      Err(e) => {
        // API unreachable - fall back to local cache for offline re-linking
        log::warn!("[link-identity] the app lookup failed ({}); using what this Vault remembers of the app, if anything", e);
        let cache = state.app_state.verified_apps.lock().unwrap();
        match cache.get(&req.client_id).cloned() {
            Some(cached) => {
                log::debug!("Falling back to cached app info for {}", crate::logged::mark(&req.client_id));
                cached
            }
            None => return Err((
                StatusCode::SERVICE_UNAVAILABLE,
                Json(IpcError {
                    error: "api_unreachable".into(),
                    description: Some(
                        "Could not verify app with Flowsta. Check your internet connection."
                            .into(),
                    ),
                }),
            )),
        }
      }
    };

    // The app's maker may register the origins the app calls from. Once
    // any is registered, a request for the app from anywhere else is not
    // put to the person at all: a site cannot ask to connect as an app
    // whose maker says it never calls from there.
    let origin_registered = registered_origin(&app_info.allowed_origins, origin.as_deref());
    if origin_registered == Some(false) {
        log::warn!("[ipc] /link-identity for {} from an origin its registration does not list", crate::logged::mark(&req.client_id));
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "origin_not_registered".into(),
                description: Some("This app is not registered to connect from this address.".into()),
            }),
        ));
    }

    // Check for existing link with different client_id (app registration changed)
    let replacing_existing = {
        let linked = state.app_state.linked_third_party_apps.lock().unwrap();
        linked.iter().any(|a| {
            a.app_agent_pub_key == req.app_agent_pub_key
                && a.client_id.as_deref() != Some(&req.client_id)
        })
    };
    // The same app, or the same install's key, already connected from a
    // DIFFERENT origin: the dialog says both places, so a request that
    // borrows a known app's name is seen for what it is.
    let already_linked_from: Option<String> = {
        let linked = state.app_state.linked_third_party_apps.lock().unwrap();
        linked
            .iter()
            .filter(|a| a.client_id.as_deref() == Some(req.client_id.as_str()) || a.app_agent_pub_key == req.app_agent_pub_key)
            .filter_map(|a| a.origin.clone())
            .find(|o| Some(o.as_str()) != origin.as_deref())
    };

    // Always require user approval for identity linking
    // What the approval dialog shows
    let event_payload = serde_json::json!({
        "app_name": app_info.name,
        "organization_name": app_info.organization_name,
        "scopes": app_info.scopes,
        "description": app_info.description,
        "logo_url": app_info.logo_url,
        "origin": origin,
        "replacing_existing": replacing_existing,
        "client_id": req.client_id,
        // true: the app's maker registered this origin; false cannot reach
        // here; null: the maker registered none, so the origin is unverified.
        "origin_registered": origin_registered,
        "already_linked_from": already_linked_from,
        // A program by its own name: where it runs from, where it ran from
        // before if that changed, and whether another goes by that name.
        "program": program.as_ref().map(|p| serde_json::json!({ "key": req.app_agent_pub_key, "name": p.name, "runs_from": p.runs_from, "again": program_before.is_some(), "ran_from": ran_from, "namesake": namesake })),
    });

    // Headless dev runs resolve the dialog automatically, exactly as
    // /sign, /authenticate and /sign-document already do. Without this the
    // linked-app surface (every /backup endpoint gates on a link) could
    // not be exercised by the matrix at all.
    let approved = if auto_approve_enabled() && !test_dialog_requested(&headers) {
        let deny = test_deny_requested(&headers);
        log::warn!(
            "AUTO-{} (dev): link-identity resolved headlessly",
            if deny { "DENY" } else { "APPROVE" }
        );
        !deny
    } else {
        let prior = raise_window(&state.app_handle);
        let rx = ask_person(&state, RequestKind::Link, program.as_ref().map_or(app_info.name.as_str(), |p| p.name.as_str()), &origin, event_payload, None).answer;

        // Wait for user response with 60s timeout
        match tokio::time::timeout(std::time::Duration::from_secs(60), rx).await {
            Ok(Ok(result)) => {
                restore_window(&state.app_handle, prior);
                if result {
                    recheck_expected_identity_after_consent(&state)?;
                }
                result
            }
            Ok(Err(_)) => {
                restore_window(&state.app_handle, prior);
                return Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(IpcError {
                        error: "internal_error".into(),
                        description: Some("Approval channel closed unexpectedly.".into()),
                    }),
                ));
            }
            Err(_) => {
                // Timeout - clean up pending request and tuck Vault back.
                restore_window(&state.app_handle, prior);
                // A program that tries again at once does not bring the window back.
                if let Some(name) = &declined {
                    mark_now(&PROGRAMS_DENIED, name);
                }
                show_next(&state, RequestKind::Link);
                return Err((
                    StatusCode::REQUEST_TIMEOUT,
                    Json(IpcError {
                        error: "timeout".into(),
                        description: Some("User did not respond within 60 seconds.".into()),
                    }),
                ));
            }
        }
    };

    // Window restore happens in the interactive branch above, next to the
    // raise that paired with it.

    if approved {
        recheck_expected_identity_after_consent(&state)?;
    }
    if !approved {
        if let Some(name) = &declined {
            mark_now(&PROGRAMS_DENIED, name);
        }
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "user_denied".into(),
                description: Some("User rejected the identity link request.".into()),
            }),
        ));
    }

    // Paused while the question stood: a yes to connecting does not undo it.
    if program.is_some() && state.app_state.linked_third_party_apps.lock().unwrap().iter().any(|a| a.app_agent_pub_key == req.app_agent_pub_key && a.program.as_ref().is_some_and(|p| p.paused)) {
        return Err(program_paused());
    }

    // Linking is the stronger consent: treat it as an authenticate
    // approval for this session too (same in-memory lifetime as the
    // dialog's "remember" option), so a link immediately followed by an
    // /authenticate - the standard third-party sign-in sequence - shows
    // ONE dialog instead of two.
    // Never for the tool, with a name or without: every program that uses
    // it shares its origin, and a yes for one is not a yes for another.
    // Nor for a program that connects under a site's address: the next to
    // come from there is the site.
    let only_names_it = |o: &str| says_page(o) && facts_now(&state.app_state).asker != Asker::Page;
    if let Some(orig) = origin.as_ref().filter(|o| !hides_its_address(o) && !only_names_it(o) && o.as_str() != crate::programs::TOOL_ORIGIN) {
        let mut apps = state.app_state.approved_apps.lock().unwrap();
        if !apps.contains(orig) {
            apps.push(orig.clone());
        }
    }
    // User approved - extract signing material from vault config (scoped to drop lock)
    let (seed_arr, vault_ed25519_pub, vault_agent_39) = {
        let config = state.app_state.vault_config.lock().unwrap();
        let config = config.as_ref().ok_or_else(|| {
            (
                StatusCode::FORBIDDEN,
                Json(IpcError {
                    error: "vault_locked".into(),
                    description: Some("Vault was locked during approval.".into()),
                }),
            )
        })?;

        let device_seed = config.device_seed.as_ref().ok_or_else(|| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(IpcError {
                    error: "no_device_seed".into(),
                    description: Some(
                        "Vault was created before signing support. Please re-create it.".into(),
                    ),
                }),
            )
        })?;

        let mut arr = [0u8; 32];
        arr.copy_from_slice(device_seed);

        let pub_key = {
            let signing_key = ed25519_dalek::SigningKey::from_bytes(&arr);
            *signing_key.verifying_key().as_bytes()
        };
        let agent_39 = construct_agent_pub_key_bytes(&pub_key);

        (arr, pub_key, agent_39)
    }; // vault_config lock dropped here - safe to call MAU recording below

    // Build the 78-byte sorted agent pair payload
    // This is the same payload the integrity zome's sorted_agent_pair_bytes() produces
    let payload = build_sorted_agent_pair_payload(&vault_agent_39, &app_agent_39);

    // Sign the raw 78-byte payload (NOT MessagePack-encoded)
    // The reusable crate's integrity zome uses verify_signature_raw to verify this
    let signature = sign_with_device_seed(&seed_arr, &payload);

    let vault_agent_pub_key = construct_agent_pub_key_string(&vault_ed25519_pub);

    let link_token = mint_link_token();

    // What stood for the program where it ran before does not stand here.
    if ran_from.is_some() {
        crate::team_secrets::standing_stop_from(&crate::programs::asker_key(&req.client_id, Some(&req.app_agent_pub_key)));
    }

    // Track this linked app in state for the Vault UI and persist to disk
    {
        let mut linked = state.app_state.linked_third_party_apps.lock().unwrap();
        // The person's yes to seeing their teams is to the registered app
        // at the address it was given from: another install of it there
        // has it too; another app, or the same client id from another
        // address, never.
        // A program keeps only its own, and not once it runs from elsewhere.
        let own = program.as_ref().map(|_| req.app_agent_pub_key.as_str());
        let same = |a: &&crate::commands::LinkedThirdPartyApp| ran_from.is_none() && crate::programs::is_asker(a, &req.client_id, origin.as_deref(), own);
        let seals_allowed = linked.iter().filter(same).any(|a| a.seals_allowed);
        let teams_listed = linked.iter().filter(same).any(|a| a.teams_listed);
        let teams_allowed_as = linked.iter().filter(same).find_map(|a| a.teams_allowed_as.clone());
        if let Some(existing) = linked.iter_mut().find(|a| a.app_agent_pub_key == req.app_agent_pub_key) {
            // Update existing link (client_id, app name, or origin may have changed).
            // The name kept is the one the API verified and the dialog
            // showed, never the caller's own word for itself. A new token
            // ends the old one.
            existing.client_id = Some(req.client_id.clone());
            existing.app_name = app_info.name.clone();
            existing.origin = origin.clone();
            existing.linked_at = unix_now();
            existing.companion_client_id = app_info.companion_client_id.clone();
            existing.link_token_hash = Some(link_token_hash(&link_token));
            existing.token_required = req.require_link_token;
            existing.teams_allowed_as = teams_allowed_as.clone();
            existing.teams_listed = teams_listed;
            existing.seals_allowed = seals_allowed;
            existing.program = program.clone();
        } else {
            linked.push(crate::commands::LinkedThirdPartyApp {
                app_name: app_info.name.clone(),
                app_agent_pub_key: req.app_agent_pub_key.clone(),
                linked_at: unix_now(),
                client_id: Some(req.client_id.clone()),
                origin: origin.clone(),
                companion_client_id: app_info.companion_client_id.clone(),
                link_token_hash: Some(link_token_hash(&link_token)),
                token_required: req.require_link_token,
                teams_allowed_as,
                teams_listed,
                seals_allowed,
                program: program.clone(),
            });
        }
    }
    state.app_state.save_linked_apps();

    // Persist the scopes the user accepted for this app.
    {
        let mut scopes_store = state.app_state.linked_app_scopes.lock().unwrap();
        scopes_store.insert(req.client_id.clone(), app_info.scopes.clone());
    }
    state.app_state.save_linked_app_scopes();

    // Record MAU event for this app (first IPC interaction this month)
    crate::mau::record_mau_event_if_needed(&state.app_state, &req.client_id);

    // Emit event for real-time Vault UI update
    let _ = state.app_handle.emit(
        "linked-app-added",
        serde_json::json!({
            "app_name": program.as_ref().map_or(app_info.name.clone(), |p| p.name.clone()),
            "app_agent_pub_key": req.app_agent_pub_key,
            "linked_at": unix_now(),
        }),
    );

    let resp = LinkIdentityResponse {
        success: true,
        vault_agent_pub_key,
        vault_signature: base64_standard_encode(&signature),
        link_token,
    };

    Ok(axum::response::IntoResponse::into_response(Json(resp)))
}

// ── POST /revoke-identity ──────────────────────────────────────────
//
// Called by third-party apps to notify Vault that an identity link was revoked.
// No user approval needed - if the app says it revoked, we just clean up locally.

#[derive(Deserialize)]
struct RevokeIdentityRequest {
    #[allow(dead_code)]
    #[serde(default)]
    app_name: String,
    app_agent_pub_key: String,
    /// The install's link token, when it has one: proof the request is
    /// from the app that holds this link.
    #[serde(default)]
    link_token: Option<String>,
}

#[derive(Serialize)]
struct RevokeIdentityResponse {
    success: bool,
    /// Whether a link was removed (an app can tell "the Vault dropped it"
    /// from "there was nothing to drop").
    removed: bool,
}

/// Which of the links an unlink request may remove: its own, and only its
/// own. With a link token: the link that holds it (made from this origin).
/// Without: a link with the named key that was made from the request's own
/// origin. No caller, a Flowsta site included, removes another app's link
/// this way; the person does that in the Vault.
fn own_link_index(
    linked: &[crate::commands::LinkedThirdPartyApp],
    origin: Option<&str>,
    app_agent_pub_key: &str,
    token: Option<&str>,
) -> Option<usize> {
    let o = origin.filter(|o| !o.is_empty())?;
    match token.filter(|t| !t.is_empty()) {
        Some(t) => {
            let hash = link_token_hash(t);
            linked.iter().position(|a| a.origin.as_deref() == Some(o) && a.link_token_hash.as_deref() == Some(hash.as_str()))
        }
        None => linked
            .iter()
            .position(|a| a.origin.as_deref() == Some(o) && a.app_agent_pub_key == app_agent_pub_key && !a.token_required),
    }
}

async fn revoke_identity_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
    Json(req): Json<RevokeIdentityRequest>,
) -> Result<Json<RevokeIdentityResponse>, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "revoke-identity");

    // An app drops its own link; nobody drops another's. (An app that
    // chooses to disconnect needs no permission: the person pressed the
    // button in the app. What must not happen is a different party doing
    // it, or it happening unseen.)
    let removed = {
        let mut apps = state.app_state.linked_third_party_apps.lock().unwrap();
        own_link_index(&apps, origin.as_deref(), &req.app_agent_pub_key, req.link_token.as_deref()).map(|i| apps.remove(i))
    };
    let Some(gone) = removed else {
        // Nothing of this caller's matched. Not an error an app must
        // handle: it asked for its link to be gone, and it has none here.
        return Ok(Json(RevokeIdentityResponse { success: true, removed: false }));
    };
    state.app_state.save_linked_apps();

    // What the Vault's own Disconnect does, so the two paths leave the
    // same state: the permissions and the email grant go when no other
    // install of the app is still linked; the pass-without-a-dialog window
    // for this origin closes; the activity list says what happened.
    let gone_name = gone.program.as_ref().map_or(gone.app_name.clone(), |p| p.name.clone());
    state.app_state.requests.decline_from(&gone.app_agent_pub_key, crate::devices::now_ms());
    crate::team_secrets::standing_stop_from(&crate::programs::remembered_under(&gone));
    let another_install = gone.client_id.as_ref().is_some_and(|cid| {
        state.app_state.linked_third_party_apps.lock().unwrap().iter().any(|a| a.client_id.as_ref() == Some(cid))
    });
    if let (Some(cid), false) = (gone.client_id.as_ref(), another_install) {
        state.app_state.linked_app_scopes.lock().unwrap().remove(cid);
        state.app_state.save_linked_app_scopes();
        crate::commands::revoke_email_grant(&state.app_state, cid);
    }
    state.app_state.activity.record("app_unlinked", format!("{gone_name} disconnected itself"), None, origin.clone(), Some(gone_name.clone()));

    // Emit event for real-time Vault UI update
    let _ = state.app_handle.emit(
        "linked-app-revoked",
        serde_json::json!({ "app_agent_pub_key": gone.app_agent_pub_key, "app_name": gone_name, "by_app": true }),
    );

    Ok(Json(RevokeIdentityResponse { success: true, removed: true }))
}

// ── GET /link-status ──────────────────────────────────────────────
//
// Third-party apps call this to check if Vault still considers the link valid.
// Used to detect vault-side revocation.

#[derive(Serialize)]
struct LinkStatusResponse {
    linked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    app_name: Option<String>,
    /// The person paused this program: it is connected and asks for nothing.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    paused: bool,
}

async fn link_status_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
    query: axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Result<Json<LinkStatusResponse>, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "link-status");
    if let Some(client_id) = query.get("client_id") {
        note_site_app(&state.app_state, origin.as_deref(), client_id);
    }

    let app_agent_pub_key = query.get("app_agent_pub_key").cloned().unwrap_or_default();

    if !state.app_state.connections_known() {
        // An app that hears "not linked" throws its connection away, and the
        // note can be behind the list: a yes is given, never a no.
        let root = state.app_state.identity_root();
        let known = crate::at_rest::known_links(&root).unwrap_or_else(|| {
            // The first start of a Vault that keeps one.
            let links: Vec<crate::commands::LinkedThirdPartyApp> = crate::at_rest::still_plain(&root, crate::paths::LINKED_APPS).unwrap_or_default();
            crate::at_rest::KnownLinks::of(&links)
        });
        let linked = match origin.as_deref() {
            Some(o) if !is_flowsta_origin(Some(o)) => known.has_link(&app_agent_pub_key, o),
            _ => known.has_key(&app_agent_pub_key),
        };
        if !linked {
            return Err(not_unlocked_yet());
        }
        return Ok(Json(LinkStatusResponse { linked, app_name: None, paused: false }));
    }

    let apps = state.app_state.linked_third_party_apps.lock().unwrap();
    // "Am I linked?" is answered for the caller's own link: the origin it
    // was made from. A Flowsta site and a local program may ask about any.
    // Anyone else asking about a key is told it is not linked, as for a
    // key that is unknown.
    let any = origin.is_none() || is_flowsta_origin(origin.as_deref());
    let found = apps
        .iter()
        .find(|a| a.app_agent_pub_key == app_agent_pub_key && (any || (a.origin.is_some() && a.origin == origin)));

    Ok(match found {
        Some(app) => Json(LinkStatusResponse {
            linked: true,
            app_name: Some(app.app_name.clone()),
            paused: app.program.as_ref().is_some_and(|p| p.paused),
        }),
        None => Json(LinkStatusResponse {
            linked: false,
            app_name: None,
            paused: false,
        }),
    })
}

// ── Utility functions ───────────────────────────────────────────────

/// Returns current UTC time as ISO 8601 string (no chrono dependency).
fn chrono_now_iso() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = dur.as_secs();

    // Convert epoch seconds to date-time components
    let days = secs / 86400;
    let time_secs = secs % 86400;
    let hours = time_secs / 3600;
    let minutes = (time_secs % 3600) / 60;
    let seconds = time_secs % 60;

    // Days since 1970-01-01 to Y-M-D (simplified calendar arithmetic)
    let mut y = 1970i64;
    let mut remaining_days = days as i64;

    loop {
        let year_days = if is_leap(y) { 366 } else { 365 };
        if remaining_days < year_days {
            break;
        }
        remaining_days -= year_days;
        y += 1;
    }

    let leap = is_leap(y);
    let month_days: [i64; 12] = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];

    let mut m = 0usize;
    for (i, &md) in month_days.iter().enumerate() {
        if remaining_days < md {
            m = i;
            break;
        }
        remaining_days -= md;
    }

    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        y,
        m + 1,
        remaining_days + 1,
        hours,
        minutes,
        seconds,
    )
}

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

// ── Base64 decoding (standard alphabet) ─────────────────────────────

fn base64_standard_decode(input: &str) -> Result<Vec<u8>, ()> {
    fn val(c: u8) -> Result<u32, ()> {
        match c {
            b'A'..=b'Z' => Ok((c - b'A') as u32),
            b'a'..=b'z' => Ok((c - b'a' + 26) as u32),
            b'0'..=b'9' => Ok((c - b'0' + 52) as u32),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(()),
        }
    }
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        if chunk.len() < 2 {
            break;
        }
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push(((a << 2) | (b >> 4)) as u8);
        if chunk.len() > 2 && chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((((b & 0xF) << 4) | (c >> 2)) as u8);
            if chunk.len() > 3 && chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((((c & 0x3) << 6) | d) as u8);
            }
        }
    }
    Ok(out)
}

// ── POST /backup ───────────────────────────────────────────────────
//
// Third-party apps can store data in the vault for backup / portability.
// The vault encrypts the data at rest. User approval is required.

#[derive(Deserialize)]
struct BackupRequest {
    client_id: String,
    app_name: String,
    /// Optional label for named backups. If omitted, auto-generates a
    /// timestamped label so each call creates a new snapshot.
    label: Option<String>,
    /// The data to back up (JSON value - will be serialized to bytes).
    /// Exactly one of `data` / `data_base64` must be present.
    data: Option<serde_json::Value>,
    /// Raw bytes, base64-encoded - for compressed or binary payloads
    /// (e.g. gzipped JSON with a matching content_type). Stored verbatim.
    data_base64: Option<String>,
    /// MIME type hint (default: application/json).
    content_type: Option<String>,
    /// The team all of it is of, as `/teams` names it. Left out where a
    /// save holds more than one team's, or the person's own: then it stays
    /// whatever becomes of the team. Name it every time: a save made again
    /// without it is of no team. Refused with 409 `not_in_team` once the
    /// person is no longer in the team and its data goes, where the app was
    /// given the team's space on this device.
    team: Option<String>,
}

#[derive(Serialize)]
struct BackupResponse {
    success: bool,
    label: String,
    data_size: usize,
    created_at: i64,
}

async fn backup_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
    Json(req): Json<BackupRequest>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "backup");

    // SECURITY: caller must be linked AND can only save under its own client_id.
    // Without these checks, a hostile app could overwrite another app's backups
    // with bogus data (data destruction / poisoning).
    let caller_client_id = match origin_to_client_id(&state.app_state, origin.as_deref()) {
        Some(c) => c,
        None => {
            return Err((
                StatusCode::FORBIDDEN,
                Json(IpcError {
                    error: "not_linked".into(),
                    description: Some("This origin is not a linked third-party app.".into()),
                }),
            ));
        }
    };
    if caller_client_id != req.client_id {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "client_id_mismatch".into(),
                description: Some("Apps may only save backups under their own client_id.".into()),
            }),
        ));
    }

    // A copy of what the person added to a team is made with /team-copy only.
    if req.label.as_deref().is_some_and(|label| label.starts_with(crate::team_apps::COPY_LABEL)) {
        return Err((StatusCode::BAD_REQUEST, Json(IpcError { error: "reserved_label".into(), description: Some("That label is kept for the Vault's own copies. Use another.".into()) })));
    }

    // Restore-or-fresh still unanswered: this vault was just rebuilt from a
    // restored identity, and the user's export may be about to fill these
    // slots. Refuse writes (reads stay open) so an app launched too early
    // can't claim an empty slot first - the exact ordering mistake that
    // used to destroy backups. Cleared by "start fresh" or a completed
    // import on the Vault's own dashboard.
    if crate::commands::restore_choice_pending_path(&state.app_state.identity_root()).exists() {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "restore_choice_pending".into(),
                description: Some(
                    "The Vault was just restored and is waiting for its owner to import \
                     their export or choose to start fresh. Backups resume after that."
                        .into(),
                ),
            }),
        ));
    }

    // Backup key must be available (set on first unlock, persists through lock)
    {
        let bk = state.app_state.backup_key.lock().unwrap();
        if bk.is_none() {
            return Err((
                StatusCode::FORBIDDEN,
                Json(IpcError {
                    error: "vault_never_unlocked".into(),
                    description: Some("Vault has never been unlocked in this session. Unlock it first.".into()),
                }),
            ));
        }
    }

    // Serialize data to bytes - JSON value, or verbatim base64 bytes.
    let data_bytes = match (&req.data, &req.data_base64) {
        (Some(json), None) => serde_json::to_vec(json).map_err(|e| {
            (
                StatusCode::BAD_REQUEST,
                Json(IpcError {
                    error: "invalid_data".into(),
                    description: Some(format!("Failed to serialize data: {}", e)),
                }),
            )
        })?,
        (None, Some(b64)) => base64_standard_decode(b64).map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                Json(IpcError {
                    error: "invalid_data".into(),
                    description: Some("data_base64 is not valid base64".into()),
                }),
            )
        })?,
        _ => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(IpcError {
                    error: "invalid_data".into(),
                    description: Some(
                        "Provide exactly one of data (JSON) or data_base64 (bytes).".into(),
                    ),
                }),
            ))
        }
    };

    if let Some(team) = req.team.as_deref() {
        if team.is_empty() || team.len() > 200 {
            return Err((StatusCode::BAD_REQUEST, Json(IpcError { error: "invalid_team".into(), description: Some("Name the team by its id, as /teams gave it.".into()) })));
        }
        let link = the_link(&state.app_state, &caller_client_id, origin.as_deref());
        if asking_program(&state.app_state).is_none() && speaks_for_its_link(&state.app_state, origin.as_deref()) && crate::team_apps::saves_closed(&state.app_state, &link, team) {
            return Err((StatusCode::CONFLICT, Json(IpcError { error: "not_in_team".into(), description: Some("The person is no longer in this team, so nothing more of it is saved. Ask /team-past what to do.".into()) })));
        }
    }

    // Save the backup
    let meta = crate::backup::save_team_backup(
        &state.app_state,
        &req.client_id,
        &req.app_name,
        req.label.as_deref(),
        &data_bytes,
        req.content_type.as_deref(),
        req.team.as_deref(),
    )
    .map_err(|e| {
        // Surface the size limit as its own code - the SDK maps it to
        // BackupTooLargeError (also matches on HTTP 413).
        if e.starts_with("Backup too large") {
            (
                StatusCode::PAYLOAD_TOO_LARGE,
                Json(IpcError {
                    error: "backup_too_large".into(),
                    description: Some(e),
                }),
            )
        } else {
            (
                StatusCode::BAD_REQUEST,
                Json(IpcError {
                    error: "backup_failed".into(),
                    description: Some(e),
                }),
            )
        }
    })?;

    Ok(axum::response::IntoResponse::into_response(Json(
        BackupResponse {
            success: true,
            label: meta.label.unwrap_or_else(|| "latest".into()),
            data_size: meta.data_size,
            created_at: meta.created_at,
        },
    )))
}

// ── GET /backup/list ───────────────────────────────────────────────

/// GET /backup/limits - the backup contract, advertised so apps size their
/// objects against the vault they're actually talking to instead of
/// hardcoding a twin constant that drifts. Non-sensitive; no origin gate.
async fn backup_limits_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
) -> Json<serde_json::Value> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "backup_limits");
    Json(serde_json::json!({
        // One backup OBJECT may be at most this many bytes (transfer/memory
        // guard). Apps split larger payloads into named parts.
        "max_object_bytes": crate::backup::MAX_BACKUP_SIZE,
        // Only auto-timestamped snapshots ("backup-<ts>") rotate, keeping
        // the newest N. Named labels are app-managed state - never rotated.
        "auto_snapshot_keep": crate::backup::MAX_BACKUPS_PER_APP,
        "named_labels_rotate": false,
        // The server understands gzipped payloads (content_type containing
        // "gzip"): readable exports decompress; raw bytes round-trip as-is.
        "gzip_supported": true,
    }))
}

/// 403 `vault_locked` from a route that also answers while a locked Vault
/// still syncs (`/devices`, `/backup/list`). `syncing` says which locked it
/// is: false = syncing was stopped (or never kept), so an app need not wait
/// for a copy. A Vault before 1.8.0 sends no `syncing` at all.
fn locked_answer(syncing: bool) -> axum::response::Response {
    axum::response::IntoResponse::into_response((
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({ "error": "vault_locked", "description": "Vault is locked.", "syncing": syncing })),
    ))
}

/// GET /devices - the identity's devices for a linked app: each one's name,
/// platform and network generation, whether it is this device, and when this
/// Vault last heard from it directly (`heard_at`, seconds; a device heard in
/// the last few minutes has its Vault unlocked and reachable - every
/// unlocked Vault announces itself at least every `announce_every_secs`).
/// Removed devices are left out. Locked Vault: 403 `vault_locked`.
async fn devices_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "devices");
    if origin_to_client_id(&state.app_state, origin.as_deref()).is_none() {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError { error: "not_linked".into(), description: Some("This origin is not a linked third-party app.".into()) }),
        ));
    }
    let me = crate::paths::install_id(&state.app_state.data_dir).unwrap_or_default();
    if state.app_state.vault_config.lock().unwrap().is_none() {
        // Locked and still syncing: the devices as the last unlocked round
        // listed them, said to be as of then. Nothing an unlocked Vault
        // does not give the same app.
        let kept = crate::commands::syncing_while_locked(&state.app_state).then(|| crate::devices::kept_list(&state.app_state.identity_root())).flatten();
        let Some((records, as_of)) = kept else {
            return Ok(locked_answer(crate::commands::apps_sync_while_locked(&state.app_state)));
        };
        let devices: Vec<serde_json::Value> = records
            .iter()
            .filter(|d| d.removed_at.is_none())
            .map(|d| {
                serde_json::json!({
                    "device": d.install_id,
                    "name": d.name,
                    "platform": d.platform,
                    "generation": d.generation,
                    "this_device": d.install_id == me,
                    "heard_at": crate::devices::heard_at(&d.install_id),
                })
            })
            .collect();
        return Ok(axum::response::IntoResponse::into_response(Json(serde_json::json!({
            "devices": devices,
            "announce_every_secs": crate::devices::ANNOUNCE_EVERY_SECS,
            "catching_up": true,
            "known_count": crate::devices::known_device_count(&state.app_state.identity_root()),
            "locked": true,
            "as_of": as_of,
        }))));
    }
    let live = tokio::time::timeout(std::time::Duration::from_secs(5), crate::devices::list(&state.app_state))
        .await
        .ok()
        .and_then(|r| r.ok());
    // Just after a start or an unlock the identity's records are still being
    // read: the list is short or unreadable while this Vault already knows
    // how many devices there are. Say so, so an app shows "catching up" and
    // not "this is your only device" (10-20).
    let known = crate::devices::known_device_count(&state.app_state.identity_root());
    let live_count = live.as_ref().map(|l| l.iter().filter(|d| d.removed_at.is_none()).count()).unwrap_or(0);
    let catching_up = live.is_none() || live_count < known;
    let records = live.unwrap_or_default();
    let devices: Vec<serde_json::Value> = records
        .iter()
        .filter(|d| d.removed_at.is_none())
        .map(|d| {
            serde_json::json!({
                "device": d.install_id,
                "name": d.name,
                "platform": d.platform,
                "generation": d.generation,
                "this_device": d.install_id == me,
                "heard_at": crate::devices::heard_at(&d.install_id),
            })
        })
        .collect();
    Ok(axum::response::IntoResponse::into_response(Json(serde_json::json!({
        "devices": devices,
        "announce_every_secs": crate::devices::ANNOUNCE_EVERY_SECS,
        "catching_up": catching_up,
        "known_count": known,
    }))))
}

/// The linked app a request about agreements is from: its client id and
/// the name its person approved. A locked Vault answers `vault_locked`:
/// agreements are in the identity's private records.
fn agreements_caller(state: &IpcState, headers: &HeaderMap, action: &str) -> Result<(String, String), axum::response::Response> {
    let origin = extract_origin(headers);
    track_request(&state.app_state, origin.as_deref(), action);
    let Some(client_id) = origin_to_client_id(&state.app_state, origin.as_deref()) else {
        return Err(axum::response::IntoResponse::into_response((
            StatusCode::FORBIDDEN,
            Json(IpcError { error: "not_linked".into(), description: Some("This origin is not a linked third-party app.".into()) }),
        )));
    };
    if state.app_state.vault_config.lock().unwrap().is_none() {
        return Err(locked_answer(crate::commands::apps_sync_while_locked(&state.app_state)));
    }
    // A route that reads the team's history or the public record answers one
    // app only so often: a loop in an app is not a loop in the Vault.
    if let Some(a_minute) = a_minute_for(action) {
        static PACE: std::sync::Mutex<Option<Pace>> = std::sync::Mutex::new(None);
        if !PACE.lock().unwrap().get_or_insert_with(Pace::default).takes(&format!("{action} {}", asker_id(&state.app_state, &client_id)), a_minute, std::time::Instant::now()) {
            return Err(agreements_error(StatusCode::TOO_MANY_REQUESTS, "too_many_requests", "This app is asking too often. Ask again in a minute."));
        }
    }
    let app_name = state
        .app_state
        .linked_third_party_apps
        .lock()
        .unwrap()
        .iter()
        .find(|a| a.client_id.as_deref() == Some(client_id.as_str()))
        .map(|a| a.app_name.clone())
        .unwrap_or_else(|| "An app".to_string());
    let app_name = asking_program(&state.app_state).map_or(app_name, |(_, program)| program.name);
    Ok((client_id, app_name))
}

/// How many times a minute one app is answered on a route, where a route
/// has a limit: far above what an app needs, far below a tight loop.
fn a_minute_for(action: &str) -> Option<usize> {
    match action {
        "seal_check" => Some(120),
        // A person approves a run, or a yes stands for it: neither needs more.
        "team_secret_run" => Some(60),
        // A question to the person each time.
        "team_secret_set" => Some(6),
        // Each reads every team's secrets.
        "team_secret_check" => Some(60),
        "teams" | "team_check" | "team_space" | "team_list" => Some(600),
        // Each reads the team's whole history, for as many records as there are.
        "team_could" => Some(120),
        // May read a copy back each time.
        "team_past" | "team_left" => Some(60),
        // Each is written down and read back.
        "team_copy" => Some(10),
        // Each one is a question to the person.
        "team_change" => Some(30),
        _ => None,
    }
}

/// Counts what each asker was answered in the last minute.
#[derive(Default)]
struct Pace(std::collections::HashMap<String, std::collections::VecDeque<std::time::Instant>>);

impl Pace {
    /// True, and counted, when `asker` has had fewer than `a_minute` answers in the last minute.
    fn takes(&mut self, asker: &str, a_minute: usize, now: std::time::Instant) -> bool {
        let minute = std::time::Duration::from_secs(60);
        // Askers who have gone quiet are forgotten, so the list stays small.
        if self.0.len() > 256 {
            self.0.retain(|_, times| times.back().is_some_and(|last| now.duration_since(*last) < minute));
        }
        let times = self.0.entry(asker.to_string()).or_default();
        while times.front().is_some_and(|first| now.duration_since(*first) >= minute) {
            times.pop_front();
        }
        if times.len() >= a_minute {
            return false;
        }
        times.push_back(now);
        true
    }
}

fn agreements_error(status: StatusCode, error: &str, description: &str) -> axum::response::Response {
    axum::response::IntoResponse::into_response((status, Json(IpcError { error: error.into(), description: Some(description.into()) })))
}

#[derive(Deserialize)]
struct AgreementProposeRequest {
    /// The agreement, as a document in the format `flowsta.agreement.v1`.
    document: serde_json::Value,
}

/// POST /agreements/propose - a linked app hands the Vault an agreement it
/// drafted. Nothing is signed and nothing is sent: it waits in the person's
/// drafts, marked as written by a program and with the app's name, until
/// the person reads it and sends it, or deletes it. A document that is not
/// a valid agreement is not kept: 400 `not_valid` with `problems`, each a
/// sentence. Answers `{ proposal, title, before_sending }`; `proposal` is
/// the id the same app asks about later.
async fn agreement_propose_handler(State(state): State<Arc<IpcState>>, headers: HeaderMap, Json(req): Json<AgreementProposeRequest>) -> axum::response::Response {
    let (client_id, app_name) = match agreements_caller(&state, &headers, "agreement_propose") {
        Ok(caller) => caller,
        Err(answer) => return answer,
    };
    let kept = match crate::agreements::propose(&state.app_state, &req.document, &asker_id(&state.app_state, &client_id), &app_name).await {
        Ok(Ok(kept)) => kept,
        Ok(Err(crate::agreements::NotTaken::Problems(problems))) => {
            return axum::response::IntoResponse::into_response((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "not_valid", "description": "This is not a valid agreement.", "problems": problems })),
            ));
        }
        Ok(Err(crate::agreements::NotTaken::TooMany)) => {
            return agreements_error(StatusCode::TOO_MANY_REQUESTS, "too_many_waiting", "This app already has as many drafts waiting in the Vault as it may. The person sends or deletes one first.");
        }
        Err(e) => return agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &e),
    };
    let _ = state.app_handle.emit("agreements-changed", serde_json::json!({}));
    let me = crate::agreements::me(&state.app_state);
    let status = crate::agreements::proposal_status(&kept, me.as_deref(), crate::agreements::now_ms());
    axum::response::IntoResponse::into_response(Json(serde_json::json!({
        "proposal": kept.proposal.as_ref().map(|p| p.id.clone()),
        "title": status["title"],
        "before_sending": status["before_sending"],
    })))
}

/// GET /teams - a connected app reads which of the person's teams use it:
/// each team's id and name, the roles the person holds there, what the
/// team's agreement lets them do in this app, and which of the app's
/// tools are paused. Only teams whose agreement names this app, and never
/// who else is in a team. The first time, the Vault asks the person; their
/// yes is kept with the connection and ends with it. Answers
/// `{ app, teams }`; 400 `no_team_powers` for an app whose registration
/// declares nothing for teams; 403 `user_denied`.
async fn teams_handler(State(state): State<Arc<IpcState>>, headers: HeaderMap) -> axum::response::Response {
    let (client_id, app_name) = match agreements_caller(&state, &headers, "teams") {
        Ok(caller) => caller,
        Err(answer) => return answer,
    };
    let origin = extract_origin(&headers);
    // The person said no a moment ago: not asked again yet, and nothing is fetched.
    let asker = format!("{client_id} {}", origin.as_deref().unwrap_or_default());
    let headless = auto_approve_enabled() && !test_dialog_requested(&headers);
    if !headless && marked_lately(&TEAMS_DENIED, &asker) {
        return agreements_error(StatusCode::FORBIDDEN, "user_denied", "The person did not let this app see their teams.");
    }
    // What the app declares now, read again when the last read is old or
    // a test asks; the kept copy stands when Flowsta cannot be reached.
    if headless || !marked_lately(&TEAMS_READ, &client_id) {
        refresh_team_powers(&state.app_state, &client_id).await;
        mark_now(&TEAMS_READ, &client_id);
    }
    let Some(app) = crate::team_home::team_app_id(&state.app_state, &client_id) else {
        return agreements_error(StatusCode::BAD_REQUEST, "no_team_powers", "This app's registration says nothing of what it lets people do in a team.");
    };
    // The yes is to this registered app, from this address, under this id in teams.
    let this_link = |a: &crate::commands::LinkedThirdPartyApp| a.program.is_none() && a.client_id.as_deref() == Some(client_id.as_str()) && a.origin == origin;
    let speaks = speaks_for_its_link(&state.app_state, origin.as_deref());
    let allowed = speaks && state.app_state.linked_third_party_apps.lock().unwrap().iter().any(|a| this_link(a) && a.teams_allowed_as.as_deref() == Some(app.as_str()));
    if !allowed {
        let approved = if headless {
            !test_deny_requested(&headers)
        } else {
            let prior = raise_window(&state.app_handle);
            let rx = ask_person(&state, RequestKind::TeamAccess, &app_name, &origin, serde_json::json!({ "app_name": app_name, "origin": origin }), Some(format!("teams:{asker}"))).answer;
            let answered = tokio::time::timeout(std::time::Duration::from_secs(60), rx).await;
            restore_window(&state.app_handle, prior);
            match answered {
                Ok(Ok(true)) => match recheck_expected_identity_after_consent(&state) {
                    Ok(()) => true,
                    Err(refused) => return axum::response::IntoResponse::into_response(refused),
                },
                Ok(Ok(false)) => {
                    mark_now(&TEAMS_DENIED, &asker);
                    false
                }
                Ok(Err(_)) => return agreements_error(StatusCode::INTERNAL_SERVER_ERROR, "internal_error", "Approval channel closed unexpectedly."),
                Err(_) => {
                    show_next(&state, RequestKind::TeamAccess);
                    mark_now(&TEAMS_DENIED, &asker);
                    return agreements_error(StatusCode::REQUEST_TIMEOUT, "timeout", "User did not respond within 60 seconds.");
                }
            }
        };
        if !approved {
            return agreements_error(StatusCode::FORBIDDEN, "user_denied", "The person did not let this app see their teams.");
        }
        for link in state.app_state.linked_third_party_apps.lock().unwrap().iter_mut().filter(|a| speaks && this_link(a)) {
            link.teams_allowed_as = Some(app.clone());
        }
        state.app_state.save_linked_apps();
    }
    match crate::team_home::teams_for_app(&state.app_state, &app).await {
        Ok(teams) => axum::response::IntoResponse::into_response(Json(serde_json::json!({ "app": app, "teams": teams }))),
        Err(e) => agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &e),
    }
}

/// Whether a request is from a page in a browser, which is not a program
/// on this computer.
fn from_a_page(origin: Option<&str>) -> bool {
    !may_keep(origin) || origin.is_some_and(|o| o == "null" || o.contains("-extension://") || o.starts_with("file:") || o.starts_with("data:") || o.starts_with("blob:") || o == BROWSER_WITHOUT_ORIGIN)
}

/// Asks the person something about their teams for a program, in the
/// Vault's own window, and waits a minute for the answer.
async fn ask_about_teams(state: &Arc<IpcState>, headers: &HeaderMap, app_name: &str, origin: &Option<String>, payload: serde_json::Value, group: Option<String>) -> Result<bool, axum::response::Response> {
    if auto_approve_enabled() && !test_dialog_requested(headers) {
        return Ok(!test_deny_requested(headers));
    }
    let prior = raise_window(&state.app_handle);
    let rx = ask_person(state, RequestKind::TeamAccess, app_name, origin, payload, group).answer;
    let answered = tokio::time::timeout(std::time::Duration::from_secs(60), rx).await;
    restore_window(&state.app_handle, prior);
    match answered {
        Ok(Ok(true)) => recheck_expected_identity_after_consent(state).map(|()| true).map_err(axum::response::IntoResponse::into_response),
        Ok(Ok(false)) => Ok(false),
        Ok(Err(_)) => Err(agreements_error(StatusCode::INTERNAL_SERVER_ERROR, "internal_error", "Approval channel closed unexpectedly.")),
        Err(_) => {
            show_next(state, RequestKind::TeamAccess);
            Err(agreements_error(StatusCode::REQUEST_TIMEOUT, "timeout", "User did not respond within 60 seconds."))
        }
    }
}

/// GET /team-list - a program on this computer (the `flowsta` tool) reads
/// the teams its person is in: each team's id and name, the roles the
/// person holds, and the roles they may invite to or give. Never who else
/// is in a team. The first time, the Vault asks the person; their yes is
/// kept with the connection and ends with it. A web page cannot ask: 403
/// `not_for_web`. Answers `{ teams }`.
async fn team_list_handler(State(state): State<Arc<IpcState>>, headers: HeaderMap) -> axum::response::Response {
    let (client_id, app_name) = match agreements_caller(&state, &headers, "team_list") {
        Ok(caller) => caller,
        Err(answer) => return answer,
    };
    let origin = extract_origin(&headers);
    if from_a_page(origin.as_deref()) {
        return agreements_error(StatusCode::FORBIDDEN, "not_for_web", "Only a program on this computer can ask for every team its person is in.");
    }
    let asker = format!("all {} {}", asker_id(&state.app_state, &client_id), origin.as_deref().unwrap_or_default());
    let program = asking_program(&state.app_state).map(|(key, _)| key);
    let this_link = |a: &crate::commands::LinkedThirdPartyApp| crate::programs::is_asker(a, &client_id, origin.as_deref(), program.as_deref());
    let speaks = speaks_for_its_link(&state.app_state, origin.as_deref());
    let allowed = speaks && state.app_state.linked_third_party_apps.lock().unwrap().iter().any(|a| this_link(a) && a.teams_listed);
    if !allowed {
        let headless = auto_approve_enabled() && !test_dialog_requested(&headers);
        if !headless && marked_lately(&TEAMS_DENIED, &asker) {
            return agreements_error(StatusCode::FORBIDDEN, "user_denied", "The person did not let this program see their teams.");
        }
        match ask_about_teams(&state, &headers, &app_name, &origin, serde_json::json!({ "app_name": app_name, "origin": origin, "all": true }), Some(format!("teams-{asker}"))).await {
            Ok(true) => {}
            Ok(false) => {
                mark_now(&TEAMS_DENIED, &asker);
                return agreements_error(StatusCode::FORBIDDEN, "user_denied", "The person did not let this program see their teams.");
            }
            Err(answer) => {
                // Not answered: not asked again for a while either.
                mark_now(&TEAMS_DENIED, &asker);
                return answer;
            }
        }
        for link in state.app_state.linked_third_party_apps.lock().unwrap().iter_mut().filter(|a| speaks && this_link(a)) {
            link.teams_listed = true;
        }
        state.app_state.save_linked_apps();
    }
    match crate::team_home::teams_out(&state.app_state).await {
        Ok(teams) => axum::response::IntoResponse::into_response(Json(serde_json::json!({ "teams": crate::team_home::mine(&teams) }))),
        Err(e) => agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &e),
    }
}

/// Whether the person has let this program see their teams (`/team-list`),
/// and the program shows that it is the one they let.
fn sees_their_teams(state: &AppState, client_id: &str, origin: Option<&str>) -> bool {
    let program = asking_program(state).map(|(key, _)| key);
    speaks_for_its_link(state, origin) && state.linked_third_party_apps.lock().unwrap().iter().any(|a| crate::programs::is_asker(a, client_id, origin, program.as_deref()) && a.teams_listed)
}

/// POST /team-change `{ team, what, who, role }` - a program on this
/// computer asks its person to invite someone to a team (`what`:
/// `invite`; `who`: a username, an identity or an email address) or to
/// give or take away a role (`give_role`, `take_role`; `who`: a username
/// or an identity). `team` is its id or its name. The person must be
/// allowed to make the change by the team's agreement (403
/// `not_allowed` says why, and nothing is asked), and says yes in the
/// Vault's own window to one sentence that says it. Only for a program
/// the person has let see their teams (`/team-list`; 403
/// `teams_not_listed` otherwise, before anything else is said). The Vault then makes
/// the change as the team's page would: this identity proposes and signs
/// it. Answers `{ sentence, done }`: `done` is false for an invite (the
/// person invited answers in their own Vault) and for a change the
/// agreement asks more signatures for. A web page cannot ask.
async fn team_change_handler(State(state): State<Arc<IpcState>>, headers: HeaderMap, Json(req): Json<serde_json::Value>) -> axum::response::Response {
    let (client_id, app_name) = match agreements_caller(&state, &headers, "team_change") {
        Ok(caller) => caller,
        Err(answer) => return answer,
    };
    let origin = extract_origin(&headers);
    if from_a_page(origin.as_deref()) {
        return agreements_error(StatusCode::FORBIDDEN, "not_for_web", "Only a program on this computer can ask for a change to a team.");
    }
    // Nothing about a team is said to a program its person has not let see their teams.
    if !sees_their_teams(&state.app_state, &client_id, origin.as_deref()) {
        return agreements_error(StatusCode::FORBIDDEN, "teams_not_listed", "This program has not been let see this person's teams. It asks for the list first.");
    }
    // After a no, or a question left unanswered: quiet for a while.
    let asker = format!("change {} {}", asker_id(&state.app_state, &client_id), origin.as_deref().unwrap_or_default());
    let headless = auto_approve_enabled() && !test_dialog_requested(&headers);
    if !headless && marked_lately(&TEAMS_DENIED, &asker) {
        return agreements_error(StatusCode::FORBIDDEN, "user_denied", "The person said no a moment ago. Ask again in a few minutes.");
    }
    let text = |key: &str| req.get(key).and_then(serde_json::Value::as_str).unwrap_or("").trim().to_string();
    let (team, what, who, role) = (text("team"), text("what"), text("who"), text("role"));
    if [&team, &what, &who, &role].iter().any(|word| word.is_empty() || word.chars().count() > 320) {
        return agreements_error(StatusCode::BAD_REQUEST, "invalid_request", "Name the team, the change, the person and the role.");
    }
    let team = match crate::team_home::team_named(&state.app_state, &team).await {
        Ok(team) => team,
        Err(why) => return agreements_error(StatusCode::NOT_FOUND, "no_such_team", &why),
    };
    let read = |teams: Vec<crate::team_home::TeamOut>| teams.into_iter().find(|t| t.team == team);
    // What the person may do there comes first: nobody is looked up for a change they could not make.
    match crate::team_home::teams_out(&state.app_state).await.map(read) {
        Ok(Some(found)) => {
            if let Err(why) = crate::team_home::may_ask(&found, &what, &role) {
                return agreements_error(StatusCode::FORBIDDEN, "not_allowed", &why);
            }
        }
        Ok(None) => return agreements_error(StatusCode::NOT_FOUND, "no_such_team", "You are in no team by that name."),
        Err(e) => return agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &e),
    }
    // Who is meant: an identity as written, an email address for an
    // invite, else a username looked up as the team's page looks one up.
    let name = who.strip_prefix('@').unwrap_or(&who);
    let (who, shown) = if who.starts_with("did:") {
        if flowsta_agreements::did_key(&who).is_none() {
            return agreements_error(StatusCode::BAD_REQUEST, "invalid_request", "That is not a Flowsta identity.");
        }
        (who.clone(), who.clone())
    } else if name.contains('@') {
        // Shown exactly as it will be used: plain visible characters only.
        let plain = name.len() <= 254 && name.matches('@').count() == 1 && !name.starts_with('@') && !name.ends_with('@') && name.chars().all(|c| c.is_ascii_graphic());
        if what != "invite" || !plain {
            return agreements_error(StatusCode::BAD_REQUEST, "invalid_request", if plain { "Name them by username or identity." } else { "That does not read as an email address." });
        }
        (name.to_string(), name.to_string())
    } else {
        match crate::delivery::find_person_inner(name.to_string(), &state.app_state).await {
            Ok(Some(person)) => (person.did, format!("@{}", person.username.unwrap_or_else(|| name.to_string()))),
            Ok(None) => return agreements_error(StatusCode::NOT_FOUND, "no_such_person", "Nobody was found by that username."),
            Err(e) => return agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &e),
        }
    };
    // The change, the sentence and who makes it, read the same way before the question and after the yes.
    let asked = |found: Option<crate::team_home::TeamOut>| match found {
        Some(found) => crate::team_home::asked_change(&found, &what, &who, &shown, &role).map(|(asked, sentence)| (asked, sentence, found.title, found.me)),
        None => Err("You are in no team by that name.".to_string()),
    };
    let before = match crate::team_home::teams_out(&state.app_state).await.map(read) {
        Ok(found) => match asked(found) {
            Ok(asked) => asked,
            Err(why) => return agreements_error(StatusCode::FORBIDDEN, "not_allowed", &why),
        },
        Err(e) => return agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &e),
    };
    let (change, sentence, title) = (before.0.clone(), before.1.clone(), before.2.clone());
    match ask_about_teams(&state, &headers, &app_name, &origin, serde_json::json!({ "app_name": app_name, "origin": origin, "team": title, "change": sentence }), None).await {
        Ok(true) => {}
        Ok(false) => {
            mark_now(&TEAMS_DENIED, &asker);
            return agreements_error(StatusCode::FORBIDDEN, "user_denied", "The person did not make this change.");
        }
        Err(answer) => {
            mark_now(&TEAMS_DENIED, &asker);
            return answer;
        }
    }
    // Read again after the yes: the team may have changed while the question stood, and what is made is what was read out, by who was asked.
    match crate::team_home::teams_out(&state.app_state).await.map(read) {
        Ok(found) => match asked(found) {
            Ok(now) if now == before => {}
            Ok(_) => return agreements_error(StatusCode::CONFLICT, "changed", "The team changed while the question stood. Ask again."),
            Err(why) => return agreements_error(StatusCode::FORBIDDEN, "not_allowed", &why),
        },
        Err(e) => return agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &e),
    }
    match crate::team_home::make_asked(&state.app_state, &team, &change).await {
        Ok(done) => {
            let _ = state.app_handle.emit("agreements-changed", serde_json::json!({}));
            axum::response::IntoResponse::into_response(Json(serde_json::json!({ "team": team, "sentence": sentence, "done": done })))
        }
        Err(e) => agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_made", &e),
    }
}

#[derive(Deserialize)]
struct TeamSpaceRequest {
    /// The team's id, as `/teams` gave it.
    team: String,
}

/// POST /team-space `{ team }` - a connected app gets its space in one of
/// the person's teams: a network seed and a key made from the team's key
/// for this app alone, the same in every member's Vault. Only after the
/// person's yes to `/teams`, and only for a team they are in, that goes
/// on, and whose agreement names the app; any other team is 404
/// `no_such_team`. The space is this registered app's own: another app
/// that goes by the same id in teams is given another. Answers `{ team, app, generation, started, space, network_seed, key }`.
/// Nothing is asked of the person here. The Vault keeps a note, on this
/// device, that the app was given the space.
async fn team_space_handler(State(state): State<Arc<IpcState>>, headers: HeaderMap, Json(req): Json<TeamSpaceRequest>) -> axum::response::Response {
    let (client_id, _) = match agreements_caller(&state, &headers, "team_space") {
        Ok(caller) => caller,
        Err(answer) => return answer,
    };
    let origin = extract_origin(&headers);
    // The registration is read again as for `/teams`: an app Flowsta no
    // longer knows, or that now goes by another id, gets no space.
    if (auto_approve_enabled() && !test_dialog_requested(&headers)) || !marked_lately(&TEAMS_READ, &client_id) {
        refresh_team_powers(&state.app_state, &client_id).await;
        mark_now(&TEAMS_READ, &client_id);
    }
    let Some(app) = crate::team_home::team_app_id(&state.app_state, &client_id) else {
        return agreements_error(StatusCode::BAD_REQUEST, "no_team_powers", "This app's registration says nothing of what it lets people do in a team.");
    };
    let allowed = speaks_for_its_link(&state.app_state, origin.as_deref()) && state.app_state.linked_third_party_apps.lock().unwrap().iter().any(|a| a.program.is_none() && a.client_id.as_deref() == Some(client_id.as_str()) && a.origin == origin && a.teams_allowed_as.as_deref() == Some(app.as_str()));
    if !allowed {
        return agreements_error(StatusCode::FORBIDDEN, "teams_not_allowed", "Ask for the person's teams first: they have not let this app see them.");
    }
    if req.team.is_empty() || req.team.len() > 200 {
        return agreements_error(StatusCode::NOT_FOUND, "no_such_team", "The person is in no such team that uses this app.");
    }
    let Some(me) = crate::agreements::me(&state.app_state) else {
        return agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", "Unlock your Vault first.");
    };
    match crate::team_home::space_for_app(&state.app_state, &req.team, &app, &client_id).await {
        // Written down first: only an app this Vault knows to hold a space hears when its person leaves the team.
        Ok(Some(space)) => match crate::team_apps::gave(&state.app_state, &me, &the_link(&state.app_state, &client_id, origin.as_deref()), &space) {
            Ok(()) => axum::response::IntoResponse::into_response(Json(space)),
            Err(e) => agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &e),
        },
        Ok(None) => agreements_error(StatusCode::NOT_FOUND, "no_such_team", "The person is in no such team that uses this app."),
        Err(e) => agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &e),
    }
}

fn the_link(state: &AppState, client_id: &str, origin: Option<&str>) -> crate::team_apps::Link {
    let connected = state.linked_third_party_apps.lock().unwrap().iter().filter(|app| app.program.is_none() && app.client_id.as_deref() == Some(client_id)).filter_map(|app| app.origin.clone()).collect();
    crate::team_apps::Link { client_id: client_id.to_string(), origin: origin.unwrap_or_default().to_string(), connected }
}

/// Who asks about the teams its person is no longer in: a connected app
/// that shows its connection is its own, and never a program named on the
/// device, which is given no space.
fn past_caller(state: &IpcState, headers: &HeaderMap, action: &str) -> Result<(crate::team_apps::Link, String), axum::response::Response> {
    let (client_id, app_name) = agreements_caller(state, headers, action)?;
    let origin = extract_origin(headers);
    if asking_program(&state.app_state).is_some() || !speaks_for_its_link(&state.app_state, origin.as_deref()) {
        return Err(agreements_error(StatusCode::FORBIDDEN, "link_token_required", "Only the connected app itself can ask this. Send the link token it was given."));
    }
    Ok((the_link(&state.app_state, &client_id, origin.as_deref()), app_name))
}

#[derive(Deserialize)]
struct TeamPastRequest {
    /// A fresh random value, 64 hex characters.
    nonce: String,
    /// The copies the app handed over, each by its team: the hash the
    /// Vault answered with.
    #[serde(default)]
    copies: std::collections::BTreeMap<String, String>,
    /// The teams that have what the person added there, where the app can
    /// tell: it is on the device of someone else in the team.
    #[serde(default)]
    shared: Vec<String>,
}

/// POST /team-past `{ nonce, copies?, shared? }` - a connected app asks what to do
/// with the data of teams its person is no longer in. It hears only of
/// teams whose space it was given on this device, and only this much:
/// `{ did, past: [{ team, generation, spaces, do, until?, copy?, shared?,
/// ends, signed }] }`. `do` is `wait` (`until`: a day, where one is known),
/// `copy` (hand over a copy of what the person added with `/team-copy`;
/// nothing is removed), `copy_and_remove` (hand over a copy, then ask
/// again with its hash in `copies`) or `remove` (`copy`: the hash it rests
/// on). `spaces` are the spaces it is about, by
/// name, up to the generation given. Signed by this device as the person,
/// over the app's id, its nonce, and all of it; good until `ends`, five
/// minutes on. The app asks again, with a new nonce, right before it
/// removes anything. A team where everything stays and no copy is owed is
/// not in the list.
///
/// Two things only the app can know. Right after the person pressed Leave
/// it is told `wait`, for a day at most, unless it names the team in
/// `shared`: what they added last may have reached nobody else yet, and
/// the app keeps the team's network running until it has. An answer that
/// rests on that word says so (`shared`, signed with the rest). And two
/// identities on one device can be in the same team, whose space has one
/// name: the app removes it only once every identity it was given that
/// space for was itself told `remove`, and reports it for each.
/// Nothing is asked of the person here.
async fn team_past_handler(State(state): State<Arc<IpcState>>, headers: HeaderMap, Json(req): Json<TeamPastRequest>) -> axum::response::Response {
    let (link, _) = match past_caller(&state, &headers, "team_past") {
        Ok(caller) => caller,
        Err(answer) => return answer,
    };
    if !crate::team_apps::plain_nonce(&req.nonce) || req.copies.len() > 1000 || req.shared.len() > 1000 {
        return agreements_error(StatusCode::BAD_REQUEST, "invalid_request", "Send a fresh random value of 32 bytes, as 64 hex characters.");
    }
    match crate::team_apps::tell(&state.app_state, &link, &req.nonce, &crate::team_apps::Said { copies: req.copies, shared: req.shared }) {
        Ok(told) => axum::response::IntoResponse::into_response(Json(told)),
        Err(e) => agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &e),
    }
}

#[derive(Deserialize)]
struct TeamCopyRequest {
    team: String,
    nonce: String,
    /// The copy, in base64: what the person added themselves, and nothing else.
    data_base64: String,
    content_type: Option<String>,
}

/// POST /team-copy `{ team, nonce, data_base64, content_type? }` - the
/// copy of what the person added to a team they are no longer in. Taken
/// only where `/team-past` says `copy`, `copy_and_remove` or `remove` for that
/// team: 404 `no_copy_due` otherwise. The Vault keeps it beside the app's
/// saves, where the person finds it, reads it back, and answers
/// `{ did, team, hash, size, ends, signed }`. An app may send it again
/// until it has removed its data; the last one counts. Where the answer is
/// `copy`, and so everything stays, the first one that reads back is kept,
/// and another one gets 404 `no_copy_due`. 400 `empty_copy` for one of no
/// bytes, 413 when it is too
/// large and 503 `not_kept` when it could not be kept: then nothing is to
/// be removed.
async fn team_copy_handler(State(state): State<Arc<IpcState>>, headers: HeaderMap, Json(req): Json<TeamCopyRequest>) -> axum::response::Response {
    let (link, app_name) = match past_caller(&state, &headers, "team_copy") {
        Ok(caller) => caller,
        Err(answer) => return answer,
    };
    if crate::commands::restore_choice_pending_path(&state.app_state.identity_root()).exists() {
        return agreements_error(StatusCode::FORBIDDEN, "restore_choice_pending", "The Vault was just restored and is waiting for its owner to import their export or choose to start fresh.");
    }
    let data = base64_standard_decode(&req.data_base64);
    let (true, Ok(data)) = (crate::team_apps::plain_nonce(&req.nonce), data) else {
        return agreements_error(StatusCode::BAD_REQUEST, "invalid_request", "Send the copy in base64, and a fresh random value of 32 bytes as 64 hex characters.");
    };
    use crate::team_apps::NoCopy;
    match crate::team_apps::take_copy(&state.app_state, &link, &app_name, &req.team, &req.nonce, &data, req.content_type.as_deref()) {
        Ok(kept) => axum::response::IntoResponse::into_response(Json(kept)),
        Err(NoCopy::Empty) => agreements_error(StatusCode::BAD_REQUEST, "empty_copy", "The copy holds nothing. Where the person added nothing, hand over one that says so."),
        Err(NoCopy::NotDue) => agreements_error(StatusCode::NOT_FOUND, "no_copy_due", "No copy is due for this team."),
        Err(NoCopy::TooBig(why)) => agreements_error(StatusCode::PAYLOAD_TOO_LARGE, "backup_too_large", &why),
        Err(NoCopy::Failed(why)) => agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_kept", &why),
    }
}

#[derive(Deserialize)]
struct TeamLeftRequest {
    team: String,
    /// The spaces the app removed, by name.
    spaces: Vec<String>,
    /// How many things were in them, where the app can say.
    count: Option<u64>,
}

/// POST /team-left `{ team, spaces, count? }` - the app removed what it
/// held of a team its person is no longer in. The Vault shows the person
/// that the app says so; it can't look inside an app. Answers `{ noted }`,
/// how many of those spaces this app had been told to remove: 404
/// `no_such_team` where that is none.
async fn team_left_handler(State(state): State<Arc<IpcState>>, headers: HeaderMap, Json(req): Json<TeamLeftRequest>) -> axum::response::Response {
    let (link, _) = match past_caller(&state, &headers, "team_left") {
        Ok(caller) => caller,
        Err(answer) => return answer,
    };
    if req.spaces.is_empty() || req.spaces.len() > 1000 {
        return agreements_error(StatusCode::BAD_REQUEST, "invalid_request", "Name the spaces that were removed, 1000 at most.");
    }
    match crate::team_apps::app_removed(&state.app_state, &link, &req.team, &req.spaces, req.count) {
        Ok(Some(noted)) => axum::response::IntoResponse::into_response(Json(serde_json::json!({ "noted": noted }))),
        Ok(None) => agreements_error(StatusCode::NOT_FOUND, "no_such_team", "Nothing of that team is known to be held by this app."),
        Err(e) => agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &e),
    }
}

#[derive(Deserialize)]
struct TeamCheckRequest {
    /// The team's id, as `/teams` gave it.
    team: String,
    /// The identities to ask about, as `did:flowsta:` ids: 200 at most.
    who: Vec<String>,
}

/// POST /team-check `{ team, who }` - a connected app asks about people it
/// met in a team's space: for each identity named, whether they are in the
/// team as a person or an AI, and what the team's agreement lets them do in
/// this app. Read from the team's history as this device holds it, so each
/// member's copy of an app checks what others wrote against the member's
/// own Vault. Only after the person's yes to `/teams`, only for a team
/// they are in whose agreement names this app, and only of the identities
/// asked about: the team's list of members is given to no app. Answers
/// `{ team, generation, point, started, ended, paused, members: [{ did,
/// kind, can }] }`, or `not_ready` while the change the team's home began
/// with is still on its way here. `point` is the newest point in the team's history and
/// `started` the one the team's home began at: an app writes `point` into
/// what its person makes, and asks `/team-could` about it later.
/// Nothing is asked of the person here and nothing is written.
async fn team_check_handler(State(state): State<Arc<IpcState>>, headers: HeaderMap, Json(req): Json<TeamCheckRequest>) -> axum::response::Response {
    let (client_id, _) = match agreements_caller(&state, &headers, "team_check") {
        Ok(caller) => caller,
        Err(answer) => return answer,
    };
    let origin = extract_origin(&headers);
    if (auto_approve_enabled() && !test_dialog_requested(&headers)) || !marked_lately(&TEAMS_READ, &client_id) {
        refresh_team_powers(&state.app_state, &client_id).await;
        mark_now(&TEAMS_READ, &client_id);
    }
    let Some(app) = crate::team_home::team_app_id(&state.app_state, &client_id) else {
        return agreements_error(StatusCode::BAD_REQUEST, "no_team_powers", "This app's registration says nothing of what it lets people do in a team.");
    };
    let allowed = speaks_for_its_link(&state.app_state, origin.as_deref()) && state.app_state.linked_third_party_apps.lock().unwrap().iter().any(|a| a.program.is_none() && a.client_id.as_deref() == Some(client_id.as_str()) && a.origin == origin && a.teams_allowed_as.as_deref() == Some(app.as_str()));
    if !allowed {
        return agreements_error(StatusCode::FORBIDDEN, "teams_not_allowed", "Ask for the person's teams first: they have not let this app see them.");
    }
    if req.who.len() > 200 || req.who.iter().any(|did| did.is_empty() || did.len() > 200) {
        return agreements_error(StatusCode::BAD_REQUEST, "invalid_request", "Name 200 identities at most, each as its did:flowsta: id.");
    }
    if req.team.is_empty() || req.team.len() > 200 {
        return agreements_error(StatusCode::NOT_FOUND, "no_such_team", "The person is in no such team that uses this app.");
    }
    match crate::team_home::check_for_app(&state.app_state, &req.team, &app, &req.who).await {
        Ok(Some(members)) => axum::response::IntoResponse::into_response(Json(members)),
        Ok(None) => agreements_error(StatusCode::NOT_FOUND, "no_such_team", "The person is in no such team that uses this app."),
        Err(e) => agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &e),
    }
}

/// How many records one `/team-could` asks about, how many limits one of
/// them names, and how many points all of them name together.
const COULD_RECORDS: usize = 500;
const COULD_LIMITS: usize = 4;
const COULD_POINTS: usize = 1000;

#[derive(Deserialize)]
struct TeamCouldRequest {
    team: String,
    records: Vec<crate::team_home::Made>,
}

/// Whether these questions are ones an app may ask: no more than there is
/// room for, and only about its own powers.
fn could_be_asked(app: &str, records: &[crate::team_home::Made]) -> bool {
    let own = format!("app:{app}:");
    let plain = |text: &str| !text.is_empty() && text.len() <= 200;
    let points: std::collections::BTreeSet<&str> = records.iter().flat_map(|one| [one.at.as_str()].into_iter().chain(one.not_before.iter().map(String::as_str))).collect();
    !records.is_empty()
        && records.len() <= COULD_RECORDS
        && points.len() <= COULD_POINTS
        && points.iter().all(|point| plain(point))
        && records.iter().all(|one| plain(&one.who) && one.not_before.len() <= COULD_LIMITS && one.power.as_ref().is_none_or(|power| power.len() <= 200 && power.starts_with(&own)))
}

/// POST /team-could `{ team, records: [{ who, power?, at, made, generation,
/// not_before?, person? }] }` - a connected app asks about what it holds
/// of a team: could its author do that when they did it? So a poll stays
/// when whoever made it leaves, or may make none any more. `/team-check`
/// says what people may do now.
///
/// "When" is a point in the team's history, and not a time anybody chose:
/// `at` is the `point` that `/team-check` gave when the record was made,
/// and the record is signed with it. `made` is the record's own time, read
/// only for what ends on a day. `generation` is the home whose space it was
/// first made in: nothing counts as made before that home began. Each of
/// `not_before` is one more such limit, for a vote the point of its poll.
/// `power` is one of the app's own; without it the question is whether
/// they were taking part in the team. With `person` no AI counts.
///
/// Answers `{ team, point, answers }`, one for each record in the order
/// asked: `yes`, `no`, or `not_known` for a point this device has not read
/// yet. The answers belong to this `point`: a change that reaches this
/// device later can turn one, so ask again once it is another, and about
/// what is not known a day later as well. `no` is the same for someone who
/// was never in the team. A power held by asking is a yes
/// only while a standing yes stood for it.
///
/// Only an app that was given a space of this team on this device and
/// still holds it: also once the team has ended, or its person is no
/// longer in it. 500 records at most, with 1000 points between them.
/// Nothing is asked of the person here and nothing is written.
async fn team_could_handler(State(state): State<Arc<IpcState>>, headers: HeaderMap, Json(req): Json<TeamCouldRequest>) -> axum::response::Response {
    let (client_id, _) = match agreements_caller(&state, &headers, "team_could") {
        Ok(caller) => caller,
        Err(answer) => return answer,
    };
    let origin = extract_origin(&headers);
    // Read again what the app is registered for, as `/team-check` does.
    if (auto_approve_enabled() && !test_dialog_requested(&headers)) || !marked_lately(&TEAMS_READ, &client_id) {
        refresh_team_powers(&state.app_state, &client_id).await;
        mark_now(&TEAMS_READ, &client_id);
    }
    let Some(app) = crate::team_home::team_app_id(&state.app_state, &client_id) else {
        return agreements_error(StatusCode::BAD_REQUEST, "no_team_powers", "This app's registration says nothing of what it lets people do in a team.");
    };
    let allowed = speaks_for_its_link(&state.app_state, origin.as_deref()) && state.app_state.linked_third_party_apps.lock().unwrap().iter().any(|a| a.program.is_none() && a.client_id.as_deref() == Some(client_id.as_str()) && a.origin == origin && a.teams_allowed_as.as_deref() == Some(app.as_str()));
    if !allowed {
        return agreements_error(StatusCode::FORBIDDEN, "teams_not_allowed", "Ask for the person's teams first: they have not let this app see them.");
    }
    if !could_be_asked(&app, &req.records) {
        return agreements_error(StatusCode::BAD_REQUEST, "invalid_request", "Ask about 1 to 500 records, each with who made it, the point and the home it was made at, and only about this app's own powers.");
    }
    let Some(me) = crate::agreements::me(&state.app_state) else {
        return agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", "Unlock your Vault first.");
    };
    let no_such = || agreements_error(StatusCode::NOT_FOUND, "no_such_team", "This app holds nothing of such a team here.");
    match crate::team_apps::holds(&state.app_state, &me, &the_link(&state.app_state, &client_id, origin.as_deref()), &req.team) {
        Ok(true) => {}
        Ok(false) => return no_such(),
        Err(e) => return agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &e),
    }
    match crate::team_home::could_for_app(&state.app_state, &req.team, &req.records).await {
        Ok(Some(could)) => axum::response::IntoResponse::into_response(Json(could)),
        Ok(None) => no_such(),
        Err(e) => agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &e),
    }
}

#[derive(Deserialize)]
struct SealRequest {
    /// The 32 bytes to seal, in hex: the app's own hash of what it holds.
    hash: String,
    /// Write the public record now, where it would wait for the day's.
    #[serde(default)]
    now: bool,
}

/// POST /seal `{ hash, now? }` - a connected app asks that 32 bytes of its
/// own be sealed under the person's identity: the identity's next public
/// record (one a day, or at once with `now`, a few times a day per app at
/// most) then shows the person's Vault held those bytes at the time the
/// record states, which the sealing device sets and the network holds to
/// within minutes of its own. The public record says nothing of what was
/// sealed, how much, or for which app.
/// The person is asked once per app. Asking again for the same bytes
/// answers where the seal stands: `{ state: "waiting" | "sealed", hash,
/// at, seal? }`, and `seal` is what any Vault's `/seal-check` reads.
async fn seal_handler(State(state): State<Arc<IpcState>>, headers: HeaderMap, Json(req): Json<SealRequest>) -> axum::response::Response {
    let (client_id, app_name) = match agreements_caller(&state, &headers, "seal") {
        Ok(caller) => caller,
        Err(answer) => return answer,
    };
    let Some(hash) = (req.hash.len() == 64).then(|| hex::decode(&req.hash).ok()).flatten().and_then(|b| <[u8; 32]>::try_from(b).ok()) else {
        return agreements_error(StatusCode::BAD_REQUEST, "invalid_request", "Give the 32 bytes to seal as 64 hex characters.");
    };
    let origin = extract_origin(&headers);
    let asker = format!("{client_id} {}", origin.as_deref().unwrap_or_default());
    let headless = auto_approve_enabled() && !test_dialog_requested(&headers);
    if !headless && marked_lately(&SEALS_DENIED, &asker) {
        return agreements_error(StatusCode::FORBIDDEN, "user_denied", "The person did not let this app seal things for them.");
    }
    let this_link = |a: &crate::commands::LinkedThirdPartyApp| a.program.is_none() && a.client_id.as_deref() == Some(client_id.as_str()) && a.origin == origin;
    let speaks = speaks_for_its_link(&state.app_state, origin.as_deref());
    let allowed = speaks && state.app_state.linked_third_party_apps.lock().unwrap().iter().any(|a| this_link(a) && a.seals_allowed);
    if !allowed {
        let approved = if headless {
            !test_deny_requested(&headers)
        } else {
            let prior = raise_window(&state.app_handle);
            let rx = ask_person(&state, RequestKind::SealAccess, &app_name, &origin, serde_json::json!({ "app_name": app_name, "origin": origin }), Some(format!("seals:{asker}"))).answer;
            let answered = tokio::time::timeout(std::time::Duration::from_secs(60), rx).await;
            restore_window(&state.app_handle, prior);
            match answered {
                Ok(Ok(true)) => match recheck_expected_identity_after_consent(&state) {
                    Ok(()) => true,
                    Err(refused) => return axum::response::IntoResponse::into_response(refused),
                },
                Ok(Ok(false)) => {
                    mark_now(&SEALS_DENIED, &asker);
                    false
                }
                Ok(Err(_)) => return agreements_error(StatusCode::INTERNAL_SERVER_ERROR, "internal_error", "Approval channel closed unexpectedly."),
                Err(_) => {
                    show_next(&state, RequestKind::SealAccess);
                    mark_now(&SEALS_DENIED, &asker);
                    return agreements_error(StatusCode::REQUEST_TIMEOUT, "timeout", "User did not respond within 60 seconds.");
                }
            }
        };
        if !approved {
            return agreements_error(StatusCode::FORBIDDEN, "user_denied", "The person did not let this app seal things for them.");
        }
        for link in state.app_state.linked_third_party_apps.lock().unwrap().iter_mut().filter(|a| speaks && this_link(a)) {
            link.seals_allowed = true;
        }
        state.app_state.save_linked_apps();
    }
    match crate::seals::ask_for_app(&state.app_state, &client_id, &hash, req.now).await {
        Ok(Some(seal)) => axum::response::IntoResponse::into_response(Json(seal)),
        Ok(None) => agreements_error(StatusCode::TOO_MANY_REQUESTS, "too_many_waiting", "This app has had too many things sealed today."),
        Err(e) => agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &e),
    }
}

#[derive(Deserialize)]
struct SealCheckRequest {
    /// A seal, as some Vault's `/seal` gave it.
    seal: serde_json::Value,
}

/// POST /seal-check `{ seal }` - a connected app checks a seal it was
/// handed, its own or another person's: the proof must lead to the record
/// the seal names, and the public signing network must hold that record,
/// signed for the identity the seal names (anyone can write a record of
/// a root they saw, so no one else is answered about). Answers `{ app,
/// hash, sealed_by: [{ did, sealed_at }] }`; `sealed_by` is empty when
/// the public record does not bear the seal out (or has not reached this
/// device yet). Whether the sealing device was later removed is not read. A seal that
/// does not hold together is 400 `invalid_seal`. Reads the public record
/// only: nothing of the person's is given, and nothing is asked of them.
async fn seal_check_handler(State(state): State<Arc<IpcState>>, headers: HeaderMap, Json(req): Json<SealCheckRequest>) -> axum::response::Response {
    if let Err(answer) = agreements_caller(&state, &headers, "seal_check") {
        return answer;
    }
    if req.seal.to_string().len() > 16 * 1024 {
        return agreements_error(StatusCode::BAD_REQUEST, "invalid_seal", "This is not a seal.");
    }
    match crate::seals::check_app_seal(&state.app_state, &req.seal).await {
        Ok(Ok(checked)) => axum::response::IntoResponse::into_response(Json(checked)),
        Ok(Err(why)) => agreements_error(StatusCode::BAD_REQUEST, "invalid_seal", &why),
        Err(e) => agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &e),
    }
}

/// POST /team-secret/set `{ team, secret, from? }`: a program on this
/// computer (an AI working for the person, a setup script) asks the person
/// to supply the value of one of a team's secrets. The Vault opens its own
/// field; the value goes from that field into the team's home and nowhere
/// else. The program learns that it was set: `{ set: true, team, secret }`.
/// `from` is the program's one line about where the value is found, shown
/// as the program's words. Someone the agreement does not let set the
/// secret is asked nothing.
async fn team_secret_set_handler(State(state): State<Arc<IpcState>>, headers: HeaderMap, Json(req): Json<serde_json::Value>) -> axum::response::Response {
    let (client_id, app_name) = match agreements_caller(&state, &headers, "team_secret_set") {
        Ok(caller) => caller,
        Err(answer) => return answer,
    };
    let origin = extract_origin(&headers);
    if from_a_page(origin.as_deref()) {
        return agreements_error(StatusCode::FORBIDDEN, "not_for_web", "Only a program on this computer can ask for a team's secret to be supplied.");
    }
    let text = |key: &str| req.get(key).and_then(serde_json::Value::as_str).unwrap_or("").to_string();
    let (team, secret) = (text("team"), text("secret").replace('-', "_"));
    if team.is_empty() || team.len() > 200 || !crate::team_secrets::name_ok(&secret) {
        return agreements_error(StatusCode::BAD_REQUEST, "invalid_request", "Name the team and the secret.");
    }
    let hint = crate::team_secrets::hint_line(&text("from"));
    let team = match crate::team_home::team_named(&state.app_state, &team).await {
        Ok(team) => team,
        Err(why) => return agreements_error(StatusCode::FORBIDDEN, "secret_not_settable", &why),
    };
    // What the agreement says first: someone who may not set it is not asked anything.
    let (title, is_set) = match crate::team_home::secret_for_set(&state.app_state, &team, &secret).await {
        Ok(found) => found,
        Err(why) => return agreements_error(StatusCode::FORBIDDEN, "secret_not_settable", &why),
    };
    let me = crate::agreements::me(&state.app_state).unwrap_or_default();
    if me.is_empty() {
        return agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", "Unlock your Vault first.");
    }
    // The window names the team by its title: where two of this person's
    // teams carry it, nothing typed there could be known to go to the right one.
    let same_title = crate::team_home::teams_out(&state.app_state).await.map(|teams| teams.iter().filter(|one| one.in_team && !one.ended && one.title.trim().to_lowercase() == title.trim().to_lowercase()).count()).unwrap_or(2);
    if same_title != 1 {
        return agreements_error(StatusCode::CONFLICT, "team_title_shared", "More than one of this person's teams has that name. They set this secret on the team's own page.");
    }
    let answer = || axum::response::IntoResponse::into_response(Json(serde_json::json!({ "set": true, "team": title, "secret": secret })));
    if auto_approve_enabled() && !test_dialog_requested(&headers) {
        // The test harness (debug builds only) supplies the value itself.
        if test_deny_requested(&headers) {
            return agreements_error(StatusCode::FORBIDDEN, "user_denied", "The person did not supply the secret.");
        }
        let value = text("test_value");
        if value.is_empty() {
            return agreements_error(StatusCode::BAD_REQUEST, "invalid_request", "No value to keep.");
        }
        return match crate::team_home::secret_set(&state.app_state, &team, &secret, Some(value.as_bytes())).await {
            Ok(()) => {
                let _ = state.app_handle.emit("agreements-changed", serde_json::json!({}));
                answer()
            }
            Err(why) => agreements_error(StatusCode::FORBIDDEN, "secret_not_settable", &why),
        };
    }
    let prior = raise_window(&state.app_handle);
    // The request itself says who was asked and for what: the dialog's
    // command reads it from there. One question per program, team and
    // secret waits at a time; asking again joins it when everything the
    // dialog shows is the same.
    let payload = serde_json::json!({ "app_name": app_name, "origin": origin, "team": title, "secret": secret, "from": hint, "is_set": is_set, "identity": me, "team_id": team });
    let pushed = ask_person(&state, RequestKind::SecretSet, &app_name, &origin, payload, Some(serde_json::json!(["secret-set", client_id, team, secret, origin, hint, is_set, me]).to_string()));
    let answered = tokio::time::timeout(std::time::Duration::from_secs(300), pushed.answer).await;
    restore_window(&state.app_handle, prior);
    match answered {
        // The value was kept before the yes: the dialog's own command did it.
        Ok(Ok(true)) => {
            let _ = state.app_handle.emit("agreements-changed", serde_json::json!({}));
            answer()
        }
        Ok(Ok(false)) => agreements_error(StatusCode::FORBIDDEN, "user_denied", "The person did not supply the secret."),
        Ok(Err(_)) => agreements_error(StatusCode::INTERNAL_SERVER_ERROR, "internal_error", "Approval channel closed unexpectedly."),
        Err(_) => {
            show_next(&state, RequestKind::SecretSet);
            agreements_error(StatusCode::REQUEST_TIMEOUT, "timeout", "User did not respond within five minutes.")
        }
    }
}

/// POST /team-secret/run `{ team, secret, command: [program, args...],
/// cwd, env_name?, env?, timeout_secs? }` - a program on this computer
/// asks that a command be run with one of a team's secrets. The person
/// must hold the secret's `use` power in the team's agreement, and says
/// yes in the Vault's own window to this command, in this folder, each
/// time. The Vault itself then finds the program (by its own search
/// path, never the caller's), and starts it in a plain environment of
/// its own with `env` (20 variables at most, none that changes what a
/// program loads, each shown to the person) and the value under
/// `env_name` (the secret's name in capitals when not given), and writes the use in the team's home: who,
/// when, which secret, the command. The answer is `{ exit_code,
/// timed_out, stdout, stderr, cut_short }` with the value blanked out of
/// what was printed. The value is given to nothing but the command: not
/// to the caller, and not to the record. A web page cannot ask: 403
/// `not_for_web`.
async fn team_secret_run_handler(State(state): State<Arc<IpcState>>, headers: HeaderMap, Json(req): Json<serde_json::Value>) -> axum::response::Response {
    let (client_id, app_name) = match agreements_caller(&state, &headers, "team_secret_run") {
        Ok(caller) => caller,
        Err(answer) => return answer,
    };
    let origin = extract_origin(&headers);
    // A page in a browser is not a program on this computer: it never
    // starts one here, whatever the person might click.
    let from_a_browser = origin.as_deref().is_some_and(|o| o == "null" || o.contains("-extension://") || o.starts_with("file:") || o.starts_with("data:") || o.starts_with("blob:") || o == BROWSER_WITHOUT_ORIGIN);
    if !may_keep(origin.as_deref()) || from_a_browser {
        return agreements_error(StatusCode::FORBIDDEN, "not_for_web", "Only a program on this computer can ask to run a command with a team's secret.");
    }
    let text = |key: &str| req.get(key).and_then(serde_json::Value::as_str).unwrap_or("").to_string();
    // The agreement says a secret's name with hyphens; either spelling names it.
    let (team, secret) = (text("team"), text("secret").replace('-', "_"));
    if team.is_empty() || team.len() > 200 || !crate::team_secrets::name_ok(&secret) {
        return agreements_error(StatusCode::BAD_REQUEST, "invalid_request", "Name the team and the secret.");
    }
    let run = match crate::team_secrets::Run::read(&secret, &req) {
        Ok(run) => run,
        Err(why) => return agreements_error(StatusCode::BAD_REQUEST, "invalid_request", &why),
    };
    let team = match crate::team_home::team_named(&state.app_state, &team).await {
        Ok(team) => team,
        Err(why) => return agreements_error(StatusCode::FORBIDDEN, "secret_not_usable", &why),
    };
    // What the agreement says first: someone who may not use it is not asked anything.
    let (title, written, stand_minutes) = match crate::team_home::secret_for_use(&state.app_state, &team, &secret).await {
        Ok((title, secret, _, minutes)) => (title, secret.commit, minutes),
        Err(why) => return agreements_error(StatusCode::FORBIDDEN, "secret_not_usable", &why),
    };
    // The mark of this exact ask, files and all: a yes that stands covers this and nothing else.
    let me = crate::agreements::me(&state.app_state).unwrap_or_default();
    let marked = |written: String| {
        let (run, me, team, secret, client_id, origin) = (run.clone(), me.clone(), team.clone(), secret.clone(), asker_id(&state.app_state, &client_id), origin.clone().unwrap_or_default());
        async move { tokio::task::spawn_blocking(move || run.mark(&me, &team, &secret, &written, &client_id, &origin)).await.ok().flatten().map(hex::encode) }
    };
    // A yes stands only for a connection that shows which one it is.
    let speaks = speaks_for_its_link(&state.app_state, origin.as_deref());
    let mark = marked(written).await.filter(|_| speaks);
    let stands = !me.is_empty() && mark.as_deref().is_some_and(|mark| crate::team_secrets::standing_covers(mark, stand_minutes));
    let mut wish = false;
    let headless = auto_approve_enabled() && !test_dialog_requested(&headers);
    let approved = if stands {
        // No window, and still the identity the caller expects.
        if let Err(refused) = recheck_expected_identity_after_consent(&state) {
            return axum::response::IntoResponse::into_response(refused);
        }
        true
    } else if headless {
        wish = test_stand_requested(&headers);
        !test_deny_requested(&headers)
    } else {
        let prior = raise_window(&state.app_handle);
        let payload = serde_json::json!({ "app_name": app_name, "origin": origin, "team": title, "secret": secret, "command": run.line(), "cwd": run.cwd.to_string_lossy(), "env_name": run.env_name, "minutes": run.secs.div_ceil(60), "stand_minutes": if mark.is_some() { stand_minutes } else { 0 } });
        let pushed = ask_person(&state, RequestKind::SecretUse, &app_name, &origin, payload, None);
        let (asked, rx) = (pushed.id, pushed.answer);
        let answered = tokio::time::timeout(std::time::Duration::from_secs(120), rx).await;
        restore_window(&state.app_handle, prior);
        wish = crate::team_secrets::standing_wished(&asked);
        match answered {
            Ok(Ok(true)) => match recheck_expected_identity_after_consent(&state) {
                Ok(()) => true,
                Err(refused) => return axum::response::IntoResponse::into_response(refused),
            },
            Ok(Ok(false)) => false,
            Ok(Err(_)) => return agreements_error(StatusCode::INTERNAL_SERVER_ERROR, "internal_error", "Approval channel closed unexpectedly."),
            Err(_) => {
                show_next(&state, RequestKind::SecretUse);
                return agreements_error(StatusCode::REQUEST_TIMEOUT, "timeout", "User did not respond within two minutes.");
            }
        }
    };
    if !approved {
        return agreements_error(StatusCode::FORBIDDEN, "user_denied", "The person did not let this command run with the secret.");
    }
    // Read again after the yes: the agreement may have changed while the question stood.
    let (secret_now, opened, minutes_now) = match crate::team_home::secret_for_use(&state.app_state, &team, &secret).await {
        Ok((_, secret_now, opened, minutes)) => (secret_now, opened, minutes),
        Err(why) => return agreements_error(StatusCode::FORBIDDEN, "secret_not_usable", &why),
    };
    // On the record before the program starts: a use that cannot be written down does not happen.
    if let Err(why) = crate::team_home::secret_used(&state.app_state, &team, &secret_now, &run.line()).await {
        return agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &why);
    }
    // The mark is made again now, the last thing before the program starts:
    // the secret as it stands, the program and the files as they are. A yes
    // that stood for something else by now runs nothing, and a yes given in
    // the window to something that has changed since does not stand.
    let mark_now = marked(secret_now.commit.clone()).await;
    let same = mark.is_some() && mark == mark_now && crate::agreements::me(&state.app_state).as_deref() == Some(me.as_str());
    if stands && !same {
        return agreements_error(StatusCode::CONFLICT, "changed", "The command's files, or the secret, changed while this was being run. Nothing was run. Ask again.");
    }
    // For as long as the person was shown, or less where the agreement now says less.
    let lasts = crate::team_secrets::minutes_of(stand_minutes.min(minutes_now));
    if approved && wish && same && !lasts.is_zero() {
        if let Some(id) = mark {
            let now = crate::agreements::now_ms();
            crate::team_secrets::standing_add(crate::team_secrets::Standing { id, identity: me, team: team.clone(), secret: secret.clone(), app_name: app_name.clone(), command: run.line(), cwd: run.cwd.to_string_lossy().to_string(), until: now + lasts.as_millis() as u64, given: std::time::Instant::now(), lasts, asker: asker_id(&state.app_state, &client_id) });
        }
    }
    match crate::team_secrets::run(&run, &opened.value).await {
        Ok(out) => axum::response::IntoResponse::into_response(Json(out)),
        Err(why) => agreements_error(StatusCode::BAD_REQUEST, "not_started", &why),
    }
}

/// POST /team-secret/check `{ pieces: [base64, ...] }`: a program on this
/// computer (a hook before a commit) asks whether any of these pieces of
/// text holds one of the values this person's Vault can open. Only for a
/// program the person has let see their teams (`/team-list`; 403
/// `teams_not_listed` otherwise), since the answer names a team and a
/// secret; nothing more is asked of them, and the text is kept nowhere.
/// The answer is `{ found: [{ piece, line, team, secret }], looked,
/// not_all, unread_teams }`: `piece` counts from 0 and `line` from 1;
/// `looked` is false when there was no value to look for; `not_all` is
/// true when some secret could not be looked for (its value is under 12
/// characters, or has not reached this Vault); `unread_teams` is how many
/// teams could not be read just now, so their secrets were not looked for
/// either. A value is found as it is written, in base64, and in UTF-16. A value is never in the answer, and a team is named only where
/// its secret was found. One program is answered for 256 MB of text an
/// hour: 429 `too_much` after that. A web page cannot ask: 403 `not_for_web`.
async fn team_secret_check_handler(State(state): State<Arc<IpcState>>, headers: HeaderMap, Json(req): Json<serde_json::Value>) -> axum::response::Response {
    let (client_id, _) = match agreements_caller(&state, &headers, "team_secret_check") {
        Ok(caller) => caller,
        Err(answer) => return answer,
    };
    let origin = extract_origin(&headers);
    if from_a_page(origin.as_deref()) {
        return agreements_error(StatusCode::FORBIDDEN, "not_for_web", "Only a program on this computer can have text looked through for a team's secrets.");
    }
    if !sees_their_teams(&state.app_state, &client_id, origin.as_deref()) {
        return agreements_error(StatusCode::FORBIDDEN, "teams_not_listed", "This program has not been let see this person's teams. It asks for the list first.");
    }
    let Some(pieces) = crate::secret_check::pieces_of(&req) else {
        return agreements_error(StatusCode::BAD_REQUEST, "invalid_request", "Send the text as pieces, each in base64.");
    };
    {
        static AMOUNT: std::sync::Mutex<Option<crate::secret_check::Amount>> = std::sync::Mutex::new(None);
        let more = pieces.iter().map(Vec::len).sum();
        if !AMOUNT.lock().unwrap().get_or_insert_with(Default::default).takes(&asker_id(&state.app_state, &client_id), more, std::time::Instant::now()) {
            return agreements_error(StatusCode::TOO_MANY_REQUESTS, "too_much", "This program had as much looked through as it can in an hour. Ask again later.");
        }
    }
    // One at a time: each reads every team and checks its signatures.
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let (values, missing, unread_teams) = match crate::team_home::secrets_opened(&state.app_state).await {
        Ok(opened) => opened,
        Err(why) => return agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &why),
    };
    let looked = !values.is_empty();
    match tokio::task::spawn_blocking(move || crate::secret_check::look(&values, pieces)).await {
        Ok((found, short)) => axum::response::IntoResponse::into_response(Json(serde_json::json!({ "found": found, "looked": looked, "not_all": missing || short, "unread_teams": unread_teams }))),
        Err(_) => agreements_error(StatusCode::INTERNAL_SERVER_ERROR, "internal_error", "The text could not be looked through."),
    }
}

/// The agreement behind `?proposal=<id>`, for the app that proposed it.
async fn agreement_of_proposal(state: &IpcState, headers: &HeaderMap, query: &std::collections::HashMap<String, String>, action: &str) -> Result<crate::agreements::Kept, axum::response::Response> {
    let (client_id, _) = agreements_caller(state, headers, action)?;
    let id = query.get("proposal").map(String::as_str).unwrap_or_default();
    if id.is_empty() || id.len() > 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(agreements_error(StatusCode::BAD_REQUEST, "invalid_proposal", "Give the proposal id this app was answered with."));
    }
    match crate::agreements::proposal(&state.app_state, id, &asker_id(&state.app_state, &client_id)).await {
        Ok(Some(kept)) => Ok(kept),
        // Not this app's, never made, or the person deleted the draft: one answer.
        Ok(None) => Err(agreements_error(StatusCode::NOT_FOUND, "not_found", "The Vault holds no agreement this app proposed under that id. The person may have deleted the draft.")),
        Err(e) => Err(agreements_error(StatusCode::SERVICE_UNAVAILABLE, "not_ready", &e)),
    }
}

/// GET /agreements/status?proposal=<id> - where an agreement this app
/// proposed stands: still a draft, or sent (waiting, partly signed, in
/// force, ...), with each party's answer. An app reads only what it
/// proposed; the person's other agreements are not listed to any app.
async fn agreement_status_handler(State(state): State<Arc<IpcState>>, headers: HeaderMap, query: axum::extract::Query<std::collections::HashMap<String, String>>) -> axum::response::Response {
    let kept = match agreement_of_proposal(&state, &headers, &query, "agreement_status").await {
        Ok(kept) => kept,
        Err(answer) => return answer,
    };
    let me = crate::agreements::me(&state.app_state);
    axum::response::IntoResponse::into_response(Json(crate::agreements::proposal_status(&kept, me.as_deref(), crate::agreements::now_ms())))
}

/// GET /agreements/export?proposal=<id> - the agreement this app proposed,
/// as an agreement file: the document as the person sent it and the signed
/// records the Vault holds. A draft is exported too, with no records.
async fn agreement_export_handler(State(state): State<Arc<IpcState>>, headers: HeaderMap, query: axum::extract::Query<std::collections::HashMap<String, String>>) -> axum::response::Response {
    let kept = match agreement_of_proposal(&state, &headers, &query, "agreement_export").await {
        Ok(kept) => kept,
        Err(answer) => return answer,
    };
    axum::response::IntoResponse::into_response(Json(serde_json::json!({
        "draft": kept.draft,
        "name": crate::delivery::file_name(kept.document.get("title").and_then(|t| t.as_str()).unwrap_or_default()),
        "file": crate::agreements::file_text(&kept),
    })))
}

async fn backup_list_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "backup_list");

    // SECURITY: only return the caller's own backups. Without this scoping,
    // any local process could enumerate which third-party apps the user has
    // linked (revealing sensitive associations: fintech app, dating app, etc).
    let caller_client_id = match origin_to_client_id(&state.app_state, origin.as_deref()) {
        Some(c) => c,
        None => {
            return Err((
                StatusCode::FORBIDDEN,
                Json(IpcError {
                    error: "not_linked".into(),
                    description: Some(
                        "This origin is not a linked third-party app.".into(),
                    ),
                }),
            ));
        }
    };

    // A Vault that is locked and still syncing answers too: the list is
    // read from the backup files and their copies, which it keeps passing
    // between the person's devices while locked.
    let locked = state.app_state.vault_config.lock().unwrap().is_none();
    if locked && !crate::commands::syncing_while_locked(&state.app_state) {
        return Ok(locked_answer(false));
    }

    // Get all stats then filter to only the caller's app.
    // Only what was made on this device: the copies kept of the other
    // devices' backups go under `other_devices` below, never in `apps`
    // (an app reconciles its own index against these labels).
    let mut stats = crate::backup::get_backup_stats(&state.app_state.identity_root());
    stats.apps.retain(|a| a.client_id == caller_client_id && a.from_device.is_none());
    stats.app_count = stats.apps.len();
    stats.total_backups = stats.apps.iter().map(|a| a.backup_count).sum();
    stats.total_size = stats.apps.iter().map(|a| a.total_size).sum();

    // What the person's other devices hold for this app (copies kept here).
    // Omitted when there is none, so the shape is the same as before.
    let mut resp = serde_json::to_value(&stats).unwrap_or_else(|_| serde_json::json!({}));
    let mut by_device: std::collections::BTreeMap<String, Vec<serde_json::Value>> = std::collections::BTreeMap::new();
    for held in crate::backup_sync::held_across_devices(&state.app_state.identity_root(), &caller_client_id) {
        if let Some(device) = held.from_install {
            by_device.entry(device).or_default().push(serde_json::json!({
                "label": held.meta.label,
                "created_at": held.meta.created_at,
                "data_size": held.meta.data_size,
            }));
        }
    }
    if !by_device.is_empty() {
        // The device registry names them (1.6.1+): an app can say "Synced
        // with Office PC" and see a device on another network generation.
        // Best effort - the list answers without names if the registry is
        // slow or unreadable.
        let registry = if locked {
            crate::devices::kept_list(&state.app_state.identity_root()).map(|(devices, _)| devices).unwrap_or_default()
        } else {
            tokio::time::timeout(std::time::Duration::from_secs(2), crate::devices::list(&state.app_state))
                .await
                .ok()
                .and_then(|r| r.ok())
                .unwrap_or_default()
        };
        resp["other_devices"] = serde_json::json!(by_device
            .into_iter()
            .map(|(device, backups)| {
                let mut entry = serde_json::json!({ "device": device, "backups": backups });
                if let Some(rec) = registry.iter().find(|d| d.install_id == device) {
                    entry["name"] = serde_json::json!(rec.name);
                    entry["platform"] = serde_json::json!(rec.platform);
                    entry["generation"] = serde_json::json!(rec.generation);
                }
                entry
            })
            .collect::<Vec<_>>());
    }

    Ok(axum::response::IntoResponse::into_response(Json(resp)))
}

// ── POST /backup/retrieve ──────────────────────────────────────────

#[derive(Deserialize)]
struct BackupRetrieveRequest {
    client_id: String,
    label: Option<String>,
    /// "devices": the newest backup with this label on any of the person's
    /// devices (a label is required). Omitted: this device's own, as always.
    #[serde(default)]
    across: Option<String>,
    /// With `across: "devices"`: the copy held from this one device (an id
    /// from `/backup/list` `other_devices`) instead of the newest - so an
    /// app can read every sibling's copy of a per-device label.
    #[serde(default)]
    device: Option<String>,
}

#[derive(Deserialize)]
struct AppSecretRequest {
    label: String,
}

/// `POST /app-secret { label }`: a 32-byte secret for this linked app and
/// label, the same on every one of the person's devices (derived from the
/// identity seed - `key_derivation::derive_app_secret`). Apps use it as a
/// private network seed or data key that every device derives alike. Needs
/// a linked origin and an unlocked Vault; nothing is written or sent.
async fn app_secret_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
    Json(req): Json<AppSecretRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "app_secret");
    let client_id = match origin_to_client_id(&state.app_state, origin.as_deref()) {
        Some(c) => c,
        None => {
            return Err((
                StatusCode::FORBIDDEN,
                Json(IpcError { error: "not_linked".into(), description: Some("This origin is not a linked third-party app.".into()) }),
            ));
        }
    };
    if !crate::key_derivation::app_secret_label_ok(&req.label) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(IpcError { error: "label_invalid".into(), description: Some("A label is 1-64 of letters, digits, '.', '_' or '-'.".into()) }),
        ));
    }
    let seed = {
        let config = state.app_state.vault_config.lock().unwrap();
        match config.as_ref() {
            None => {
                return Err((
                    StatusCode::FORBIDDEN,
                    Json(IpcError { error: "vault_locked".into(), description: Some("Unlock the Vault first.".into()) }),
                ));
            }
            Some(c) => match c.device_seed.as_ref().filter(|s| s.len() == 32) {
                Some(s) => s.clone(),
                None => {
                    return Err((
                        StatusCode::CONFLICT,
                        Json(IpcError { error: "not_available".into(), description: Some("This identity has no device-hosted seed.".into()) }),
                    ));
                }
            },
        }
    };
    let secret = crate::key_derivation::derive_app_secret(&seed, &client_id, &req.label);
    Ok(Json(serde_json::json!({
        "success": true,
        "label": req.label,
        "secret_hex": hex::encode(secret),
        "derivation": crate::key_derivation::APP_SECRET_CONSTANT,
    })))
}

async fn backup_retrieve_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
    Json(req): Json<BackupRetrieveRequest>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "backup_retrieve");

    // SECURITY: caller must be a linked app AND can only access its own
    // backups. Without these checks, a hostile app could enumerate and
    // download backups belonging to ANY other linked app the user has.
    let caller_client_id = match origin_to_client_id(&state.app_state, origin.as_deref()) {
        Some(c) => c,
        None => {
            return Err((
                StatusCode::FORBIDDEN,
                Json(IpcError {
                    error: "not_linked".into(),
                    description: Some(
                        "This origin is not a linked third-party app.".into(),
                    ),
                }),
            ));
        }
    };
    if caller_client_id != req.client_id {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "client_id_mismatch".into(),
                description: Some(
                    "Apps may only retrieve their own backups.".into(),
                ),
            }),
        ));
    }

    {
        let bk = state.app_state.backup_key.lock().unwrap();
        if bk.is_none() {
            return Err((
                StatusCode::FORBIDDEN,
                Json(IpcError {
                    error: "vault_never_unlocked".into(),
                    description: Some("Vault has never been unlocked in this session.".into()),
                }),
            ));
        }
    }

    // Error taxonomy is part of the bridge contract: apps building on this
    // MUST be able to tell an absent slot (safe to write into) from a slot
    // holding data they cannot read. Collapsing everything to 404 is what
    // let write guards treat a foreign identity's backup as an empty slot.
    //   404 backup_not_found  - the slot is genuinely empty
    //   409 identity_mismatch - a file exists but does not decrypt under the
    //                           active identity's key (written by a different
    //                           identity, or corrupted - indistinguishable by
    //                           design, and equally unsafe to overwrite)
    //   500 backup_unreadable - present but damaged before decryption
    //                           (unparseable file, bad hex, I/O error)
    let across_devices = req.across.as_deref() == Some("devices");
    if across_devices && req.label.is_none() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(IpcError { error: "label_required".into(), description: Some("across: \"devices\" needs a label.".into()) }),
        ));
    }
    let mut from_device: Option<String> = None;
    let retrieved = if across_devices {
        let label = req.label.as_deref().unwrap_or_default();
        let held = match req.device.as_deref() {
            Some(device) => crate::backup_sync::held_from_device(&state.app_state.identity_root(), &req.client_id, label, device),
            None => crate::backup_sync::newest_across_devices(&state.app_state.identity_root(), &req.client_id, label),
        };
        match held {
            Some(held) => {
                from_device = held.from_install.clone();
                crate::backup::backup_keys(&state.app_state).and_then(|keys| crate::backup::open_backup_file(&held.path, &keys))
            }
            None => Err(format!("No backup found for label '{}'", label)),
        }
    } else {
        crate::backup::retrieve_backup(&state.app_state, &req.client_id, req.label.as_deref())
    };
    let (data, meta) = retrieved
    .map_err(|e| {
        if e.starts_with("No backup found") || e.starts_with("No backups found") {
            (
                StatusCode::NOT_FOUND,
                Json(IpcError {
                    error: "backup_not_found".into(),
                    description: Some(e),
                }),
            )
        } else if e.starts_with("Backup decryption failed") {
            (
                StatusCode::CONFLICT,
                Json(IpcError {
                    error: "identity_mismatch".into(),
                    description: Some(
                        "A backup exists under this label but does not decrypt under \
                         the active identity's key - it was written by a different \
                         identity (or is corrupted). It is NOT safe to overwrite."
                            .into(),
                    ),
                }),
            )
        } else {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(IpcError {
                    error: "backup_unreadable".into(),
                    description: Some(e),
                }),
            )
        }
    })?;

    let mut resp = serde_json::json!({
        "success": true,
        "client_id": meta.client_id,
        "app_name": meta.app_name,
        "label": meta.label,
        "created_at": meta.created_at,
        "data_size": meta.data_size,
        "content_type": meta.content_type,
    });
    if across_devices {
        // Which device wrote it: null for this one.
        resp["from_device"] = serde_json::json!(from_device);
    }

    // Compressed/binary payloads return verbatim bytes as data_base64;
    // plain JSON returns as `data` (hex-string fallback preserved for
    // legacy non-JSON content saved without a gzip marker).
    if meta.content_type.contains("gzip") {
        resp["data_base64"] = serde_json::Value::String(
            crate::key_derivation::base64_standard_encode(&data),
        );
    } else if meta.content_type.contains("json") {
        resp["data"] = serde_json::from_slice(&data)
            .unwrap_or_else(|_| serde_json::Value::String(hex::encode(&data)));
    } else {
        resp["data"] = serde_json::Value::String(hex::encode(&data));
    }

    Ok(axum::response::IntoResponse::into_response(Json(resp)))
}

// ── POST /backup/delete ────────────────────────────────────────────

#[derive(Deserialize)]
struct BackupDeleteRequest {
    client_id: String,
    /// If omitted, deletes ALL backups for this app.
    label: Option<String>,
    /// If true, delete all backups for this client_id.
    #[serde(default)]
    delete_all: bool,
}

async fn backup_delete_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
    Json(req): Json<BackupDeleteRequest>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "backup_delete");

    // SECURITY: caller must be linked AND can only delete its own backups.
    // Without this, hostile app could destroy data of any other linked app.
    let caller_client_id = match origin_to_client_id(&state.app_state, origin.as_deref()) {
        Some(c) => c,
        None => {
            return Err((
                StatusCode::FORBIDDEN,
                Json(IpcError {
                    error: "not_linked".into(),
                    description: Some("This origin is not a linked third-party app.".into()),
                }),
            ));
        }
    };
    if caller_client_id != req.client_id {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "client_id_mismatch".into(),
                description: Some("Apps may only delete their own backups.".into()),
            }),
        ));
    }

    {
        let config = state.app_state.vault_config.lock().unwrap();
        if config.is_none() {
            return Err((
                StatusCode::FORBIDDEN,
                Json(IpcError {
                    error: "vault_locked".into(),
                    description: Some("Vault is locked.".into()),
                }),
            ));
        }
    }

    if req.label.as_deref().is_some_and(|label| label.starts_with(crate::team_apps::COPY_LABEL)) {
        return Err((StatusCode::FORBIDDEN, Json(IpcError { error: "reserved_label".into(), description: Some("That copy is the person's own. They can delete it in the Vault.".into()) })));
    }

    // Same hold as /backup writes: deleting is destructive too.
    if crate::commands::restore_choice_pending_path(&state.app_state.identity_root()).exists() {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "restore_choice_pending".into(),
                description: Some(
                    "The Vault was just restored and is waiting for its owner to import \
                     their export or choose to start fresh."
                        .into(),
                ),
            }),
        ));
    }

    if req.delete_all {
        let count =
            crate::backup::delete_an_apps_own(&state.app_state.identity_root(), &req.client_id)
                .map_err(|e| {
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(IpcError {
                            error: "delete_failed".into(),
                            description: Some(e),
                        }),
                    )
                })?;
        Ok(axum::response::IntoResponse::into_response(Json(
            serde_json::json!({ "success": true, "deleted_count": count }),
        )))
    } else {
        // Same taxonomy as retrieve: absent is 404; an I/O failure is NOT
        // absence and must not masquerade as it.
        crate::backup::delete_backup(
            &state.app_state.identity_root(),
            &req.client_id,
            req.label.as_deref(),
        )
        .map_err(|e| {
            if e.starts_with("No backup found") {
                (
                    StatusCode::NOT_FOUND,
                    Json(IpcError {
                        error: "backup_not_found".into(),
                        description: Some(e),
                    }),
                )
            } else {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(IpcError {
                        error: "delete_failed".into(),
                        description: Some(e),
                    }),
                )
            }
        })?;
        Ok(axum::response::IntoResponse::into_response(Json(
            serde_json::json!({ "success": true }),
        )))
    }
}

// ── Server startup ──────────────────────────────────────────────────

// ── POST /sign-document - Sign It document signing ──────────────────

#[derive(Deserialize)]
struct SignDocumentRequest {
    /// SHA-256 hex string of the file
    file_hash: String,
    /// Human-readable label for the approval dialog
    #[serde(default)]
    label: Option<String>,
    /// Why this file is being signed
    #[serde(default)]
    intent: Option<String>,
    /// AI generation disclosure
    #[serde(default)]
    ai_generation: Option<String>,
    /// Content rights manifest
    #[serde(default)]
    content_rights: Option<serde_json::Value>,
    /// App name (shown in approval dialog)
    #[serde(default)]
    app_name: Option<String>,
    /// Developer client_id from dev.flowsta.com
    #[serde(default)]
    client_id: Option<String>,
    /// Signer-declared note stored with a published signature (280 max)
    #[serde(default)]
    comment: Option<String>,
    /// Perceptual hash (image/audio/video fingerprint) stored with a
    /// published signature - enables fuzzy matching on the verify page.
    #[serde(default)]
    perceptual_hash: Option<serde_json::Value>,
    /// Small preview image (data:image/... URI) committed alongside a
    /// published signature, like the in-app signing flow does.
    #[serde(default)]
    thumbnail: Option<String>,
    /// Hex action hash of an earlier signature this one amends/replaces.
    #[serde(default)]
    supersedes: Option<String>,
    /// Run as an async job: respond immediately with a job_id and report
    /// progress via /op-status. The page polls; nothing is held open.
    #[serde(default)]
    job: bool,
    /// Keep the request in "Waiting for you" for up to a day, through a
    /// lock and after the asking program has gone, and hold the answer for
    /// it to read with /op-status. Always a job. For programs on this
    /// computer only; from a web page it is an ordinary request.
    #[serde(default)]
    keep: bool,
    /// Publish the signature to the Sign It network from THIS device's
    /// signing cell (web-delegated signing for upgraded accounts).
    /// Restricted to Flowsta origins and LINKED third-party apps; the
    /// approval dialog says so, and every publish draws on the sign quota.
    #[serde(default)]
    commit: bool,
}

/// Wait for the vault to be unlocked, up to `secs`. Used by Flowsta-page
/// requests that arrive while locked: instead of failing immediately, the
/// request rides through the unlock and its approval dialog appears the
/// moment the user is in - no second attempt needed from the web page.
async fn wait_for_unlock(state: &Arc<AppState>, secs: u64) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    loop {
        if state.vault_config.lock().unwrap().is_some() {
            return true;
        }
        if std::time::Instant::now() > deadline {
            return false;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
}

/// Wait for the conductor to come up, up to `secs`. The conductor spawns
/// on unlock and takes a while on a fresh start - a request that rode
/// through the unlock would otherwise approve and then fail to commit.
async fn wait_for_conductor(secs: u64) -> Option<(u16, u16)> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    loop {
        // The 0.6 ports where that line runs; an identity on 0.7 alone
        // signs through its active line and the ports are not read.
        let ports = {
            let sup = crate::conductor::supervisor();
            sup.session().map(|_| sup.ports(crate::hc::Line::V06).unwrap_or((0, 0)))
        };
        if ports.is_some() {
            return ports;
        }
        if std::time::Instant::now() > deadline {
            return None;
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
}

/// Flowsta pages (flowsta.com or its subdomains) are one of the two
/// trusted requesters for publishing to the user's own signing cell -
/// the other is a linked third-party app (`origin_to_client_id`).
/// Signature-only requests stay available to every app, dialog-gated.
/// The client a web-login challenge was issued for: auth-api builds it as
/// `flowsta-auth-challenge:v1:<nonce base64>:<client_id>` - the client is
/// what follows the last colon (a base64 nonce never holds one).
pub(crate) fn web_login_challenge_client(challenge: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(challenge).ok()?;
    let rest = text.strip_prefix("flowsta-auth-challenge:v1:")?;
    let client = rest.rsplit(':').next()?;
    (!client.is_empty() && client.len() <= 128 && client.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))).then_some(client)
}

/// A linked app may have a web-login challenge signed when it names the
/// app's own client or its companion web client - never another app's.
pub(crate) fn linked_app_may_sign_web_login(client_id: Option<&str>, companion: Option<&str>, challenge: &[u8]) -> bool {
    match web_login_challenge_client(challenge) {
        Some(c) => Some(c) == client_id || (companion.is_some() && Some(c) == companion),
        None => false,
    }
}

#[cfg(test)]
mod silent_signature_tests {
    use super::{connected_name, hides_its_address, silent_signature_allowed, Asker};

    /// A connected app's name is given to its own website, and to a program
    /// only where the program is known to be that app.
    #[test]
    fn a_connected_apps_name_is_not_given_to_another() {
        let link = |name: &str, client: &str, origin: &str| -> crate::commands::LinkedThirdPartyApp {
            serde_json::from_value(serde_json::json!({ "app_name": name, "app_agent_pub_key": "uhCAk-key", "linked_at": 1, "client_id": client, "origin": origin })).unwrap()
        };
        let linked = [link("ProofPoll", "poll", "tauri://localhost"), link("Openboard", "board", "https://openboard.example"), link("One", "one", "https://two.example"), link("Two", "two", "https://two.example")];
        let name = |known, origin| connected_name(&linked, known, Some(origin));
        assert_eq!(name(None, "tauri://localhost"), None);
        assert_eq!(name(Some("poll"), "tauri://localhost").as_deref(), Some("ProofPoll"));
        assert_eq!(name(None, "https://openboard.example").as_deref(), Some("Openboard"));
        assert_eq!(name(None, "https://two.example"), None);
        assert_eq!(name(Some("two"), "https://two.example").as_deref(), Some("Two"));
        assert_eq!(connected_name(&linked, None, None), None);
    }

    /// Pages that share one origin with every other page like them.
    #[test]
    fn a_page_that_hides_its_address_is_told_apart() {
        for page in ["null", super::BROWSER_WITHOUT_ORIGIN, "file://", "data:text/html", "blob:x"] {
            assert!(hides_its_address(page), "{page}");
        }
        for other in ["https://a.example", "tauri://localhost", "yoai://app", "chrome-extension://abc"] {
            assert!(!hides_its_address(other), "{other}");
        }
    }

    #[test]
    fn browser_origins_ride_on_the_remembered_origin() {
        assert!(silent_signature_allowed(true, false, "https://login.flowsta.com", Asker::Page, None, None));
        assert!(!silent_signature_allowed(false, false, "https://login.flowsta.com", Asker::Page, None, None));
        assert!(!silent_signature_allowed(true, true, "https://login.flowsta.com", Asker::Page, None, None));
        // Another program that names the site does not, whatever it is connected as.
        assert!(!silent_signature_allowed(true, false, "https://login.flowsta.com", Asker::App, Some("k"), Some("k")));
        assert!(!silent_signature_allowed(true, false, "https://login.flowsta.com", Asker::Program, None, None));
    }

    #[test]
    fn native_origins_need_the_link_token_and_key() {
        let allowed = |linked, shown| silent_signature_allowed(true, false, "yoai://app", Asker::App, linked, shown);
        assert!(!allowed(Some("uhCAk-link"), None));
        assert!(!allowed(Some("uhCAk-link"), Some("uhCAk-other")));
        assert!(!allowed(None, Some("uhCAk-link")));
        assert!(allowed(Some("uhCAk-link"), Some("uhCAk-link")));
        // The key is public: without the token it shows nothing.
        assert!(!silent_signature_allowed(true, false, "yoai://app", Asker::Program, Some("uhCAk-link"), Some("uhCAk-link")));
        // The tool is shared by every program that uses it: never silent, whatever it shows.
        assert!(!silent_signature_allowed(true, false, crate::programs::TOOL_ORIGIN, Asker::Program, Some("uhCAk-link"), Some("uhCAk-link")));
    }
}

#[cfg(test)]
mod handoff_tests {
    use super::{linked_app_may_sign_web_login, web_login_challenge_client};

    #[test]
    fn the_client_is_the_last_field() {
        assert_eq!(web_login_challenge_client(b"flowsta-auth-challenge:v1:AbC+/=xyz:flowsta_app_6a1d"), Some("flowsta_app_6a1d"));
        assert_eq!(web_login_challenge_client(b"flowsta-auth-challenge:v1:nonce:"), None);
        assert_eq!(web_login_challenge_client(b"flowsta-relay-login:v1:n:c"), None);
        assert_eq!(web_login_challenge_client(b"flowsta-auth-challenge:v1:n:bad client"), None);
    }

    #[test]
    fn only_the_apps_own_or_companion_client() {
        let ch = b"flowsta-auth-challenge:v1:n0nce:web_app";
        assert!(linked_app_may_sign_web_login(Some("desktop_app"), Some("web_app"), ch));
        assert!(linked_app_may_sign_web_login(Some("web_app"), None, ch), "the app's own client");
        assert!(!linked_app_may_sign_web_login(Some("desktop_app"), None, ch), "no companion declared");
        assert!(!linked_app_may_sign_web_login(Some("desktop_app"), Some("other_web"), ch), "another app's client");
        assert!(!linked_app_may_sign_web_login(None, Some("web_app"), b"random-challenge"));
    }

    #[test]
    fn a_real_oauth_client_id_is_read_and_allowed_as_the_companion() {
        // "flowsta_app_" + 64 hex = 76 characters, as the dev portal issues them.
        let web = "flowsta_app_6a1d801a0c327b55ea84530926c9b9e8cd7abb3cea07375449dfa35bfdb74668";
        let desktop = "flowsta_app_583c054abe01f0179d2c396aaa8adcb754b8c5be8187471476bc3a060d44c4c4";
        let ch = format!("flowsta-auth-challenge:v1:TrDZMuzFi93ortA6JsWP+abc/def=:{web}");
        assert_eq!(super::web_login_challenge_client(ch.as_bytes()), Some(web));
        assert!(super::linked_app_may_sign_web_login(Some(desktop), Some(web), ch.as_bytes()));
        assert!(!super::linked_app_may_sign_web_login(Some(desktop), None, ch.as_bytes()));
    }
}

/// Whether a caller may learn which identity this Vault holds (see /status).
fn origin_may_see_identity(state: &AppState, origin: Option<&str>) -> bool {
    let Some(o) = origin.filter(|o| !o.is_empty()) else {
        // Not a web page (curl, a local tool, a desktop app without an
        // Origin header): a local process is not what the identity is
        // hidden from.
        return true;
    };
    if is_flowsta_origin(Some(o)) {
        return true;
    }
    if hides_its_address(o) {
        return false;
    }
    if origin_is_linked(state, Some(o)) {
        return true;
    }
    if !state.connections_known() {
        // Until the first unlock, an app that shows the token of its link.
        return captured_expectation().link_token.is_some_and(|token| token_in_root(&state.identity_root(), o, &link_token_hash(&token)));
    }
    state.approved_apps.lock().unwrap().iter().any(|a| a == o)
}

fn is_flowsta_origin(origin: Option<&str>) -> bool {
    let Some(origin) = origin else { return false };
    let Ok(url) = url::Url::parse(origin) else { return false };
    if url.scheme() != "https" {
        return false;
    }
    match url.host_str() {
        Some(host) => host == "flowsta.com" || host.ends_with(".flowsta.com"),
        None => false,
    }
}

#[derive(Serialize)]
struct SignDocumentResponse {
    success: bool,
    file_hash: String,
    signature: String,
    agent_pub_key: String,
    signed_at: String,
    /// Set when the signature was published to the Sign It network
    /// (`commit: true`) - hex of the committed record's action hash.
    action_hash: Option<String>,
}

async fn sign_document_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
    Json(req): Json<SignDocumentRequest>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "sign-document");
    let test_deny = test_deny_requested(&headers);
    let test_dialog = test_dialog_requested(&headers);
    let keep_secs = (req.keep && may_keep(origin.as_deref())).then_some(KEEP_SECS);

    if req.job || keep_secs.is_some() {
        // Identical request already in flight (double-submit / double-click)
        // → join its job instead of publishing twice.
        // Only the same asker's: a job's answer is the signature, and another
        // app that names the same file is asked about by itself.
        let fingerprint = sign_job_key(&req, asked_by(&state.app_state, origin.as_deref()));
        let (job_id, joined) = state.op_jobs.create_or_join_for("sign", &fingerprint, keep_secs);
        let started = serde_json::json!({ "job_id": job_id, "kept": keep_secs.is_some(), "keep_secs": keep_secs });
        if joined {
            return Ok(axum::response::IntoResponse::into_response(Json(started)));
        }
        let task_state = state.clone();
        let task_origin = origin.clone();
        let task_job = job_id.clone();
        let op_name = if req.supersedes.is_some() { "amend" } else { "sign" };
        let op_label = req.label.clone();
        let op_origin = origin.clone();
        spawn_with_identity(async move {
            match sign_document_core(
                task_state.clone(),
                task_origin,
                req,
                Some(task_job.clone()),
                test_deny,
                test_dialog,
                keep_secs,
            )
            .await
            {
                Ok(v) => {
                    task_state.op_jobs.finish(&task_job, v);
                    emit_op_outcome(&task_state, op_name, &op_origin, op_label.as_deref(), true, None, None);
                }
                Err((_, Json(e))) => {
                    task_state.op_jobs.fail(
                        &task_job,
                        &e.error,
                        e.description.as_deref().unwrap_or(""),
                    );
                    emit_op_outcome(&task_state, op_name, &op_origin, op_label.as_deref(), false, Some(&e.error), e.description.as_deref());
                }
            }
        });
        return Ok(axum::response::IntoResponse::into_response(Json(started)));
    }

    let op_name = if req.supersedes.is_some() { "amend" } else { "sign" };
    let op_label = req.label.clone();
    let op_origin = origin.clone();
    let result = sign_document_core(state.clone(), origin, req, None, test_deny, test_dialog, None).await;
    match &result {
        Ok(_) => emit_op_outcome(&state, op_name, &op_origin, op_label.as_deref(), true, None, None),
        Err((_, Json(e))) => emit_op_outcome(&state, op_name, &op_origin, op_label.as_deref(), false, Some(&e.error), e.description.as_deref()),
    }
    result.map(|v| axum::response::IntoResponse::into_response(Json(v)))
}

fn made_to_another_identity() -> (StatusCode, Json<IpcError>) {
    (StatusCode::CONFLICT, Json(IpcError { error: "identity_mismatch".into(), description: Some("This request was made to another identity than the one that is open now. Nothing was signed.".into()) }))
}

async fn sign_document_core(
    state: Arc<IpcState>,
    origin: Option<String>,
    req: SignDocumentRequest,
    job_id: Option<String>,
    test_deny: bool,
    // Dev harness only: show the real dialog and wait for its answer.
    test_dialog: bool,
    // A kept request: how long it may wait for an unlock and for an answer.
    keep_secs: Option<u64>,
) -> Result<serde_json::Value, (StatusCode, Json<IpcError>)> {

    // 1. Verify vault is unlocked. For Flowsta pages, surface the locked
    // vault and WAIT through the unlock - the approval dialog then appears
    // immediately and the page's original click completes on its own.
    // A kept request can outlive a lock, and whoever unlocks next may be
    // another identity: it is put to, and signed by, the one it was made to.
    let made_to = keep_secs.and_then(|_| active_identity_for_gate(&state.app_state));
    let locked = state.app_state.vault_config.lock().unwrap().is_none();
    if locked {
        set_job_stage(&state, &job_id, "waiting_unlock");
        let flowsta = is_flowsta_origin(origin.as_deref());
        if flowsta {
            raise_window(&state.app_handle);
        }
        // A kept request does not pull the window forward (the person may
        // be away); the unlock screen says something is waiting.
        if flowsta || keep_secs.is_some() {
            let _ = state.app_handle.emit(
                "unlock-attention",
                serde_json::json!({ "reason": "sign", "origin": origin }),
            );
        }
        // Jobs hold nothing open, so they can politely wait longer; a kept
        // request waits as long as it is kept.
        let unlock_budget = keep_secs.unwrap_or(if job_id.is_some() { 180 } else { 60 });
        if !(flowsta || keep_secs.is_some()) || !wait_for_unlock(&state.app_state, unlock_budget).await {
            let _ = state.app_handle.emit("unlock-attention-clear", serde_json::json!({}));
            return Err((
                StatusCode::FORBIDDEN,
                Json(IpcError {
                    error: "vault_locked".into(),
                    description: Some("Vault is locked. Unlock it first.".into()),
                }),
            ));
        }
        let _ = state.app_handle.emit("unlock-attention-clear", serde_json::json!({}));
        if made_to.is_some() && !same_identity_as_asked(made_to.as_deref(), active_identity_for_gate(&state.app_state).as_deref()) {
            return Err(made_to_another_identity());
        }
    }

    recheck_expected_identity(&state)?;
    check_connection_after_unlock(&state.app_state, origin.as_deref())?;

    // 2. Validate file_hash is valid hex and 32 bytes
    let hash_bytes = hex::decode(&req.file_hash).map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            Json(IpcError {
                error: "invalid_file_hash".into(),
                description: Some("file_hash must be a valid hex string".into()),
            }),
        )
    })?;
    if hash_bytes.len() != 32 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(IpcError {
                error: "invalid_file_hash".into(),
                description: Some("file_hash must be exactly 64 hex characters (32 bytes SHA-256)".into()),
            }),
        ));
    }
    // Reserved-prefix refusal (same rule as /sign): a crafted 32-byte ASCII
    // "hash" must never yield a signature over a flowsta- auth payload.
    if hash_bytes.starts_with(b"flowsta-") {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "reserved_prefix".into(),
                description: Some(
                    "Hashes with the reserved 'flowsta-' prefix cannot be signed.".into(),
                ),
            }),
        ));
    }

    // Publishing needs a trusted requester: a Flowsta page (web-delegated
    // signing) or a LINKED third-party app - the same trust gate /sign uses.
    // The user approved the link, and every publish still passes the
    // per-action approval dialog and the quota gate below.
    let linked_client_id = origin_to_client_id(&state.app_state, origin.as_deref());
    if req.commit && !is_flowsta_origin(origin.as_deref()) && linked_client_id.is_none() {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "tier_forbidden".into(),
                description: Some(
                    "Publishing a signature through Vault is available to Flowsta pages \
                     and linked apps only."
                        .into(),
                ),
            }),
        ));
    }
    if let Some(ref comment) = req.comment {
        if comment.len() > 280 {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(IpcError {
                    error: "invalid_comment".into(),
                    description: Some("comment must be 280 characters or fewer".into()),
                }),
            ));
        }
    }
    let supersedes_bytes = match req.supersedes.as_deref() {
        Some(hex_str) => match hex::decode(hex_str) {
            Ok(b) if b.len() == 39 => Some(b),
            _ => {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(IpcError {
                        error: "invalid_supersedes".into(),
                        description: Some(
                            "supersedes must be the hex action hash of an earlier signature".into(),
                        ),
                    }),
                ));
            }
        },
        None => None,
    };
    if let Some(ref t) = req.thumbnail {
        if !t.starts_with("data:image/") || t.len() > 300_000 {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(IpcError {
                    error: "invalid_thumbnail".into(),
                    description: Some(
                        "thumbnail must be a data:image/... URI under 300 KB".into(),
                    ),
                }),
            ));
        }
    }

    // 3. Resolve app name for the approval dialog. A linked app's registry
    // name wins over its self-reported one - the dialog must show the name
    // the user approved at link time, not whatever the caller claims.
    let known_name = linked_client_id
        .as_ref()
        .and_then(|cid| {
            let apps = state.app_state.linked_third_party_apps.lock().unwrap();
            apps.iter()
                .find(|a| a.client_id.as_deref() == Some(cid.as_str()))
                .map(|a| a.app_name.clone())
        });
    let known_name = asking_program(&state.app_state).map(|(_, program)| program.name).or(known_name);
    let app_name = known_name
        .clone()
        .or_else(|| req.app_name.clone())
        .unwrap_or_else(|| origin.clone().unwrap_or_else(|| "Unknown app".to_string()));

    // Quota, sponsorship, and MAU attribute to the linked app's registered
    // client_id when there is one; self-reported client_id otherwise.
    let effective_client_id = linked_client_id.clone().or_else(|| req.client_id.clone());

    // When publishing, make sure the sign is within quota and the conductor
    // is up BEFORE asking for approval - an approval must always be able to
    // commit. (The conductor spawns on unlock; right after a restart it can
    // need a minute.) The UI shows a visible "preparing" banner for the wait.
    // Sponsorship (org pays for app-initiated signs) - resolved by the quota
    // gate below; drives the approval dialog and the post-commit accounting.
    let mut sponsor_state: Option<crate::commands::SponsorState> = None;
    // Signatures left in the user's personal quota - shown in the approval
    // dialog when the personal meter is what this publish will draw from.
    let mut quota_remaining: Option<u32> = None;

    if req.commit {
        set_job_stage(&state, &job_id, "preparing");

        // Quota gate - same rule as the in-app sign flow: refresh from the
        // server (fall back to the signed local cache offline) and refuse
        // when the period's signatures are used up. An amend counts like
        // any other published signature.
        let api_url = option_env!("FLOWSTA_API_URL").unwrap_or("https://auth-api.flowsta.com");
        let quota_state = crate::commands::current_sign_quota(
            &state.app_state,
            api_url,
            effective_client_id.as_deref(),
        )
        .await;
        if let Some((q, sponsor)) = quota_state {
            sponsor_state = sponsor;
            let sponsor = &sponsor_state;
            if q.limit >= 1 && q.used >= q.limit {
                let description = match sponsor {
                    // Sponsor pool dry AND the personal quota is also full.
                    Some(sp) if sp.exhausted => format!(
                        "{}'s signing pool for this period is used up, and you've used all {} of your own signature{} ({} plan). Upgrade at flowsta.com/dashboard/premium to keep signing.",
                        sp.app_name,
                        q.limit,
                        if q.limit == 1 { "" } else { "s" },
                        q.tier
                    ),
                    _ => format!(
                        "You've used all {} signature{} for this period ({} plan). Upgrade at flowsta.com/dashboard/premium to keep signing.",
                        q.limit,
                        if q.limit == 1 { "" } else { "s" },
                        q.tier
                    ),
                };
                return Err((
                    StatusCode::FORBIDDEN,
                    Json(IpcError {
                        error: "quota_exceeded".into(),
                        description: Some(description),
                    }),
                ));
            }
            if q.limit >= 1 {
                quota_remaining = Some(q.limit.saturating_sub(q.used));
            }
        }
        let _ = state.app_handle.emit(
            "op-pending",
            serde_json::json!({ "op": "sign", "origin": origin }),
        );
        // Jobs can outwait a full cold start; sync callers stay snappy.
        let conductor_budget = if job_id.is_some() { 300 } else { 90 };
        let ready = wait_for_conductor(conductor_budget)
            .await
            .is_some();
        let _ = state.app_handle.emit("op-pending-clear", serde_json::json!({}));
        if !ready {
            return Err((
                StatusCode::SERVICE_UNAVAILABLE,
                Json(IpcError {
                    error: "conductor_not_ready".into(),
                    description: Some(
                        "Your Vault is still starting up - try again in a moment.".into(),
                    ),
                }),
            ));
        }
    }

    // 4. What the approval dialog shows. `commit` tells the dialog this
    // signature will be PUBLISHED to the Sign It network, not just returned
    // to the calling app.
    let event_payload = serde_json::json!({
        "app_name": app_name,
        "known_name": known_name,
        "file_hash": req.file_hash,
        "label": req.label,
        "origin": origin,
        "commit": req.commit,
        "amends": supersedes_bytes.is_some(),
        // Everything else that is published with it: the person says yes to
        // all of it, so all of it is shown.
        "intent": req.intent,
        "ai_generation": req.ai_generation,
        "content_rights": req.content_rights,
        "comment": req.comment,
        "look_alike": req.perceptual_hash.is_some(),
        "picture": req.thumbnail,
        // Whose quota this signature draws from - the dialog says so.
        "sponsored_by": sponsor_state.as_ref().filter(|sp| !sp.exhausted).map(|sp| sp.app_name.clone()),
        "sponsor_exhausted": sponsor_state.as_ref().map(|sp| sp.exhausted).unwrap_or(false),
        // Personal signatures left BEFORE this one - only when the personal
        // meter pays (no active sponsor), so the dialog can say the cost.
        "quota_remaining": if sponsor_state.as_ref().map(|sp| !sp.exhausted).unwrap_or(false) {
            None
        } else {
            quota_remaining
        },
    });
    set_job_stage(&state, &job_id, "awaiting_approval");
    raise_window(&state.app_handle);
    // 5. Ask the person
    let asked_as = made_to.or_else(|| keep_secs.and_then(|_| active_identity_for_gate(&state.app_state)));
    let rx = ask_person_for(&state, RequestKind::DocumentSign, &app_name, &origin, event_payload, None, keep_secs).answer;

    // 6. Wait for user response (jobs can wait longer - nothing is held
    // open; a kept request waits as long as it is kept)
    let approval_budget = keep_secs.unwrap_or(if job_id.is_some() { 120 } else { 60 });
    let approved = if auto_approve_enabled() && !test_dialog {
        drop(rx);
        log::warn!(
            "AUTO-{} (dev): document-sign resolved headlessly",
            if test_deny { "DENY" } else { "APPROVE" }
        );
        !test_deny
    } else {
        match tokio::time::timeout(std::time::Duration::from_secs(approval_budget), rx).await {
        Ok(Ok(result)) => {
                if result {
                    recheck_expected_identity_after_consent(&state)?;
                }
                result
            }
        Ok(Err(_)) => {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(IpcError {
                    error: "internal_error".into(),
                    description: Some("Approval channel closed unexpectedly.".into()),
                }),
            ));
        }
        Err(_) => {
            // Timeout: the next request of this kind, if any, takes the screen.
            show_next(&state, RequestKind::DocumentSign);
            return Err((
                StatusCode::REQUEST_TIMEOUT,
                Json(IpcError {
                    error: "timeout".into(),
                    description: Some("User did not respond within 60 seconds.".into()),
                }),
            ));
        }
    }
    };

    if approved {
        recheck_expected_identity_after_consent(&state)?;
    }
    if approved && keep_secs.is_some() && !same_identity_as_asked(asked_as.as_deref(), active_identity_for_gate(&state.app_state).as_deref()) {
        return Err(made_to_another_identity());
    }
    if !approved {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "user_denied".into(),
                description: Some("User rejected the document signing request.".into()),
            }),
        ));
    }

    // The approval just resolved - from here the Vault works on the user's
    // behalf, and its own UI narrates that (the requesting app may not).
    let _ = state.app_handle.emit(
        "op-progress",
        serde_json::json!({
            "op": if req.supersedes.is_some() { "amend" } else { "sign" },
            "origin": origin,
            "label": req.label,
            "publish": req.commit,
        }),
    );

    // 8. Sign the file hash with the device Ed25519 key
    let (signature_bytes, vault_agent_pub_key) = {
        let config = state.app_state.vault_config.lock().unwrap();
        let config = config.as_ref().ok_or_else(|| {
            (
                StatusCode::FORBIDDEN,
                Json(IpcError {
                    error: "vault_locked".into(),
                    description: Some("Vault was locked during approval.".into()),
                }),
            )
        })?;

        let device_seed = config.device_seed.as_ref().ok_or_else(|| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(IpcError {
                    error: "no_device_seed".into(),
                    description: Some(
                        "Vault was created before signing support. Please re-create it.".into(),
                    ),
                }),
            )
        })?;

        let mut seed_arr = [0u8; 32];
        seed_arr.copy_from_slice(device_seed);

        // Sign the raw file hash bytes (NOT MessagePack-encoded)
        let signature = sign_with_device_seed(&seed_arr, &hash_bytes);

        let pub_key = {
            let signing_key = ed25519_dalek::SigningKey::from_bytes(&seed_arr);
            *signing_key.verifying_key().as_bytes()
        };
        let agent_pub_key = construct_agent_pub_key_string(&pub_key);

        (signature, agent_pub_key)
    }; // vault_config lock dropped

    let now_iso = {
        let secs = unix_now();
        // Simple ISO 8601 without external dep
        format!("{}Z", chrono_lite(secs))
    };

    // 9. Record MAU event if a client_id is known
    if let Some(ref client_id) = effective_client_id {
        crate::mau::record_mau_event_if_needed(&state.app_state, client_id);
    }

    // 10. Publish to the Sign It network when requested - same call the
    // in-app signing flow uses, against this device's signing cell. A
    // requested publish that cannot happen is an ERROR, not a silent
    // signature-only response: the calling page treats the action hash as
    // proof the signature exists on the network.
    set_job_stage(&state, &job_id, "publishing");
    let _commit_guard = if req.commit {
        Some(state.app_state.commit_serial.lock().await)
    } else {
        None
    };
    let action_hash = if req.commit {
        let Some((admin_port, app_port)) = wait_for_conductor(30).await
        else {
            return Err((
                StatusCode::SERVICE_UNAVAILABLE,
                Json(IpcError {
                    error: "conductor_not_ready".into(),
                    description: Some(
                        "Your Vault is still starting up - try again in a moment.".into(),
                    ),
                }),
            ));
        };
        let now_ms = (unix_now() as i64) * 1000;
        match crate::commands::commit_signature_to_dht(
            &state.app_state,
            admin_port,
            app_port,
            &hash_bytes,
            now_ms,
            req.intent.as_deref(),
            req.ai_generation.as_deref(),
            req.content_rights.as_ref(),
            None,
            req.perceptual_hash.as_ref(),
            req.comment.as_deref(),
            supersedes_bytes.as_deref(),
        )
        .await
        {
            Ok(hash) => {
                // A published signature counts against the sign quota just
                // like an in-app sign: bump the local cache and push the
                // count to the server so web quota meters update.
                let sponsored_active =
                    sponsor_state.as_ref().map(|sp| !sp.exhausted).unwrap_or(false);
                if sponsored_active {
                    // The org pool paid - the personal meter is untouched.
                } else if let Err(e) = crate::quota_cache::increment_used(&state.app_state.identity_root()) {
                    log::warn!("Quota cache increment failed (non-fatal): {}", e);
                }
                let sync_state = state.app_state.clone();
                let sync_client_id = effective_client_id.clone();
                let api_url = option_env!("FLOWSTA_API_URL")
                    .unwrap_or("https://auth-api.flowsta.com")
                    .to_string();
                spawn_with_identity(async move {
                    if let Err(e) = crate::commands::sync_quota_to_server_inner(
                        &sync_state,
                        api_url,
                        1,
                        sync_client_id,
                    )
                    .await
                    {
                        log::warn!("Quota sync after published sign failed (non-fatal): {}", e);
                    }
                });
                // The record exists NOW - tell the Vault UI immediately so
                // the signatures view and quota meter refresh live.
                let _ = state.app_handle.emit(
                    "signature-published",
                    serde_json::json!({ "action_hash": hash, "file_hash": req.file_hash }),
                );
                // The thumbnail rides BEHIND the publish, in the background:
                // its zome fn opens with a network get_links that can hang
                // for minutes on a cold conductor, and neither the job nor
                // the commit lock may wait on that. Best-effort - the
                // signature stands without its preview, and the UI refreshes
                // again when (if) it lands.
                if let Some(thumb) = req.thumbnail.clone() {
                    let bg = state.clone();
                    let bg_hash = hash.clone();
                    let bg_file = req.file_hash.clone();
                    spawn_with_identity(async move {
                        let _guard = bg.app_state.commit_serial.lock().await;
                        match crate::commands::set_thumbnail_inner(
                            &bg.app_state,
                            bg_hash.clone(),
                            thumb,
                        )
                        .await
                        {
                            Ok(_) => {
                                let _ = bg.app_handle.emit(
                                    "signature-published",
                                    serde_json::json!({
                                        "action_hash": bg_hash,
                                        "file_hash": bg_file,
                                    }),
                                );
                            }
                            Err(e) => log::warn!(
                                "Thumbnail commit after publish failed (non-fatal, record stands without preview): {}",
                                e
                            ),
                        }
                    });
                }
                Some(hash)
            }
            Err(e) => {
                log::error!("Web-delegated signature publish failed: {}", e);
                return Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(IpcError {
                        error: "commit_failed".into(),
                        description: Some(
                            "The signature was not published - nothing changed. Try again."
                                .into(),
                        ),
                    }),
                ));
            }
        }
    } else {
        None
    };

    let resp = SignDocumentResponse {
        success: true,
        file_hash: req.file_hash,
        signature: base64_standard_encode(&signature_bytes),
        agent_pub_key: vault_agent_pub_key,
        signed_at: now_iso,
        action_hash,
    };

    serde_json::to_value(&resp).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(IpcError {
                error: "internal_error".into(),
                description: Some(format!("Response encoding failed: {}", e)),
            }),
        )
    })
}

// ── POST /show - a second launch of this Vault asks this one to show ────────

/// Local callers only (a second launch of the same install; a page always
/// sends an Origin): bring the window to the front. Nothing else happens.
async fn show_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<IpcError>)> {
    if extract_origin(&headers).is_some() {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError { error: "tier_forbidden".into(), description: Some("Local callers only.".into()) }),
        ));
    }
    log::info!("[instance] a second launch asked this Vault to show its window");
    let _ = raise_window(&state.app_handle);
    Ok(Json(serde_json::json!({ "shown": true })))
}

// ── POST /profile-update - web dashboard delegating a profile write ─────────
//
// Device-hosted accounts keep their canonical profile in the encrypted
// private cell on THIS device; the dashboard can't write it server-side.
// Flowsta pages only (same capability rule as publishing a signature),
// and every update passes a per-action approval dialog. The dashboard
// separately refreshes the server's public-profile cache so
// flowsta.com/<username> keeps working.

#[derive(Deserialize)]
struct ProfileUpdateRequest {
    #[serde(default)]
    display_name: Option<String>,
    /// Data URI (or https URL) for the profile picture.
    #[serde(default)]
    profile_picture: Option<String>,
    /// Back to the Vault's own default face: the picture record is cleared
    /// and the custom-picture flag with it. Until 1.7.0 the dashboard's
    /// "Reset to identicon" had to write the identicon image in as a picture.
    #[serde(default)]
    reset_picture: bool,
    #[serde(default)]
    job: bool,
}

async fn profile_update_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
    Json(req): Json<ProfileUpdateRequest>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "profile-update");
    let test_deny = test_deny_requested(&headers);

    if req.job {
        let fingerprint = serde_json::json!(["profile", req.display_name, short_of(req.profile_picture.as_deref()), req.reset_picture, asked_by(&state.app_state, origin.as_deref())]).to_string();
        let (job_id, joined) = state.op_jobs.create_or_join("profile", &fingerprint);
        if joined {
            return Ok(axum::response::IntoResponse::into_response(Json(
                serde_json::json!({ "job_id": job_id }),
            )));
        }
        let task_state = state.clone();
        let task_origin = origin.clone();
        let task_job = job_id.clone();
        let op_label = req.display_name.clone();
        let op_origin = origin.clone();
        spawn_with_identity(async move {
            match profile_update_core(task_state.clone(), task_origin, req, Some(task_job.clone()), test_deny).await {
                Ok(v) => {
                    task_state.op_jobs.finish(&task_job, v);
                    emit_op_outcome(&task_state, "profile", &op_origin, op_label.as_deref(), true, None, None);
                }
                Err((_, Json(e))) => {
                    task_state.op_jobs.fail(
                        &task_job,
                        &e.error,
                        e.description.as_deref().unwrap_or(""),
                    );
                    emit_op_outcome(&task_state, "profile", &op_origin, op_label.as_deref(), false, Some(&e.error), e.description.as_deref());
                }
            }
        });
        return Ok(axum::response::IntoResponse::into_response(Json(
            serde_json::json!({ "job_id": job_id }),
        )));
    }
    let op_label = req.display_name.clone();
    let op_origin = origin.clone();
    let result = profile_update_core(state.clone(), origin, req, None, test_deny).await;
    match &result {
        Ok(_) => emit_op_outcome(&state, "profile", &op_origin, op_label.as_deref(), true, None, None),
        Err((_, Json(e))) => emit_op_outcome(&state, "profile", &op_origin, op_label.as_deref(), false, Some(&e.error), e.description.as_deref()),
    }
    result.map(|v| axum::response::IntoResponse::into_response(Json(v)))
}

async fn profile_update_core(
    state: Arc<IpcState>,
    origin: Option<String>,
    req: ProfileUpdateRequest,
    job_id: Option<String>,
    test_deny: bool,
) -> Result<serde_json::Value, (StatusCode, Json<IpcError>)> {

    if !is_flowsta_origin(origin.as_deref()) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "tier_forbidden".into(),
                description: Some(
                    "Updating the Vault-stored profile is available to Flowsta pages only.".into(),
                ),
            }),
        ));
    }
    if state.app_state.vault_config.lock().unwrap().is_none() {
        set_job_stage(&state, &job_id, "waiting_unlock");
        raise_window(&state.app_handle);
        let _ = state.app_handle.emit(
            "unlock-attention",
            serde_json::json!({ "reason": "profile", "origin": origin }),
        );
        let unlock_budget = if job_id.is_some() { 180 } else { 60 };
        let unlocked = wait_for_unlock(&state.app_state, unlock_budget).await;
        let _ = state.app_handle.emit("unlock-attention-clear", serde_json::json!({}));
        if !unlocked {
            return Err((
                StatusCode::FORBIDDEN,
                Json(IpcError {
                    error: "vault_locked".into(),
                    description: Some("Vault is locked. Unlock it first.".into()),
                }),
            ));
        }
    }
    recheck_expected_identity(&state)?;

    let display_name = req
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    if let Some(ref name) = display_name {
        if name.len() > 80 {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(IpcError {
                    error: "invalid_display_name".into(),
                    description: Some("Display name must be 80 characters or fewer.".into()),
                }),
            ));
        }
    }
    let picture = req.profile_picture.filter(|p| !p.is_empty());
    if let Some(ref p) = picture {
        let ok_scheme = p.starts_with("data:image/") || p.starts_with("https://");
        if !ok_scheme || p.len() > 800_000 {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(IpcError {
                    error: "invalid_profile_picture".into(),
                    description: Some(
                        "Profile picture must be a data:image/... URI or https URL under 800 KB."
                            .into(),
                    ),
                }),
            ));
        }
    }
    // A reset only counts when no new picture comes with it.
    let reset_picture = req.reset_picture && picture.is_none();
    if display_name.is_none() && picture.is_none() && !reset_picture {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(IpcError {
                error: "nothing_to_update".into(),
                description: Some("Provide display_name, profile_picture or reset_picture.".into()),
            }),
        ));
    }

    // The write needs the conductor - make sure it's up BEFORE asking for
    // approval so an approval can always land.
    set_job_stage(&state, &job_id, "preparing");
    let conductor_budget = if job_id.is_some() { 300 } else { 90 };
    if wait_for_conductor(conductor_budget)
        .await
        .is_none()
    {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(IpcError {
                error: "conductor_not_ready".into(),
                description: Some(
                    "Your Vault is still starting up - try again in a moment.".into(),
                ),
            }),
        ));
    }

    // Per-action approval - no silent writes into the user's cell.
    set_job_stage(&state, &job_id, "awaiting_approval");
    raise_window(&state.app_handle);
    let rx = ask_person(
        &state,
        RequestKind::ProfileUpdate,
        origin.as_deref().unwrap_or("Flowsta"),
        &origin,
        serde_json::json!({
            "origin": origin,
            "display_name": display_name,
            "picture_changed": picture.is_some() || reset_picture,
            "picture_reset": reset_picture,
            "picture": picture,
        }),
        None,
    )
    .answer;

    let approved = if auto_approve_enabled() {
        drop(rx);
        log::warn!(
            "AUTO-{} (dev): profile update resolved headlessly",
            if test_deny { "DENY" } else { "APPROVE" }
        );
        !test_deny
    } else {
        match tokio::time::timeout(std::time::Duration::from_secs(60), rx).await {
            Ok(Ok(result)) => {
                if result {
                    recheck_expected_identity_after_consent(&state)?;
                }
                result
            }
            Ok(Err(_)) => {
                return Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(IpcError {
                        error: "internal_error".into(),
                        description: Some("Approval channel closed unexpectedly.".into()),
                    }),
                ));
            }
            Err(_) => {
                show_next(&state, RequestKind::ProfileUpdate);
                return Err((
                    StatusCode::REQUEST_TIMEOUT,
                    Json(IpcError {
                        error: "timeout".into(),
                        description: Some("User did not respond within 60 seconds.".into()),
                    }),
                ));
            }
        }
    };
    if !approved {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "user_denied".into(),
                description: Some("User rejected the profile update.".into()),
            }),
        ));
    }
    let _ = state.app_handle.emit(
        "op-progress",
        serde_json::json!({ "op": "profile", "origin": origin, "label": display_name }),
    );

    set_job_stage(&state, &job_id, "publishing");
    crate::commands::write_profile_records(&state.app_state, display_name.clone(), picture.clone(), reset_picture)
        .await
        .map_err(|e| match e {
            crate::commands::ProfileWriteError::NotReady(msg) => (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(IpcError {
                    error: "conductor_not_ready".into(),
                    description: Some(format!(
                        "Your Vault is still starting up ({}) - try again in a moment.",
                        msg
                    )),
                }),
            ),
            crate::commands::ProfileWriteError::Failed(msg) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(IpcError {
                    error: "write_failed".into(),
                    description: Some(format!("Profile write failed: {}", msg)),
                }),
            ),
        })?;

    // Carry the changed fields: the frontend pushes bridge-approved edits
    // to the server's public-profile cache (same best-effort path as an
    // in-app edit), so the cache stays fresh no matter which client asked.
    // In-app edits emit an EMPTY payload (their caller already refreshes) -
    // the listener only pushes when fields are present.
    let _ = state.app_handle.emit(
        "profile-updated",
        serde_json::json!({
            "display_name": display_name,
            "profile_picture": picture,
        }),
    );
    Ok(serde_json::json!({ "success": true }))
}

// ── Web-delegated signature management: revoke + thumbnail ─────────────────
//
// Same capability rule as publishing: Flowsta pages only, per-action
// approval in Vault, operations land on THIS device's signing cell.

/// Run the shared approval dialog for a signature-management operation.
/// Returns Ok(()) on approval; an error response otherwise.
async fn cell_op_approval(
    state: &Arc<IpcState>,
    op: &str,
    origin: Option<String>,
    detail: Option<String>,
    // The signature it is about, and the new picture where there is one: the
    // dialog shows both.
    action_hash: &str,
    picture: Option<&str>,
    test_deny: bool,
) -> Result<(), (StatusCode, Json<IpcError>)> {
    raise_window(&state.app_handle);
    let rx = ask_person(
        state,
        RequestKind::CellOp,
        origin.as_deref().unwrap_or("Flowsta"),
        &origin,
        serde_json::json!({
            "op": op,
            "origin": origin,
            "detail": detail,
            "action_hash": action_hash,
            "picture": picture,
        }),
        None,
    )
    .answer;

    if auto_approve_enabled() {
        drop(rx);
        log::warn!(
            "AUTO-{} (dev): {} resolved headlessly",
            if test_deny { "DENY" } else { "APPROVE" },
            op
        );
        if test_deny {
            return Err((
                StatusCode::FORBIDDEN,
                Json(IpcError {
                    error: "user_denied".into(),
                    description: Some("User rejected the request.".into()),
                }),
            ));
        }
        let _ = state.app_handle.emit(
            "op-progress",
            serde_json::json!({ "op": op, "origin": origin, "label": detail }),
        );
        return Ok(());
    }
    match tokio::time::timeout(std::time::Duration::from_secs(60), rx).await {
        Ok(Ok(true)) => {
            recheck_expected_identity_after_consent(state)?;
            let _ = state.app_handle.emit(
                "op-progress",
                serde_json::json!({ "op": op, "origin": origin, "label": detail }),
            );
            Ok(())
        }
        Ok(Ok(false)) => Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "user_denied".into(),
                description: Some("User rejected the request.".into()),
            }),
        )),
        Ok(Err(_)) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(IpcError {
                error: "internal_error".into(),
                description: Some("Approval channel closed unexpectedly.".into()),
            }),
        )),
        Err(_) => {
            show_next(state, RequestKind::CellOp);
            Err((
                StatusCode::REQUEST_TIMEOUT,
                Json(IpcError {
                    error: "timeout".into(),
                    description: Some("User did not respond within 60 seconds.".into()),
                }),
            ))
        }
    }
}

/// Shared front door for the management endpoints: Flowsta origin,
/// unlocked vault (riding through the unlock like signing does), and a
/// valid 39-byte hex action hash.
async fn cell_op_gate(
    state: &Arc<IpcState>,
    origin: Option<&str>,
    action_hash_hex: &str,
    reason: &str,
    job_id: &Option<String>,
) -> Result<(), (StatusCode, Json<IpcError>)> {
    if !is_flowsta_origin(origin) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "tier_forbidden".into(),
                description: Some(
                    "Managing Vault-published signatures is available to Flowsta pages only."
                        .into(),
                ),
            }),
        ));
    }
    if hex::decode(action_hash_hex).map(|b| b.len() != 39).unwrap_or(true) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(IpcError {
                error: "invalid_action_hash".into(),
                description: Some("action_hash must be a hex 39-byte action hash".into()),
            }),
        ));
    }
    if state.app_state.vault_config.lock().unwrap().is_none() {
        set_job_stage(state, job_id, "waiting_unlock");
        raise_window(&state.app_handle);
        let _ = state.app_handle.emit(
            "unlock-attention",
            serde_json::json!({ "reason": reason, "origin": origin }),
        );
        // Jobs hold nothing open, so they can politely wait longer.
        let unlock_budget = if job_id.is_some() { 180 } else { 60 };
        let unlocked = wait_for_unlock(&state.app_state, unlock_budget).await;
        let _ = state
            .app_handle
            .emit("unlock-attention-clear", serde_json::json!({}));
        if !unlocked {
            return Err((
                StatusCode::FORBIDDEN,
                Json(IpcError {
                    error: "vault_locked".into(),
                    description: Some("Vault is locked. Unlock it first.".into()),
                }),
            ));
        }
        recheck_expected_identity(state)?;
        set_job_stage(state, job_id, "preparing");
    }
    // The operation commits to the signing cell - wait for the conductor
    // before the approval dialog so an approval can always land.
    let conductor_budget = if job_id.is_some() { 300 } else { 90 };
    if wait_for_conductor(conductor_budget)
        .await
        .is_none()
    {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(IpcError {
                error: "conductor_not_ready".into(),
                description: Some(
                    "Your Vault is still starting up - try again in a moment.".into(),
                ),
            }),
        ));
    }
    Ok(())
}

#[derive(Deserialize)]
struct RevokeSignatureRequest {
    /// Hex 39-byte action hash of the signature to revoke.
    action_hash: String,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    job: bool,
}

async fn revoke_signature_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
    Json(req): Json<RevokeSignatureRequest>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "revoke-signature");
    let test_deny = test_deny_requested(&headers);

    if req.job {
        let fingerprint = serde_json::json!(["revoke", req.action_hash, req.reason, asked_by(&state.app_state, origin.as_deref())]).to_string();
        let (job_id, joined) = state.op_jobs.create_or_join("revoke", &fingerprint);
        if joined {
            return Ok(axum::response::IntoResponse::into_response(Json(
                serde_json::json!({ "job_id": job_id }),
            )));
        }
        let task_state = state.clone();
        let task_origin = origin.clone();
        let task_job = job_id.clone();
        let op_origin = origin.clone();
        spawn_with_identity(async move {
            match revoke_signature_core(task_state.clone(), task_origin, req, Some(task_job.clone()), test_deny).await {
                Ok(v) => {
                    task_state.op_jobs.finish(&task_job, v);
                    emit_op_outcome(&task_state, "revoke", &op_origin, None, true, None, None);
                }
                Err((_, Json(e))) => {
                    task_state.op_jobs.fail(
                        &task_job,
                        &e.error,
                        e.description.as_deref().unwrap_or(""),
                    );
                    emit_op_outcome(&task_state, "revoke", &op_origin, None, false, Some(&e.error), e.description.as_deref());
                }
            }
        });
        return Ok(axum::response::IntoResponse::into_response(Json(
            serde_json::json!({ "job_id": job_id }),
        )));
    }
    let op_origin = origin.clone();
    let result = revoke_signature_core(state.clone(), origin, req, None, test_deny).await;
    match &result {
        Ok(_) => emit_op_outcome(&state, "revoke", &op_origin, None, true, None, None),
        Err((_, Json(e))) => emit_op_outcome(&state, "revoke", &op_origin, None, false, Some(&e.error), e.description.as_deref()),
    }
    result.map(|v| axum::response::IntoResponse::into_response(Json(v)))
}

async fn revoke_signature_core(
    state: Arc<IpcState>,
    origin: Option<String>,
    req: RevokeSignatureRequest,
    job_id: Option<String>,
    test_deny: bool,
) -> Result<serde_json::Value, (StatusCode, Json<IpcError>)> {
    set_job_stage(&state, &job_id, "preparing");
    cell_op_gate(&state, origin.as_deref(), &req.action_hash, "revoke", &job_id).await?;

    if let Some(ref r) = req.reason {
        if r.len() > 280 {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(IpcError {
                    error: "invalid_reason".into(),
                    description: Some("reason must be 280 characters or fewer".into()),
                }),
            ));
        }
    }

    set_job_stage(&state, &job_id, "awaiting_approval");
    cell_op_approval(&state, "revoke", origin.clone(), req.reason.clone(), &req.action_hash, None, test_deny).await?;

    set_job_stage(&state, &job_id, "publishing");
    let _commit_guard = state.app_state.commit_serial.lock().await;
    let revocation = crate::commands::revoke_signature_inner(
        &state.app_state,
        req.action_hash.clone(),
        req.reason.clone(),
    )
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(IpcError {
                error: "revoke_failed".into(),
                description: Some(format!("Revocation failed: {}", e)),
            }),
        )
    })?;

    let _ = state.app_handle.emit("signature-published", serde_json::json!({}));
    Ok(serde_json::json!({ "success": true, "revocation_hash": revocation }))
}

#[derive(Deserialize)]
struct SetThumbnailRequest {
    /// Hex 39-byte action hash of the signature the preview belongs to.
    action_hash: String,
    /// data:image/... URI.
    thumbnail: String,
    #[serde(default)]
    job: bool,
}

async fn set_thumbnail_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
    Json(req): Json<SetThumbnailRequest>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "set-thumbnail");
    let test_deny = test_deny_requested(&headers);

    if req.job {
        let fingerprint = serde_json::json!(["thumbnail", req.action_hash, short_of(Some(&req.thumbnail)), asked_by(&state.app_state, origin.as_deref())]).to_string();
        let (job_id, joined) = state.op_jobs.create_or_join("thumbnail", &fingerprint);
        if joined {
            return Ok(axum::response::IntoResponse::into_response(Json(
                serde_json::json!({ "job_id": job_id }),
            )));
        }
        let task_state = state.clone();
        let task_origin = origin.clone();
        let task_job = job_id.clone();
        let op_origin = origin.clone();
        spawn_with_identity(async move {
            match set_thumbnail_core(task_state.clone(), task_origin, req, Some(task_job.clone()), test_deny).await {
                Ok(v) => {
                    task_state.op_jobs.finish(&task_job, v);
                    emit_op_outcome(&task_state, "thumbnail", &op_origin, None, true, None, None);
                }
                Err((_, Json(e))) => {
                    task_state.op_jobs.fail(
                        &task_job,
                        &e.error,
                        e.description.as_deref().unwrap_or(""),
                    );
                    emit_op_outcome(&task_state, "thumbnail", &op_origin, None, false, Some(&e.error), e.description.as_deref());
                }
            }
        });
        return Ok(axum::response::IntoResponse::into_response(Json(
            serde_json::json!({ "job_id": job_id }),
        )));
    }
    let op_origin = origin.clone();
    let result = set_thumbnail_core(state.clone(), origin, req, None, test_deny).await;
    match &result {
        Ok(_) => emit_op_outcome(&state, "thumbnail", &op_origin, None, true, None, None),
        Err((_, Json(e))) => emit_op_outcome(&state, "thumbnail", &op_origin, None, false, Some(&e.error), e.description.as_deref()),
    }
    result.map(|v| axum::response::IntoResponse::into_response(Json(v)))
}

async fn set_thumbnail_core(
    state: Arc<IpcState>,
    origin: Option<String>,
    req: SetThumbnailRequest,
    job_id: Option<String>,
    test_deny: bool,
) -> Result<serde_json::Value, (StatusCode, Json<IpcError>)> {
    set_job_stage(&state, &job_id, "preparing");
    cell_op_gate(&state, origin.as_deref(), &req.action_hash, "thumbnail", &job_id).await?;

    if !req.thumbnail.starts_with("data:image/") || req.thumbnail.len() > 300_000 {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(IpcError {
                error: "invalid_thumbnail".into(),
                description: Some("thumbnail must be a data:image/... URI under 300 KB".into()),
            }),
        ));
    }

    set_job_stage(&state, &job_id, "awaiting_approval");
    cell_op_approval(&state, "thumbnail", origin.clone(), None, &req.action_hash, Some(req.thumbnail.as_str()), test_deny).await?;

    set_job_stage(&state, &job_id, "publishing");
    let _commit_guard = state.app_state.commit_serial.lock().await;
    let thumb_hash = crate::commands::set_thumbnail_inner(
        &state.app_state,
        req.action_hash.clone(),
        req.thumbnail.clone(),
    )
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(IpcError {
                error: "write_failed".into(),
                description: Some(format!("Thumbnail publish failed: {}", e)),
            }),
        )
    })?;

    let _ = state.app_handle.emit("signature-published", serde_json::json!({}));
    Ok(serde_json::json!({ "success": true, "thumbnail_hash": thumb_hash }))
}

// ── Async operation jobs ────────────────────────────────────────────────────
//
// Committing operations from web pages run as JOBS: the POST validates and
// returns a job id immediately; the page polls /op-status while the request
// rides through unlock, conductor startup, the approval dialog, and the
// commit. Nothing is held open, so there are no client timeout budgets, no
// ghost failures (the client giving up changes nothing), and no duplicate
// risk on retry - the page always learns the real outcome.

use std::collections::HashMap;

#[derive(Clone, Serialize)]
pub struct OpJobSnapshot {
    pub job_id: String,
    /// waiting_unlock | preparing | awaiting_approval | publishing |
    /// done | failed
    pub stage: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

struct OpJob {
    snapshot: OpJobSnapshot,
    updated_at: i64,
    /// How long the job is held after its last change.
    ttl_secs: i64,
}

#[derive(Default)]
struct OpJobsInner {
    jobs: HashMap<String, OpJob>,
    /// Fingerprint of each still-running job → its job_id. A resubmit of an
    /// identical request (double-click, page retry) joins the in-flight job
    /// instead of running the operation twice.
    active: HashMap<String, String>,
}

#[derive(Default)]
pub struct OpJobs {
    inner: std::sync::Mutex<OpJobsInner>,
}

const JOB_TTL_SECS: i64 = 10 * 60;

impl OpJobs {
    fn prune(inner: &mut OpJobsInner) {
        let now = unix_now();
        let jobs = &mut inner.jobs;
        jobs.retain(|_, j| now - j.updated_at < j.ttl_secs);
        inner.active.retain(|_, id| jobs.contains_key(id));
    }

    /// Create a job - or, when an identical request is already in flight,
    /// join it. Returns (job_id, joined).
    pub fn create_or_join(&self, op: &str, fingerprint: &str) -> (String, bool) {
        self.create_or_join_for(op, fingerprint, None)
    }

    /// [`OpJobs::create_or_join`] for a job that may be kept: it and its
    /// answer are held `keep_secs` past its last change instead of ten
    /// minutes, and its id is long enough that it cannot be guessed (the
    /// id is all a program needs to read the answer).
    pub fn create_or_join_for(&self, op: &str, fingerprint: &str, keep_secs: Option<u64>) -> (String, bool) {
        let mut inner = self.inner.lock().unwrap();
        Self::prune(&mut inner);
        if let Some(existing) = inner.active.get(fingerprint) {
            if let Some(job) = inner.jobs.get(existing) {
                let stage = job.snapshot.stage.as_str();
                if stage != "done" && stage != "failed" {
                    return (existing.clone(), true);
                }
            }
        }
        let job_id = match keep_secs {
            Some(_) => format!("{}-{}-{:032x}", op, unix_now(), rand::random::<u128>()),
            None => format!("{}-{}-{:x}", op, unix_now(), rand::random::<u32>()),
        };
        inner.jobs.insert(
            job_id.clone(),
            OpJob {
                snapshot: OpJobSnapshot {
                    job_id: job_id.clone(),
                    stage: "preparing".into(),
                    result: None,
                    error: None,
                    description: None,
                },
                updated_at: unix_now(),
                ttl_secs: keep_secs.map(|s| s as i64).unwrap_or(JOB_TTL_SECS).max(JOB_TTL_SECS),
            },
        );
        inner.active.insert(fingerprint.to_string(), job_id.clone());
        (job_id, false)
    }

    fn release_fingerprint(inner: &mut OpJobsInner, job_id: &str) {
        inner.active.retain(|_, id| id != job_id);
    }

    pub fn set_stage(&self, job_id: &str, stage: &str) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(job) = inner.jobs.get_mut(job_id) {
            job.snapshot.stage = stage.into();
            job.updated_at = unix_now();
        }
    }

    pub fn finish(&self, job_id: &str, result: serde_json::Value) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(job) = inner.jobs.get_mut(job_id) {
            job.snapshot.stage = "done".into();
            job.snapshot.result = Some(result);
            job.updated_at = unix_now();
        }
        Self::release_fingerprint(&mut inner, job_id);
    }

    pub fn fail(&self, job_id: &str, error: &str, description: &str) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(job) = inner.jobs.get_mut(job_id) {
            job.snapshot.stage = "failed".into();
            job.snapshot.error = Some(error.into());
            job.snapshot.description = Some(description.into());
            job.updated_at = unix_now();
        }
        Self::release_fingerprint(&mut inner, job_id);
    }

    pub fn snapshot(&self, job_id: &str) -> Option<OpJobSnapshot> {
        let mut inner = self.inner.lock().unwrap();
        Self::prune(&mut inner);
        inner.jobs.get(job_id).map(|j| j.snapshot.clone())
    }
}

async fn op_status_handler(
    State(state): State<Arc<IpcState>>,
    axum::extract::Path(job_id): axum::extract::Path<String>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    match state.op_jobs.snapshot(&job_id) {
        Some(snap) => Ok(axum::response::IntoResponse::into_response(Json(snap))),
        None => Err((
            StatusCode::NOT_FOUND,
            Json(IpcError {
                error: "unknown_job".into(),
                description: Some("No such job (it may have expired).".into()),
            }),
        )),
    }
}

// ── GET /signatures - the dashboard reads from the Vault, not the network ──
//
// The Vault is the source of truth for the user's own records: this serves
// exactly what the Vault UI shows (own chain, instantly consistent, plus
// linked-agent history as gossip warms). Flowsta pages only; read-only, so
// no approval dialog. The page falls back to the server's shared-network
// lookup only when the Vault isn't reachable.

async fn signatures_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "signatures");

    if !is_flowsta_origin(origin.as_deref()) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "tier_forbidden".into(),
                description: Some("Signature reads are available to Flowsta pages only.".into()),
            }),
        ));
    }
    if state.app_state.vault_config.lock().unwrap().is_none() {
        // A background read must not pop the unlock screen - the page
        // just falls back to the network lookup.
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "vault_locked".into(),
                description: Some("Vault is locked.".into()),
            }),
        ));
    }
    if wait_for_conductor(5).await.is_none() {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(IpcError {
                error: "conductor_not_ready".into(),
                description: Some("Vault is still starting up.".into()),
            }),
        ));
    }

    // Own signatures are the Vault's ground truth - a failed read (cells
    // still enabling right after unlock) must be an ERROR the page can
    // fall back from, never a false-authoritative empty list.
    let own = crate::commands::get_my_own_signatures_inner(&state.app_state)
        .await
        .map_err(|e| {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(IpcError {
                    error: "conductor_not_ready".into(),
                    description: Some(format!("Vault is still starting up ({}).", e)),
                }),
            )
        })?;
    // Linked history is best-effort: DHT-bound, additive only.
    // An answer without them says so (`other_devices_read`): the list is
    // then this device's own, and a reader that had more keeps what it had.
    let linked = crate::commands::get_my_linked_signatures_inner(&state.app_state).await.map(|r| r.signatures);
    let other_devices_read = linked.is_ok();
    let linked = linked.unwrap_or_default();

    let own_hashes: std::collections::HashSet<String> = own
        .iter()
        .filter_map(|s| s.get("action_hash").and_then(|h| h.as_str()).map(String::from))
        .collect();
    let mut signatures = own;
    signatures.extend(linked.into_iter().filter(|s| {
        s.get("action_hash")
            .and_then(|h| h.as_str())
            .map(|h| !own_hashes.contains(h))
            .unwrap_or(true)
    }));
    // One row per original across the two lists (every device carried the
    // same records), and the amendment chain read over the whole.
    let mut signatures = crate::signing_07::one_copy_per_original(signatures);
    crate::commands::apply_superseded_by(&mut signatures);

    Ok(axum::response::IntoResponse::into_response(Json(
        serde_json::json!({ "source": "vault", "signatures": signatures, "other_devices_read": other_devices_read }),
    )))
}

// ── Dev-only lock/unlock - headless test harness support ───────────────────
//
// The operation matrix needs to drive the locked and cold-start legs
// without a human at the keyboard. Both endpoints are inert unless the
// dev auto-approve flag is active (and compile-gated out of release via
// auto_approve_enabled always returning false there). /dev/lock stashes
// the in-memory passphrase so /dev/unlock can re-unlock - no secret is
// ever transmitted or logged.

async fn dev_status_handler(
    State(state): State<Arc<IpcState>>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(IpcError { error: "not_found".into(), description: None }),
        ));
    }
    // The conductor status lets the matrix wait for "ready" after a
    // password change / relock instead of guessing with sleeps.
    let conductor = state.app_state.conductor_status.lock().unwrap().clone();
    // "ready" above is the admin API; the cells can lag it by minutes on a
    // returning identity (CellDisabled until the space joins). The matrix
    // measures that lag through this flag: set once the readiness probe on
    // the primary line has stored the signing cell's credentials.
    let cells_ready = crate::commands::primary_cells_ready(&state.app_state);
    let old_keystores = std::fs::read_dir(&state.app_state.identity_root())
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with(crate::paths::LAIR_OLD_PREFIX))
                .count()
        })
        .unwrap_or(0);
    // Which apps hold an email grant in this vault - lets the matrix prove
    // that an unbound origin files none.
    let email_grants: Vec<String> = state.app_state.email_grants.lock().unwrap().keys().cloned().collect();
    let activity = state.app_state.activity.kinds_newest_first(10);
    let activity_last = state.app_state.activity.recent(1).into_iter().next();
    let enrollment_07 = {
        let root = state.app_state.identity_root();
        if root.join("enrollment-published-07").exists() {
            "published"
        } else if root.join("enrollment-pending-07").exists() {
            "pending"
        } else {
            "none"
        }
    };
    // Whether this device is still being set up as one of the identity's
    // devices (the Overview's card follows exactly this): joined, and the
    // round has not yet written its setup-done marker.
    let setup = {
        let joined = state.app_state.vault_config.lock().unwrap().as_ref().map(|c| c.joined_existing).unwrap_or(false);
        let pending = joined && !crate::paths::setup_done_path(&state.app_state.identity_root()).exists();
        serde_json::json!({ "joined": joined, "pending": pending })
    };
    Ok(axum::response::IntoResponse::into_response(Json(
        serde_json::json!({
            "harness": true, "conductor": conductor, "cells_ready": cells_ready, "kits": crate::kits::status(&state.app_state.data_dir), "old_keystores": old_keystores, "email_grants": email_grants, "activity": activity, "activity_last": activity_last,
            "setup": setup,
            // Signing v1.6: this device's v1.5 records carried and its
            // writes switched there.
            "signing_v16": crate::signing_v16::switched(&state.app_state.identity_root()),
            "signing_v17": crate::signing_v17::switched(&state.app_state.identity_root()),
            // Phase 2 partitioning: where this identity's files live.
            "layout": if state.app_state.identity_root() == state.app_state.data_dir { "legacy" } else { "partitioned" },
            "identity_root": state.app_state.identity_root().display().to_string(),
            // 1.7.0: which lines serve, where the identity stands in the
            // move, and whether its enrollment key is on identity 1.5 -
            // the matrix asserts these on a born, a moved and a mixed pair.
            "holochain_lines": holochain_lines(&state.app_state),
            "move": crate::move_07::status(&state.app_state),
            "enrollment_07": enrollment_07,
            // Whether the enrollment key waits for this device's first
            // public record (a device with a key of its own).
            "enrollment_waits": crate::device_registry::enrollment_waits(&state.app_state),
        }),
    )))
}

/// Dev-only: run the real password-change command headlessly so the matrix
/// can prove change → relock → unlock-with-new → conductor ready.
async fn dev_change_password_handler(
    State(state): State<Arc<IpcState>>,
    Json(body): Json<serde_json::Value>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(IpcError { error: "not_found".into(), description: None }),
        ));
    }
    let field = |k: &str| body.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let (current, new) = (field("current_password"), field("new_password"));
    crate::commands::change_vault_password_inner(
        current,
        new,
        state.app_handle.clone(),
        &state.app_state,
    )
    .await
    .map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(IpcError { error: "change_failed".into(), description: Some(e) }),
        )
    })?;
    Ok(axum::response::IntoResponse::into_response(Json(
        serde_json::json!({ "success": true }),
    )))
}

/// Dev-only read-back for the headless matrix: what identity does the
/// vault currently hold? Lets sync tests assert that a bridge or in-app
/// profile write actually landed (config mirror), not just that the job
/// reported success. Returns the picture length only - tests must not
/// overwrite a real picture they cannot restore.
async fn dev_identity_handler(
    State(state): State<Arc<IpcState>>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(IpcError { error: "not_found".into(), description: None }),
        ));
    }
    let config = state.app_state.vault_config.lock().unwrap();
    let Some(cfg) = config.as_ref() else {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError { error: "vault_locked".into(), description: None }),
        ));
    };
    Ok(axum::response::IntoResponse::into_response(Json(serde_json::json!({
        "display_name": cfg.display_name,
        "web_username": cfg.web_username,
        "web_email": cfg.web_email,
        "profile_picture_len": cfg.profile_picture.as_ref().map(|p| p.len()).unwrap_or(0),
        "hosting_model": cfg.hosting_model,
        "has_private_cell_key": cfg.private_network_seed.is_some(),
    }))))
}

/// Dev-only: counts of sealed records by entry type. Lets the restore
/// harness assert exactly which private records survived (or didn't)
/// without exposing record contents.
async fn dev_sealed_handler(
    State(state): State<Arc<IpcState>>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(IpcError { error: "not_found".into(), description: None }),
        ));
    }
    let records = crate::sealed::sealed_list_inner(&state.app_state)
        .await
        .map_err(|e| {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(IpcError { error: "conductor_not_ready".into(), description: Some(e) }),
            )
        })?;
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for r in &records {
        *counts.entry(r.entry_type.clone()).or_insert(0) += 1;
    }
    Ok(axum::response::IntoResponse::into_response(Json(serde_json::json!({
        "total": records.len(),
        "counts_by_entry_type": counts,
    }))))
}

/// Dev-only: the apps of the 0.7 line, each with its agent key and its
/// cells' source chains (seq, action hash, action type).
async fn chains_07(state: &Arc<AppState>) -> Result<Vec<serde_json::Value>, String> {
    use holochain_client_07::{AdminWebsocket, CellInfo};
    let (admin_port, _) = crate::hc::line_ports(state, flowsta_hc_lines::Line::V07)?;
    let admin = AdminWebsocket::connect(format!("localhost:{}", admin_port), Some(crate::conductor::node_origin()))
        .await
        .map_err(|e| format!("0.7 admin: {}", e))?;
    let apps = admin.list_apps(None).await.map_err(|e| format!("list_apps: {}", e))?;
    let mut out = Vec::new();
    for app in &apps {
        let mut cells = Vec::new();
        for cell in app.cell_info.values().flat_map(|c| c.iter()) {
            let CellInfo::Provisioned(p) = cell else { continue };
            let actions: Vec<serde_json::Value> = match admin.dump_full_state(p.cell_id.clone(), None, None).await {
                Ok(dump) => {
                    let mut rows: Vec<(u32, String, String)> = dump
                        .source_chain_dump
                        .records
                        .iter()
                        .map(|r| (r.action.action_seq(), r.action_address.to_string(), format!("{:?}", r.action.action_type())))
                        .collect();
                    rows.sort();
                    rows.into_iter().map(|(seq, hash, kind)| serde_json::json!({ "seq": seq, "hash": hash, "type": kind })).collect()
                }
                Err(e) => vec![serde_json::json!({ "error": e.to_string() })],
            };
            cells.push(serde_json::json!({ "dna": p.cell_id.dna_hash().to_string(), "agent": p.cell_id.agent_pubkey().to_string(), "actions": actions }));
        }
        out.push(serde_json::json!({ "app": app.installed_app_id, "status": format!("{:?}", app.status), "agent": app.agent_pub_key.to_string(), "cells": cells }));
    }
    Ok(out)
}

/// Dev-only: the multi-device commands, run headlessly so the harness can
/// drive two instances: add a device with a code, list and remove devices,
/// lock with or without syncing, write a test record.
async fn dev_devices_handler(
    State(state): State<Arc<IpcState>>,
    Json(body): Json<serde_json::Value>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(IpcError { error: "not_found".into(), description: None }),
        ));
    }
    // Only what moves this install to a key of its own by the run's hand
    // counts as a person at work: the runs that drive a Vault's devices
    // rely on its restarts for memory, which wait for a quiet moment.
    if body.get("op").and_then(|v| v.as_str()) == Some("own-key") {
        crate::commands::person_acted();
    }
    let app = &state.app_state;
    let api_url = option_env!("FLOWSTA_API_URL").unwrap_or("https://auth-api.flowsta.com").to_string();
    let text = |key: &str| body.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let result: Result<serde_json::Value, String> = match text("op").as_str() {
        "pair-begin" => crate::pairing::pair_begin_inner(api_url, text("password"), state.app_handle.clone(), app.clone())
            .await
            .map(|code| serde_json::json!({ "code": code })),
        "pair-claim" => crate::pairing::pair_claim_inner(api_url, text("code"), app)
            .await
            .map(|intro| serde_json::json!({ "intro": intro })),
        "pair-approve" => crate::pairing::pair_approve_inner(app).await.map(|_| serde_json::json!({ "approved": true })),
        "list" => crate::devices::devices_list_inner(app).await.map(|rows| serde_json::json!({ "devices": rows })),
        "remove" => crate::devices::device_remove_inner(api_url, text("install_id"), app)
            .await
            .map(|_| serde_json::json!({ "removed": true })),
        "lock" => {
            // Stash the passphrase so /dev/unlock can re-unlock, as /dev/lock does.
            let pass = app.unlock_passphrase.lock().unwrap().as_mut().map(|locked| locked.lock().to_vec());
            if let Some(p) = pass {
                *app.dev_relock_passphrase.lock().unwrap() = Some(lair_keystore_api::dependencies::sodoken::LockedArray::from(p));
            }
            crate::commands::lock_and_keep_syncing(app, state.app_handle.clone()).map(|_| serde_json::json!({ "locked": true }))
        }
        "round" => Ok(serde_json::json!({ "round": crate::commands::run_devices_round(app, &state.app_handle).await })),
        // A flowsta:// link as the OS delivers it (deep link), for UI tests
        // of the relay hand-over.
        "open_url" => {
            let url = text("url");
            crate::relay_login::handle_flowsta_url(&state.app_handle, &url);
            Ok(serde_json::json!({ "opened": url }))
        }
        "connections" => Ok(serde_json::json!({
            "sites": app.approved_apps.lock().unwrap().clone(),
            "apps": app.linked_third_party_apps.lock().unwrap().iter().map(|a| a.client_id.clone()).collect::<Vec<_>>(),
            "scopes": app.linked_app_scopes.lock().unwrap().clone(),
            "email_grants": app.email_grants.lock().unwrap().keys().cloned().collect::<Vec<_>>(),
            // Connected on another device only: a link here says "you already use this app".
            "elsewhere": crate::connections_sync::known_elsewhere(),
            "programs": app.linked_third_party_apps.lock().unwrap().iter().filter_map(|a| a.program.as_ref().map(|p| serde_json::json!({ "key": a.app_agent_pub_key, "name": p.name, "runs_from": p.runs_from, "paused": p.paused }))).collect::<Vec<_>>(),
        })),
        "program-pause" => crate::commands::pause_program(text("key"), body.get("paused").and_then(|v| v.as_bool()).unwrap_or(true), state.app_handle.clone(), tauri::Manager::state::<Arc<AppState>>(&state.app_handle)).map(|_| serde_json::json!({ "set": true })),
        // A connection as /link-identity leaves it, without the app: for
        // driving what follows the identity across devices.
        "connect" => {
            let client_id = text("client_id");
            app.linked_third_party_apps.lock().unwrap().push(crate::commands::LinkedThirdPartyApp {
                app_name: text("app_name"),
                // A harness may name the app's own link key so the app's
                // `/link-status` check finds this entry.
                app_agent_pub_key: body
                    .get("app_agent_pub_key")
                    .and_then(|v| v.as_str())
                    .filter(|k| !k.is_empty())
                    .map(String::from)
                    .unwrap_or_else(|| format!("harness-{}-{}", client_id, crate::paths::install_id(&app.data_dir).unwrap_or_default())),
                linked_at: crate::ipc_server::unix_now(),
                client_id: Some(client_id.clone()),
                // An origin lets the matrix drive the real app routes
                // (`/app-secret`, `/backup/*`) for this app.
                origin: body.get("origin").and_then(|v| v.as_str()).filter(|o| !o.is_empty()).map(String::from),
                companion_client_id: body.get("companion_client_id").and_then(|v| v.as_str()).filter(|c| !c.is_empty()).map(String::from),
                // A harness may give the link a token, and require it, to
                // drive the token rules without a dialog.
                link_token_hash: body.get("give_link_token").and_then(|v| v.as_str()).filter(|t| !t.is_empty()).map(link_token_hash),
                token_required: body.get("require_its_token").and_then(|v| v.as_bool()).unwrap_or(false),
                teams_allowed_as: None,
                teams_listed: false,
                seals_allowed: false,
                program: None,
            });
            app.save_linked_apps();
            app.linked_app_scopes.lock().unwrap().insert(client_id.clone(), vec!["profile".into()]);
            app.save_linked_app_scopes();
            // A harness may have the person share their email with the app,
            // as the consent screen leaves it (already filed, so nothing is
            // sent): for driving what an unlink does to the grant.
            if body.get("give_email_grant").and_then(|v| v.as_bool()).unwrap_or(false) {
                app.email_grants.lock().unwrap().insert(client_id, crate::commands::EmailGrant { app_name: text("app_name"), granted_at: crate::ipc_server::unix_now() as i64, synced: true });
                app.save_email_grants();
            }
            Ok(serde_json::json!({ "connected": true }))
        }
        "disconnect" => {
            let client_id = text("client_id");
            app.linked_third_party_apps.lock().unwrap().retain(|a| a.client_id.as_deref() != Some(client_id.as_str()));
            app.save_linked_apps();
            app.linked_app_scopes.lock().unwrap().remove(&client_id);
            app.save_linked_app_scopes();
            Ok(serde_json::json!({ "disconnected": true }))
        }
        // An app backup as /backup leaves it, without the app.
        "backup" => crate::backup::save_backup(
            app,
            &text("client_id"),
            "Harness App",
            Some(&text("label")),
            text("text").as_bytes(),
            Some("text/plain"),
        )
        .map(|meta| serde_json::json!({ "saved": meta.label })),
        "backup-delete" => crate::backup::delete_backup(&app.identity_root(), &text("client_id"), Some(&text("label")))
            .map(|_| serde_json::json!({ "deleted": true })),
        "backups" => {
            let keys = crate::backup::backup_keys(app);
            let held: Vec<serde_json::Value> = crate::backup_sync::held_across_devices(&app.identity_root(), &text("client_id"))
                .into_iter()
                .map(|h| {
                    let opened = keys
                        .as_ref()
                        .ok()
                        .and_then(|k| crate::backup::open_backup_file(&h.path, k).ok())
                        .map(|(bytes, _)| String::from_utf8_lossy(&bytes).chars().take(60).collect::<String>());
                    serde_json::json!({ "label": h.meta.label, "from": h.from_install, "created_at": h.meta.created_at, "opens_as": opened })
                })
                .collect();
            Ok(serde_json::json!({ "held": held }))
        }
        "standing" => Ok(serde_json::json!({ "standing": crate::device_registry::standing(&state.app_state), "tray": crate::commands::tray_state_label(app) })),
        "phrase-once" => crate::device_registry::use_recovery_phrase_once_inner(api_url, text("phrase"), app)
            .await
            .map(|done| serde_json::json!({ "done": done })),
        "confirm-begin" => crate::pairing::pair_confirm_begin_inner(api_url, state.app_handle.clone(), app.clone())
            .await
            .map(|code| serde_json::json!({ "code": code })),
        "pair-cancel" => crate::pairing::pair_cancel().await.map(|_| serde_json::json!({ "cancelled": true })),
        "phrase-door" => {
            let install_id = crate::paths::install_id(&app.data_dir).unwrap_or_default();
            match crate::device_identity::restore_device_identity_inner(api_url, text("phrase"), &install_id).await {
                Ok(account) => crate::commands::setup_vault_inner(
                    text("phrase"),
                    text("password"),
                    account.web_agent_pub_key.clone(),
                    None,
                    account.username.clone(),
                    account.display_name.clone(),
                    account.profile_picture.clone(),
                    Some("device-hosted".to_string()),
                    false,
                    false,
                    true,
                    false, // restored by phrase: the identity exists elsewhere
                    state.app_handle.clone(),
                    app,
                )
                .map(|done| {
                    crate::commands::record_identity_setup(app, true);
                    serde_json::json!({ "agent_pub_key": done.agent_pub_key, "did": done.did })
                }),
                Err(e) => Err(e),
            }
        }
        // Another install running as the identity's key: what the keeper has
        // seen, the notice shown without waiting for it, and the button.
        "same-key" => {
            if let Some(seen) = body.get("force").and_then(|v| v.as_bool()) {
                crate::own_key::force_seen_for_test(seen);
            }
            if let Some(told) = body.get("told").and_then(|v| v.as_bool()) {
                crate::own_key::force_told_for_test(&app.identity_root(), told);
            }
            let rounds: Vec<serde_json::Value> = [crate::hc::Line::V06, crate::hc::Line::V07]
                .into_iter()
                .filter_map(|line| crate::conductor::supervisor().last_round(line).map(|s| serde_json::json!({ "line": line.to_string(), "same_key_elsewhere": s.round.same_key_elsewhere, "reached": s.round.reached })))
                .collect();
            Ok(serde_json::json!({ "status": crate::own_key::same_key_now(app), "rounds": rounds }))
        }
        // The v1.5 -> v1.6 pass, held by VAULT_TEST_HOLD_V16, runs from now.
        "v16-release" => {
            crate::signing_v16::release_test_hold();
            crate::signing_v16::schedule(app.clone());
            Ok(serde_json::json!({ "released": true, "switched": crate::signing_v16::switched(&app.identity_root()) }))
        }
        // The pass to v1.7, held by VAULT_TEST_HOLD_V17 (or _V16), runs from now.
        "v17-release" => {
            crate::signing_v17::release_test_hold();
            crate::signing_v17::schedule(app.clone());
            Ok(serde_json::json!({ "released": true, "switched": crate::signing_v17::switched(&app.identity_root()) }))
        }
        // Which signing DNA this device writes on now. Reads only.
        "signing-lines" => {
            let root = app.identity_root();
            let (v16, v17) = (crate::signing_v16::switched(&root), crate::signing_v17::switched(&root));
            Ok(serde_json::json!({ "v16": v16, "v17": v17, "writes_on": if v17 { "1.7" } else if v16 { "1.6" } else { "1.5" } }))
        }
        // The list of nodes read now; `api: false` leaves Flowsta's service out.
        "node-list" => crate::node_time::read_now(app, body.get("api").and_then(|v| v.as_bool()).unwrap_or(true)).await.map(|read| serde_json::json!(read)),
        // A run lets an install it held move by itself from here on (or holds it).
        "quiet-move" => {
            crate::own_key::hold_quiet_move_for_test(body.get("hold").and_then(|v| v.as_bool()).unwrap_or(false));
            Ok(serde_json::json!({ "ok": true }))
        }
        "own-key" => crate::own_key::give_own_key_inner(&api_url, body.get("phrase").and_then(|v| v.as_str()).map(String::from), &state.app_handle, app)
            .await
            .map(|carried| serde_json::json!({ "carried": carried })),
        "stop-syncing" => {
            crate::commands::stop_syncing_while_locked(app);
            Ok(serde_json::json!({ "stopped": true }))
        }
        "status" => {
            let config = app.vault_config.lock().unwrap();
            Ok(serde_json::json!({
                "unlocked": config.is_some(),
                "agent_pub_key": config.as_ref().map(|c| c.agent_pub_key.clone()),
                "own_conductor_key": config.as_ref().map(|c| c.conductor_seed.is_some()),
                "joined_existing": config.as_ref().map(|c| c.joined_existing),
                "display_name": config.as_ref().and_then(|c| c.display_name.clone()),
                "syncing_while_locked": config.is_none() && app.kept_conductor.lock().unwrap().is_some(),
                "removed": crate::paths::removed_marker_path(&app.identity_root()).exists(),
                "install_id": crate::paths::install_id(&app.data_dir),
                // A move to a key of its own whose records are still owed,
                // and how often a run has stopped that carry partway.
                "carry_owed": crate::own_key::carry_path(&app.identity_root()).exists(),
                "carry_stopped_by_run": crate::own_key::stopped_by_run(),
                // Mail this Vault sent since it started: handed to another
                // Vault directly, and left in Flowsta's mailbox.
                "mail_direct": crate::direct_delivery::counts().0,
                "mail_mailbox": crate::direct_delivery::counts().1,
                "mail_in_parts": crate::direct_delivery::in_parts(),
                "mail_listening": crate::direct_delivery::listening(&app),
                "conductor": app.conductor_status.lock().unwrap().clone(),
                "earlier_web_key": app.linked_web_agent_key.lock().unwrap().clone(),
                "profile_picture": config.as_ref().and_then(|c| c.profile_picture.clone()),
            }))
        }
        // Every app on the 0.7 line with its key and each cell's chain as this
        // conductor holds it (seq and action hash), so two instances' chains
        // under one key can be laid side by side.
        "chains-07" => chains_07(app).await.map(|apps| serde_json::json!({ "apps": apps })),
        // The key of an earlier web account, as an unlock of a migrated identity leaves it.
        "earlier-web-key" => {
            *app.linked_web_agent_key.lock().unwrap() = Some(text("key"));
            Ok(serde_json::json!({ "set": true }))
        }
        // A line's cached kit, restored and run (the kit cache's check).
        #[cfg(debug_assertions)]
        "kit-restore" => match flowsta_hc_lines::Line::from_generation(&text("line")) {
            Some(line) => crate::kits::restore_for_test(&app.data_dir, line),
            None => Err("line: holochain-0.6 or holochain-0.7".to_string()),
        },
        // What a command does when it finds the conductor down.
        "watchdog" => Ok(serde_json::json!({
            "watchdog": crate::commands::ensure_conductor_alive(app, &state.app_handle).await.err(),
        })),
        // A profile picture record as versions before devices were named wrote it.
        "old-picture" => {
            crate::sealed::WRITE_WITHOUT_DEVICE.store(true, std::sync::atomic::Ordering::SeqCst);
            let written = crate::sealed::sealed_store_inner(
                app,
                "profile_picture".into(),
                serde_json::json!({ "profile_picture": text("picture") }),
                Vec::new(),
                crate::ipc_server::unix_now() as u64 * 1000,
            )
            .await;
            crate::sealed::WRITE_WITHOUT_DEVICE.store(false, std::sync::atomic::Ordering::SeqCst);
            written.map(|hash| serde_json::json!({ "action_hash": hash }))
        }
        "write" => crate::sealed::sealed_store_inner(
            app,
            "harness_note".into(),
            serde_json::json!({ "text": text("text") }),
            Vec::new(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0),
        )
        .await
        .map(|hash| serde_json::json!({ "action_hash": hash })),
        // Many records in one go, one write after another: an identity
        // large enough that one gossip exchange of all of it passes what a
        // 0.7.1 conductor can check at once (the bulk leg, 10-28).
        "write-many" => {
            let count = body.get("count").and_then(|v| v.as_u64()).unwrap_or(0).min(20_000);
            let prefix = text("text");
            let base = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
            let started = std::time::Instant::now();
            let mut written = 0u64;
            let mut failed: Option<String> = None;
            for i in 0..count {
                match crate::sealed::sealed_store_inner(
                    app,
                    "harness_note".into(),
                    serde_json::json!({ "text": format!("{} {}", prefix, i) }),
                    Vec::new(),
                    base + i,
                )
                .await
                {
                    Ok(_) => written += 1,
                    Err(e) => {
                        failed = Some(e);
                        break;
                    }
                }
            }
            Ok(serde_json::json!({ "written": written, "secs": started.elapsed().as_secs(), "failed": failed }))
        }
        "notes" => crate::sealed::sealed_list_inner(app).await.map(|records| {
            let notes: Vec<serde_json::Value> = records
                .iter()
                .filter(|r| r.entry_type == "harness_note")
                .map(|r| r.body.clone())
                .collect();
            serde_json::json!({ "notes": notes })
        }),
        other => Err(format!("unknown op {:?}", other)),
    };
    match result {
        Ok(value) => Ok(axum::response::IntoResponse::into_response(Json(value))),
        Err(e) => Err((
            StatusCode::BAD_REQUEST,
            Json(IpcError { error: "failed".into(), description: Some(e) }),
        )),
    }
}

#[derive(serde::Deserialize)]
struct DevLegacyBody {
    phrase: String,
    password: String,
    /// When true, keep the device-hosted shape (v2 cell installed) instead
    /// of stripping to the custodial-era shape. Lets the bridge matrix stand
    /// up an unlocked device-hosted vault headlessly.
    #[serde(default)]
    keep_device_hosted: bool,
}

/// Dev-only: create a vault in the custodial-linked ("legacy") shape from
/// a recovery phrase - hosting_model unset, no private-cell material, so
/// the conductor starts WITHOUT the v2 encrypted cell, exactly like a vault
/// from before device hosting. This is the true starting state for the
/// in-place account-upgrade walkthrough; no historical build needed.
/// Dev-only: the Overview's "add the email you registered with" step.
async fn dev_confirm_email_handler(
    State(state): State<Arc<IpcState>>,
    Json(body): Json<serde_json::Value>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(IpcError { error: "not_found".into(), description: None }),
        ));
    }
    let api_url = body.get("api_url").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let email = body.get("email").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    match crate::commands::confirm_account_email_inner(&state.app_state, &api_url, &email).await {
        Ok(verified) => Ok(axum::response::IntoResponse::into_response(Json(serde_json::json!({ "success": true, "email_verified": verified })))),
        Err(e) if e == "email_mismatch" => Err((StatusCode::FORBIDDEN, Json(IpcError { error: "email_mismatch".into(), description: None }))),
        Err(e) => Err((StatusCode::BAD_GATEWAY, Json(IpcError { error: "confirm_failed".into(), description: Some(e) }))),
    }
}

/// Dev-only: what the "Remember this site" tick does on approval - so the
/// matrix can prove a remembered origin signs in without a dialog and that
/// the memory survives lock and relaunch.
async fn dev_remember_origin_handler(
    State(state): State<Arc<IpcState>>,
    Json(body): Json<serde_json::Value>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(IpcError { error: "not_found".into(), description: None }),
        ));
    }
    let origin = body.get("origin").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    if origin.is_empty() {
        return Err((StatusCode::BAD_REQUEST, Json(IpcError { error: "origin_required".into(), description: None })));
    }
    let forget = body.get("forget").and_then(|v| v.as_bool()).unwrap_or(false);
    {
        let mut apps = state.app_state.approved_apps.lock().unwrap();
        apps.retain(|o| o != &origin);
        if !forget {
            apps.push(origin.clone());
        }
    }
    state.app_state.save_approved_sites();
    Ok(axum::response::IntoResponse::into_response(Json(serde_json::json!({ "success": true, "remembered": !forget }))))
}

#[derive(Deserialize)]
struct DevSetupIdentityBody {
    api_url: String,
    password: String,
    /// Omitted = a fresh 24-word phrase is generated (create). Given with
    /// `restore: true` = the offline-restore path from that phrase.
    #[serde(default)]
    phrase: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    restore: bool,
}

/// Dev-only: create an identity exactly as the wizard does online
/// (register the device key with Flowsta, then build the vault), or restore
/// one offline from a phrase (keys derive locally; the account layer
/// reattaches on the first unlock). Returns the phrase so a second fresh
/// instance can restore the same identity.
async fn dev_setup_identity_handler(
    State(state): State<Arc<IpcState>>,
    Json(body): Json<DevSetupIdentityBody>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(IpcError { error: "not_found".into(), description: None }),
        ));
    }
    let fail = |code: &str, e: String| (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(IpcError { error: code.into(), description: Some(e) }),
    );
    // Unlocked = refuse (one live vault). LOCKED with a vault on disk = the
    // 1.5.0 "add another identity" path: setup_vault_inner adopts a new
    // partition beside the existing one (identities.rs).
    if state.app_state.vault_config.lock().unwrap().is_some() {
        return Err((
            StatusCode::CONFLICT,
            Json(IpcError { error: "already_set_up".into(), description: Some("this instance is unlocked; lock it to add another identity".into()) }),
        ));
    }
    let app_state = state.app_state.clone();
    let phrase = match body.phrase.clone() {
        Some(p) => p,
        None => crate::device_identity::generate_new_mnemonic().map_err(|e| fail("mnemonic_failed", e))?,
    };
    crate::commands::validate_vault_password(&body.password).map_err(|e| fail("weak_password", e))?;

    let result = if body.restore {
        // The wizard's offline restore: no web fields, marked for reconcile.
        crate::commands::setup_vault_inner(
            phrase.clone(), body.password.clone(), None, None, None, None, None,
            Some("device-hosted".to_string()), true, false, true, false,
            state.app_handle.clone(), &app_state,
        )
        .map_err(|e| fail("setup_failed", e))?
    } else {
        let email = body.email.clone();
        let reg = crate::device_identity::register_device_identity(
            body.api_url.clone(), phrase.clone(), email.clone(), body.display_name.clone(),
        )
        .await
        .map_err(|e| fail("register_failed", e))?;
        let email = email.map(|e| crate::commands::normalize_email(&e)).transpose().map_err(|e| fail("bad_email", e))?;
        crate::commands::setup_vault_inner(
            phrase.clone(), body.password.clone(), None, email, None,
            body.display_name.clone(), reg.profile_picture.clone(),
            Some("device-hosted".to_string()), false, false, false, true,
            state.app_handle.clone(), &app_state,
        )
        .map_err(|e| fail("setup_failed", e))?
    };
    crate::commands::record_identity_setup(&app_state, body.restore);
    log::warn!("DEV: identity {} headlessly ({})", if body.restore { "restored" } else { "created" }, result.agent_pub_key);
    Ok(axum::response::IntoResponse::into_response(Json(serde_json::json!({
        "agent_pub_key": result.agent_pub_key,
        "did": result.did,
        "phrase": phrase,
        "restored": body.restore,
    }))))
}

/// Dev-only: the identities on this device as the unlock picker sees them.
async fn dev_identities_handler(
    State(state): State<Arc<IpcState>>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((StatusCode::NOT_FOUND, Json(IpcError { error: "not_found".into(), description: None })));
    }
    let device_root = state.app_state.data_dir.clone();
    let current = state.app_state.identity_root();
    let list = crate::identities::list_on_disk(&device_root, &current);
    let epoch = crate::paths::read_identity_epoch(&device_root);
    Ok(axum::response::IntoResponse::into_response(Json(serde_json::json!({
        "identities": list,
        "identity_epoch": epoch,
        "active_identity": crate::paths::read_active_identity(&device_root),
    }))))
}

/// Dev-only: the picker's choice. Refused while unlocked (as in the UI).
async fn dev_select_identity_handler(
    State(state): State<Arc<IpcState>>,
    Json(body): Json<serde_json::Value>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((StatusCode::NOT_FOUND, Json(IpcError { error: "not_found".into(), description: None })));
    }
    let key = body.get("key").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    match crate::identities::select_identity_inner(&state.app_state, &key) {
        Ok(entry) => Ok(axum::response::IntoResponse::into_response(Json(serde_json::json!({ "success": true, "selected": entry })))),
        Err(e) => Err((StatusCode::CONFLICT, Json(IpcError { error: "select_refused".into(), description: Some(e) }))),
    }
}

/// Dev-only: a `flowsta://claim/v1?nonce=` URL as the OS would hand it to
/// the running instance (the deep-link path minus the window raise).
async fn dev_claim_handler(
    State(state): State<Arc<IpcState>>,
    Json(body): Json<serde_json::Value>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((StatusCode::NOT_FOUND, Json(IpcError { error: "not_found".into(), description: None })));
    }
    let url = body.get("url").and_then(|v| v.as_str()).unwrap_or_default();
    match crate::relay_login::parse_claim_nonce(url) {
        Some(nonce) => {
            crate::relay_login::record_claim(&state.app_state, nonce.clone());
            Ok(axum::response::IntoResponse::into_response(Json(serde_json::json!({ "success": true, "nonce": nonce }))))
        }
        None => Err((StatusCode::BAD_REQUEST, Json(IpcError { error: "not_a_claim".into(), description: Some("not a flowsta://claim/v1?nonce=<8-64 hex> URL".into()) }))),
    }
}

fn dev_answer<T: serde::Serialize>(result: Result<T, String>) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    match result {
        Ok(value) => Ok(axum::response::IntoResponse::into_response(Json(serde_json::json!({ "success": true, "data": value })))),
        Err(why) => Err((StatusCode::BAD_GATEWAY, Json(IpcError { error: "failed".into(), description: Some(why) }))),
    }
}

fn dev_only() -> Result<(), (StatusCode, Json<IpcError>)> {
    if auto_approve_enabled() { Ok(()) } else { Err((StatusCode::NOT_FOUND, Json(IpcError { error: "not_found".into(), description: None }))) }
}

/// Dev-only: the Overview's "choose a username".
async fn dev_username_handler(State(state): State<Arc<IpcState>>, Json(body): Json<serde_json::Value>) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    dev_only()?;
    let text = |key: &str| body.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    dev_answer(crate::commands::claim_web_username_inner(&state.app_state, text("api_url"), text("username")).await)
}

/// Dev-only: what the Settings card "People can find you by your username" shows.
async fn dev_findable_handler(State(state): State<Arc<IpcState>>) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    dev_only()?;
    dev_answer(crate::names::name_findable_inner(&state.app_state).await)
}

/// Dev-only: that card's switch.
async fn dev_set_findable_handler(State(state): State<Arc<IpcState>>, Json(body): Json<serde_json::Value>) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    dev_only()?;
    let on = body.get("on").and_then(|v| v.as_bool()).unwrap_or(true);
    dev_answer(crate::names::name_set_findable_inner(on, &state.app_state).await)
}

/// Dev-only: the lookup a new agreement makes of the other person.
async fn dev_find_person_handler(State(state): State<Arc<IpcState>>, Json(body): Json<serde_json::Value>) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    dev_only()?;
    let who = body.get("who").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    // What the identity network alone answers, beside what the person is shown.
    let network = match flowsta_names::normalize(&who) {
        Some(name) => match crate::names::on_network(&state.app_state, &name).await {
            crate::names::OnNetwork::Holder(identity) => serde_json::json!({ "answer": "holder", "did": crate::names::did_of(&identity) }),
            crate::names::OnNetwork::Nobody => serde_json::json!({ "answer": "nobody" }),
            crate::names::OnNetwork::NotKnown => serde_json::json!({ "answer": "not_known" }),
        },
        None => serde_json::json!({ "answer": "not_a_username" }),
    };
    dev_answer(crate::delivery::find_person_inner(who, &state.app_state).await.map(|person| serde_json::json!({ "person": person, "network": network })))
}

/// Dev-only: what the Agreements pages do, one action a call, through the
/// same commands the pages call. `{"do": "new" | "final" | "act" | "suggest" | "list" |
/// "open" | "round" | "link" | "file" | "bring_in" | "block" | "blocked" |
/// "unblock" | "seal" | "proof" | "quota", ...}`.
async fn dev_agreement_handler(State(state): State<Arc<IpcState>>, Json(body): Json<serde_json::Value>) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    use crate::{agreements, delivery};
    use serde_json::json;
    use tauri::Manager;
    dev_only()?;
    crate::commands::person_acted();
    let text = |key: &str| body.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let maybe = |key: &str| body.get(key).and_then(|v| v.as_str()).map(str::to_string);
    let app = state.app_state.clone();
    let held = || state.app_handle.state::<Arc<crate::commands::AppState>>();
    let out = |value: Result<serde_json::Value, String>| dev_answer(value);
    let to = |value: &dyn erased::Out| value.out();
    match text("do").as_str() {
        "new" => out(agreements::agreement_new(text("template"), text("title"), text("other"), text("text"), held()).await.map(|key| json!({ "key": key }))),
        "final" => out(agreements::agreement_make_final(text("key"), body.get("sign").and_then(|v| v.as_bool()).unwrap_or(true), None, held()).await.map(|done| match done {
            Ok(key) => json!({ "key": key }),
            Err(problems) => json!({ "problems": problems }),
        })),
        "act" => out(agreements::agreement_act(text("key"), text("act"), maybe("stated_name"), maybe("note"), held()).await.map(|row| to(&row))),
        // The builder's Next: a draft as the page writes it.
        "save" => out(agreements::agreement_save_draft(maybe("key"), body.get("document").cloned().unwrap_or_default(), held()).await.map(|key| json!({ "key": key }))),
        "comment" => out(agreements::agreement_comment(text("key"), body.get("on").and_then(|v| v.as_u64()).unwrap_or(0) as u32, text("text"), held()).await.map(|row| to(&row))),
        "ask_name" => out(agreements::agreement_ask_name(text("key"), text("whom"), text("name"), held()).await.map(|row| to(&row))),
        "news" => out(agreements::agreements_news_count(held()).await.map(|count| json!({ "count": count }))),
        // Opened by a person looking at it: what is new on it is taken as seen.
        "seen" => out(agreements::open_detail(text("key"), held(), Some(state.app_handle.clone())).await.map(|detail| to(&detail))),
        "attach" => out(agreements::agreement_attach(text("key"), text("path"), held()).await.map(|attached| to(&attached))),
        "check_attachment" => out(agreements::agreement_check_attachment(text("key"), text("name"), text("path"), held()).await.map(|check| to(&check))),
        "promise-done" => out(crate::promises::agreement_promise_done(text("key"), text("promise"), maybe("file"), held()).await.map(|list| to(&list))),
        "promise-answer" => out(crate::promises::agreement_promise_answer(text("key"), text("promise"), maybe("problem"), held()).await.map(|list| to(&list))),
        "promise-check-file" => out(crate::promises::agreement_promise_check_file(text("key"), text("promise"), text("path"), held()).await.map(|check| to(&check))),
        "suggest" => out(agreements::agreement_suggest_change(text("key"), held()).await.map(|key| json!({ "key": key }))),
        "list" => out(agreements::agreements_list(held()).await.map(|rows| to(&rows))),
        "open" => {
            let detail = match agreements::open_detail(text("key"), held(), None).await {
                Ok(detail) => detail,
                Err(why) => return out(Err(why)),
            };
            let kept = agreements::find(&app, &text("key")).await.ok().flatten().map(|(kept, _, _)| json!({ "sent": kept.sent, "request": kept.request, "counted": kept.counted.len(), "count_reported": kept.count_reported, "records": kept.signed.len(), "signed": kept.signed, "cover": kept.document.get("cover") }));
            out(Ok(json!({ "detail": to(&detail), "kept": kept })))
        }
        // What the Vault does every minute: collect and send, count, seal.
        "round" => {
            Box::pin(delivery::round(&app, &state.app_handle)).await;
            let counted = crate::allowance::round(&app).await;
            out(Ok(json!({ "counted": counted.as_ref().ok(), "count_error": counted.err() })))
        }
        "link" => out(delivery::agreement_link(text("key"), held()).await.map(|url| json!({ "url": url }))),
        "file" => out(match agreements::find(&app, &text("key")).await {
            Ok(Some((kept, _, _))) => Ok(json!({ "text": agreements::file_text(&kept), "name": delivery::file_name(kept.document.get("title").and_then(|v| v.as_str()).unwrap_or("")) })),
            Ok(None) => Err("This agreement is no longer here.".into()),
            Err(why) => Err(why),
        }),
        "bring_in" => out(agreements::agreement_bring_in(text("text"), held()).await.map(|brought| to(&brought))),
        "block" => out(delivery::agreement_block_sender(text("key"), held()).await.map(|_| json!({}))),
        "signatures" => out(agreements::agreement_signatures(held()).await.map(|list| to(&list))),
        // A draft of the team library's group agreement: this identity and one other.
        "group" => {
            let me = agreements::me(&app).unwrap_or_default();
            let mut document = flowsta_teams::group_agreement(&text("title"), &[me, text("other")], "", "", &[]);
            if let Some(map) = document.as_object_mut() {
                for member in ["made_by", "made_at", "open_until"] {
                    map.remove(member);
                }
            }
            out(agreements::agreement_save_draft(None, document, held()).await.map(|key| json!({ "key": key })))
        }
        "teams" => out(crate::team_home::teams_out(&app).await.map(|list| to(&list))),
        "team-change" => out(crate::team_home::propose(&app, &text("team"), body.get("change").cloned().unwrap_or(serde_json::Value::Null), body.get("note").and_then(serde_json::Value::as_str).map(str::to_string)).await.map(|(proposal, placed)| json!({ "proposal": proposal, "placed": placed }))),
        "team-change-open" => out(crate::team_home::change_open(&app, &text("team")).await.map(|answers| to(&answers))),
        "team-change-preview" | "team-change-agreement" => {
            let keep: Vec<String> = body.get("keep").and_then(|v| v.as_array()).map(|list| list.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
            match serde_json::from_value::<crate::team_home::Setup>(body.get("setup").cloned().unwrap_or(serde_json::Value::Null)) {
                Ok(setup) if text("do") == "team-change-preview" => out(crate::team_home::change_preview(&app, &text("team"), &setup, &keep).await.map(|changed| to(&changed))),
                Ok(setup) => out(crate::team_home::change_agreement(&app, &text("team"), &setup, &keep).await.map(|placed| json!({ "placed": placed }))),
                Err(why) => out(Err::<serde_json::Value, String>(why.to_string())),
            }
        }
        "team-templates" => out(Ok::<serde_json::Value, String>(to(&crate::team_rules::templates_out(&crate::agreements::me(&app).unwrap_or_default())))),
        "team-rules" => out(crate::team_home::rules_of(&app, &text("team")).await.map(|rules| to(&rules))),
        "team-rule-preview" | "team-rule-change" => match serde_json::from_value::<Vec<crate::team_rules::RuleEdit>>(body.get("edits").cloned().unwrap_or(serde_json::Value::Null)) {
            Ok(edits) if text("do") == "team-rule-preview" => out(crate::team_home::rule_preview(&app, &text("team"), &text("version"), &edits).await.map(|changed| to(&changed))),
            Ok(edits) => out(crate::team_home::rule_change(&app, &text("team"), &text("version"), &edits).await.map(|placed| json!({ "placed": placed }))),
            Err(why) => out(Err::<serde_json::Value, String>(why.to_string())),
        },
        "team-new" => {
            let people: Vec<String> = body.get("people").and_then(|v| v.as_array()).map(|list| list.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
            match body.get("setup").filter(|v| !v.is_null()).map(|v| serde_json::from_value::<crate::team_home::Setup>(v.clone())).transpose() {
                Ok(setup) => out(crate::team_home::start(&app, &text("title"), &people, setup, body.get("template").and_then(|t| t.as_str())).await.map(|key| json!({ "key": key }))),
                Err(why) => out(Err::<serde_json::Value, String>(why.to_string())),
            }
        }
        // A team as a page of blocks: started, read, looked over and changed.
        "team-page" => out(crate::team_home::page_of(&app, &text("team")).await.map(|page| to(&page))),
        "team-page-new" | "team-page-preview" | "team-page-change" => match serde_json::from_value::<Vec<crate::team_page::Block>>(body.get("blocks").cloned().unwrap_or(serde_json::Value::Null)) {
            Ok(blocks) => {
                let (team, version, title, is_a) = (text("team"), text("version"), text("title"), maybe("is_a"));
                match text("do").as_str() {
                    "team-page-new" => out(crate::team_home::start_page(&app, &title, is_a.as_deref(), &blocks).await.map(|key| json!({ "key": key }))),
                    "team-page-preview" => out(crate::team_home::page_preview(&app, &team, &version, &title, is_a.as_deref(), &blocks).await.map(|shows| to(&shows))),
                    _ => out(crate::team_home::page_change(&app, &team, &version, &text("seen"), &title, is_a.as_deref(), &blocks).await.map(|placed| json!({ "placed": placed }))),
                }
            }
            Err(why) => out(Err::<serde_json::Value, String>(why.to_string())),
        },
        "team-rule-keep" => out(crate::team_home::rule_keep(&app, &text("team"), &text("rule"), &text("says")).await.map(|placed| json!({ "placed": placed }))),
        "team-look-ask" => out(crate::team_home::look_ask(&app, &text("team")).await.map(|(proposal, placed)| json!({ "proposal": proposal, "placed": placed }))),
        "team-looked" => out(crate::team_home::looked(&app, &text("team")).await.map(|(proposal, placed)| json!({ "proposal": proposal, "placed": placed }))),
        // Joining by a team's link.
        "team-link-make" => out(crate::team_join::make(&app, &text("team")).await.map(|link| to(&link))),
        "team-link-end" => out(crate::team_join::end(&app, &text("team")).await.map(|_| json!({}))),
        "team-joining" => out(crate::team_join::joining(&app, &text("team")).await.map(|joining| to(&joining))),
        "team-join-look" => out(crate::team_join::look(&app, &text("code")).await.map(|look| to(&look))),
        "team-join-now" => out(crate::team_join::join_now(&app, &text("code")).await.map(|left| json!({ "left": left }))),
        "team-join-ask" => out(crate::team_join::ask(&app, &text("code")).await.map(|left| json!({ "left": left }))),
        "team-join-let-in" => out(crate::team_join::let_in(&app, &text("team"), &text("asker")).await.map(|(proposal, placed)| json!({ "proposal": proposal, "placed": placed }))),
        "team-join-decline" => out(crate::team_join::decline(&app, &text("team"), &text("asker")).await.map(|_| json!({}))),
        "team-joins-asked" => out(crate::team_join::asked_list(&app).await.map(|list| to(&list))),
        "team-join-asked-dismiss" => out(crate::team_join::asked_dismiss(&app, &text("team")).await.map(|_| json!({}))),
        "team-ask-pause" => out(crate::pause_asks::send(&app, &text("team"), &text("what"), body.get("why").and_then(serde_json::Value::as_str).map(str::to_string)).await.map(|left| json!({ "left": left }))),
        "team-ask-dismiss" => out(crate::pause_asks::dismiss(&app, &text("team"), &text("what"), &text("by")).await.map(|_| json!({}))),
        "team-stage" => out(crate::team_home::stage_happened(&app, &text("team"), &text("event"), maybe("version").as_deref()).await.map(|(proposal, placed)| json!({ "proposal": proposal, "placed": placed }))),
        "team-invites" => out(crate::team_home::invites_out(&app).await.map(|list| to(&list))),
        "team-accept" => out(crate::team_home::accept(&app, &text("proposal")).await.map(|_| json!({}))),
        "team-decline" => out(crate::team_home::decline(&app, &text("proposal")).await.map(|_| json!({}))),
        "email-invite" => out(crate::email_invites::invite_to_team(&app, &text("team"), &text("email"), body.get("roles").and_then(|roles| serde_json::from_value(roles.clone()).ok()).unwrap_or_default(), body.get("until").and_then(serde_json::Value::as_u64), body.get("note").and_then(serde_json::Value::as_str).map(str::to_string), body.get("without_waiting").and_then(serde_json::Value::as_bool).unwrap_or(false)).await.map(|code| json!({ "code": code }))),
        "email-invite-agreement" => out(crate::email_invites::invite_to_agreement(&app, &text("key"), &text("role"), &text("email"), body.get("note").and_then(serde_json::Value::as_str).map(str::to_string)).await.map(|code| json!({ "code": code }))),
        // What a locked Vault does each minute for invites sent by email.
        "email-locked-round" => out(Ok(json!({ "sent": crate::email_invites::locked_round().await }))),
        "email-note" => out(crate::email_invites::note_for_agreement(&app, &text("key"), &text("email")).await.map(|_| json!({}))),
        #[cfg(debug_assertions)]
        "email-locked-forget" => {
            crate::email_invites::forget_held_for_lock();
            out(Ok(json!({ "forgot": true })))
        }
        "email-send" => out(crate::email_invites::send_noted(&app, &text("key"), None, body.get("without_waiting").and_then(serde_json::Value::as_bool).unwrap_or(false)).await.map(|sent| json!({ "sent": sent }))),
        "email-take-back" => out(crate::email_invites::take_back(&app, &text("key")).await.map(|taken| json!({ "taken": taken }))),
        "team-email-back" => out(crate::email_invites::take_back_from_team(&app, &text("team"), &text("code")).await.map(|_| json!({}))),
        "email-invites-waiting" => out(crate::email_invites::waiting_out(&app).await.map(|waiting| to(&waiting))),
        "email-invites" => out(crate::email_invites::sent_out(&app).await.map(|list| to(&list))),
        "email-invite-open" => out(crate::email_invites::open(&app, &text("link")).await.map(|opened| to(&opened))),
        "team-app-preview" | "team-app-add" => match serde_json::from_value::<crate::team_home::AppSetup>(body.get("app").cloned().unwrap_or(serde_json::Value::Null)) {
            Ok(one) if text("do") == "team-app-preview" => out(crate::team_home::app_preview(&app, &text("team"), one).await.map(|changed| to(&changed))),
            Ok(one) => out(crate::team_home::app_add(&app, &text("team"), one, None).await.map(|placed| json!({ "placed": placed }))),
            Err(why) => out(Err::<serde_json::Value, String>(why.to_string())),
        },
        "team-add-keeper" => out(crate::team_keeper::add(&app, &text("team"), &text("who")).await.map(|_| json!({}))),
        "team-home-count" => out(crate::team_home::home_count(&app, &text("team")).await.map(|count| json!({ "records": count }))),
        "team-keeper-again" => out(crate::team_keeper::send_again(&app, &text("team"), &text("who")).await.map(|_| json!({}))),
        "team-kept" => out(crate::team_keeper::kept_out(&app).await.map(|kept| to(&kept))),
        "team-keep-answer" => out(crate::team_keeper::answer(&app, &text("team"), &text("by"), body.get("yes").and_then(serde_json::Value::as_bool).unwrap_or(false)).await.map(|_| json!({}))),
        "team-secret-name" => out(crate::team_home::secret_name(&app, &text("team"), &text("name"), &text("who"), None).await.map(|placed| json!({ "placed": placed }))),
        "team-secret-set" => out(crate::team_home::secret_set(&app, &text("team"), &text("name"), body.get("value").and_then(serde_json::Value::as_str).map(str::as_bytes)).await.map(|_| json!({}))),
        "team-secrets" => out(crate::team_home::secrets_out(&app, &text("team")).await.map(|secrets| to(&secrets))),
        "team-secret-standing" => out(Ok(json!(crate::team_secrets::standing_of(&crate::agreements::me(&app).unwrap_or_default(), &text("team"))))),
        "team-secret-standing-stop" => {
            crate::team_secrets::standing_stop(&text("id"));
            out(Ok(json!({})))
        }
        "team-secret-uses" => out(crate::team_home::secret_uses(&app, &text("team")).await.map(|uses| json!(uses))),
        "team-apps" => out(crate::team_home::apps_offered(&app, &text("team")).await.map(|offered| to(&offered))),
        "team-clear" => out(crate::team_home::clear_change(&app, &text("team"), &text("proposal")).await.map(|_| json!({}))),
        "team-change-back" => out(crate::team_home::take_back(&app, &text("team"), &text("proposal")).await.map(|_| json!({}))),
        "team-change-signal" => out(crate::team_home::say_signal(&app, &text("team"), &text("proposal"), &text("says"), body.get("words").and_then(serde_json::Value::as_str).map(str::to_string)).await.map(|_| json!({}))),
        "team-change-object" => out(crate::team_home::say_at_once(&app, &text("team"), json!({ "act": if body.get("object").and_then(serde_json::Value::as_bool).unwrap_or(true) { "object" } else { "withdraw" }, "proposal": text("proposal") })).await.map(|_| json!({}))),
        "team-sign" => out(crate::team_home::sign_change(&app, &text("team"), &text("proposal")).await.map(|placed| json!({ "placed": placed }))),
        "blocked" => out(delivery::blocked_identities(held()).await.map(|list| to(&list))),
        "unblock" => out(delivery::unblock_identity(text("did"), held()).await.map(|_| json!({}))),
        "seal" => out(agreements::agreement_seal_now(text("key"), held()).await.map(|seal| to(&seal))),
        "days-set" => out(crate::agreement_days::set_agreement_days_inner(&app, delivery::api_url(), body.get("on").and_then(serde_json::Value::as_bool).unwrap_or(false)).await.map(|shown| to(&shown))),
        #[cfg(debug_assertions)]
        "days-follow" => out(crate::agreement_days::follow_now(&app, delivery::api_url()).await.map(|_| json!({}))),
        "proof" => {
            let path = std::env::temp_dir().join(format!("flowsta-dev-proof-{}-{}.json", std::process::id(), agreements::now_ms()));
            let saved = delivery::agreement_save_proof(text("key"), path.to_string_lossy().into_owned(), held()).await;
            let read = saved.and_then(|_| std::fs::read_to_string(&path).map_err(|e| e.to_string()));
            let _ = std::fs::remove_file(&path);
            out(read.map(|text| json!({ "text": text })))
        }
        "quota" => out(Ok(json!(crate::commands::current_sign_quota(&app, delivery::api_url(), None).await.map(|(cache, _)| json!({ "tier": cache.tier, "used": cache.used, "limit": cache.limit }))))),
        _ => out(Err("not something this route does".into())),
    }
}

/// Anything the pages are handed, as JSON.
mod erased {
    pub trait Out {
        fn out(&self) -> serde_json::Value;
    }
    impl<T: serde::Serialize> Out for T {
        fn out(&self) -> serde_json::Value {
            serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
        }
    }
}

/// Dev-only: Reset Vault (wipe this device's identity data), as the unlock
/// screen's reset does.
async fn dev_reset_handler(
    State(state): State<Arc<IpcState>>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((StatusCode::NOT_FOUND, Json(IpcError { error: "not_found".into(), description: None })));
    }
    let app_state = state.app_state.clone();
    let result = tokio::task::spawn_blocking(move || crate::commands::remove_identity_inner(&app_state))
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(IpcError { error: "internal_error".into(), description: Some(e.to_string()) })))?;
    match result {
        Ok(remaining) => {
            log::warn!("DEV: identity removed via /dev/reset ({} remaining)", remaining);
            Ok(axum::response::IntoResponse::into_response(Json(serde_json::json!({ "success": true, "remaining": remaining }))))
        }
        Err(e) => Err((StatusCode::INTERNAL_SERVER_ERROR, Json(IpcError { error: "reset_failed".into(), description: Some(e) }))),
    }
}

/// Dev-only: erase every identity on this device (Settings "Erase everything").
async fn dev_erase_device_handler(
    State(state): State<Arc<IpcState>>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((StatusCode::NOT_FOUND, Json(IpcError { error: "not_found".into(), description: None })));
    }
    let app_state = state.app_state.clone();
    let result = tokio::task::spawn_blocking(move || crate::commands::erase_device_inner(&app_state))
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(IpcError { error: "internal_error".into(), description: Some(e.to_string()) })))?;
    match result {
        Ok(()) => {
            log::warn!("DEV: device erased via /dev/erase-device");
            Ok(axum::response::IntoResponse::into_response(Json(serde_json::json!({ "success": true }))))
        }
        Err(e) => Err((StatusCode::INTERNAL_SERVER_ERROR, Json(IpcError { error: "erase_failed".into(), description: Some(e) }))),
    }
}

async fn dev_setup_legacy_handler(
    State(state): State<Arc<IpcState>>,
    Json(body): Json<DevLegacyBody>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(IpcError { error: "not_found".into(), description: None }),
        ));
    }
    let app_state = state.app_state.clone();
    // setup_vault_inner builds a device-hosted vault; immediately strip it
    // back to the custodial-era shape (unset hosting model, no cell keys)
    // and re-save under the same password, then restart so the conductor
    // comes up WITHOUT the v2 cell.
    crate::commands::setup_vault_inner(
        body.phrase.clone(),
        body.password.clone(),
        None,
        None,
        None,
        None,
        None,
        Some("device-hosted".to_string()),
        false,
        false,
        false,
        false, // the custodial-era test shape keeps its 0.6 line
        state.app_handle.clone(),
        &app_state,
    )
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(IpcError { error: "setup_failed".into(), description: Some(e) }),
        )
    })?;
    if !body.keep_device_hosted {
        let vault_path = app_state.vault_path.lock().unwrap().clone();
        let mut config = app_state.vault_config.lock().unwrap();
        if let Some(cfg) = config.as_mut() {
            cfg.hosting_model = None;
            cfg.data_key = None;
            cfg.private_network_seed = None;
            let mut encrypted = crate::vault::encrypt_vault(cfg, &body.password).map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(IpcError { error: "save_failed".into(), description: Some(e.to_string()) }),
                )
            })?;
            encrypted.display_email = cfg.name_at_the_door();
            crate::vault::save_vault(&vault_path, &encrypted).map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(IpcError { error: "save_failed".into(), description: Some(e.to_string()) }),
                )
            })?;
        }
    }
    log::warn!(
        "DEV: manufactured a {} vault via /dev/setup-legacy-vault",
        if body.keep_device_hosted { "device-hosted" } else { "custodial-era" }
    );
    Ok(axum::response::IntoResponse::into_response(Json(
        serde_json::json!({ "success": true }),
    )))
}

/// Dev-only: run the phrase-first account upgrade end to end against the
/// currently-unlocked legacy vault - the same path the Overview card's
/// phrase door drives, but callable headlessly for the regression harness.
async fn dev_run_upgrade_handler(
    State(state): State<Arc<IpcState>>,
    Json(body): Json<serde_json::Value>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(IpcError { error: "not_found".into(), description: None }),
        ));
    }
    let phrase = body
        .get("phrase")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let api_url = option_env!("FLOWSTA_API_URL")
        .unwrap_or("https://auth-api.flowsta.com")
        .to_string();
    let login = crate::migration::phrase_migration_login(api_url.clone(), phrase.clone())
        .await
        .map_err(|e| {
            (
                StatusCode::BAD_REQUEST,
                Json(IpcError { error: "phrase_login_failed".into(), description: Some(e) }),
            )
        })?;
    let summary = crate::migration::migrate_custodial_account_inner(
        api_url,
        login.token,
        login.password,
        phrase,
        None, // existing vault → uses the cached unlock passphrase
        state.app_handle.clone(),
        state.app_state.clone(),
    )
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(IpcError { error: "upgrade_failed".into(), description: Some(e) }),
        )
    })?;
    Ok(axum::response::IntoResponse::into_response(Json(serde_json::json!({
        "records_migrated": summary.records_migrated,
        "cells_disabled": summary.cells_disabled,
        "did": summary.did,
        "agent_pub_key": summary.agent_pub_key,
    }))))
}

async fn dev_lock_handler(
    State(state): State<Arc<IpcState>>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(IpcError {
                error: "not_found".into(),
                description: None,
            }),
        ));
    }
    // Stash the unlock passphrase before lock_vault_inner zeroes it.
    let pass = {
        let mut guard = state.app_state.unlock_passphrase.lock().unwrap();
        guard.as_mut().map(|locked| locked.lock().to_vec())
    };
    if let Some(p) = pass {
        *state.app_state.dev_relock_passphrase.lock().unwrap() =
            Some(lair_keystore_api::dependencies::sodoken::LockedArray::from(p));
    }
    crate::commands::lock_vault_inner(&state.app_state).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(IpcError {
                error: "lock_failed".into(),
                description: Some(e),
            }),
        )
    })?;
    log::warn!("DEV: vault locked via /dev/lock");
    let _ = state.app_handle.emit("dev-vault-locked", serde_json::json!({}));
    Ok(axum::response::IntoResponse::into_response(Json(
        serde_json::json!({ "success": true }),
    )))
}

#[derive(Deserialize)]
struct DevStopForUpdateBody {
    /// As an update's install stops the lines (the Vault closing for
    /// good); `false` ends only the starts under way, as before that.
    #[serde(default = "default_true")]
    closing: bool,
}

fn default_true() -> bool {
    true
}

/// The lines stopped as an update's install stops them, without the
/// install or the restart, for the matrix (`scripts/matrix-update-stop.sh`).
async fn dev_stop_for_update_handler(
    Json(body): Json<DevStopForUpdateBody>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(IpcError {
                error: "not_found".into(),
                description: None,
            }),
        ));
    }
    let closing = body.closing;
    let stopped = tokio::task::spawn_blocking(move || {
        if closing {
            crate::conductor::begin_closing();
        } else {
            crate::conductor::end_starts();
        }
        crate::conductor::stop_all_lines()
    })
    .await
    .unwrap_or(false);
    log::warn!("DEV: lines stopped as an update's install does ({})", if closing { "closing" } else { "starts under way ended only" });
    Ok(axum::response::IntoResponse::into_response(Json(
        serde_json::json!({ "success": true, "stopped": stopped, "closing": closing }),
    )))
}

async fn dev_unlock_handler(
    State(state): State<Arc<IpcState>>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(IpcError {
                error: "not_found".into(),
                description: None,
            }),
        ));
    }
    // Already unlocked → no-op. Re-running unlock on a live vault would
    // respawn the conductor stack under everything mid-flight.
    if state.app_state.vault_config.lock().unwrap().is_some() {
        return Ok(axum::response::IntoResponse::into_response(Json(
            serde_json::json!({ "success": true, "already_unlocked": true }),
        )));
    }
    let pass = {
        let mut guard = state.app_state.dev_relock_passphrase.lock().unwrap();
        guard.as_mut().map(|locked| locked.lock().to_vec())
    };
    let Some(pass_bytes) = pass else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(IpcError {
                error: "no_stashed_passphrase".into(),
                description: Some("Lock via /dev/lock first (in this session).".into()),
            }),
        ));
    };
    let password = String::from_utf8(pass_bytes).map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(IpcError {
                error: "internal_error".into(),
                description: Some("Stashed passphrase is not valid UTF-8.".into()),
            }),
        )
    })?;
    let app_handle = state.app_handle.clone();
    let app_state = state.app_state.clone();
    // The vault KDF is deliberately slow - keep it off the async runtime.
    let result = tokio::task::spawn_blocking(move || {
        crate::commands::unlock_vault_inner(password, app_handle, &app_state)
    })
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(IpcError {
                error: "internal_error".into(),
                description: Some(format!("Unlock task failed: {}", e)),
            }),
        )
    })?
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(IpcError {
                error: "unlock_failed".into(),
                description: Some(e),
            }),
        )
    })?;
    log::warn!("DEV: vault unlocked via /dev/unlock");
    let _ = state.app_handle.emit("dev-vault-unlocked", serde_json::json!({}));
    Ok(axum::response::IntoResponse::into_response(Json(
        serde_json::json!({ "success": true, "agent_pub_key": result.agent_pub_key }),
    )))
}

/// Dev-only: unlock with a LITERAL password (not the stash) - the harness
/// uses this after a full process restart to prove which password the
/// vault file is actually encrypted with (the upgrade-lockout regression
/// test). Success/failure is the whole point, so a bad password returns
/// a clean 403 rather than a 500.
async fn dev_unlock_pw_handler(
    State(state): State<Arc<IpcState>>,
    Json(body): Json<serde_json::Value>,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    if !auto_approve_enabled() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(IpcError { error: "not_found".into(), description: None }),
        ));
    }
    if state.app_state.vault_config.lock().unwrap().is_some() {
        return Ok(axum::response::IntoResponse::into_response(Json(
            serde_json::json!({ "success": true, "already_unlocked": true }),
        )));
    }
    let password = body
        .get("password")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let app_handle = state.app_handle.clone();
    let app_state = state.app_state.clone();
    let result = tokio::task::spawn_blocking(move || {
        crate::commands::unlock_vault_inner(password, app_handle, &app_state)
    })
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(IpcError { error: "internal_error".into(), description: Some(e.to_string()) }),
        )
    })?;
    match result {
        Ok(r) => Ok(axum::response::IntoResponse::into_response(Json(
            serde_json::json!({ "success": true, "agent_pub_key": r.agent_pub_key }),
        ))),
        Err(e) => Err((
            StatusCode::FORBIDDEN,
            Json(IpcError { error: "wrong_password".into(), description: Some(e) }),
        )),
    }
}

// ── GET /connections - the registry, read-only, for Flowsta pages ─────────
//
// The Vault is the consent authority; the web dashboard is a WINDOW onto
// it (authority follows custody, visibility follows the user). Serves the
// identity-linked apps (with scopes) and trusted origins. Flowsta pages
// only; a locked vault refuses without popping the unlock screen.

async fn connections_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "connections");

    if !is_flowsta_origin(origin.as_deref()) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "tier_forbidden".into(),
                description: Some("Connection reads are available to Flowsta pages only.".into()),
            }),
        ));
    }
    if state.app_state.vault_config.lock().unwrap().is_none() {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "vault_locked".into(),
                description: Some("Vault is locked.".into()),
            }),
        ));
    }

    let apps: Vec<serde_json::Value> = {
        let linked = state.app_state.linked_third_party_apps.lock().unwrap();
        let scopes = state.app_state.linked_app_scopes.lock().unwrap();
        linked
            .iter()
            .filter(|a| a.program.is_none())
            .map(|a| {
                let app_scopes = a
                    .client_id
                    .as_ref()
                    .and_then(|cid| scopes.get(cid).cloned())
                    .unwrap_or_default();
                serde_json::json!({
                    "app_name": a.app_name,
                    "app_agent_pub_key": a.app_agent_pub_key,
                    "linked_at": a.linked_at,
                    "client_id": a.client_id,
                    "scopes": app_scopes,
                })
            })
            .collect()
    };
    // `trusted` on the raw map is a display field computed at query time -
    // the live source of truth is the approved_apps list.
    let trusted_origins: Vec<serde_json::Value> = {
        // Lock order matches get_connected_sites / revoke_site on the UI
        // thread (sites, then approved) - the reverse order deadlocked the
        // whole IPC server against an open Connections page.
        let sites = state.app_state.connected_sites.lock().unwrap();
        let approved = state.app_state.approved_apps.lock().unwrap();
        approved
            .iter()
            .map(|origin| {
                serde_json::json!({
                    "origin": origin,
                    "first_seen": sites.get(origin).map(|s| s.first_seen),
                })
            })
            .collect()
    };

    Ok(axum::response::IntoResponse::into_response(Json(
        serde_json::json!({ "apps": apps, "trusted_origins": trusted_origins }),
    )))
}

/// Simple timestamp to ISO 8601 string (avoids adding chrono dependency).
fn chrono_lite(unix_secs: i64) -> String {
    let secs = unix_secs as u64;
    // Days since epoch
    let days = secs / 86400;
    let time_of_day = secs % 86400;
    let hours = time_of_day / 3600;
    let minutes = (time_of_day % 3600) / 60;
    let seconds = time_of_day % 60;

    // Simple year/month/day from days since 1970-01-01 (Rata Die algorithm)
    let (year, month, day) = days_to_ymd(days);

    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        year, month, day, hours, minutes, seconds
    )
}

fn days_to_ymd(days: u64) -> (u64, u64, u64) {
    // Algorithm from http://howardhinnant.github.io/date_algorithms.html
    let z = days + 719468;
    let era = z / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

/// Start the IPC server on localhost.
/// Tries ports 27777, 27778, 27779 in order.
// ── Identity contract on every call ────────────────────────────────────
//
// Every bridge response carries `x-flowsta-vault-identity` while the vault
// is unlocked - the same disclosure /status already makes ungated, so a
// client can notice an account switch from ANY response without a second
// round trip. Locked responses carry no header (matching /status, which
// reports null while locked).
//
// A POST body may carry `expected_identity` (an agent key string). The call
// then proceeds ONLY when it provably matches this vault's active identity:
// the unlocked key when available, else the plaintext active-identity
// marker (backups deliberately keep working while locked, and the marker is
// what locked-state identity checks compare against). Stateless per call.
// A definite mismatch, an undecodable key, or no identity to compare
// against all refuse - a caller that states an expectation wants certainty,
// never best-effort.

/// The identity this vault's on-disk state belongs to, readable locked or
/// unlocked: the live key first, the active-identity marker as fallback.
fn active_identity_for_gate(app: &AppState) -> Option<String> {
    if let Some(key) = app
        .vault_config
        .lock()
        .unwrap()
        .as_ref()
        .map(|c| c.agent_pub_key.clone())
    {
        return Some(key);
    }
    let path = crate::paths::active_identity_path(&app.data_dir);
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Agent keys appear in two encodings (base64url and the API's base58
/// hybrid) - compare through bytes; undecodable strings only match exactly.
/// The last four bytes say where a key is in a network, which two lines of
/// Holochain write in two ways: the key itself is what counts.
fn expected_identity_matches(expected: &str, active: &str) -> bool {
    match (
        crate::key_derivation::decode_agent_pub_key_flexible(expected),
        crate::key_derivation::decode_agent_pub_key_flexible(active),
    ) {
        (Some(a), Some(b)) => a[..35] == b[..35],
        _ => expected == active,
    }
}

tokio::task_local! {
    /// The `expected_identity` the current request carried (POST body or
    /// GET query), kept for the request's lifetime so a handler can check
    /// it AGAIN after a long wait (unlock up to 180 s, approval 60 s): the
    /// identity can change while the request waits, and a gate that ran
    /// once at entry would then act as the wrong person.
    static REQUEST_EXPECTED_IDENTITY: ExpectedIdentity;
}

/// What a request said about the identity it expects.
#[derive(Clone, Default)]
struct ExpectedIdentity {
    key: Option<String>,
    /// The caller is not entitled to learn, before the person consents,
    /// whether this Vault holds that identity (`entitled_to_identity_answer`):
    /// no check at entry or after an unlock wait; the check runs once the
    /// person has allowed the request, before anything is signed or stored.
    after_consent_only: bool,
    /// The request's own `client_id` and `link_token` (body or query):
    /// what `resolve_app` reads to tell which linked app is asking.
    client_id: Option<String>,
    link_token: Option<String>,
    /// The key of the connection that token belongs to, settled in the gate.
    link_key: Option<String>,
    /// What kind of asker it is from.
    asker: Asker,
    /// Set for a request that came before the first unlock since the Vault
    /// started, when nobody could say who is connected: what the gate saw,
    /// for the same questions once that is known.
    before_unlock: Option<SeenAtTheGate>,
}

/// What can be told of whoever is asking only while the request arrives.
#[derive(Clone, Default, Debug)]
struct SeenAtTheGate {
    path: String,
    origin: Option<String>,
    /// The program at the other end, and whether it is a browser.
    runs_from: Option<String>,
    browser: Option<bool>,
}

/// The request's expected identity, if it carried one (None outside a
/// request or when none was given).
fn captured_expected_identity() -> Option<String> {
    REQUEST_EXPECTED_IDENTITY.try_with(|e| e.key.clone()).ok().flatten()
}

fn captured_expectation() -> ExpectedIdentity {
    REQUEST_EXPECTED_IDENTITY.try_with(|e| e.clone()).unwrap_or_default()
}

/// May this caller be told at once whether the Vault holds identity
/// `expected`? A caller that can already see which identity the Vault
/// holds (a local program, a Flowsta site, an origin linked or remembered
/// under it) learns nothing new from the answer. So does an origin the
/// person linked or remembered UNDER THE IDENTITY IT NAMES on this device:
/// that is an app bound to an identity the Vault has since switched away
/// from, the case the check exists for. Any other origin could use the
/// answer to test a guessed key, and is not told.
fn entitled_to_identity_answer(app: &AppState, origin: Option<&str>, token: Option<&str>, expected: &str) -> bool {
    if origin_may_see_identity(app, origin) {
        return true;
    }
    let Some(o) = origin.filter(|o| !o.is_empty()) else { return true };
    let Some(partition) = crate::paths::partition_key(expected) else { return false };
    let root = crate::paths::identity_root_for(&app.data_dir, &partition);
    // The token says so by itself, whoever can or cannot read the lists.
    token.is_some_and(|token| token_in_root(&root, o, &link_token_hash(token))) || origin_known_in_root(&root, o)
}

/// Whether a link token belongs to a link made from this origin under an
/// identity on this device other than the one whose lists are loaded.
fn token_known_under_another_identity(app: &AppState, origin: &str, token: &str) -> bool {
    let hash = link_token_hash(token);
    let current = app.identity_root();
    crate::identities::list_on_disk(&app.data_dir, &current)
        .into_iter()
        .filter(|e| !e.active)
        .any(|e| token_in_root(std::path::Path::new(&e.root), origin, &hash))
}

/// Read from what an identity's folder says while it is locked.
fn token_in_root(root: &std::path::Path, origin: &str, hash: &str) -> bool {
    if let Some(known) = crate::at_rest::known_links(root) {
        return known.has_token(origin, hash);
    }
    links_of_another(root).iter().any(|a| a.origin.as_deref() == Some(origin) && a.link_token_hash.as_deref() == Some(hash))
}

/// The connections of an identity that is not the open one: known where it
/// was unlocked since the Vault started, and where no Vault that encrypts
/// has opened it yet.
fn links_of_another(root: &std::path::Path) -> Vec<crate::commands::LinkedThirdPartyApp> {
    if crate::at_rest::is_open(root) {
        crate::commands::load_linked_apps(root)
    } else {
        crate::at_rest::still_plain(root, crate::paths::LINKED_APPS).unwrap_or_default()
    }
}

/// Whether an identity's own files hold this origin as a linked app's or a
/// remembered site's. Only where they can be read (see `links_of_another`):
/// origins are never noted readably, and a page that is not told here is
/// told once the person has answered.
fn origin_known_in_root(root: &std::path::Path, origin: &str) -> bool {
    if !root.is_dir() {
        return false;
    }
    let sites = if crate::at_rest::is_open(root) {
        crate::commands::load_approved_sites(root)
    } else {
        crate::at_rest::still_plain(root, crate::paths::APPROVED_SITES).unwrap_or_default()
    };
    links_of_another(root).iter().any(|a| a.origin.as_deref() == Some(origin)) || sites.iter().any(|s| s == origin)
}

/// Re-run the entry gate after a wait. No expected identity = nothing to
/// check (older clients), never a refusal.
// ── POST /sign-node-manifest ────────────────────────────────────────────
//
// A Flowsta node manifest (what every node on a channel should run) is
// signed by Team Flowsta's identity in this Vault. The caller sends the
// manifest body; the Vault derives the statement ITSELF (never signs a
// caller-supplied statement), shows every item the manifest carries, and
// signs on approval. Verifier: flowsta-dht-node/agent/lib/manifest.mjs;
// canonical JSON must match it byte for byte (sorted keys, no whitespace,
// integers only).

#[derive(Deserialize)]
struct SignNodeManifestRequest {
    /// The manifest; a `signature` member, if present, is ignored.
    manifest: serde_json::Value,
}

#[derive(Serialize)]
struct SignNodeManifestResponse {
    success: bool,
    /// Ed25519 over the UTF-8 statement, base64 (standard).
    signature: String,
    signer_did: String,
    statement: String,
    agent_pub_key: String,
}

/// The statement for a manifest body, plus the summary the dialog shows.
pub(crate) fn node_manifest_statement(manifest: &serde_json::Value) -> Result<(String, serde_json::Value), String> {
    let obj = manifest.as_object().ok_or("manifest must be an object")?;
    let channel = obj.get("channel").and_then(|c| c.as_str()).ok_or("manifest.channel missing")?;
    if !channel.chars().next().map(|c| c.is_ascii_lowercase()).unwrap_or(false)
        || channel.len() > 32
        || !channel.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err("manifest.channel is not a channel name".into());
    }
    let sequence = obj.get("sequence").and_then(|s| s.as_u64()).filter(|s| *s >= 1).ok_or("manifest.sequence must be a positive integer")?;
    let generations = obj.get("generations").and_then(|g| g.as_array()).filter(|g| !g.is_empty()).ok_or("manifest.generations missing")?;
    let agent_image = obj.get("agent").and_then(|a| a.get("image")).and_then(|i| i.as_str()).ok_or("manifest.agent.image missing")?;
    // The statement itself comes from the shared rule, the one every
    // checker uses, so the signer and the checkers cannot drift apart.
    let statement = flowsta_manifest::statement(flowsta_manifest::Kind::Node, manifest).map_err(|e| e.to_string())?;
    let digest_tail = |s: &str| s.rsplit("@sha256:").next().map(|d| d.chars().take(12).collect::<String>()).unwrap_or_default();
    let summary = serde_json::json!({
        "channel": channel,
        "sequence": sequence,
        "issued_at": obj.get("issued_at").and_then(|v| v.as_str()).unwrap_or(""),
        "generations": generations.iter().map(|g| serde_json::json!({
            "id": g.get("id").and_then(|v| v.as_str()).unwrap_or("?"),
            "state": g.get("state").and_then(|v| v.as_str()).unwrap_or("?"),
            "holochain": g.get("holochain").and_then(|v| v.as_str()).unwrap_or("?"),
            "image_digest": g.get("conductor").and_then(|c| c.get("image")).and_then(|i| i.as_str()).map(digest_tail).unwrap_or_default(),
            "dnas": g.get("dnas").and_then(|d| d.as_array()).map(|d| d.iter().filter_map(|x| x.get("app_id").and_then(|a| a.as_str()).map(String::from)).collect::<Vec<_>>()).unwrap_or_default(),
        })).collect::<Vec<_>>(),
        "agent_digest": digest_tail(agent_image),
        "advisories": obj.get("advisories").and_then(|a| a.as_array()).map(|a| a.iter().map(|x| serde_json::json!({
            "id": x.get("id").and_then(|v| v.as_str()).unwrap_or("?"),
            "severity": x.get("severity").and_then(|v| v.as_str()).unwrap_or("?"),
            "action": x.get("action").and_then(|v| v.as_str()).unwrap_or("?"),
            "text": x.get("text").and_then(|v| v.as_str()).unwrap_or(""),
        })).collect::<Vec<_>>()).unwrap_or_default(),
        "statement": statement,
    });
    Ok((statement, summary))
}

async fn sign_node_manifest_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
    Json(req): Json<SignNodeManifestRequest>,
) -> Result<Json<SignNodeManifestResponse>, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "sign-node-manifest");

    // Linked apps only, as for /sign: the release tool links once.
    if origin_to_client_id(&state.app_state, origin.as_deref()).is_none() {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "not_linked".into(),
                description: Some("This origin is not a linked app. Call /link-identity and obtain user approval first.".into()),
            }),
        ));
    }

    let (statement, summary) = node_manifest_statement(&req.manifest).map_err(|e| {
        (StatusCode::BAD_REQUEST, Json(IpcError { error: "bad_manifest".into(), description: Some(e) }))
    })?;
    approve_and_sign_manifest(&state, origin, statement, summary).await
}

/// The dialog and the signature, shared by both manifest routes: the
/// statement was derived by the Vault from the manifest itself.
async fn approve_and_sign_manifest(
    state: &Arc<IpcState>,
    origin: Option<String>,
    statement: String,
    summary: serde_json::Value,
) -> Result<Json<SignNodeManifestResponse>, (StatusCode, Json<IpcError>)> {
    let (seed_arr, agent_pub_key, did) = {
        let config_guard = state.app_state.vault_config.lock().unwrap();
        let config = config_guard.as_ref().ok_or_else(|| {
            (StatusCode::FORBIDDEN, Json(IpcError { error: "vault_locked".into(), description: Some("Vault is locked. Unlock it first.".into()) }))
        })?;
        let device_seed = config.device_seed.as_ref().ok_or_else(|| {
            (StatusCode::INTERNAL_SERVER_ERROR, Json(IpcError { error: "no_device_seed".into(), description: Some("Vault was created before signing support. Please re-create it.".into()) }))
        })?;
        let mut seed_arr = [0u8; 32];
        seed_arr.copy_from_slice(device_seed);
        (seed_arr, config.agent_pub_key.clone(), config.did.clone())
    };

    // Always a dialog: a manifest tells every node, or every install of an
    // app, on a channel what to run.
    let app_name = origin_to_client_id(&state.app_state, origin.as_deref())
        .and_then(|cid| {
            let apps = state.app_state.linked_third_party_apps.lock().unwrap();
            apps.iter().find(|a| a.client_id.as_deref() == Some(cid.as_str())).map(|a| a.app_name.clone())
        })
        .or_else(|| origin.clone())
        .unwrap_or_else(|| "Unknown app".to_string());
    let app_name = asking_program(&state.app_state).map_or(app_name, |(_, program)| program.name);
    let prior = raise_window(&state.app_handle);
    let rx = ask_person(
        state,
        RequestKind::Manifest,
        &app_name,
        &origin,
        serde_json::json!({ "app_name": app_name, "origin": origin, "summary": summary }),
        None,
    )
    .answer;
    // Reading a manifest takes longer than a byte count, and the person may
    // not be at the screen when the release tool asks: ten minutes (two were
    // not enough on 2026-10-25; the approval went to a dropped request).
    let waited = tokio::time::timeout(std::time::Duration::from_secs(600), rx).await;
    restore_window(&state.app_handle, prior);
    let approved = match waited {
        Ok(Ok(result)) => {
            if result {
                recheck_expected_identity_after_consent(state)?;
            }
            result
        }
        Ok(Err(_)) => false,
        Err(_) => {
            // Nobody answered in time: said as a timeout, as on every
            // other dialog route, so a tool can tell it from a refusal.
            show_next(state, RequestKind::Manifest);
            return Err((
                StatusCode::REQUEST_TIMEOUT,
                Json(IpcError { error: "timeout".into(), description: Some("No response in Flowsta Vault - request timed out. Please try again.".into()) }),
            ));
        }
    };
    if !approved {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError { error: "user_denied".into(), description: Some("The user did not approve signing this manifest.".into()) }),
        ));
    }

    let signature = sign_with_device_seed(&seed_arr, statement.as_bytes());
    log::info!("[manifest] signed {} for {}", statement, crate::logged::mark(&app_name));
    Ok(Json(SignNodeManifestResponse {
        success: true,
        signature: base64_standard_encode(&signature),
        signer_did: did,
        statement,
        agent_pub_key,
    }))
}

// ── POST /sign-release-manifest ─────────────────────────────────────────
//
// An app's release manifest: the version every install on a channel
// updates to, with the size and SHA-256 of every file. Signed the same way
// as a node manifest (the Vault derives the statement from the body, shows
// every file, signs on approval); the app checks it before installing
// anything. Third-party developers sign their own apps' manifests with
// their own identity through this route.

#[derive(Deserialize)]
struct SignReleaseManifestRequest {
    /// The manifest; a `signature` member, if present, is ignored.
    manifest: serde_json::Value,
}

const RELEASE_PLATFORMS: [&str; 4] = ["darwin-aarch64", "darwin-x86_64", "windows-x86_64", "linux-x86_64"];
const RELEASE_KINDS: [&str; 6] = ["app-tarball", "nsis", "msi", "deb", "rpm", "dmg"];

/// The first number in `v` that is not an integer, by its path: the hash
/// must come out the same in every language, and floats print differently.
fn first_non_integer(v: &serde_json::Value, path: &str) -> Option<String> {
    match v {
        serde_json::Value::Number(n) if !(n.is_i64() || n.is_u64()) => Some(path.to_string()),
        serde_json::Value::Object(map) => map.iter().find_map(|(k, x)| first_non_integer(x, &format!("{}.{}", path, k))),
        serde_json::Value::Array(items) => items.iter().enumerate().find_map(|(i, x)| first_non_integer(x, &format!("{}[{}]", path, i))),
        _ => None,
    }
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// A version as releases name them: digits, letters, dots, dashes, plus.
fn is_version(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().next().is_some_and(|c| c.is_ascii_digit()) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
}

/// Letters, digits, dots, dashes and underscores, starting with a letter or
/// digit: a word an app can put in a file name or an address.
fn is_plain_word(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        && s.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && !s.contains("..")
}

/// The statement for a release manifest, plus the summary the dialog shows.
pub(crate) fn release_manifest_statement(manifest: &serde_json::Value) -> Result<(String, serde_json::Value), String> {
    let obj = manifest.as_object().ok_or("manifest must be an object")?;
    let mut body = obj.clone();
    body.remove("signature");
    if body.get("v").and_then(|v| v.as_u64()) != Some(1) {
        return Err("manifest.v must be 1".into());
    }
    if let Some(path) = first_non_integer(&serde_json::Value::Object(body.clone()), "manifest") {
        return Err(format!("{} is not a whole number (a release manifest carries integers only)", path));
    }
    let text = |key: &str| body.get(key).and_then(|v| v.as_str());
    let app = text("app").ok_or("manifest.app missing")?;
    if app.len() > 128
        || !app.contains('.')
        || app.starts_with('.')
        || app.ends_with('.')
        || !app.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
    {
        return Err("manifest.app is not an app id (like com.example.app)".into());
    }
    let channel = text("channel").ok_or("manifest.channel missing")?;
    if !channel.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        || channel.len() > 32
        || !channel.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err("manifest.channel is not a channel name".into());
    }
    let sequence = body.get("sequence").and_then(|s| s.as_u64()).filter(|s| *s >= 1).ok_or("manifest.sequence must be a positive integer")?;
    let version = text("version").filter(|v| is_version(v)).ok_or("manifest.version missing or not a version")?;
    let from_version = match body.get("from_version") {
        None => None,
        Some(v) => Some(v.as_str().filter(|v| is_version(v)).ok_or("manifest.from_version is not a version")?),
    };
    // The Holochain block belongs to apps that run Holochain: an app that
    // does not leaves it out. A block that is there names at least one line.
    let (lines, changes_line): (Vec<&str>, bool) = match body.get("holochain") {
        None => (Vec::new(), false),
        Some(h) => {
            let holochain = h.as_object().ok_or("manifest.holochain must be an object")?;
            let lines: Vec<&str> = holochain
                .get("lines")
                .and_then(|l| l.as_array())
                .map(|l| l.iter().filter_map(|x| x.as_str()).collect())
                .filter(|l: &Vec<&str>| !l.is_empty())
                .ok_or("manifest.holochain.lines missing")?;
            let changes_line = match holochain.get("changes_line") {
                None => false,
                Some(v) => v.as_bool().ok_or("manifest.holochain.changes_line must be true or false")?,
            };
            (lines, changes_line)
        }
    };
    let percent = match body.get("rollout") {
        None => 100,
        Some(r) => r.get("percent").and_then(|p| p.as_u64()).filter(|p| *p <= 100).ok_or("manifest.rollout.percent must be 0 to 100")?,
    };
    let files = body.get("files").and_then(|f| f.as_array()).filter(|f| !f.is_empty()).ok_or("manifest.files missing")?;
    let mut file_rows = Vec::new();
    for (i, f) in files.iter().enumerate() {
        let field = |k: &str| f.get(k).and_then(|v| v.as_str());
        let platform = field("platform").filter(|p| RELEASE_PLATFORMS.contains(p)).ok_or(format!("manifest.files[{}].platform is not one of {}", i, RELEASE_PLATFORMS.join(", ")))?;
        let kind = field("kind").filter(|k| RELEASE_KINDS.contains(k)).ok_or(format!("manifest.files[{}].kind is not one of {}", i, RELEASE_KINDS.join(", ")))?;
        let name = field("name").filter(|n| !n.is_empty() && !n.contains('/') && !n.contains('\\')).ok_or(format!("manifest.files[{}].name missing", i))?;
        field("url").filter(|u| u.starts_with("https://")).ok_or(format!("manifest.files[{}].url must be https", i))?;
        let size = f.get("size").and_then(|v| v.as_u64()).filter(|n| *n > 0).ok_or(format!("manifest.files[{}].size must be a positive integer", i))?;
        let sha256 = field("sha256").filter(|h| is_sha256_hex(h)).ok_or(format!("manifest.files[{}].sha256 must be 64 lowercase hex", i))?;
        file_rows.push(serde_json::json!({ "platform": platform, "kind": kind, "name": name, "size": size, "sha256": &sha256[..12] }));
    }
    let mut kit_rows = Vec::new();
    for (i, k) in body.get("kit").and_then(|k| k.as_array()).map(|k| k.as_slice()).unwrap_or(&[]).iter().enumerate() {
        let field = |key: &str| k.get(key).and_then(|v| v.as_str()).filter(|v| !v.is_empty());
        let (Some(line), Some(target), Some(sidecar)) = (field("line"), field("target"), field("sidecar")) else {
            return Err(format!("manifest.kit[{}] needs line, target and sidecar", i));
        };
        let sha256 = field("sha256").filter(|h| is_sha256_hex(h)).ok_or(format!("manifest.kit[{}].sha256 must be 64 lowercase hex", i))?;
        kit_rows.push(serde_json::json!({ "line": line, "target": target, "sidecar": sidecar, "sha256": &sha256[..12] }));
    }
    // Further downloads the release needs beside the app itself (an optional
    // engine, a helper program): a name, a target, a version, a size and a
    // hash each, never an address. They are part of what is signed, so the
    // dialog shows them like the files.
    let mut part_rows = Vec::new();
    for (i, p) in body.get("parts").and_then(|p| p.as_array()).map(|p| p.as_slice()).unwrap_or(&[]).iter().enumerate() {
        let word = |key: &str| p.get(key).and_then(|v| v.as_str()).filter(|v| is_plain_word(v));
        let (Some(name), Some(target), Some(version)) = (word("name"), word("target"), word("version")) else {
            return Err(format!("manifest.parts[{}] needs a name, a target and a version in plain words (letters, digits, . - _)", i));
        };
        let size = p.get("size").and_then(|v| v.as_u64()).filter(|n| *n > 0).ok_or(format!("manifest.parts[{}].size must be a positive integer", i))?;
        let sha256 = p.get("sha256").and_then(|v| v.as_str()).filter(|h| is_sha256_hex(h)).ok_or(format!("manifest.parts[{}].sha256 must be 64 lowercase hex", i))?;
        part_rows.push(serde_json::json!({ "name": name, "target": target, "version": version, "size": size, "sha256": &sha256[..12] }));
    }
    let statement = flowsta_manifest::statement(flowsta_manifest::Kind::Release, manifest).map_err(|e| e.to_string())?;
    let summary = serde_json::json!({
        "kind": "release",
        "app": app,
        "channel": channel,
        "sequence": sequence,
        "issued_at": text("issued_at").unwrap_or(""),
        "version": version,
        "from_version": from_version,
        "notes_url": text("notes_url").unwrap_or(""),
        "lines": lines,
        "changes_line": changes_line,
        "rollout_percent": percent,
        "files": file_rows,
        "kit": kit_rows,
        "parts": part_rows,
        "statement": statement,
    });
    Ok((statement, summary))
}

async fn sign_release_manifest_handler(
    State(state): State<Arc<IpcState>>,
    headers: HeaderMap,
    Json(req): Json<SignReleaseManifestRequest>,
) -> Result<Json<SignNodeManifestResponse>, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(&headers);
    track_request(&state.app_state, origin.as_deref(), "sign-release-manifest");

    // Linked apps only, as for /sign: the release tool links once.
    if origin_to_client_id(&state.app_state, origin.as_deref()).is_none() {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "not_linked".into(),
                description: Some("This origin is not a linked app. Call /link-identity and obtain user approval first.".into()),
            }),
        ));
    }

    let (statement, summary) = release_manifest_statement(&req.manifest).map_err(|e| {
        (StatusCode::BAD_REQUEST, Json(IpcError { error: "bad_manifest".into(), description: Some(e) }))
    })?;
    approve_and_sign_manifest(&state, origin, statement, summary).await
}

#[cfg(test)]
mod release_manifest_tests {
    use super::*;

    fn fixture() -> serde_json::Value {
        serde_json::json!({
            "v": 1, "app": "com.solar.yourowai", "channel": "stable", "sequence": 12,
            "issued_at": "2026-11-20T03:00:00Z", "version": "0.9.2",
            "notes_url": "https://github.com/WeAreFlowsta/your-own-ai/releases/tag/v0.9.2",
            "holochain": { "lines": ["holochain-0.7"], "changes_line": false },
            "rollout": { "percent": 100 }, "from_version": "0.9.1",
            "files": [
                { "platform": "darwin-aarch64", "kind": "app-tarball", "name": "Your.Own.AI_aarch64.app.tar.gz", "url": "https://example.com/a.tar.gz", "size": 123456, "sha256": "a".repeat(64) },
                { "platform": "windows-x86_64", "kind": "nsis", "name": "Your.Own.AI_0.9.2_x64-setup.exe", "url": "https://example.com/b.exe", "size": 654321, "sha256": "b".repeat(64) }
            ],
            "kit": [{ "line": "holochain-0.7", "target": "x86_64-pc-windows-msvc", "sidecar": "yourowai-holochain-07", "sha256": "c".repeat(64) }],
            "signature": { "signer": "x", "sig": "y", "statement": "z" }
        })
    }

    /// The node agent's canonical.mjs over the same body (signature left
    /// out) gave this hash (2026-11-02); the update check must match it.
    /// An app that does not run Holochain leaves the block out.
    #[test]
    fn a_manifest_without_a_holochain_block_is_signed_and_names_no_line() {
        let mut m = fixture();
        m.as_object_mut().unwrap().remove("holochain");
        m.as_object_mut().unwrap().remove("kit");
        let (statement, summary) = release_manifest_statement(&m).unwrap();
        assert!(statement.starts_with("flowsta-release-manifest:v1:com.solar.yourowai:stable:12:"));
        assert_eq!(summary["lines"], serde_json::json!([]));
        assert_eq!(summary["changes_line"], false);
    }

    #[test]
    fn statement_names_the_app_channel_sequence_and_body_hash() {
        let (statement, summary) = release_manifest_statement(&fixture()).unwrap();
        assert_eq!(statement, "flowsta-release-manifest:v1:com.solar.yourowai:stable:12:58363d398fa0463cbcb947af90a91756c1b0f59d66b476560b9a08a1c08794e8");
        assert_eq!(summary["kind"], "release");
        assert_eq!(summary["files"][1]["sha256"], "bbbbbbbbbbbb");
        assert_eq!(summary["kit"][0]["sidecar"], "yourowai-holochain-07");
        assert_eq!(summary["rollout_percent"], 100);
        // The signature member never changes what is signed.
        let mut other = fixture();
        other["signature"] = serde_json::json!({ "signer": "someone else" });
        assert_eq!(release_manifest_statement(&other).unwrap().0, statement);
    }

    #[test]
    fn the_parts_a_release_names_are_shown_and_checked() {
        // None named: an empty list, and the statement is the one above.
        let (_, plain) = release_manifest_statement(&fixture()).unwrap();
        assert_eq!(plain["parts"].as_array().unwrap().len(), 0);

        let mut m = fixture();
        m["parts"] = serde_json::json!([
            { "name": "nvidia-engine", "target": "x86_64-pc-windows-msvc", "version": "b12359", "size": 790346417u64, "sha256": "d".repeat(64) },
            { "name": "projects-helper", "target": "linux-x86_64", "version": "0.4.3", "size": 73031195u64, "sha256": "e".repeat(64) }
        ]);
        let (statement, summary) = release_manifest_statement(&m).unwrap();
        assert_eq!(summary["parts"][0]["name"], "nvidia-engine");
        assert_eq!(summary["parts"][0]["version"], "b12359");
        assert_eq!(summary["parts"][0]["size"], 790346417u64);
        assert_eq!(summary["parts"][1]["sha256"], "eeeeeeeeeeee");
        // They are inside what is signed: another hash, another statement.
        let (without, _) = release_manifest_statement(&fixture()).unwrap();
        assert_ne!(statement, without);
        let mut other = m.clone();
        other["parts"][0]["sha256"] = serde_json::json!("f".repeat(64));
        assert_ne!(release_manifest_statement(&other).unwrap().0, statement);

        // A part's words end up in file names and addresses: plain ones only.
        for (key, bad) in [("version", serde_json::json!("../b1")), ("version", serde_json::json!("b1/x")), ("name", serde_json::json!("a b")), ("target", serde_json::json!("")), ("size", serde_json::json!(0)), ("sha256", serde_json::json!("short"))] {
            let mut m = m.clone();
            m["parts"][0][key] = bad;
            assert!(release_manifest_statement(&m).unwrap_err().contains("manifest.parts[0]"), "{key}");
        }
    }

    #[test]
    fn a_manifest_that_could_hash_differently_or_mislead_is_refused() {
        let refused = |edit: &dyn Fn(&mut serde_json::Value)| {
            let mut m = fixture();
            edit(&mut m);
            release_manifest_statement(&m).unwrap_err()
        };
        assert!(refused(&|m| m["rollout"]["percent"] = serde_json::json!(12.5)).contains("manifest.rollout.percent is not a whole number"));
        assert!(refused(&|m| m["files"][0]["size"] = serde_json::json!(1.0)).contains("manifest.files[0].size"));
        assert!(refused(&|m| m["v"] = serde_json::json!(2)).contains("manifest.v"));
        assert!(refused(&|m| m["holochain"] = serde_json::json!({})).contains("manifest.holochain.lines missing"));
        assert!(refused(&|m| m["holochain"] = serde_json::json!("holochain-0.7")).contains("manifest.holochain must be an object"));
        assert!(refused(&|m| m["app"] = serde_json::json!("Your Own AI")).contains("manifest.app"));
        assert!(refused(&|m| m["channel"] = serde_json::json!("Stable")).contains("manifest.channel"));
        assert!(refused(&|m| m["sequence"] = serde_json::json!(0)).contains("manifest.sequence"));
        assert!(refused(&|m| m["version"] = serde_json::json!("latest")).contains("manifest.version"));
        assert!(refused(&|m| m["files"] = serde_json::json!([])).contains("manifest.files missing"));
        assert!(refused(&|m| m["files"][0]["platform"] = serde_json::json!("linux-arm")).contains("platform"));
        assert!(refused(&|m| m["files"][1]["kind"] = serde_json::json!("exe")).contains("kind"));
        assert!(refused(&|m| m["files"][0]["url"] = serde_json::json!("http://example.com/a")).contains("https"));
        assert!(refused(&|m| m["files"][0]["sha256"] = serde_json::json!("A".repeat(64))).contains("sha256"));
        assert!(refused(&|m| m["files"][0]["name"] = serde_json::json!("../a.tar.gz")).contains("name"));
        assert!(refused(&|m| m["kit"][0]["sha256"] = serde_json::json!("short")).contains("manifest.kit[0].sha256"));
        assert!(refused(&|m| m["rollout"]["percent"] = serde_json::json!(101)).contains("0 to 100"));
        assert!(refused(&|m| m["holochain"]["lines"] = serde_json::json!([])).contains("lines"));
    }
}

#[cfg(test)]
mod node_manifest_tests {
    use super::*;

    /// The same fixture run through the node agent's manifest.mjs gave this
    /// statement (2026-10-24); the Rust side must match it byte for byte.
    #[test]
    fn statement_matches_the_node_agents_canonical_json() {
        let m = serde_json::json!({
            "v": 1, "channel": "stable", "issued_at": "2026-10-25T00:00:00Z", "sequence": 7,
            "generations": [{ "id": "holochain-0.6", "state": "serving", "holochain": "0.6.1",
                "conductor": { "image": format!("us-docker.pkg.dev/flowsta-475001/public/flowsta-edgenode@sha256:{}", "9".repeat(64)), "admin_port": 4444 },
                "bootstrap": { "url": "https://bootstrap.flowsta.com" }, "dnas": [] }],
            "agent": { "image": format!("us-docker.pkg.dev/flowsta-475001/public/flowsta-dht-node@sha256:{}", "1".repeat(64)) },
            "advisories": [{ "id": "note-1", "severity": "routine", "action": "notice", "text": "Hello, \"world\" & friends / ünïcode" }],
            "signature": { "signer": "x", "sig": "y" }
        });
        let (statement, summary) = node_manifest_statement(&m).unwrap();
        assert_eq!(statement, "flowsta-node-manifest:v1:stable:7:0204db22b8317758961a97283e78c1ead35f742ae62c739f11cc6b2fe9168c13");
        assert_eq!(summary["generations"][0]["image_digest"], "999999999999");
        assert_eq!(summary["agent_digest"], "111111111111");
        assert_eq!(summary["advisories"][0]["id"], "note-1");
    }

    #[test]
    fn a_manifest_without_a_channel_or_sequence_is_refused() {
        assert!(node_manifest_statement(&serde_json::json!({ "v": 1 })).is_err());
        assert!(node_manifest_statement(&serde_json::json!({ "channel": "Stable", "sequence": 1, "generations": [{}], "agent": { "image": "x" } })).is_err());
        assert!(node_manifest_statement(&serde_json::json!({ "channel": "stable", "sequence": 0, "generations": [{}], "agent": { "image": "x" } })).is_err());
    }

    #[test]
    fn a_number_two_programs_could_write_differently_is_refused() {
        // 2^53 + 1: JavaScript cannot hold it exactly, so a node's check
        // would hash other bytes than the ones signed here.
        let m = serde_json::json!({ "channel": "stable", "sequence": 1, "generations": [{}], "agent": { "image": "x" }, "big": 9007199254740993u64 });
        assert!(node_manifest_statement(&m).unwrap_err().contains("manifest.big"));
    }
}

fn recheck_expected_identity(state: &IpcState) -> Result<(), (StatusCode, Json<IpcError>)> {
    let e = captured_expectation();
    match e.key {
        Some(expected) if !e.after_consent_only => check_expected_identity(&state.app_state, &expected),
        _ => Ok(()),
    }
}

/// The same check once the person has allowed the request: it runs for
/// every caller, entitled to the early answer or not, before anything is
/// signed or stored.
/// So does whether the connection that asked is still there: a yes given
/// to one that was removed or paused meanwhile is not acted on.
fn recheck_expected_identity_after_consent(state: &IpcState) -> Result<(), (StatusCode, Json<IpcError>)> {
    if let Some(expected) = captured_expected_identity() {
        check_expected_identity(&state.app_state, &expected)?;
    }
    if connection_is_over(&state.app_state) {
        return Err((StatusCode::FORBIDDEN, Json(IpcError { error: "not_linked".into(), description: Some("This connection was removed or paused while its request was waiting.".into()) })));
    }
    Ok(())
}

/// Spawn a background job that keeps the spawning request's expected
/// identity, so its own waits re-check against the same identity.
fn spawn_with_identity<F>(fut: F) -> tokio::task::JoinHandle<F::Output>
where
    F: std::future::Future + Send + 'static,
    F::Output: Send + 'static,
{
    tokio::spawn(REQUEST_EXPECTED_IDENTITY.scope(captured_expectation(), fut))
}

/// A fresh link token: 32 random bytes, base64url, 43 characters.
fn mint_link_token() -> String {
    use base64::Engine as _;
    use rand::RngCore;
    let mut b = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut b);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

/// Is `origin` one the app's maker registered? `None` when the maker
/// registered none (nothing to hold the request to). Compared without
/// regard to letter case or a trailing slash.
fn registered_origin(allowed: &[String], origin: Option<&str>) -> Option<bool> {
    if allowed.is_empty() {
        return None;
    }
    let norm = |o: &str| o.trim().trim_end_matches('/').to_ascii_lowercase();
    let Some(o) = origin.filter(|o| !o.is_empty()) else { return Some(false) };
    Some(allowed.iter().any(|a| norm(a) == norm(o)))
}

/// The routes that act for a linked app and nothing else.
const LINKED_APP_ROUTES: &[&str] = &[
    "/sign", "/backup", "/backup/retrieve", "/backup/delete", "/backup/list", "/app-secret", "/devices",
    "/sign-node-manifest", "/sign-release-manifest", "/teams", "/team-space", "/team-check", "/team-could", "/team-past", "/team-copy", "/team-left", "/seal", "/seal-check", "/team-secret/run", "/team-secret/set", "/team-secret/check", "/team-list", "/team-change",
];

/// One non-empty value out of a query string, percent-decoded.
fn query_value(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == key && !v.is_empty()).then(|| percent_encoding::percent_decode_str(v).decode_utf8_lossy().to_string())
    })
}

/// `expected_identity=<key>` out of a query string (GETs carry no body).
fn expected_identity_from_query(query: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        if k != "expected_identity" || v.is_empty() {
            return None;
        }
        Some(percent_encoding::percent_decode_str(v).decode_utf8_lossy().to_string())
    })
}

fn check_expected_identity(
    app: &AppState,
    expected: &str,
) -> Result<(), (StatusCode, Json<IpcError>)> {
    let Some(active) = active_identity_for_gate(app) else {
        return Err((
            StatusCode::CONFLICT,
            Json(IpcError {
                error: "identity_unconfirmed".into(),
                description: Some(
                    "This Vault has no identity to check the request's expected_identity against."
                        .into(),
                ),
            }),
        ));
    };
    if !expected_identity_matches(expected, &active) {
        return Err((
            StatusCode::CONFLICT,
            Json(IpcError {
                error: "identity_mismatch".into(),
                description: Some(
                    "This Vault holds a different identity than the request's expected_identity."
                        .into(),
                ),
            }),
        ));
    }
    Ok(())
}

fn not_for_programs() -> (StatusCode, Json<IpcError>) {
    (StatusCode::FORBIDDEN, Json(IpcError { error: "not_for_programs".into(), description: Some("A program cannot use this. It is for apps that connect as themselves.".into()) }))
}

fn invalid_link_token() -> (StatusCode, Json<IpcError>) {
    (StatusCode::FORBIDDEN, Json(IpcError { error: "invalid_link_token".into(), description: Some("This link token is not one this Vault issued for this origin. Connect again.".into()) }))
}

fn program_moved() -> (StatusCode, Json<IpcError>) {
    (StatusCode::FORBIDDEN, Json(IpcError { error: "program_moved".into(), description: Some("This program runs from another place than when it was connected. It has to connect again.".into()) }))
}

fn connected_under_another_identity() -> (StatusCode, Json<IpcError>) {
    (StatusCode::CONFLICT, Json(IpcError { error: "identity_mismatch".into(), description: Some("This Vault holds a different identity than the one this app is connected under.".into()) }))
}

fn not_unlocked_yet() -> (StatusCode, Json<IpcError>) {
    (StatusCode::FORBIDDEN, Json(IpcError { error: "vault_locked".into(), description: Some("Vault is locked. Unlock it first.".into()) }))
}

/// What a request is told before the first unlock since the Vault started,
/// when who is connected is not known yet. None: it may go on to its route,
/// which answers without that, or waits for the unlock and then asks
/// [`check_connection_after_unlock`].
fn before_the_first_unlock(app: &AppState, origin: Option<&str>, token: Option<&str>, path: &str) -> Option<(StatusCode, Json<IpcError>)> {
    if let (Some(o), Some(t)) = (origin, token) {
        // A token the note does not have may be newer than the note: it is
        // not called invalid, which an app answers by throwing it away.
        let known = crate::at_rest::known_links(&app.identity_root()).map(|known| known.has_token(o, &link_token_hash(t)));
        if known == Some(false) && token_known_under_another_identity(app, o, t) {
            return Some(connected_under_another_identity());
        }
    }
    if path.starts_with("/backup") {
        return Some((StatusCode::FORBIDDEN, Json(IpcError { error: "vault_never_unlocked".into(), description: Some("Vault has never been unlocked in this session. Unlock it first.".into()) })));
    }
    (LINKED_APP_ROUTES.contains(&path) || path.starts_with("/agreements/") || path == "/revoke-identity").then(not_unlocked_yet)
}

/// What the gate asks of a connection, for a request that came before the
/// first unlock and waited through it.
fn check_connection_after_unlock(app: &AppState, origin: Option<&str>) -> Result<(), (StatusCode, Json<IpcError>)> {
    let facts = captured_expectation();
    let Some(seen) = &facts.before_unlock else { return Ok(()) };
    let Some(token) = facts.link_token.as_deref() else { return Ok(()) };
    if origin.is_none() && token_is_a_programs(app, token) {
        return Err(invalid_link_token());
    }
    crate::programs::end_unused(app, unix_now());
    let linked = app.linked_third_party_apps.lock().unwrap();
    if let Some((_, program)) = program_of_token(&linked, origin, Some(token)) {
        if !crate::programs::may_use(&seen.path) {
            return Err(not_for_programs());
        }
        if program.paused {
            return Err(program_paused());
        }
        if crate::programs::moved(program.runs_from.as_deref(), seen.runs_from.as_deref()) {
            return Err(program_moved());
        }
    }
    if origin.is_some() && resolve_app(&linked, origin, facts.client_id.as_deref(), Some(token)) == AppResolution::InvalidToken {
        drop(linked);
        return Err(if origin.is_some_and(|o| token_known_under_another_identity(app, o, token)) { connected_under_another_identity() } else { invalid_link_token() });
    }
    Ok(())
}

/// Whose program is looked at to tell whether a browser is at the other end,
/// or what is known without looking. Only for a request that says it is from
/// a page, with a token or without one, and not for the two a page asks over
/// and over, which give no site but Flowsta's own anything that depends on it.
fn whose_to_look_at(origin: Option<&str>, req: &axum::extract::Request) -> Result<crate::peer_owner::Peer, Option<bool>> {
    let asks_often = req.uri().path() == "/link-status" || (req.uri().path() == "/status" && !is_flowsta_origin(origin));
    if !origin.is_some_and(says_page) || asks_often || req.method() == Method::OPTIONS {
        return Err(None);
    }
    if stands_in_for_a_page(req.headers()) {
        return Err(Some(true));
    }
    req.extensions().get::<axum::extract::ConnectInfo<crate::peer_owner::Peer>>().map(|c| c.0.clone()).ok_or(None)
}

/// What a paused program is told. The person is asked nothing.
fn program_paused() -> (StatusCode, Json<IpcError>) {
    (StatusCode::FORBIDDEN, Json(IpcError { error: "program_paused".into(), description: Some("This program is paused in Flowsta Vault. Its person can let it ask again, in Connections.".into()) }))
}

async fn identity_gate(
    State(app): State<Arc<AppState>>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    let origin = extract_origin(req.headers());
    let mut expected = ExpectedIdentity::default();
    // An entitled caller is answered at entry; anyone else after consent.
    let at_entry = |e: &str, token: Option<&str>| -> Result<bool, (StatusCode, Json<IpcError>)> {
        let entitled = entitled_to_identity_answer(&app, origin.as_deref(), token, e);
        if entitled {
            check_expected_identity(&app, e)?;
        }
        Ok(!entitled)
    };
    let text = |v: Option<&serde_json::Value>| v.and_then(|x| x.as_str()).filter(|x| !x.is_empty()).map(String::from);
    let req = if req.method() == Method::POST {
        let (parts, body) = req.into_parts();
        // Buffer within the largest route allowance (55 MB on /backup); the
        // per-route DefaultBodyLimit still applies when the handler reads.
        // A team copy is of the same size, and always in base64.
        let most = if parts.uri.path() == "/team-copy" { 71 } else { 56 };
        let bytes = axum::body::to_bytes(body, most * 1024 * 1024)
            .await
            .map_err(|_| {
                (
                    StatusCode::PAYLOAD_TOO_LARGE,
                    Json(IpcError { error: "body_too_large".into(), description: None }),
                )
            })?;
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
            expected.client_id = text(v.get("client_id"));
            expected.link_token = text(v.get("link_token"));
            if let Some(e) = v.get("expected_identity").and_then(|x| x.as_str()) {
                expected.after_consent_only = at_entry(e, expected.link_token.as_deref())?;
                expected.key = Some(e.to_string());
            }
        }
        axum::extract::Request::from_parts(parts, axum::body::Body::from(bytes))
    } else {
        // GETs (/link-status, /backup/list, /signatures, /connections, ...)
        // carry it in the query string.
        expected.client_id = req.uri().query().and_then(|q| query_value(q, "client_id"));
        expected.link_token = req.uri().query().and_then(|q| query_value(q, "link_token"));
        if let Some(e) = req.uri().query().and_then(expected_identity_from_query) {
            expected.after_consent_only = at_entry(&e, expected.link_token.as_deref())?;
            expected.key = Some(e);
        }
        req
    };

    // The tool, by a name or without one, reaches what it offers and
    // nothing of an app's.
    if origin.as_deref() == Some(crate::programs::TOOL_ORIGIN) && !crate::programs::may_use(req.uri().path()) {
        return Err(not_for_programs());
    }
    // Before the first unlock nobody can say who is connected: an app's
    // routes wait for it, and what goes on is looked at again after it.
    if !app.connections_known() {
        if let Some(refusal) = before_the_first_unlock(&app, origin.as_deref(), expected.link_token.as_deref(), req.uri().path()) {
            return Err(refusal);
        }
        let peer = req.extensions().get::<axum::extract::ConnectInfo<crate::peer_owner::Peer>>().map(|c| c.0.clone());
        let mut seen = SeenAtTheGate { path: req.uri().path().to_string(), origin: origin.clone(), ..Default::default() };
        if let Some(peer) = peer.filter(|_| req.method() == Method::POST) {
            if expected.link_token.is_some() {
                seen.runs_from = peer.program().await;
            }
        }
        seen.browser = match whose_to_look_at(origin.as_deref(), &req) {
            Ok(peer) => peer.is_a_browsers().await,
            Err(known) => known,
        };
        expected.asker = asker_of(origin.as_deref(), false, seen.browser);
        expected.before_unlock = Some(seen);
        return Ok(answer_with_identity(&app, origin.as_deref(), expected, req, next).await);
    }
    // A link token says which connection a request is from only together
    // with the origin it was made from: without one it is not looked up
    // below, and a paused program would go unseen.
    if origin.is_none() && expected.link_token.as_deref().is_some_and(|token| token_is_a_programs(&app, token)) {
        return Err((StatusCode::FORBIDDEN, Json(IpcError { error: "invalid_link_token".into(), description: Some("This link token was not issued for this origin.".into()) })));
    }

    // A program that connected by name: what it may use, whether it is
    // paused, and whether it is still the program the person said yes to.
    if expected.link_token.is_some() {
        crate::programs::end_unused(&app, unix_now());
        let asking = program_of_token(&app.linked_third_party_apps.lock().unwrap(), origin.as_deref(), expected.link_token.as_deref());
        if let Some((key, program)) = asking {
            let path = req.uri().path().to_string();
            if !crate::programs::may_use(&path) {
                return Err(not_for_programs());
            }
            let asks = !matches!(path.as_str(), "/status" | "/link-status" | "/revoke-identity");
            if asks && program.paused {
                return Err(program_paused());
            }
            // It may ask to connect again from where it runs now.
            if !matches!(path.as_str(), "/status" | "/revoke-identity" | "/link-identity") {
                let peer = req.extensions().get::<axum::extract::ConnectInfo<crate::peer_owner::Peer>>().map(|c| c.0.clone());
                let now_at = match peer {
                    Some(peer) => peer.program().await,
                    None => None,
                };
                if crate::programs::moved(program.runs_from.as_deref(), now_at.as_deref()) {
                    return Err(program_moved());
                }
            }
            if asks {
                crate::programs::used(&app, &key, unix_now());
            }
        }
    }

    let by_its_token;
    // Which linked app is asking, settled before any route runs: a token
    // that matches no link is refused everywhere; on the routes that act
    // for a linked app, so is a request that does not say which of several
    // apps it is, or that leaves out a token its link requires.
    {
        let resolution = {
            let linked = app.linked_third_party_apps.lock().unwrap();
            resolve_app(&linked, origin.as_deref(), expected.client_id.as_deref(), expected.link_token.as_deref())
        };
        let for_linked_app = LINKED_APP_ROUTES.contains(&req.uri().path());
        let is_an_app = matches!(resolution, AppResolution::App { .. });
        // A token this Vault issued under ANOTHER identity on this device
        // is not a bad token: the Vault holds a different identity than the
        // one the app is linked under. Saying so (and not "invalid") keeps
        // the app from throwing a good token away.
        if resolution == AppResolution::InvalidToken {
            if let (Some(o), Some(t)) = (origin.as_deref(), expected.link_token.as_deref()) {
                if token_known_under_another_identity(&app, o, t) {
                    return Err(connected_under_another_identity());
                }
            }
            return Err(invalid_link_token());
        }
        let refusal = match resolution {
            AppResolution::TokenRequired if for_linked_app => Some(("link_token_required", "This app's connection needs its link token.")),
            AppResolution::Ambiguous if for_linked_app => Some(("app_ambiguous", "Several apps on this computer share this origin. Send client_id.")),
            _ => None,
        };
        if let Some((error, description)) = refusal {
            return Err((StatusCode::FORBIDDEN, Json(IpcError { error: error.into(), description: Some(description.into()) })));
        }
        by_its_token = expected.link_token.is_some() && is_an_app;
        if is_an_app {
            expected.link_key = link_key_of(&app, origin.as_deref(), expected.link_token.as_deref());
        }
    }

    let browser = match whose_to_look_at(origin.as_deref(), &req) {
        Ok(peer) => peer.is_a_browsers().await,
        Err(known) => known,
    };
    expected.asker = asker_of(origin.as_deref(), by_its_token, browser);
    // What Flowsta's own pages may read, a program that names them may not.
    if is_flowsta_origin(origin.as_deref()) && expected.asker != Asker::Page && matches!(req.uri().path(), "/connections" | "/signatures") {
        return Err((StatusCode::FORBIDDEN, Json(IpcError { error: "tier_forbidden".into(), description: Some("This is for Flowsta pages in a browser.".into()) })));
    }

    Ok(answer_with_identity(&app, origin.as_deref(), expected, req, next).await)
}

/// The route's own answer, with the open identity in a header where the
/// caller may see it.
async fn answer_with_identity(app: &AppState, origin: Option<&str>, expected: ExpectedIdentity, req: axum::extract::Request, next: axum::middleware::Next) -> axum::response::Response {
    let mut resp = REQUEST_EXPECTED_IDENTITY.scope(expected, next.run(req)).await;

    // Read AFTER the handler so lock/unlock calls report their new state.
    let identity = app
        .vault_config
        .lock()
        .unwrap()
        .as_ref()
        .map(|c| c.agent_pub_key.clone());
    // Only for a caller that may see the identity on /status: the header
    // says the same thing.
    if let Some(key) = identity.filter(|_| origin_may_see_identity(app, origin)) {
        if let Ok(val) = axum::http::HeaderValue::from_str(&key) {
            resp.headers_mut().insert("x-flowsta-vault-identity", val);
        }
    }
    resp
}

/// Whether a `Host` header (with or without a port) names this computer:
/// `localhost`, a 127.x.x.x address or `::1`.
fn host_names_this_computer(host: &str) -> bool {
    let a = host.trim();
    let name = if a.starts_with('[') {
        a.split_inclusive(']').next().unwrap_or(a)
    } else {
        a.rsplit_once(':').filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit())).map(|(h, _)| h).unwrap_or(a)
    };
    let h = name.trim_end_matches('.').to_ascii_lowercase();
    h == "localhost" || h == "[::1]" || h.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_loopback())
}

/// The gate itself, as the server mounts it, in front of a handler that
/// reports what the gate handed it.
#[cfg(test)]
mod identity_gate_tests {
    use super::*;
    use tower::ServiceExt;

    const HELD: &str = "uhCAk-the-identity-this-vault-holds";
    const OTHER: &str = "uhCAk-some-other-identity";
    const STRANGER: &str = "https://never-seen.example";

    /// A Vault's folder, locked: with `held`, the marker names its identity.
    fn vault(held: Option<&str>) -> (tempfile::TempDir, Arc<AppState>) {
        let dir = tempfile::tempdir().unwrap();
        if let Some(key) = held {
            let marker = crate::paths::active_identity_path(dir.path());
            std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
            std::fs::write(marker, key).unwrap();
        }
        let app = Arc::new(AppState::new(dir.path().to_path_buf()));
        (dir, app)
    }

    /// What reached the handler: that it ran, whether the identity check
    /// was left for after consent, the client id, and the body as sent.
    async fn seen(body: String) -> Json<serde_json::Value> {
        let e = REQUEST_EXPECTED_IDENTITY.try_with(|e| e.clone()).unwrap_or_default();
        Json(serde_json::json!({ "ran": true, "expected": e.key, "after_consent_only": e.after_consent_only, "client_id": e.client_id, "asker": format!("{:?}", e.asker), "link_key": e.link_key, "body": body }))
    }

    fn router(app: Arc<AppState>) -> Router {
        Router::new()
            .route("/status", get(|| seen(String::new())))
            .route("/sign", post(seen))
            .route("/sign-document", post(seen))
            .route("/connections", get(|| seen(String::new())))
            .layer(axum::middleware::from_fn_with_state(app, identity_gate))
    }

    async fn ask(app: &Arc<AppState>, method: &str, uri: &str, origin: Option<&str>, body: &str) -> (u16, serde_json::Value, bool) {
        let mut req = axum::http::Request::builder().method(method).uri(uri);
        if let Some(o) = origin {
            req = req.header("origin", o);
        }
        let r = router(app.clone()).oneshot(req.body(axum::body::Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = r.status().as_u16();
        let has_identity_header = r.headers().contains_key("x-flowsta-vault-identity");
        let bytes = axum::body::to_bytes(r.into_body(), 65536).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null), has_identity_header)
    }

    fn with_program(app: &Arc<AppState>, paused: bool) {
        app.linked_third_party_apps.lock().unwrap().push(crate::commands::LinkedThirdPartyApp {
            app_name: "Flowsta command line".into(),
            app_agent_pub_key: "uhCAk-a-program".into(),
            linked_at: 1,
            client_id: Some("tool".into()),
            origin: Some(crate::programs::TOOL_ORIGIN.into()),
            companion_client_id: None,
            link_token_hash: Some(link_token_hash("its-token")),
            token_required: true,
            teams_allowed_as: None,
            teams_listed: false,
            seals_allowed: false,
            program: Some(crate::programs::Program { name: "Claude Code".into(), runs_from: None, used_at: unix_now(), paused }),
        });
    }

    #[test]
    fn what_a_program_asks_for_in_the_persons_name_needs_the_password() {
        let none = serde_json::json!({});
        for kind in [RequestKind::SignIn, RequestKind::DocumentSign, RequestKind::RawSign, RequestKind::ProfileUpdate, RequestKind::CellOp, RequestKind::SealAccess, RequestKind::Manifest, RequestKind::SecretUse, RequestKind::SecretSet] {
            assert!(needs_the_person(kind, Asker::Program, &none), "{kind:?}");
            assert!(!needs_the_person(kind, Asker::App, &none) && !needs_the_person(kind, Asker::Page, &none), "{kind:?}");
        }
        assert!(needs_the_person(RequestKind::TeamAccess, Asker::Program, &serde_json::json!({ "change": "Invite @kim?" })));
        for see in [none.clone(), serde_json::json!({ "change": null })] {
            assert!(!needs_the_person(RequestKind::TeamAccess, Asker::Program, &see));
        }
        assert!(!needs_the_person(RequestKind::Link, Asker::Program, &none));
        assert!(!needs_the_person(RequestKind::Link, Asker::Program, &serde_json::json!({ "origin": "yoai://notes" })));
        // Under a site's address, when it is not the site.
        let site = serde_json::json!({ "origin": "https://a.example" });
        assert!(needs_the_person(RequestKind::Link, Asker::Program, &site) && !needs_the_person(RequestKind::Link, Asker::Page, &site));
    }

    /// What a request says of itself does not make it a page or an app.
    #[test]
    fn who_asks_is_found_out_and_not_taken_at_its_word() {
        let tool = Some(crate::programs::TOOL_ORIGIN);
        let site = Some("https://flowsta.com");
        assert_eq!(asker_of(site, false, Some(true)), Asker::Page);
        // A program can keep itself from being looked at: not told is not a browser.
        assert_eq!(asker_of(site, false, None), Asker::Program);
        // Connected under a site's address, it is still not the site.
        assert_eq!(asker_of(site, true, Some(false)), Asker::Program);
        assert_eq!(asker_of(site, true, None), Asker::Program);
        assert_eq!(asker_of(site, true, Some(true)), Asker::Page);
        assert_eq!(asker_of(site, false, Some(false)), Asker::Program, "a program that names a site");
        assert_eq!(asker_of(Some(BROWSER_WITHOUT_ORIGIN), false, Some(true)), Asker::Page);
        assert_eq!(asker_of(Some("yoai://notes"), true, None), Asker::App);
        assert_eq!(asker_of(Some("yoai://notes"), false, None), Asker::Program, "an app that did not show its token");
        assert_eq!(asker_of(Some("http://tauri.localhost"), false, Some(true)), Asker::Program);
        // An app whose window runs from this device: its token says which it is.
        for own in ["http://localhost:3000", "http://127.0.0.1:5173", "http://[::1]:80", "null", "file://"] {
            assert_eq!(asker_of(Some(own), true, Some(false)), Asker::App, "{own}");
            assert_eq!(asker_of(Some(own), true, None), Asker::App, "{own}");
            assert_eq!(asker_of(Some(own), false, Some(false)), Asker::Program, "{own}");
            assert_eq!(asker_of(Some(own), true, Some(true)), Asker::Page, "{own}");
        }
        // A yes remembered for the page is the page's.
        assert!(!silent_signature_allowed(true, false, "http://localhost:3000", Asker::App, Some("k"), Some("k")));
        for site in ["https://localhost.example", "http://127.0.0.1.example", "https://a.example"] {
            assert_eq!(asker_of(Some(site), true, Some(false)), Asker::Program, "{site}");
        }
        for app in [true, false] {
            assert_eq!(asker_of(tool, app, Some(true)), Asker::Program);
        }
        assert_eq!(asker_of(None, false, None), Asker::Program);
        assert_eq!(Asker::default(), Asker::Program, "not settled is not trusted");
    }

    /// The gate says so to the handler, from the connection itself.
    #[tokio::test]
    async fn a_program_that_names_a_site_is_a_program_to_the_handler() {
        let (_dir, app) = vault(Some(HELD));
        let asker = |browser: Option<bool>| {
            let app = app.clone();
            async move {
                let mut req = axum::http::Request::builder().method("POST").uri("/sign-document").header("origin", "https://flowsta.com").body(axum::body::Body::from("{}")).unwrap();
                req.extensions_mut().insert(axum::extract::ConnectInfo(crate::peer_owner::Peer::of_a_browser(browser)));
                let r = router(app).oneshot(req).await.unwrap();
                let bytes = axum::body::to_bytes(r.into_body(), 65536).await.unwrap();
                serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["asker"].as_str().unwrap().to_string()
            }
        };
        assert_eq!(asker(Some(true)).await, "Page");
        assert_eq!(asker(Some(false)).await, "Program");
        assert_eq!(asker(None).await, "Program");
    }

    /// Connected under a site's address, by a token of its own, a program
    /// is still a program, and reads nothing of what Flowsta's pages do.
    #[tokio::test]
    async fn a_token_does_not_make_a_program_the_site_it_names() {
        let (_dir, app) = vault(Some(HELD));
        with_program(&app, false);
        {
            let mut linked = app.linked_third_party_apps.lock().unwrap();
            linked[0].origin = Some("https://login.flowsta.com".into());
            linked[0].program = None;
        }
        let ask_as = |browser: Option<bool>, method: &'static str, path: &'static str| {
            let app = app.clone();
            async move {
                let (uri, body) = if method == "GET" { (format!("{path}?link_token=its-token"), "") } else { (path.to_string(), r#"{"link_token":"its-token"}"#) };
                let mut req = axum::http::Request::builder().method(method).uri(uri).header("origin", "https://login.flowsta.com").body(axum::body::Body::from(body)).unwrap();
                req.extensions_mut().insert(axum::extract::ConnectInfo(crate::peer_owner::Peer::of_a_browser(browser)));
                let r = router(app).oneshot(req).await.unwrap();
                let status = r.status().as_u16();
                let bytes = axum::body::to_bytes(r.into_body(), 65536).await.unwrap();
                (status, serde_json::from_slice::<serde_json::Value>(&bytes).unwrap_or_default()["asker"].as_str().unwrap_or_default().to_string())
            }
        };
        assert_eq!(ask_as(Some(false), "POST", "/sign-document").await, (200, "Program".into()));
        assert_eq!(ask_as(Some(true), "POST", "/sign-document").await, (200, "Page".into()));
        assert_eq!(ask_as(Some(false), "GET", "/connections").await.0, 403);
        assert_eq!(ask_as(Some(true), "GET", "/connections").await.0, 200);
    }

    /// Two requests share a job only when they are one: the same asker, and
    /// the same in everything that is shown, signed or published.
    #[tokio::test]
    async fn a_signature_is_shared_only_by_the_same_request_twice() {
        let (_dir, app) = vault(Some(HELD));
        let req = |extra: serde_json::Value| {
            let mut body = serde_json::json!({ "file_hash": "aa", "commit": true });
            body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            serde_json::from_value::<SignDocumentRequest>(body).unwrap()
        };
        let none = serde_json::json!({});
        assert_eq!(sign_job_key(&req(none.clone()), none.clone()), sign_job_key(&req(none.clone()), none.clone()));
        for other in [
            serde_json::json!({ "comment": "mine" }),
            serde_json::json!({ "intent": "approval" }),
            serde_json::json!({ "label": "a.pdf" }),
            serde_json::json!({ "ai_generation": "full" }),
            serde_json::json!({ "content_rights": { "license": "x" } }),
            serde_json::json!({ "perceptual_hash": { "h": 1 } }),
            serde_json::json!({ "thumbnail": "data:image/png;base64,AA" }),
            serde_json::json!({ "client_id": "another" }),
        ] {
            assert_ne!(sign_job_key(&req(none.clone()), none.clone()), sign_job_key(&req(other.clone()), none.clone()), "{other}");
        }
        let by = |asker: Asker, token: Option<&str>| REQUEST_EXPECTED_IDENTITY.scope(ExpectedIdentity { asker, link_token: token.map(String::from), ..Default::default() }, async { asked_by(&app, Some("yoai://notes")) });
        assert_eq!(by(Asker::App, Some("k")).await, by(Asker::App, Some("k")).await);
        assert_eq!(by(Asker::Program, Some("k")).await, by(Asker::Program, Some("k")).await);
        assert_eq!(by(Asker::Page, None).await, by(Asker::Page, None).await);
        assert_ne!(by(Asker::Program, None).await, by(Asker::Program, None).await, "two that cannot be told apart");
    }

    /// An app that leaves its token out is still asked about as what it
    /// names, so its question goes when the connection does.
    #[test]
    fn an_address_leads_to_its_connection_only_when_there_is_one() {
        let (_dir, app) = vault(Some(HELD));
        with_program(&app, false);
        let tool = Some(crate::programs::TOOL_ORIGIN);
        assert_eq!(link_it_names(&app, tool), None, "the tool's address is every program's");
        let mut one = app.linked_third_party_apps.lock().unwrap()[0].clone();
        one.program = None;
        one.origin = Some("yoai://notes".into());
        one.app_agent_pub_key = "its-key".into();
        app.linked_third_party_apps.lock().unwrap().push(one.clone());
        assert_eq!(link_it_names(&app, Some("yoai://notes")).as_deref(), Some("its-key"));
        assert_eq!(link_it_names(&app, Some("yoai://other")), None);
        assert_eq!(link_it_names(&app, None), None);
        one.app_agent_pub_key = "another".into();
        app.linked_third_party_apps.lock().unwrap().push(one);
        assert_eq!(link_it_names(&app, Some("yoai://notes")), None, "either of two");
    }

    /// What was allowed a connection counts for who shows its token.
    #[tokio::test]
    async fn a_yes_given_before_counts_only_for_who_shows_the_connection() {
        let (_dir, app) = vault(Some(HELD));
        let speaks = |asker: Asker, link_key: Option<&str>, origin: &'static str| {
            let app = app.clone();
            REQUEST_EXPECTED_IDENTITY.scope(ExpectedIdentity { asker, link_key: link_key.map(String::from), ..Default::default() }, async move { speaks_for_its_link(&app, Some(origin)) })
        };
        assert!(speaks(Asker::App, Some("k"), "yoai://notes").await);
        assert!(speaks(Asker::Page, None, "https://a.example").await);
        assert!(!speaks(Asker::Program, None, "yoai://notes").await, "it only names the app");
        assert!(!speaks(Asker::Program, Some("k"), "https://a.example").await, "nor is it the site it connected as");
        assert!(speaks(Asker::Program, Some("k"), crate::programs::TOOL_ORIGIN).await);
        assert!(!speaks(Asker::Program, None, crate::programs::TOOL_ORIGIN).await);
    }

    /// The tool without a name is held to what it offers too: no route of
    /// an app's, with a token or without one.
    #[tokio::test]
    async fn the_tool_reaches_nothing_of_an_apps_by_leaving_its_token_out() {
        let (_dir, app) = vault(Some(HELD));
        with_program(&app, true);
        let tool = Some(crate::programs::TOOL_ORIGIN);
        for body in ["{}", r#"{"client_id":"tool"}"#] {
            let (status, v, _) = ask(&app, "POST", "/sign", tool, body).await;
            assert_eq!((status, v["error"].as_str()), (403, Some("not_for_programs")), "{body}");
        }
        // A paused program does not get past its pause by leaving out where it is from.
        let (status, v, _) = ask(&app, "POST", "/sign-document", None, r#"{"client_id":"tool","link_token":"its-token"}"#).await;
        assert_eq!((status, v["error"].as_str()), (403, Some("invalid_link_token")));
    }

    /// A pause or a removal while a request is being made ready counts.
    #[tokio::test]
    async fn a_connection_that_ended_meanwhile_asks_nothing() {
        let (_dir, app) = vault(Some(HELD));
        with_program(&app, false);
        let key = app.linked_third_party_apps.lock().unwrap()[0].app_agent_pub_key.clone();
        let facts = ExpectedIdentity { link_key: Some(key), ..Default::default() };
        let over = || REQUEST_EXPECTED_IDENTITY.scope(facts.clone(), async { connection_is_over(&app) });
        assert!(!over().await);
        app.linked_third_party_apps.lock().unwrap()[0].program.as_mut().unwrap().paused = true;
        assert!(over().await);
        app.linked_third_party_apps.lock().unwrap().clear();
        assert!(over().await);
        // A request without a token is no connection's.
        assert!(!REQUEST_EXPECTED_IDENTITY.scope(ExpectedIdentity::default(), async { connection_is_over(&app) }).await);
    }

    /// A program reaches what the tool offers and nothing of an app's;
    /// paused, it is told so and nothing runs.
    #[tokio::test]
    async fn a_program_is_held_to_what_it_may_use_and_to_its_pause() {
        let (_dir, app) = vault(Some(HELD));
        with_program(&app, false);
        let tool = Some(crate::programs::TOOL_ORIGIN);
        let body = r#"{"client_id":"tool","link_token":"its-token"}"#;
        let (status, v, _) = ask(&app, "POST", "/sign", tool, body).await;
        assert_eq!((status, v["error"].as_str()), (403, Some("not_for_programs")));
        let (status, v, _) = ask(&app, "POST", "/sign-document", tool, body).await;
        assert_eq!((status, v["ran"].as_bool()), (200, Some(true)));

        app.linked_third_party_apps.lock().unwrap()[0].program.as_mut().unwrap().paused = true;
        let (status, v, _) = ask(&app, "POST", "/sign-document", tool, body).await;
        assert_eq!((status, v["error"].as_str()), (403, Some("program_paused")));
        let (status, _, _) = ask(&app, "GET", "/status?link_token=its-token", tool, "").await;
        assert_eq!(status, 200);
    }

    /// A Vault that was not unlocked since it started: its vault file and
    /// its note are there, its lists are not known.
    fn not_unlocked_yet_vault(paused: bool) -> (tempfile::TempDir, Arc<AppState>) {
        let (dir, app) = vault(Some(HELD));
        std::fs::write(crate::paths::vault_file(dir.path()), "{}").unwrap();
        crate::at_rest::open_for_test(dir.path());
        with_program(&app, paused);
        let program = app.linked_third_party_apps.lock().unwrap()[0].clone();
        app.linked_third_party_apps.lock().unwrap().push(crate::commands::LinkedThirdPartyApp {
            app_name: "Notes".into(),
            app_agent_pub_key: "uhCAk-an-app".into(),
            client_id: Some("notes".into()),
            origin: Some("yoai://notes".into()),
            link_token_hash: Some(link_token_hash("app-token")),
            program: None,
            ..program
        });
        app.save_linked_apps();
        crate::at_rest::close(dir.path());
        (dir, Arc::new(AppState::new(app.data_dir.clone())))
    }

    #[tokio::test]
    async fn before_the_first_unlock_an_app_hears_locked_and_never_that_it_is_not_connected() {
        let (_dir, app) = not_unlocked_yet_vault(false);
        assert!(!app.connections_known() && app.linked_third_party_apps.lock().unwrap().is_empty());
        let notes = Some("yoai://notes");
        for body in ["{}", r#"{"link_token":"app-token"}"#] {
            let (status, v, _) = ask(&app, "POST", "/sign", notes, body).await;
            assert_eq!((status, v["error"].as_str()), (403, Some("vault_locked")), "{body}");
        }
        // A token it has no note of is not called invalid yet.
        let (status, v, _) = ask(&app, "POST", "/sign", notes, r#"{"link_token":"not-one-of-ours"}"#).await;
        assert_eq!((status, v["error"].as_str()), (403, Some("vault_locked")));
        // What can wait for the unlock goes on.
        let (status, v, _) = ask(&app, "POST", "/sign-document", notes, r#"{"link_token":"app-token"}"#).await;
        assert_eq!((status, v["ran"].as_bool()), (200, Some(true)));
        // Who holds its token may ask which identity is here; its origin alone is not enough.
        assert!(!origin_may_see_identity(&app, notes));
        let facts = ExpectedIdentity { link_token: Some("app-token".into()), ..Default::default() };
        assert!(REQUEST_EXPECTED_IDENTITY.scope(facts, async { origin_may_see_identity(&app, notes) }).await);
    }

    /// From the key being there to the lists being read, they are not known,
    /// and what is in memory is not written over them.
    #[tokio::test]
    async fn while_the_lists_are_read_nobody_is_told_they_are_not_connected() {
        let (dir, app) = not_unlocked_yet_vault(false);
        crate::at_rest::open_for_test(dir.path());
        {
            let _reading = app.lists_are_being_read();
            assert!(!app.connections_known());
            let (status, v, _) = ask(&app, "POST", "/sign", Some("yoai://notes"), r#"{"link_token":"app-token"}"#).await;
            assert_eq!((status, v["error"].as_str()), (403, Some("vault_locked")));
            app.save_linked_apps();
            assert!(crate::at_rest::known_links(dir.path()).unwrap().has_token("yoai://notes", &link_token_hash("app-token")));
        }
        app.repoint_root(dir.path());
        assert!(app.connections_known());
        assert_eq!(app.linked_third_party_apps.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn what_waited_through_the_first_unlock_is_asked_about_then() {
        for (paused, token, origin, want) in [
            (false, "its-token", crate::programs::TOOL_ORIGIN, None),
            (true, "its-token", crate::programs::TOOL_ORIGIN, Some("program_paused")),
            (false, "gone", "yoai://notes", Some("invalid_link_token")),
            (false, "app-token", "yoai://notes", None),
        ] {
            let (dir, app) = not_unlocked_yet_vault(paused);
            let seen = SeenAtTheGate { path: "/sign-document".into(), origin: Some(origin.into()), ..Default::default() };
            let facts = ExpectedIdentity { link_token: Some(token.into()), before_unlock: Some(seen), ..Default::default() };
            crate::at_rest::open_for_test(dir.path());
            app.repoint_root(dir.path());
            let (answer, asker, over) = REQUEST_EXPECTED_IDENTITY
                .scope(facts, async { (check_connection_after_unlock(&app, Some(origin)).err().map(|(_, Json(e))| e.error), facts_now(&app).asker, connection_is_over(&app)) })
                .await;
            assert_eq!(answer.as_deref(), want, "{token}, paused: {paused}");
            assert_eq!(asker, if token == "app-token" { Asker::App } else { Asker::Program }, "{token}");
            assert_eq!(over, want.is_some(), "{token}, paused: {paused}");
        }
    }

    /// Ninety days without use and the token opens nothing.
    #[tokio::test]
    async fn a_program_not_used_for_ninety_days_is_no_longer_connected() {
        let (_dir, app) = vault(Some(HELD));
        with_program(&app, false);
        app.linked_third_party_apps.lock().unwrap()[0].program.as_mut().unwrap().used_at = unix_now() - crate::programs::UNUSED_SECS;
        let (status, v, _) = ask(&app, "POST", "/sign-document", Some(crate::programs::TOOL_ORIGIN), r#"{"link_token":"its-token"}"#).await;
        assert_eq!((status, v["error"].as_str()), (403, Some("invalid_link_token")));
        assert!(app.linked_third_party_apps.lock().unwrap().is_empty());
    }

    /// A request that names no identity passes, its body untouched.
    #[tokio::test]
    async fn a_request_that_expects_no_identity_passes_through() {
        let (_dir, app) = vault(Some(HELD));
        let (status, v, _) = ask(&app, "GET", "/status", None, "").await;
        assert_eq!((status, v["ran"].as_bool()), (200, Some(true)));
        assert!(v["expected"].is_null());
        let sent = r#"{"client_id":"an_app","payload":"kept as sent"}"#;
        let (status, v, _) = ask(&app, "POST", "/sign", None, sent).await;
        assert_eq!(status, 200);
        assert_eq!(v["body"], sent, "the handler reads the body the caller sent");
        assert_eq!(v["client_id"], "an_app");
    }

    /// A caller entitled to the answer (a local program here) is refused
    /// at entry when this Vault holds another identity: the handler never
    /// runs. In a body and in a query string alike.
    #[tokio::test]
    async fn an_entitled_caller_expecting_another_identity_is_refused_at_entry() {
        let (_dir, app) = vault(Some(HELD));
        let (status, v, _) = ask(&app, "POST", "/sign", None, &format!(r#"{{"expected_identity":"{OTHER}"}}"#)).await;
        assert_eq!((status, v["error"].as_str()), (409, Some("identity_mismatch")));
        assert!(v["ran"].is_null(), "the handler did not run");
        let (status, v, _) = ask(&app, "GET", &format!("/status?expected_identity={OTHER}"), None, "").await;
        assert_eq!((status, v["error"].as_str()), (409, Some("identity_mismatch")));
        // The identity it holds: through, checked at entry.
        for (method, uri, body) in [("POST", "/sign".to_string(), format!(r#"{{"expected_identity":"{HELD}"}}"#)), ("GET", format!("/status?expected_identity={HELD}"), String::new())] {
            let (status, v, _) = ask(&app, method, &uri, None, &body).await;
            assert_eq!((status, v["ran"].as_bool(), v["after_consent_only"].as_bool()), (200, Some(true), Some(false)), "{method} {uri}");
        }
    }

    /// A Vault with no identity cannot confirm one: refused, not let through.
    #[tokio::test]
    async fn an_expectation_no_identity_can_meet_is_refused() {
        let (_dir, app) = vault(None);
        let (status, v, _) = ask(&app, "GET", &format!("/status?expected_identity={HELD}"), None, "").await;
        assert_eq!((status, v["error"].as_str()), (409, Some("identity_unconfirmed")));
    }

    /// A website this Vault has no history with is not told at entry
    /// whether its guess is right: a right and a wrong guess get the same
    /// answer, and the handler is told the check waits for consent.
    #[tokio::test]
    async fn a_strangers_guess_is_not_answered_at_entry() {
        let (_dir, app) = vault(Some(HELD));
        let right = ask(&app, "GET", &format!("/status?expected_identity={HELD}"), Some(STRANGER), "").await;
        let wrong = ask(&app, "GET", &format!("/status?expected_identity={OTHER}"), Some(STRANGER), "").await;
        assert_eq!(right.0, 200);
        assert_eq!(wrong.0, 200);
        assert_eq!(right.1["after_consent_only"], true);
        assert_eq!(wrong.1["after_consent_only"], true);
        assert_eq!((right.0, right.2), (wrong.0, wrong.2), "status and headers do not tell the two apart");
        assert!(!right.2 && !wrong.2, "and no identity header for a stranger");
        let (status, v, _) = ask(&app, "POST", "/sign", Some(STRANGER), &format!(r#"{{"expected_identity":"{OTHER}"}}"#)).await;
        assert_eq!((status, v["after_consent_only"].as_bool()), (200, Some(true)));
    }

    /// A link token this Vault never issued is refused on every route,
    /// before the handler.
    #[tokio::test]
    async fn a_token_this_vault_never_issued_is_refused() {
        let (_dir, app) = vault(Some(HELD));
        let (status, v, _) = ask(&app, "GET", "/status?client_id=an_app&link_token=made-up", Some("tauri://localhost"), "").await;
        assert_eq!((status, v["error"].as_str()), (403, Some("invalid_link_token")));
        assert!(v["ran"].is_null());
    }
}

#[cfg(test)]
mod linked_app_tests {
    use super::*;
    use crate::commands::LinkedThirdPartyApp;

    fn link(name: &str, key: &str, client: &str, origin: Option<&str>, token: Option<&str>, required: bool) -> LinkedThirdPartyApp {
        LinkedThirdPartyApp {
            app_name: name.into(),
            app_agent_pub_key: key.into(),
            linked_at: 1,
            client_id: Some(client.into()),
            origin: origin.map(String::from),
            companion_client_id: None,
            link_token_hash: token.map(link_token_hash),
            token_required: required,
            teams_allowed_as: None,
            teams_listed: false,
            seals_allowed: false,
            program: None,
        }
    }
    fn app(c: &str) -> AppResolution {
        AppResolution::App { client_id: c.into() }
    }
    const SHELL: &str = "tauri://localhost";

    #[test]
    fn one_app_on_an_origin_is_that_app_as_it_always_was() {
        let linked = vec![link("ProofPoll", "k1", "pp", Some(SHELL), None, false), link("Your Own AI", "k2", "yoai", Some("yoai://app"), None, false)];
        assert_eq!(resolve_app(&linked, Some(SHELL), None, None), app("pp"));
        assert_eq!(resolve_app(&linked, Some("yoai://app"), None, None), app("yoai"));
        assert_eq!(resolve_app(&linked, Some("https://other.example"), None, None), AppResolution::Unlinked);
        assert_eq!(resolve_app(&linked, None, None, None), AppResolution::Unlinked);
        // Two installs of one app (two keys, one client) are still one app.
        let two = vec![link("ProofPoll", "k1", "pp", Some(SHELL), None, false), link("ProofPoll", "k3", "pp", Some(SHELL), None, false)];
        assert_eq!(resolve_app(&two, Some(SHELL), None, None), app("pp"));
        // A request that names another client than the origin's one app is
        // still that one app: the route's own client_id check then refuses it.
        assert_eq!(resolve_app(&linked, Some(SHELL), Some("someone-else"), None), app("pp"));
        // A link made with no origin can be reached from none.
        let no_origin = vec![link("Tool", "k9", "tool", None, None, false)];
        assert_eq!(resolve_app(&no_origin, Some(SHELL), None, None), AppResolution::Unlinked);
    }

    #[test]
    fn two_apps_on_one_origin_are_never_resolved_to_the_first() {
        let linked = vec![link("First", "k1", "first", Some(SHELL), None, false), link("Second", "k2", "second", Some(SHELL), None, false)];
        assert_eq!(resolve_app(&linked, Some(SHELL), None, None), AppResolution::Ambiguous, "no first-match");
        assert_eq!(resolve_app(&linked, Some(SHELL), Some("second"), None), app("second"));
        assert_eq!(resolve_app(&linked, Some(SHELL), Some("first"), None), app("first"));
        assert_eq!(resolve_app(&linked, Some(SHELL), Some("neither"), None), AppResolution::Ambiguous);
    }

    #[test]
    fn a_link_token_names_its_app_and_a_wrong_one_is_refused() {
        let linked = vec![
            link("First", "k1", "first", Some(SHELL), Some("token-one"), true),
            link("Second", "k2", "second", Some(SHELL), Some("token-two"), false),
        ];
        assert_eq!(resolve_app(&linked, Some(SHELL), None, Some("token-one")), app("first"));
        assert_eq!(resolve_app(&linked, Some(SHELL), Some("first"), Some("token-two")), app("second"), "the token decides, not the name the request gives itself");
        assert_eq!(resolve_app(&linked, Some(SHELL), None, Some("nobody's")), AppResolution::InvalidToken);
        assert_eq!(resolve_app(&linked, Some("https://elsewhere.example"), None, Some("token-one")), AppResolution::InvalidToken, "a token is good only from the origin its link was made from");
        // First asked for its link to need the token; Second did not.
        assert_eq!(resolve_app(&linked, Some(SHELL), Some("first"), None), AppResolution::TokenRequired);
        assert_eq!(resolve_app(&linked, Some(SHELL), Some("second"), None), app("second"));
        // Alone on its origin, a link that needs its token still needs it.
        let alone = vec![link("First", "k1", "first", Some(SHELL), Some("token-one"), true)];
        assert_eq!(resolve_app(&alone, Some(SHELL), None, None), AppResolution::TokenRequired);
        assert_eq!(resolve_app(&alone, Some(SHELL), None, Some("token-one")), app("first"));
    }

    #[test]
    fn an_app_unlinks_only_its_own_link() {
        let linked = vec![
            link("ProofPoll", "k1", "pp", Some(SHELL), Some("token-one"), true),
            link("Old app", "k2", "old", Some("https://old.example"), None, false),
        ];
        assert_eq!(own_link_index(&linked, Some(SHELL), "k1", Some("token-one")), Some(0));
        assert_eq!(own_link_index(&linked, Some(SHELL), "k1", None), None, "a link that needs its token is not dropped on a key anyone can know");
        assert_eq!(own_link_index(&linked, Some(SHELL), "k2", Some("token-one")), Some(0), "the token names the link; the key in the body does not redirect it");
        assert_eq!(own_link_index(&linked, Some("https://old.example"), "k2", None), Some(1), "an app on an older SDK: its own origin and key");
        assert_eq!(own_link_index(&linked, Some("https://evil.example"), "k2", None), None, "another site");
        assert_eq!(own_link_index(&linked, Some("https://login.flowsta.com"), "k2", None), None, "no site of ours either");
        assert_eq!(own_link_index(&linked, None, "k2", None), None);
        assert_eq!(own_link_index(&linked, Some("https://old.example"), "k2", Some("wrong")), None);
    }

    #[test]
    fn only_a_program_on_this_computer_may_leave_a_request_waiting() {
        assert!(may_keep(Some("flowsta-cli://tool")));
        assert!(may_keep(Some("tauri://localhost")));
        assert!(may_keep(Some("http://tauri.localhost")));
        assert!(!may_keep(Some("https://example.org")), "a web page");
        assert!(!may_keep(Some("http://localhost:7331")), "http is a browser's origin");
        assert!(!may_keep(Some(BROWSER_WITHOUT_ORIGIN)));
        assert!(!may_keep(Some("")));
        assert!(!may_keep(None));
    }

    #[test]
    fn a_kept_request_is_signed_only_by_the_identity_it_was_put_to() {
        assert!(same_identity_as_asked(Some("uhCAkA"), Some("uhCAkA")));
        assert!(!same_identity_as_asked(Some("uhCAkA"), Some("uhCAkB")), "someone else unlocked");
        assert!(!same_identity_as_asked(None, Some("uhCAkA")), "not known when asked");
        assert!(!same_identity_as_asked(Some("uhCAkA"), None));
    }

    #[test]
    fn a_kept_job_is_held_for_its_day_and_cannot_be_guessed() {
        let jobs = OpJobs::default();
        let (plain, _) = jobs.create_or_join("sign", "a");
        let (kept, joined) = jobs.create_or_join_for("sign", "b", Some(KEEP_SECS));
        assert!(!joined);
        assert!(kept.len() >= plain.len() + 20, "a kept job's id is long: {kept}");
        assert_eq!(jobs.create_or_join_for("sign", "b", Some(KEEP_SECS)), (kept.clone(), true), "asked twice: the same job");
        {
            let mut inner = jobs.inner.lock().unwrap();
            // Eleven minutes on: the plain job is forgotten, the kept one is not.
            for job in inner.jobs.values_mut() {
                job.updated_at -= 11 * 60;
            }
            OpJobs::prune(&mut inner);
            assert!(!inner.jobs.contains_key(&plain));
            assert!(inner.jobs.contains_key(&kept));
            // A day and a minute on: gone.
            inner.jobs.get_mut(&kept).unwrap().updated_at -= KEEP_SECS as i64;
            OpJobs::prune(&mut inner);
            assert!(inner.jobs.is_empty());
        }
    }

    #[test]
    fn a_registered_app_links_only_from_an_origin_its_maker_listed() {
        let none: Vec<String> = vec![];
        assert_eq!(registered_origin(&none, Some("https://anything.example")), None, "nothing registered: nothing to hold it to");
        let listed = vec!["https://app.example.org".to_string(), "tauri://localhost".to_string()];
        assert_eq!(registered_origin(&listed, Some("https://app.example.org")), Some(true));
        assert_eq!(registered_origin(&listed, Some("HTTPS://APP.example.org/")), Some(true));
        assert_eq!(registered_origin(&listed, Some("tauri://localhost")), Some(true));
        assert_eq!(registered_origin(&listed, Some("https://evil.example")), Some(false));
        assert_eq!(registered_origin(&listed, Some("https://app.example.org.evil.example")), Some(false));
        assert_eq!(registered_origin(&listed, None), Some(false));
    }

    #[test]
    fn a_desktop_shell_is_not_a_browser_and_a_token_is_fresh_each_time() {
        assert!(is_browser_origin("https://example.org"));
        assert!(is_browser_origin("http://localhost:7331"));
        assert!(!is_browser_origin("http://tauri.localhost"), "Windows' desktop shell origin");
        assert!(!is_browser_origin("http://TAURI.localhost"));
        assert!(!is_browser_origin("tauri://localhost"));
        assert!(!is_browser_origin("yoai://app"));
        let (a, b) = (mint_link_token(), mint_link_token());
        assert_eq!(a.len(), 43);
        assert_ne!(a, b);
        assert_eq!(link_token_hash(&a).len(), 64);
        assert_eq!(query_value("a=1&link_token=ab%2Bc&client_id=x", "link_token").as_deref(), Some("ab+c"));
        assert_eq!(query_value("client_id=", "client_id"), None);
    }
}

#[cfg(test)]
mod caller_tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(axum::http::HeaderName::from_bytes(k.as_bytes()).unwrap(), axum::http::HeaderValue::from_str(v).unwrap());
        }
        h
    }

    #[test]
    fn an_app_in_a_loop_is_answered_only_so_often_and_again_a_minute_later() {
        let mut pace = Pace::default();
        let start = std::time::Instant::now();
        let at = |secs: u64| start + std::time::Duration::from_secs(secs);
        assert!((0..3).all(|_| pace.takes("seal_check a", 3, at(0))));
        assert!(!pace.takes("seal_check a", 3, at(30)), "the fourth in a minute is refused");
        assert!(pace.takes("seal_check b", 3, at(30)) && pace.takes("teams a", 3, at(30)), "another app, and another route, are counted apart");
        assert!(pace.takes("seal_check a", 3, at(61)), "a minute on it is answered again");
        assert_eq!((a_minute_for("seal_check"), a_minute_for("team_check"), a_minute_for("sign")), (Some(120), Some(600), None));
    }

    #[test]
    fn an_app_asks_what_people_could_do_only_about_its_own_powers_and_so_much_at_once() {
        let record = |power: Option<&str>, at: &str, not_before: usize| -> crate::team_home::Made {
            serde_json::from_value(serde_json::json!({ "who": "did:flowsta:uA", "power": power, "at": at, "made": 1, "generation": 1, "not_before": vec!["x"; not_before] })).unwrap()
        };
        let asked = |records: &[crate::team_home::Made]| could_be_asked("polls", records);
        assert!(asked(&[record(Some("app:polls:vote"), "a", 4), record(None, "a", 0)]));
        for wrong in [record(Some("app:notes:pin"), "a", 0), record(Some("app:pollsters:vote"), "a", 0), record(Some("read"), "a", 0), record(None, "", 0), record(None, &"a".repeat(201), 0), record(None, "a", 5)] {
            assert!(!asked(&[wrong]));
        }
        assert!(!asked(&[]) && asked(&vec![record(None, "a", 0); 500]) && !asked(&vec![record(None, "a", 0); 501]));
    }

    #[test]
    fn a_browser_request_without_an_origin_is_a_page_not_a_local_program() {
        assert_eq!(extract_origin(&headers(&[])), None, "a local program");
        assert_eq!(extract_origin(&headers(&[("origin", "https://example.org")])).as_deref(), Some("https://example.org"));
        assert_eq!(extract_origin(&headers(&[("sec-fetch-site", "cross-site"), ("sec-fetch-mode", "no-cors")])).as_deref(), Some(BROWSER_WITHOUT_ORIGIN));
        assert_eq!(extract_origin(&headers(&[("sec-fetch-dest", "image")])).as_deref(), Some(BROWSER_WITHOUT_ORIGIN));
        // Node's built-in fetch: the mode alone, no site and no destination.
        assert_eq!(extract_origin(&headers(&[("sec-fetch-mode", "cors"), ("user-agent", "node")])), None, "a Node program is a local program");
        assert_eq!(extract_origin(&headers(&[("sec-fetch-site", "cross-site")])).as_deref(), Some(BROWSER_WITHOUT_ORIGIN));
        assert_eq!(extract_origin(&headers(&[("origin", "tauri://localhost"), ("sec-fetch-site", "cross-site")])).as_deref(), Some("tauri://localhost"), "a stated origin stands");
        // The stand-in is no Flowsta origin and can match no link.
        assert!(!is_flowsta_origin(Some(BROWSER_WITHOUT_ORIGIN)));
    }

    #[test]
    fn each_origin_gets_its_own_instance_id_and_a_local_program_the_real_one() {
        let real = "0123456789abcdef";
        assert_eq!(instance_id_for(real, None), real);
        assert_eq!(instance_id_for(real, Some("")), real);
        let a = instance_id_for(real, Some("https://a.example"));
        let b = instance_id_for(real, Some("https://b.example"));
        assert_eq!(a.len(), 16);
        assert!(a != real && b != real && a != b);
        assert_eq!(a, instance_id_for(real, Some("https://a.example")), "steady for one origin");
        assert_ne!(a, instance_id_for("fedcba9876543210", Some("https://a.example")), "a new process, a new id");
    }

    #[test]
    fn an_origin_is_known_under_an_identity_from_that_identitys_own_files() {
        let dir = std::env::temp_dir().join(format!("fv-known-{}-{}", std::process::id(), unix_now()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!origin_known_in_root(&dir, "yoai://app"), "no files yet");
        std::fs::write(
            crate::paths::store_path(&dir, crate::paths::LINKED_APPS),
            r#"[{"app_name":"A","app_agent_pub_key":"k1","linked_at":1,"client_id":"c1","origin":"yoai://app"}]"#,
        )
        .unwrap();
        std::fs::write(crate::paths::store_path(&dir, crate::paths::APPROVED_SITES), r#"["https://remembered.example"]"#).unwrap();
        assert!(origin_known_in_root(&dir, "yoai://app"), "a linked app's origin");
        assert!(origin_known_in_root(&dir, "https://remembered.example"), "a remembered site");
        assert!(!origin_known_in_root(&dir, "https://other.example"));
        assert!(!origin_known_in_root(&dir.join("missing"), "yoai://app"), "an identity that is not on this device");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod addressed_here_tests {
    use super::host_names_this_computer as here;

    #[test]
    fn only_a_loopback_name_or_address_names_this_computer() {
        for ok in ["127.0.0.1:27777", "127.0.0.1", "localhost:27778", "LOCALHOST:27777", "localhost.", "[::1]:27777", "127.0.0.2:27777"] {
            assert!(here(ok), "{ok}");
        }
        for no in ["example.org:27777", "example.org", "127.0.0.1.example.org:27777", "localhost.example.org:27777", "192.168.1.20:27777", "0.0.0.0:27777", "", "flowsta.com"] {
            assert!(!here(no), "{no}");
        }
    }
}

/// Refuse every request from another account on this computer
/// (`peer_owner`). Outside the identity gate so a refused caller learns
/// nothing - not even the identity header; inside CORS so the page can read
/// the refusal and look for its own Vault instead.
async fn owner_guard(
    axum::extract::ConnectInfo(peer): axum::extract::ConnectInfo<crate::peer_owner::Peer>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Result<axum::response::Response, (StatusCode, Json<IpcError>)> {
    // The request must be addressed to this computer by a loopback name
    // or address: a page that reached this port under a name of its own is
    // not a page on another site (whose origin the routes judge), and not
    // a local program either.
    let here = req
        .headers()
        .get(axum::http::header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(host_names_this_computer)
        // HTTP/1.0 sends none: a program, never a browser.
        .unwrap_or(true);
    if !here {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "not_addressed_here".into(),
                description: Some("Flowsta Vault answers at 127.0.0.1 or localhost.".into()),
            }),
        ));
    }
    // Browsers put an Origin on every POST. One that arrives marked as a
    // browser's and without it is not a request any page of ours makes.
    if req.method() == Method::POST && extract_origin(req.headers()).as_deref() == Some(BROWSER_WITHOUT_ORIGIN) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError { error: "origin_required".into(), description: Some("A page must send its Origin.".into()) }),
        ));
    }
    if peer.verdict().await == crate::peer_owner::Verdict::Other {
        return Err((
            StatusCode::FORBIDDEN,
            Json(IpcError {
                error: "other_user".into(),
                description: Some(
                    "This Vault belongs to another account on this device.".into(),
                ),
            }),
        ));
    }
    Ok(next.run(req).await)
}

pub async fn start_ipc_server(
    app_state: Arc<AppState>,
    app_handle: tauri::AppHandle,
) -> Result<u16, String> {
    let ipc_state = Arc::new(IpcState {
        instance_id: mint_instance_id(),
        app_state,
        app_handle,
        op_jobs: OpJobs::default(),
    });

    // CORS: deliberately permissive. Third-party desktop apps use varied
    // Tauri/Electron custom origins and we can't enumerate them ahead of time.
    // Security relies on the in-handler `origin_to_client_id` check that gates
    // sensitive operations on the caller being a user-approved linked app.
    // CORS here is defense-in-depth, not the primary control.
    let cors = CorsLayer::new()
        .allow_origin(tower_http::cors::Any)
        .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers([
            axum::http::header::CONTENT_TYPE,
            axum::http::header::ACCEPT,
        ])
        .max_age(std::time::Duration::from_secs(3600));

    // Written at bind: a second launch of this same install reads it and
    // hands over to this one (`instance_guard::running_vault_of`).
    let port_file = crate::paths::ipc_port_path(&ipc_state.app_state.data_dir);
    let instance_id = ipc_state.instance_id.clone();

    let app = Router::new()
        .route("/status", get(status_handler))
        .route("/show", post(show_handler))
        .route("/sign", post(sign_handler))
        .route("/sign-node-manifest", post(sign_node_manifest_handler))
        .route("/sign-release-manifest", post(sign_release_manifest_handler))
        .route("/authenticate", post(authenticate_handler))
        .route("/link-identity", post(link_identity_handler))
        .route("/sign-document", post(sign_document_handler))
        .route("/profile-update", post(profile_update_handler))
        .route("/revoke-signature", post(revoke_signature_handler))
        .route("/set-thumbnail", post(set_thumbnail_handler))
        .route("/op-status/:job_id", get(op_status_handler))
        .route("/signatures", get(signatures_handler))
        .route("/connections", get(connections_handler))
        .route("/revoke-identity", post(revoke_identity_handler))
        .route("/link-status", get(link_status_handler))
        // Backups can be up to MAX_BACKUP_SIZE (50 MB); override the global cap
        // for this one route so large backups aren't silently rejected.
        .route(
            "/backup",
            post(backup_handler).layer(DefaultBodyLimit::max(55 * 1024 * 1024)),
        )
        .route("/backup/limits", get(backup_limits_handler))
        .route("/backup/list", get(backup_list_handler))
        .route("/devices", get(devices_handler))
        .route("/teams", get(teams_handler))
        .route("/team-space", post(team_space_handler))
        .route("/team-past", post(team_past_handler))
        .route("/team-copy", post(team_copy_handler).layer(DefaultBodyLimit::max(71 * 1024 * 1024)))
        .route("/team-left", post(team_left_handler))
        .route("/team-list", get(team_list_handler))
        .route("/team-change", post(team_change_handler))
        .route("/team-check", post(team_check_handler))
        .route("/team-could", post(team_could_handler))
        .route("/seal", post(seal_handler))
        .route("/seal-check", post(seal_check_handler))
        .route("/team-secret/run", post(team_secret_run_handler))
        .route("/team-secret/set", post(team_secret_set_handler))
        .route("/team-secret/check", post(team_secret_check_handler))
        .route("/agreements/propose", post(agreement_propose_handler))
        .route("/agreements/status", get(agreement_status_handler))
        .route("/agreements/export", get(agreement_export_handler))
        .route("/backup/retrieve", post(backup_retrieve_handler))
        .route("/backup/delete", post(backup_delete_handler))
        .route("/app-secret", post(app_secret_handler))
        // Dev-only harness endpoints: 404 unless the auto-approve flag is
        // active in a debug build (never active in release).
        .route("/dev/status", get(dev_status_handler))
        .route("/dev/identity", get(dev_identity_handler))
        .route("/dev/sealed", get(dev_sealed_handler))
        .route("/dev/devices", post(dev_devices_handler))
        .route("/dev/lock", post(dev_lock_handler))
        .route("/dev/unlock", post(dev_unlock_handler))
        .route("/dev/setup-legacy-vault", post(dev_setup_legacy_handler))
        .route("/dev/setup-identity", post(dev_setup_identity_handler))
        .route("/dev/remember-origin", post(dev_remember_origin_handler))
        .route("/dev/confirm-email", post(dev_confirm_email_handler))
        .route("/dev/run-upgrade", post(dev_run_upgrade_handler))
        .route("/dev/unlock-with-password", post(dev_unlock_pw_handler))
        .route("/dev/change-password", post(dev_change_password_handler))
        .route("/dev/identities", get(dev_identities_handler))
        .route("/dev/select-identity", post(dev_select_identity_handler))
        .route("/dev/claim", post(dev_claim_handler))
        .route("/dev/username", post(dev_username_handler))
        .route("/dev/findable", get(dev_findable_handler).post(dev_set_findable_handler))
        .route("/dev/find-person", post(dev_find_person_handler))
        .route("/dev/agreement", post(dev_agreement_handler))
        .route("/dev/reset", post(dev_reset_handler))
        .route("/dev/erase-device", post(dev_erase_device_handler))
        .route("/dev/stop-for-update", post(dev_stop_for_update_handler))
        // Global body cap (8 MB) - generous for base64 images/thumbnails/sign
        // payloads, bounds loopback-DoS amplification. /backup opts into a
        // larger limit above. Was axum's implicit 2 MB default (which also
        // silently broke large backups).
        .layer(DefaultBodyLimit::max(8 * 1024 * 1024))
        // Identity header on every response + the expected_identity gate on
        // every request that carries it.
        .layer(axum::middleware::from_fn_with_state(
            ipc_state.app_state.clone(),
            identity_gate,
        ))
        // Only this computer account's own processes get past here.
        .layer(axum::middleware::from_fn(owner_guard))
        // Outermost, so every answer (a refusal too) carries CORS headers.
        .layer(cors)
        .with_state(ipc_state);

    // Try ports in sequence
    for port in [27777, 27778, 27779] {
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let mut bound = tokio::net::TcpListener::bind(addr).await;
        if let Err(e) = &bound {
            log::warn!("Port {} unavailable: {}", port, e);
            // A Vault of ours that stayed behind and no longer answers is
            // ended, and this start takes the port; anything else keeps it.
            let ended = tokio::task::spawn_blocking(move || crate::instance_guard::end_vault_left_behind(port)).await.unwrap_or(false);
            if ended {
                bound = tokio::net::TcpListener::bind(addr).await;
            }
        }
        match bound {
            Ok(listener) => {
                log::info!("IPC server listening on http://127.0.0.1:{}", port);
                if let Err(e) = std::fs::write(&port_file, format!("{}\n{}\n", port, instance_id)) {
                    log::warn!("[instance] the port file was not written: {}", e);
                }
                spawn_with_identity(async move {
                    let svc = app.into_make_service_with_connect_info::<crate::peer_owner::Peer>();
                    if let Err(e) = axum::serve(listener, svc).await {
                        log::error!("IPC server error: {}", e);
                    }
                });
                return Ok(port);
            }
            Err(_) => {}
        }
    }

    Err("All IPC ports (27777-27779) are unavailable".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_a_client_id_shaped_like_one_is_asked_about() {
        for id in ["flowsta_app_6a1d", "flowsta", "a.b-c_d"] {
            assert!(super::client_id_shaped(id), "{id}");
        }
        for id in ["", "flowsta_app_6a1d&x=1", "a b", "a/b", "a?b", "a#b", "a%20b", &"x".repeat(129)] {
            assert!(!super::client_id_shaped(id), "{id}");
        }
    }

    use super::{expected_identity_matches, is_flowsta_origin, OpJobs};

    #[test]
    fn expected_identity_comes_out_of_a_query_string() {
        use super::expected_identity_from_query as q;
        assert_eq!(q("expected_identity=uhCAkabc").as_deref(), Some("uhCAkabc"));
        assert_eq!(q("a=1&expected_identity=uhCAk%2Babc&b=2").as_deref(), Some("uhCAk+abc"));
        assert_eq!(q("expected_identity="), None);
        assert_eq!(q("other=uhCAkabc"), None);
    }

    #[test]
    fn expected_identity_compares_through_bytes() {
        // The same 39-byte key in both wild encodings.
        let mut raw = [0u8; 39];
        raw[0] = 0x84;
        raw[1] = 0x20;
        raw[2] = 0x24;
        for (i, b) in raw.iter_mut().enumerate().skip(3) {
            *b = i as u8;
        }
        let key32: [u8; 32] = raw[3..35].try_into().unwrap();
        // construct_agent_pub_key_* derive the full key from the ed25519
        // part, so build both encodings from the same 32 bytes instead.
        let canonical = crate::key_derivation::construct_agent_pub_key_string(&key32);
        let full = crate::key_derivation::construct_agent_pub_key_bytes(&key32);
        let hybrid = format!("uhCAk{}", bs58::encode(&full).into_string());

        assert!(expected_identity_matches(&canonical, &hybrid));
        assert!(expected_identity_matches(&canonical, &canonical));
        // The same key with another place in the network is the same identity.
        let mut elsewhere = full;
        elsewhere[35..].fill(7);
        assert!(expected_identity_matches(&format!("uhCAk{}", bs58::encode(&elsewhere).into_string()), &canonical));

        let other32 = [9u8; 32];
        let other = crate::key_derivation::construct_agent_pub_key_string(&other32);
        assert!(!expected_identity_matches(&canonical, &other));

        // Undecodable strings only match exactly.
        assert!(expected_identity_matches("garbage", "garbage"));
        assert!(!expected_identity_matches("garbage", &canonical));
    }

    #[test]
    fn test_job_coalescing() {
        let jobs = OpJobs::default();

        // Identical in-flight request joins the same job.
        let (a, joined_a) = jobs.create_or_join("sign", "sign|abc|true|");
        let (b, joined_b) = jobs.create_or_join("sign", "sign|abc|true|");
        assert!(!joined_a);
        assert!(joined_b);
        assert_eq!(a, b);

        // A different request gets its own job.
        let (c, joined_c) = jobs.create_or_join("sign", "sign|def|true|");
        assert!(!joined_c);
        assert_ne!(a, c);

        // Once finished, the same fingerprint starts a NEW job (the old
        // result stays pollable by its id).
        jobs.finish(&a, serde_json::json!({ "success": true }));
        let (d, joined_d) = jobs.create_or_join("sign", "sign|abc|true|");
        assert!(!joined_d);
        assert_ne!(a, d);
        assert_eq!(jobs.snapshot(&a).unwrap().stage, "done");

        // Failure also releases the fingerprint.
        jobs.fail(&c, "user_denied", "");
        let (e, joined_e) = jobs.create_or_join("sign", "sign|def|true|");
        assert!(!joined_e);
        assert_ne!(c, e);
    }

    #[test]
    fn test_flowsta_origin_gate() {
        // Flowsta pages over https may request publishing
        assert!(is_flowsta_origin(Some("https://flowsta.com")));
        assert!(is_flowsta_origin(Some("https://www.flowsta.com")));
        assert!(is_flowsta_origin(Some("https://ourtest.flowsta.com")));

        // Everyone else is signature-only
        assert!(!is_flowsta_origin(None));
        assert!(!is_flowsta_origin(Some("https://example.com")));
        assert!(!is_flowsta_origin(Some("https://evilflowsta.com")));
        assert!(!is_flowsta_origin(Some("https://flowsta.com.evil.com")));
        assert!(!is_flowsta_origin(Some("http://flowsta.com"))); // no plaintext
        assert!(!is_flowsta_origin(Some("tauri://localhost")));
        assert!(!is_flowsta_origin(Some("not a url")));
    }
}

#[cfg(test)]
mod owner_guard_tests {
    use super::owner_guard;
    use axum::{routing::get, Router};

    /// Another account's request: 403 `other_user`, CORS headers on it so
    /// the page can read it, and nothing about this Vault's identity.
    #[tokio::test]
    async fn another_accounts_request_is_refused() {
        use tower::ServiceExt;
        let app = Router::new()
            .route("/status", get(|| async { "ok" }))
            .layer(axum::middleware::from_fn(owner_guard))
            .layer(tower_http::cors::CorsLayer::new().allow_origin(tower_http::cors::Any));
        let mut req = axum::http::Request::builder()
            .uri("/status")
            .header("origin", "https://login.flowsta.com")
            .body(axum::body::Body::empty())
            .unwrap();
        req.extensions_mut().insert(axum::extract::ConnectInfo(
            crate::peer_owner::Peer::known(crate::peer_owner::Verdict::Other),
        ));
        let r = app.oneshot(req).await.unwrap();
        assert_eq!(r.status(), 403);
        assert!(r.headers().contains_key("access-control-allow-origin"));
        assert!(!r.headers().contains_key("x-flowsta-vault-identity"));
        let body = axum::body::to_bytes(r.into_body(), 4096).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["error"], "other_user");
    }

    /// The guard behind the same connection-info setup the server uses: a
    /// request from this account gets through, with CORS on the answer.
    #[tokio::test]
    async fn this_accounts_request_passes_the_guard() {
        let app = Router::new()
            .route("/status", get(|| async { "ok" }))
            .layer(axum::middleware::from_fn(owner_guard))
            .layer(tower_http::cors::CorsLayer::new().allow_origin(tower_http::cors::Any));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let svc = app.into_make_service_with_connect_info::<crate::peer_owner::Peer>();
            axum::serve(listener, svc).await.unwrap();
        });
        // From another process, as in the field. Three requests in one curl
        // run share one kept-alive connection: looked up once.
        let url = format!("http://127.0.0.1:{port}/status");
        let args = ["-D".to_string(), "-".to_string(), "-H".to_string(), "origin: https://login.flowsta.com".to_string(), url.clone(), url.clone(), url];
        let out = tokio::task::spawn_blocking(move || crate::peer_owner::tests::client_process(&args).output().expect("curl")).await.unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
        assert_eq!(text.matches("http/1.1 200").count(), 3, "{text}");
        assert_eq!(text.matches("access-control-allow-origin").count(), 3, "{text}");
        assert_eq!(text.matches("\r\n\r\nok").count(), 3, "{text}");
    }
}
