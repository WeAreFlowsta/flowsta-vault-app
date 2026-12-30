//! Relay login - approve a sign-in happening on another
//! device (a phone, or a Firefox/Safari desktop that can't reach the
//! loopback IPC). The browser and this Vault meet at the auth-api:
//!
//!   other device: POST /auth/relay/start  -> shows a XXXX-XXXX code
//!   here:         user types the code (or a flowsta://relay/v1?code= link
//!                 arrives) -> claim -> approval screen -> sign -> approve
//!   other device: poll returns the session.
//!
//! Server side: the auth API's /auth/relay/* routes.
//!
//! Security invariants (do not relax):
//! - The approval screen is ALWAYS shown - no remember/auto-approve for
//!   relay logins. Cross-device approval is the phishing surface ("read me
//!   your code"); the screen is the defense.
//! - The challenge is signed exactly as the server returned it (raw UTF-8
//!   bytes) and is held Rust-side between claim and approve - the webview
//!   never supplies it back, so a compromised frontend can't substitute one.

use crate::commands::AppState;
use crate::key_derivation::sign_with_device_seed;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::{Emitter, Manager, State};

/// Relay calls carry a timeout like every other API call the Vault makes -
/// a hung API must not hang the approval dialog.
fn relay_http() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .unwrap_or_default()
}

/// A claimed relay session held between claim and approve/deny.
#[derive(Debug, Clone, Serialize)]
pub struct RelayClaim {
    /// Names this claim to the window. The answer carries it back, so an
    /// Approve goes only to the claim its dialog showed.
    pub id: String,
    /// Stays on this side: the window shows the claim and never needs these.
    #[serde(skip_serializing)]
    pub claim_token: String,
    #[serde(skip_serializing)]
    pub challenge: String,
    pub app_name: String,
    pub ua_family: Option<String>,
    pub ip_prefix: Option<String>,
    pub expires_in: u64,
    /// The OAuth app the browser consents to after this sign-in (server
    /// resolved). None when the relay is a plain Flowsta sign-in.
    pub app_client_id: Option<String>,
    /// That app's requested ∩ registered scopes.
    #[serde(default)]
    pub app_scopes: Vec<String>,
    /// The address that will be shared with the app on Approve - present
    /// only when it asked for `email` and the Vault holds a verified one.
    pub share_email: Option<String>,
    /// `email` requested, but the Vault's email is not verified yet.
    pub email_unverified: bool,
    /// `email` requested, and the Vault holds none.
    pub email_missing: bool,
}

#[derive(Deserialize)]
struct ClaimResponse {
    claim_token: Option<String>,
    challenge: Option<String>,
    app_name: Option<String>,
    app: Option<ClaimApp>,
    origin_hint: Option<OriginHint>,
    expires_in: Option<u64>,
    error: Option<String>,
    message: Option<String>,
}

#[derive(Deserialize)]
struct ClaimApp {
    client_id: Option<String>,
    #[serde(default)]
    scopes: Vec<String>,
}

#[derive(Deserialize)]
struct OriginHint {
    #[serde(rename = "ipPrefix")]
    ip_prefix: Option<String>,
    #[serde(rename = "uaFamily")]
    ua_family: Option<String>,
}

#[derive(Deserialize)]
struct SimpleResponse {
    error: Option<String>,
    message: Option<String>,
}

fn api_err(status: reqwest::StatusCode, error: Option<String>, message: Option<String>, fallback: &str) -> String {
    let code = error.unwrap_or_else(|| fallback.to_string());
    match message {
        Some(m) => format!("{} [{}]: {}", code, status.as_u16(), m),
        None => format!("{} [{}]", code, status.as_u16()),
    }
}

/// Claim a relay code with the API. Plain function so the integration test
/// can drive it without Tauri state.
pub async fn relay_claim_core(api_url: &str, user_code: &str) -> Result<RelayClaim, String> {
    let base = api_url.trim_end_matches('/');
    let resp = relay_http()
        .post(format!("{}/auth/relay/claim", base))
        .json(&serde_json::json!({ "user_code": user_code }))
        .send()
        .await
        .map_err(|e| format!("Claim request failed: {}", e))?;
    let status = resp.status();
    let body: ClaimResponse = resp
        .json()
        .await
        .map_err(|e| format!("Claim response parse failed: {}", e))?;
    if !status.is_success() {
        // Machine-readable codes the UI branches on:
        // code_not_found | already_claimed | invalid_code | rate_limited
        return Err(api_err(status, body.error, body.message, "relay_claim_failed"));
    }
    Ok(RelayClaim {
        id: String::new(),
        claim_token: body.claim_token.ok_or("Claim response missing claim_token")?,
        challenge: body.challenge.ok_or("Claim response missing challenge")?,
        app_name: body.app_name.unwrap_or_else(|| "Flowsta".to_string()),
        ua_family: body.origin_hint.as_ref().and_then(|o| o.ua_family.clone()),
        ip_prefix: body.origin_hint.as_ref().and_then(|o| o.ip_prefix.clone()),
        expires_in: body.expires_in.unwrap_or(0),
        app_client_id: body.app.as_ref().and_then(|a| a.client_id.clone()),
        app_scopes: body.app.as_ref().map(|a| a.scopes.clone()).unwrap_or_default(),
        share_email: None,
        email_unverified: false,
        email_missing: false,
    })
}

/// Sign the claimed challenge and approve the relay session.
pub async fn relay_approve_core(
    api_url: &str,
    claim: &RelayClaim,
    device_seed: &[u8; 32],
    agent_b64: &str,
) -> Result<(), String> {
    // Domain separation: sign the challenge string exactly as received, raw
    // UTF-8 bytes (same contract as the vault-grant in device_identity.rs).
    let signature = crate::key_derivation::base64_standard_encode(&sign_with_device_seed(
        device_seed,
        claim.challenge.as_bytes(),
    ));

    let mut approval = serde_json::json!({
        "claim_token": claim.claim_token,
        "agent_pub_key": agent_b64,
        "signature": signature,
    });
    // This device signs beside the identity key (see device_registry.rs).
    if let Some((device_key, device_signature)) = crate::device_registry::cosign(&claim.challenge) {
        approval["device_key"] = serde_json::json!(device_key);
        approval["device_signature"] = serde_json::json!(device_signature);
    }

    let base = api_url.trim_end_matches('/');
    let resp = relay_http()
        .post(format!("{}/auth/relay/approve", base))
        .json(&approval)
        .send()
        .await
        .map_err(|e| format!("Approve request failed: {}", e))?;
    let status = resp.status();
    let body: SimpleResponse = resp
        .json()
        .await
        .map_err(|e| format!("Approve response parse failed: {}", e))?;
    if !status.is_success() {
        return Err(api_err(status, body.error, body.message, "relay_approve_failed"));
    }
    Ok(())
}

/// Tell the API the user declined (or the approval timed out). Best-effort.
pub async fn relay_deny_core(api_url: &str, claim_token: &str) -> Result<(), String> {
    let base = api_url.trim_end_matches('/');
    let _ = relay_http()
        .post(format!("{}/auth/relay/deny", base))
        .json(&serde_json::json!({ "claim_token": claim_token }))
        .send()
        .await
        .map_err(|e| format!("Deny request failed: {}", e))?;
    Ok(())
}

// ── Tauri commands (thin wrappers holding the claim Rust-side) ──────────────

/// Claim a typed/deep-linked code. Requires the vault unlocked (approval
/// needs the device seed anyway - surface locked state before claiming so
/// the code isn't burned on a vault that can't sign).
#[tauri::command]
pub async fn relay_claim(
    api_url: String,
    user_code: String,
    state: State<'_, Arc<AppState>>,
) -> Result<RelayClaim, String> {
    let unlocked_as = {
        let config = state.vault_config.lock().unwrap();
        match config.as_ref() {
            Some(cfg) => cfg.agent_pub_key_raw_b64.clone(),
            None => return Err("vault_locked".into()),
        }
    };
    let mut claim = relay_claim_core(&api_url, &user_code).await.map_err(|e| {
        log::warn!("[relay] claim failed: {e}");
        e
    })?;
    log::info!("[relay] code claimed; waiting for the approval in the window");
    // Offer the email when the target app asked for it and the Vault's
    // email is verified - same rule as the /authenticate dialog.
    if claim.app_scopes.iter().any(|s| s == "email") {
        let verified = crate::commands::ensure_email_verified_known(state.inner()).await;
        let config = state.vault_config.lock().unwrap();
        if let Some(cfg) = config.as_ref() {
            if verified == Some(true) {
                claim.share_email = cfg.web_email.clone();
            } else if cfg.web_email.is_some() {
                claim.email_unverified = true;
            } else {
                claim.email_missing = true;
            }
        }
    }
    claim.id = new_claim_id();
    {
        // The Vault may have been locked, or unlocked as someone else, while
        // the code was being claimed: a claim is kept only for the identity
        // that was unlocked when it was asked for. The config stays locked
        // while the claim is stored, so a lock cannot fall between the two.
        let config = state.vault_config.lock().unwrap();
        if config.as_ref().map(|cfg| &cfg.agent_pub_key_raw_b64) != Some(&unlocked_as) {
            return Err("vault_locked".into());
        }
        let mut pending = state.pending_relay_claim.lock().unwrap();
        *pending = Some(claim.clone());
    }
    Ok(claim)
}

fn new_claim_id() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("relay-{}-{n}", crate::devices::now_ms())
}

/// The waiting claim, taken only when it is the one named. A dialog answers
/// the claim it showed: when another code was claimed in the meantime, the
/// answer finds nothing and the newer claim keeps waiting for its own.
fn take_claim(slot: &std::sync::Mutex<Option<RelayClaim>>, id: &str) -> Option<RelayClaim> {
    let mut pending = slot.lock().unwrap();
    if pending.as_ref().is_some_and(|c| !c.id.is_empty() && c.id == id) {
        pending.take()
    } else {
        None
    }
}

/// Approve the claim the dialog showed (`id`). Signs the RUST-HELD challenge:
/// the frontend never holds it.
#[tauri::command]
pub async fn relay_approve(
    api_url: String,
    id: String,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let claim = take_claim(&state.pending_relay_claim, &id).ok_or("no_pending_relay_claim")?;
    let (seed_vec, agent_b64) = {
        let config = state.vault_config.lock().unwrap();
        let cfg = config.as_ref().ok_or("vault_locked")?;
        (
            cfg.device_seed.clone().ok_or("No device seed in vault")?,
            cfg.agent_pub_key_raw_b64
                .clone()
                .ok_or("No raw agent key in vault")?,
        )
    };
    let mut seed = [0u8; 32];
    if seed_vec.len() != 32 {
        return Err("Invalid device seed length".into());
    }
    seed.copy_from_slice(&seed_vec);

    // Email grant first, so the consent page the browser lands on after
    // this sign-in already sees it and does not ask the user to type the
    // address on a phone. A grant that cannot be filed does not block the
    // sign-in - the consent page falls back to asking.
    state.activity.record(
        "relay_approved",
        format!("Approved a sign-in to {} from another device", claim.app_name),
        claim.share_email.as_ref().map(|_| "Your email was shared".to_string()),
        None,
        Some(claim.app_name.clone()),
    );
    if let (Some(_), Some(cid)) = (&claim.share_email, &claim.app_client_id) {
        let already = state.email_grants.lock().unwrap().contains_key(cid);
        if !already {
            crate::commands::record_email_grant(state.inner(), cid, &claim.app_name).await;
        }
    }

    relay_approve_core(&api_url, &claim, &seed, &agent_b64).await
}

/// Deny the pending claim (user clicked Deny, or the approval screen timed out).
#[tauri::command]
pub async fn relay_deny(api_url: String, id: String, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let claim = take_claim(&state.pending_relay_claim, &id);
    if let Some(claim) = claim {
        relay_deny_core(&api_url, &claim.claim_token).await?;
    }
    Ok(())
}

/// Drain a relay code queued while the vault was locked (deep link arrived
/// pre-unlock). The unlock flow calls this and, if present, opens the
/// approval flow with it.
#[tauri::command]
pub fn take_pending_relay_code(state: State<'_, Arc<AppState>>) -> Option<String> {
    state.pending_relay_code.lock().unwrap().take()
}

// ── F3: flowsta:// deep-link routing ────────────────────────────────────────

/// True if a launch/single-instance arg is a flowsta:// URL (vs a file path
/// to sign). MUST be checked BEFORE sign-file path extraction - an auth link
/// misread as a file path would silently do nothing (round-5 catch 7).
pub fn is_flowsta_url(arg: &str) -> bool {
    arg.starts_with("flowsta://")
}

/// Extract the relay code from a flowsta://relay/v1?code=XXXX-XXXX URL.
/// Returns None for any other action/version (forward-compatible: unknown
/// links just focus the window).
pub fn parse_relay_code(url_str: &str) -> Option<String> {
    let url = url::Url::parse(url_str).ok()?;
    if url.scheme() != "flowsta" {
        return None;
    }
    // flowsta://relay/v1?code=... -> host = "relay", path = "/v1"
    if url.host_str() != Some("relay") || url.path() != "/v1" {
        return None;
    }
    let code = url
        .query_pairs()
        .find(|(k, _)| k == "code")
        .map(|(_, v)| v.to_string())?;
    // Normalize like the server: uppercase, letters only, exactly 8.
    let normalized: String = code
        .to_uppercase()
        .chars()
        .filter(|c| c.is_ascii_alphabetic())
        .collect();
    if normalized.len() == 8 {
        Some(normalized)
    } else {
        None
    }
}

/// Extract the claim nonce from a `flowsta://claim/v1?nonce=<8-64 hex>` URL.
///
/// Loopback ports are shared by every user account on a computer, and a
/// page cannot tell which Vault belongs to the person at the keyboard. The
/// OS can: it routes `flowsta://` to the CURRENT user's handler. So the
/// login page opens this URL with a fresh nonce, only this user's Vault
/// records it, and the page then talks to the Vault whose `/status` lists
/// the nonce (`claims`). Seen needed 2026-09-28: a sign-in request had been
/// delivered to another account's Vault.
pub fn parse_claim_nonce(url_str: &str) -> Option<String> {
    let url = url::Url::parse(url_str).ok()?;
    if url.scheme() != "flowsta" || url.host_str() != Some("claim") || url.path() != "/v1" {
        return None;
    }
    let nonce = url.query_pairs().find(|(k, _)| k == "nonce").map(|(_, v)| v.to_string())?;
    let ok = (8..=64).contains(&nonce.len()) && nonce.chars().all(|c| c.is_ascii_hexdigit());
    ok.then(|| nonce.to_ascii_lowercase())
}

/// How long a claim is reported in `/status`. The page polls within seconds.
pub const CLAIM_TTL: std::time::Duration = std::time::Duration::from_secs(120);

/// Record a claim nonce on the app state (pruning old ones).
pub fn record_claim(state: &AppState, nonce: String) {
    let mut claims = state.recent_claims.lock().unwrap();
    claims.retain(|(_, at)| at.elapsed() < CLAIM_TTL);
    claims.retain(|(n, _)| n != &nonce);
    claims.push((nonce, std::time::Instant::now()));
    if claims.len() > 8 {
        let drop = claims.len() - 8;
        claims.drain(0..drop);
    }
}

/// Handle an incoming flowsta:// URL: queue the relay code, surface the
/// window, and notify the frontend. Works locked or unlocked - the frontend
/// (or the unlock flow via take_pending_relay_code) picks it up.
pub fn handle_flowsta_url(app: &tauri::AppHandle, url_str: &str) {
    let state = app.state::<Arc<AppState>>();
    if crate::email_invites::hold_link(url_str) {
        // An invite someone emailed: opened at the next round, or once the
        // Vault is unlocked. The page shows it then.
        log::info!("flowsta:// invite link received via deep link");
        let _ = app.emit("invite-link-received", ());
    } else if crate::team_home::hold_link(url_str) {
        // From an app: open Teams on New team, or on a team's "Add an app".
        log::info!("flowsta:// teams link received via deep link");
        let _ = app.emit("team-link-received", ());
    } else if let Some(nonce) = parse_claim_nonce(url_str) {
        log::info!("flowsta:// claim received via deep link");
        record_claim(&state, nonce);
    } else {
        match parse_relay_code(url_str) {
            Some(code) => {
                log::info!("flowsta:// relay code received via deep link");
                {
                    let mut pending = state.pending_relay_code.lock().unwrap();
                    *pending = Some(code.clone());
                }
                let _ = app.emit("relay-code-received", code);
            }
            None => {
                log::warn!("Unrecognized flowsta:// URL (action/version) - focusing window only");
            }
        }
    }
    // Remember where the window was before the link brought it forward:
    // after the person answers, the browser that asked comes back in front
    // (relay_step_back) instead of being left behind the Vault.
    let prior = crate::ipc_server::raise_window_for_caller(app);
    if let Ok(mut slot) = RAISED_BY_LINK.lock() {
        if slot.is_none() {
            *slot = prior;
        }
    }
}

/// The window state from before a flowsta:// link raised the Vault.
static RAISED_BY_LINK: std::sync::Mutex<Option<crate::ipc_server::PriorWindowState>> = std::sync::Mutex::new(None);

/// After a handed-over sign-in is answered: put the Vault back where it was,
/// so the browser that asked is in front again. No-op when the person opened
/// the Vault themselves.
#[tauri::command]
pub fn relay_step_back(app: tauri::AppHandle) {
    let prior = RAISED_BY_LINK.lock().ok().and_then(|mut s| s.take());
    crate::ipc_server::restore_window(&app, prior);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claim_nonce_parses_only_the_claim_action_with_a_hex_nonce() {
        assert_eq!(parse_claim_nonce("flowsta://claim/v1?nonce=0123456789abcdef").as_deref(), Some("0123456789abcdef"));
        assert_eq!(parse_claim_nonce("flowsta://claim/v1?nonce=ABCDEF01").as_deref(), Some("abcdef01"));
        assert_eq!(parse_claim_nonce("flowsta://claim/v1?nonce=short"), None);
        assert_eq!(parse_claim_nonce("flowsta://claim/v1?nonce=zzzzzzzzzz"), None);
        assert_eq!(parse_claim_nonce("flowsta://claim/v2?nonce=0123456789abcdef"), None);
        assert_eq!(parse_claim_nonce("flowsta://relay/v1?nonce=0123456789abcdef"), None);
        assert_eq!(parse_relay_code("flowsta://claim/v1?nonce=0123456789abcdef"), None, "a claim is not a relay code");
    }

    #[test]
    fn an_answer_takes_only_the_claim_its_dialog_showed() {
        let claim = |id: &str| RelayClaim {
            id: id.to_string(),
            claim_token: "t".into(),
            challenge: "c".into(),
            app_name: "App".into(),
            ua_family: None,
            ip_prefix: None,
            expires_in: 60,
            app_client_id: None,
            app_scopes: vec![],
            share_email: None,
            email_unverified: false,
            email_missing: false,
        };
        let slot = std::sync::Mutex::new(Some(claim("relay-1-1")));
        // Another code was claimed while the first dialog was up.
        *slot.lock().unwrap() = Some(claim("relay-1-2"));
        assert!(take_claim(&slot, "relay-1-1").is_none(), "an answer to the first claim must not take the second");
        assert_eq!(slot.lock().unwrap().as_ref().map(|c| c.id.clone()).as_deref(), Some("relay-1-2"), "the second keeps waiting");
        assert!(take_claim(&slot, "").is_none());
        assert_eq!(take_claim(&slot, "relay-1-2").map(|c| c.id).as_deref(), Some("relay-1-2"));
        assert!(take_claim(&slot, "relay-1-2").is_none(), "answered once");
        // A claim with no name is never taken by an empty answer.
        *slot.lock().unwrap() = Some(claim(""));
        assert!(take_claim(&slot, "").is_none());
        // What the window is sent names the claim and leaves the secrets out.
        let sent = serde_json::to_value(claim("relay-1-3")).unwrap();
        assert_eq!(sent["id"], "relay-1-3");
        assert!(sent.get("claim_token").is_none() && sent.get("challenge").is_none(), "{sent}");
    }

    #[test]
    fn test_parse_relay_code() {
        assert_eq!(
            parse_relay_code("flowsta://relay/v1?code=BCDF-GHJK"),
            Some("BCDFGHJK".to_string())
        );
        assert_eq!(
            parse_relay_code("flowsta://relay/v1?code=bcdfghjk"),
            Some("BCDFGHJK".to_string())
        );
        // Wrong action / version / scheme / shape
        assert_eq!(parse_relay_code("flowsta://relay/v2?code=BCDF-GHJK"), None);
        assert_eq!(parse_relay_code("flowsta://other/v1?code=BCDF-GHJK"), None);
        assert_eq!(parse_relay_code("https://relay/v1?code=BCDF-GHJK"), None);
        assert_eq!(parse_relay_code("flowsta://relay/v1?code=SHORT"), None);
        assert_eq!(parse_relay_code("flowsta://relay/v1"), None);
        assert_eq!(parse_relay_code("/home/user/file.pdf"), None);
    }

    #[test]
    fn test_is_flowsta_url() {
        assert!(is_flowsta_url("flowsta://relay/v1?code=X"));
        assert!(!is_flowsta_url("/home/user/flowsta.pdf"));
        assert!(!is_flowsta_url("https://flowsta.com"));
    }

    /// Full relay contract test against STAGING with the real signing code.
    /// Simulates the phone with reqwest; this Vault side uses the same core
    /// functions the commands wrap. Run explicitly:
    /// `cargo test --lib relay_login -- --ignored`
    #[tokio::test]
    #[ignore]
    async fn test_relay_e2e_against_staging() {
        const STAGING: &str = "https://auth-api-staging.flowsta.com";
        use crate::device_identity;
        use crate::key_derivation::{
            base64_standard_encode, construct_agent_pub_key_bytes, derive_device_keypair,
            derive_seed, DEVICE_1_CONSTANT,
        };

        // Fresh identity (register like the device_identity test).
        let mnemonic = device_identity::generate_new_mnemonic().expect("mnemonic");
        let email = format!(
            "relayvault-{}@example.com",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs()
        );
        device_identity::register_device_identity(
            STAGING.into(),
            mnemonic.clone(),
            Some(email),
            Some("Relay Vault Test".into()),
        )
        .await
        .expect("register");

        let signing_key = derive_device_keypair(&mnemonic).expect("keypair");
        let agent_b64 =
            base64_standard_encode(&construct_agent_pub_key_bytes(&signing_key.verifying_key().to_bytes()));
        let device_seed = derive_seed(&mnemonic, DEVICE_1_CONSTANT).expect("seed");

        // Phone side: start.
        let client = relay_http();
        let start: serde_json::Value = client
            .post(format!("{}/auth/relay/start", STAGING))
            .json(&serde_json::json!({ "client_id": "flowsta" }))
            .send()
            .await
            .expect("start")
            .json()
            .await
            .expect("start json");
        let relay_id = start["relay_id"].as_str().expect("relay_id").to_string();
        let user_code = start["user_code"].as_str().expect("user_code").to_string();

        // Vault side: claim + approve with the real core functions.
        let claim = relay_claim_core(STAGING, &user_code).await.expect("claim");
        assert!(claim.challenge.starts_with("flowsta-relay-login:v1:"));
        assert_eq!(claim.app_name, "Flowsta");
        relay_approve_core(STAGING, &claim, &device_seed, &agent_b64)
            .await
            .expect("approve");

        // Phone side: poll -> approved with a device-hosted session.
        let poll: serde_json::Value = client
            .post(format!("{}/auth/relay/poll", STAGING))
            .json(&serde_json::json!({ "relay_id": relay_id }))
            .send()
            .await
            .expect("poll")
            .json()
            .await
            .expect("poll json");
        assert_eq!(poll["status"], "approved");
        assert!(poll["token"].as_str().is_some());
        assert_eq!(poll["user"]["hostingModel"], "device-hosted");
    }
}
