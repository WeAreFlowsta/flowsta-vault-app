//! Delivering an agreement to another person's Vault, and collecting what
//! other people's Vaults have left for this one.
//!
//! The file a Vault would write to disk is sealed to the other person's
//! identity and left in Flowsta's mailbox, addressed to that identity. It
//! waits there for up to 30 days. The mailbox is told who it is for and
//! holds the sealed bytes; it is not told who sent it (the send carries no
//! identity and no signature), and it has no key to what is inside. Who it
//! is from is read from the agreement's own signed records once opened.
//!
//! One of the recipient's devices collects it: it signs the request with
//! its device key, opens the seal with the identity's key (which every
//! device of the identity holds while unlocked), keeps the agreement in
//! the person's private data, and tells the mailbox it has it. The sender
//! reads "Delivered" from a receipt the mailbox gave it.
//!
//! Something from an identity this person has never dealt with is kept as
//! a request: listed apart, no notification, and "Block this identity"
//! drops it and everything that identity sends later. The block is a
//! private record of this person's; nobody is told.

use crate::agreements::{self, Kept, Sent};
use crate::commands::AppState;
use crate::sealed::StoreSpec;
use base64::Engine as _;
use flowsta_agreements as format;
use lair_keystore_api::dependencies::sodoken;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use tauri::{Emitter, State};

/// What the sealed bytes hold: `{"mail": MAIL_FORMAT, "kind": ..., ...}`.
const MAIL_FORMAT: &str = "flowsta.mail.v1";
const SEAL_BYTES: usize = 48;
/// The private record type of a blocked identity.
const BLOCKED_TYPE: &str = "blocked-identity";
const B64: base64::engine::general_purpose::GeneralPurpose = base64::engine::general_purpose::STANDARD;

fn api_url() -> &'static str {
    option_env!("FLOWSTA_API_URL").unwrap_or("https://auth-api.flowsta.com")
}

/// Seals `plain` to an identity: only a holder of that identity's key opens it.
pub(crate) fn seal_to(identity: &[u8; 32], plain: &[u8]) -> Result<Vec<u8>, String> {
    let mut to = [0u8; 32];
    sodoken::sign::pk_to_curve25519(&mut to, identity).map_err(|_| "This identity cannot be sent to.".to_string())?;
    let mut sealed = vec![0u8; plain.len() + SEAL_BYTES];
    sodoken::crypto_box::xsalsa_seal(&mut sealed, plain, &to).map_err(|e| e.to_string())?;
    Ok(sealed)
}

/// Opens what was sealed to the identity whose seed this is.
pub(crate) fn open_sealed(identity_seed: &[u8; 32], sealed: &[u8]) -> Option<Vec<u8>> {
    if sealed.len() < SEAL_BYTES {
        return None;
    }
    let key = ed25519_dalek::SigningKey::from_bytes(identity_seed);
    let public = key.verifying_key().to_montgomery().to_bytes();
    let mut secret = key.to_scalar_bytes();
    let mut plain = vec![0u8; sealed.len() - SEAL_BYTES];
    let opened = sodoken::crypto_box::xsalsa_seal_open(&mut plain, sealed, &public, &secret).is_ok();
    secret.fill(0);
    opened.then_some(plain)
}

/// What is sealed for an agreement: the file another Vault opens.
pub(crate) fn agreement_mail(file_text: &str) -> Vec<u8> {
    json!({ "mail": MAIL_FORMAT, "kind": "agreement", "file": file_text }).to_string().into_bytes()
}

/// What an opened item is.
#[derive(Debug, PartialEq)]
pub(crate) enum Mail {
    Agreement(String),
    /// Mail of a kind a later Vault knows: left in the mailbox for it.
    Later,
    /// Not mail at all.
    Junk,
}

pub(crate) fn read_mail(plain: &[u8]) -> Mail {
    let Ok(value) = serde_json::from_slice::<Value>(plain) else { return Mail::Junk };
    if value.get("mail").and_then(Value::as_str) != Some(MAIL_FORMAT) {
        return if value.get("mail").is_some() { Mail::Later } else { Mail::Junk };
    }
    match (value.get("kind").and_then(Value::as_str), value.get("file").and_then(Value::as_str)) {
        (Some("agreement"), Some(file)) => Mail::Agreement(file.to_string()),
        (Some("agreement"), None) | (None, _) => Mail::Junk,
        (Some(_), _) => Mail::Later,
    }
}

/// What a device signs to read (`waiting`) or clear (`taken`) its
/// identity's mail. The API writes the same line (`collectMessage`).
pub(crate) fn collect_message(action: &str, identity: &str, device: &str, at: u64, ids: &[String]) -> String {
    let base = format!("flowsta-mail:v1:{action}:{identity}:{device}:{at}");
    if action == "taken" {
        format!("{base}:{}", hex::encode(Sha256::digest(ids.join(",").as_bytes())))
    } else {
        base
    }
}

/// What a receipt's answer changes in the record of a send.
pub(crate) fn apply_status(sent: &mut Sent, state: &str, at: Option<u64>, now: u64) -> bool {
    match state {
        "delivered" => {
            sent.delivered_at = sent.delivered_at.or(Some(at.unwrap_or(now)));
            sent.receipt = None;
            sent.gone = false;
            true
        }
        "gone" => {
            sent.receipt = None;
            sent.gone = sent.delivered_at.is_none();
            true
        }
        _ => false,
    }
}

struct Api {
    base: String,
    http: reqwest::Client,
}

impl Api {
    fn new() -> Result<Api, String> {
        let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(40)).build().map_err(|e| e.to_string())?;
        Ok(Api { base: api_url().trim_end_matches('/').to_string(), http })
    }

    /// The answer, or the API's own word for why not (`unknown_identity`, ...).
    async fn post(&self, path: &str, body: Value) -> Result<Value, String> {
        let resp = self.http.post(format!("{}/auth/mail/{}", self.base, path)).json(&body).send().await.map_err(|e| format!("api_unreachable: {e}"))?;
        let ok = resp.status().is_success();
        let value: Value = resp.json().await.unwrap_or_default();
        if ok {
            Ok(value)
        } else {
            Err(value.get("error").and_then(Value::as_str).unwrap_or("mail_failed").to_string())
        }
    }
}

/// The identity's seed, while unlocked.
fn identity_seed(state: &AppState) -> Option<[u8; 32]> {
    state.vault_config.lock().unwrap().as_ref().and_then(|c| c.device_seed.clone()).and_then(|seed| seed.try_into().ok())
}

async fn blocked(state: &Arc<AppState>) -> Result<Vec<(String, String)>, String> {
    Ok(crate::sealed::sealed_list_inner(state)
        .await?
        .into_iter()
        .filter(|item| item.entry_type == BLOCKED_TYPE)
        .filter_map(|item| item.body.get("did").and_then(Value::as_str).map(|did| (did.to_string(), item.action_hash.clone())))
        .collect())
}

/// Sends this identity's latest records of one agreement to everyone who
/// has not had them. True when the record of what was sent changed.
async fn send_due(api: &Api, kept: &mut Kept, me: &str) -> bool {
    let due = agreements::sends_due(kept, me);
    if due.is_empty() {
        return false;
    }
    let mail = agreement_mail(&agreements::file_text(kept));
    let mine = agreements::own_records(kept, me);
    let mut changed = false;
    for to in due {
        let Some(key) = format::did_key(&to) else { continue };
        let Ok(sealed) = seal_to(&key, &mail) else { continue };
        let answer = api.post("send", json!({ "to": to, "body": B64.encode(sealed) })).await;
        let at = kept.sent.iter().position(|sent| sent.to == to).unwrap_or_else(|| {
            kept.sent.push(Sent { to: to.clone(), ..Sent::default() });
            kept.sent.len() - 1
        });
        let entry = &mut kept.sent[at];
        match answer {
            Ok(value) => {
                entry.receipt = value.get("receipt").and_then(Value::as_str).map(str::to_string);
                entry.at = agreements::now_ms();
                entry.records = mine;
                entry.gone = false;
                changed = true;
            }
            Err(why) if why == "unknown_identity" => {
                entry.no_vault = true;
                changed = true;
            }
            Err(why) => log::info!("[mail] an agreement was not left in the mailbox (tried again next round): {}", why),
        }
    }
    changed
}

/// Asks after every receipt still out. True when an answer changed something.
async fn read_receipts(api: &Api, kept: &mut Kept) -> bool {
    let receipts: Vec<String> = kept.sent.iter().filter_map(|sent| sent.receipt.clone()).collect();
    if receipts.is_empty() {
        return false;
    }
    let Ok(answer) = api.post("status", json!({ "receipts": receipts })).await else { return false };
    let now = agreements::now_ms();
    let mut changed = false;
    for row in answer.get("receipts").and_then(Value::as_array).into_iter().flatten() {
        let (Some(receipt), Some(state)) = (row.get("receipt").and_then(Value::as_str), row.get("state").and_then(Value::as_str)) else { continue };
        if let Some(sent) = kept.sent.iter_mut().find(|sent| sent.receipt.as_deref() == Some(receipt)) {
            changed |= apply_status(sent, state, row.get("at").and_then(Value::as_u64), now);
        }
    }
    changed
}

/// What collecting brought: agreements that are new here and not requests
/// (each with the name its maker's record gives), and whether anything changed.
#[derive(Default)]
struct Collected {
    from: Vec<Option<String>>,
    changed: bool,
}

/// Collects what waits for this identity.
async fn collect(state: &Arc<AppState>, api: &Api, me: &str) -> Result<Collected, String> {
    let seed = identity_seed(state).ok_or("locked")?;
    let identity = format::did_key(me).ok_or("no identity")?;
    if ed25519_dalek::SigningKey::from_bytes(&seed).verifying_key().to_bytes() != identity {
        return Err("this Vault does not hold the key mail to this identity is sealed to".into());
    }
    let identity_b64 = B64.encode(identity);
    let mut collected = Collected::default();
    // A long wait is read in parts; a part that clears nothing ends it.
    for _ in 0..20 {
        let at = agreements::now_ms();
        let device_b64 = B64.encode(crate::device_registry::device_public().ok_or("locked")?);
        let (_, signature) = crate::device_registry::sign_as_device(collect_message("waiting", &identity_b64, &device_b64, at, &[]).as_bytes()).ok_or("locked")?;
        let answer = api.post("waiting", json!({ "identity": me, "device": device_b64, "at": at, "signature": B64.encode(signature) })).await?;
        let items: Vec<&Value> = answer.get("items").and_then(Value::as_array).into_iter().flatten().collect();
        if items.is_empty() {
            break;
        }
        let blocked: Vec<String> = blocked(state).await?.into_iter().map(|(did, _)| did).collect();
        let mut done: Vec<String> = Vec::new();
        for item in items {
            let (Some(id), Some(body)) = (item.get("id").and_then(Value::as_str), item.get("body").and_then(Value::as_str)) else { continue };
            let mail = B64.decode(body).ok().and_then(|sealed| open_sealed(&seed, &sealed)).map(|plain| read_mail(&plain)).unwrap_or(Mail::Junk);
            match mail {
                Mail::Agreement(file) => {
                    let held: Vec<Kept> = agreements::all(state).await?.into_iter().map(|(kept, _, _)| kept).collect();
                    if let Some((kept, new)) = agreements::from_delivery(&file, me, &held, &blocked) {
                        agreements::keep(state, &kept).await?;
                        collected.changed = true;
                        if new && !kept.request {
                            collected.from.push(maker_name(&kept));
                        }
                    }
                    done.push(id.to_string());
                }
                Mail::Junk => done.push(id.to_string()),
                Mail::Later => {}
            }
        }
        if done.is_empty() {
            break;
        }
        let at = agreements::now_ms();
        let (_, signature) = crate::device_registry::sign_as_device(collect_message("taken", &identity_b64, &device_b64, at, &done).as_bytes()).ok_or("locked")?;
        api.post("taken", json!({ "identity": me, "device": device_b64, "at": at, "signature": B64.encode(signature), "ids": done })).await?;
        if answer.get("more").and_then(Value::as_bool) != Some(true) {
            break;
        }
    }
    Ok(collected)
}

/// The username the maker's own record gives, if it gives one.
fn maker_name(kept: &Kept) -> Option<String> {
    let maker = kept.document.get("made_by").and_then(Value::as_str)?;
    kept.signed
        .iter()
        .filter(|record| record.get("signer").and_then(Value::as_str) == Some(maker))
        .find_map(|record| record.get("username").and_then(Value::as_str))
        .map(|name| format!("@{name}"))
}

/// One round: collect what waits, send what is due, read the receipts.
/// Runs every minute while the identity is unlocked, and at once when the
/// person sends or signs. Quiet when there is nothing to do or no network.
pub(crate) async fn round(state: &Arc<AppState>, app: &tauri::AppHandle) {
    // One at a time: the minute's round and the page's own call do not
    // both send the same records.
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let Some(me) = agreements::me(state) else { return };
    let Ok(api) = Api::new() else { return };
    let mut changed = false;
    match collect(state, &api, &me).await {
        Ok(collected) => {
            changed |= collected.changed;
            for from in collected.from {
                use tauri_plugin_notification::NotificationExt;
                // Never the title: a notification is read by whoever sees the screen.
                let body = match from {
                    Some(name) => format!("{name} sent you an agreement."),
                    None => "Someone you have agreed with before sent you an agreement.".to_string(),
                };
                if let Err(e) = app.notification().builder().title("Flowsta Vault").body(body).show() {
                    log::info!("[mail] an agreement arrived (notification not shown: {})", e);
                }
            }
        }
        Err(why) if why == "locked" => return,
        Err(why) => log::info!("[mail] nothing collected this round: {}", why),
    }
    let held = match agreements::all(state).await {
        Ok(held) => held,
        Err(_) => return,
    };
    for (mut kept, _, _) in held {
        if kept.draft {
            continue;
        }
        let mut touched = send_due(&api, &mut kept, &me).await;
        touched |= read_receipts(&api, &mut kept).await;
        if touched {
            match agreements::keep(state, &kept).await {
                Ok(()) => changed = true,
                Err(e) => log::info!("[mail] what was sent could not be written down: {}", e),
            }
        }
    }
    if changed {
        let _ = app.emit("agreements-changed", json!({}));
    }
}

/// Send and collect now: the page calls it after the person sends or signs,
/// and when it opens.
#[tauri::command]
pub async fn agreements_deliver_now(app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    round(&state, &app).await;
    Ok(())
}

/// A blocked identity, for Settings.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Blocked {
    pub did: String,
}

#[tauri::command]
pub async fn blocked_identities(state: State<'_, Arc<AppState>>) -> Result<Vec<Blocked>, String> {
    Ok(blocked(&state).await?.into_iter().map(|(did, _)| Blocked { did }).collect())
}

/// "Block this identity", on a request: the request is dropped, and so is
/// whatever that identity sends from now on. Nobody is told.
#[tauri::command]
pub async fn agreement_block_sender(key: String, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let Some((kept, action_hash, _)) = agreements::find(&state, &key).await? else { return Ok(()) };
    if !kept.request {
        return Err("Only a request from someone you have never dealt with can be blocked here.".into());
    }
    let maker = kept.document.get("made_by").and_then(Value::as_str).ok_or("This agreement does not say who made it.")?.to_string();
    if !blocked(&state).await?.iter().any(|(did, _)| *did == maker) {
        let now = agreements::now_ms();
        crate::sealed::sealed_store_spec(
            &state,
            StoreSpec { entry_type: BLOCKED_TYPE.to_string(), body: json!({ "did": maker, "at": now }), refs: Vec::new(), created_at: now, id: Some(format!("blocked:{maker}")), updated_at: Some(now), deleted: false },
            None,
        )
        .await?;
    }
    crate::sealed::sealed_delete_inner(&state, &action_hash).await
}

#[tauri::command]
pub async fn unblock_identity(did: String, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    for (blocked_did, action_hash) in blocked(&state).await? {
        if blocked_did == did {
            crate::sealed::sealed_delete_inner(&state, &action_hash).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_sealed_to_an_identity_is_opened_with_its_seed_alone() {
        let seed = [7u8; 32];
        let identity = ed25519_dalek::SigningKey::from_bytes(&seed).verifying_key().to_bytes();
        let sealed = seal_to(&identity, b"an agreement").unwrap();
        assert_eq!(sealed.len(), b"an agreement".len() + SEAL_BYTES);
        assert_eq!(open_sealed(&seed, &sealed).as_deref(), Some(&b"an agreement"[..]));
        assert_eq!(open_sealed(&[8u8; 32], &sealed), None, "another identity opens nothing");
        let mut altered = sealed.clone();
        *altered.last_mut().unwrap() ^= 1;
        assert_eq!(open_sealed(&seed, &altered), None);
        assert_eq!(open_sealed(&seed, &sealed[..10]), None);
        assert_ne!(seal_to(&identity, b"an agreement").unwrap(), sealed, "two seals of one text differ");
    }

    #[test]
    fn the_line_a_device_signs_is_the_one_the_mailbox_checks() {
        // The same values as the API's test of `collectMessage`.
        let identity = B64.encode([1u8; 32]);
        let device = B64.encode(ed25519_dalek::SigningKey::from_bytes(&[7u8; 32]).verifying_key().to_bytes());
        assert_eq!(collect_message("waiting", &identity, &device, 1_800_000_000_000, &[]), format!("flowsta-mail:v1:waiting:{identity}:{device}:1800000000000"));
        assert_eq!(
            collect_message("taken", &identity, &device, 1_800_000_000_000, &["a".into(), "b".into()]),
            format!("flowsta-mail:v1:taken:{identity}:{device}:1800000000000:{}", hex::encode(Sha256::digest(b"a,b")))
        );
    }

    #[test]
    fn mail_is_an_agreement_something_for_a_later_vault_or_junk() {
        assert_eq!(read_mail(&agreement_mail("the file")), Mail::Agreement("the file".into()));
        assert_eq!(read_mail(br#"{"mail":"flowsta.mail.v1","kind":"team-invite","x":1}"#), Mail::Later);
        assert_eq!(read_mail(br#"{"mail":"flowsta.mail.v2","kind":"agreement","file":"x"}"#), Mail::Later);
        assert_eq!(read_mail(br#"{"mail":"flowsta.mail.v1","kind":"agreement"}"#), Mail::Junk);
        assert_eq!(read_mail(br#"{"kind":"agreement","file":"x"}"#), Mail::Junk);
        assert_eq!(read_mail(b"not json"), Mail::Junk);
    }

    #[test]
    fn a_receipt_reads_delivered_once_and_stays_so() {
        let mut sent = Sent { to: "did".into(), receipt: Some("r1".into()), ..Sent::default() };
        assert!(!apply_status(&mut sent, "waiting", None, 5));
        assert_eq!(sent.receipt.as_deref(), Some("r1"));
        assert!(apply_status(&mut sent, "delivered", Some(9), 20));
        assert_eq!((sent.delivered_at, sent.receipt.clone(), sent.gone), (Some(9), None, false));
        // A later send of new records that is never collected does not undo it.
        sent.receipt = Some("r2".into());
        assert!(apply_status(&mut sent, "gone", None, 30));
        assert_eq!((sent.delivered_at, sent.receipt.clone(), sent.gone), (Some(9), None, false));

        let mut never = Sent { to: "did".into(), receipt: Some("r3".into()), ..Sent::default() };
        assert!(apply_status(&mut never, "gone", None, 30));
        assert_eq!((never.delivered_at, never.receipt.clone(), never.gone), (None, None, true));
    }
}
