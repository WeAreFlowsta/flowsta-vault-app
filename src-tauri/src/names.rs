//! The signed statement that this identity holds its username.
//!
//! A username is reserved with Flowsta's service, which is the one place
//! two people asking for the same name at the same moment can be told
//! apart. When it is reserved, Flowsta's names key signs a short statement:
//! this name belongs to this identity since this time. The Vault asks for
//! that statement and keeps it in the person's private data, which is
//! backed up and carried between their devices. The name can then be shown
//! to be theirs from what they hold, with or without Flowsta's service.
//!
//! The statement is checked before it is kept (`flowsta-names`): it must
//! name this identity and this username and be signed by the names key
//! this build was made with. A build made with no names key asks for none.

use crate::agreements;
use crate::commands::AppState;
use crate::delivery;
use base64::Engine as _;
use flowsta_agreements as format;
use flowsta_names::Grant;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The private record type of the statement. One record: a later statement
/// replaces it.
const GRANT_TYPE: &str = "name-grant";
const GRANT_ID: &str = "name-grant";
/// After an ask that was not answered with a statement, how long until the
/// next one.
const ASK_AGAIN_MS: u64 = 60 * 60 * 1000;
const B64: base64::engine::general_purpose::GeneralPurpose = base64::engine::general_purpose::STANDARD;

/// The names key this build checks statements against.
pub(crate) fn names_key() -> Option<[u8; 32]> {
    key_from(option_env!("FLOWSTA_NAMES_KEY")?)
}

fn key_from(encoded: &str) -> Option<[u8; 32]> {
    B64.decode(encoded.trim()).ok()?.try_into().ok()
}

/// What a device signs to ask for its identity's statement: the mailbox's
/// line, over the hash of the name asked for.
pub(crate) fn ask_line(identity: &str, device: &str, at: u64, name: &str) -> String {
    delivery::collect_message("name-grant", identity, device, at, &[hex::encode(flowsta_names::name_hash(name))])
}

/// The statement in an answer, when it is for this identity and this name
/// and the names key signed it.
pub(crate) fn accepted(answer: &Value, identity: &[u8; 32], name: &str, names_key: &[u8; 32]) -> Result<Grant, &'static str> {
    let grant: Grant = answer.get("grant").cloned().and_then(|g| serde_json::from_value(g).ok()).ok_or("no statement in the answer")?;
    if &grant.identity != identity {
        return Err("the statement is for another identity");
    }
    if grant.name != name {
        return Err("the statement is for another name");
    }
    grant.check(names_key).map_err(|_| "the statement is not signed by the names key")?;
    Ok(grant)
}

/// The statement this identity keeps, when it still checks.
pub(crate) async fn held(state: &Arc<AppState>) -> Option<Grant> {
    let me = format::did_key(&agreements::me(state)?)?;
    let key = names_key()?;
    crate::sealed::sealed_list_inner(state)
        .await
        .ok()?
        .into_iter()
        .filter(|item| item.entry_type == GRANT_TYPE)
        .filter_map(|item| serde_json::from_value::<Grant>(item.body).ok())
        .filter(|grant| grant.identity == me && grant.check(&key).is_ok())
        .max_by_key(|grant| grant.granted_at)
}

/// The username this Vault knows its identity by, in the form a statement
/// holds.
fn my_name(state: &AppState) -> Option<String> {
    state.vault_config.lock().unwrap().as_ref().and_then(|c| c.web_username.clone()).and_then(|name| flowsta_names::normalize(&name))
}

async fn ask(me: &str, identity: &[u8; 32], name: &str, names_key: &[u8; 32]) -> Result<Grant, String> {
    let at = agreements::now_ms();
    let identity_b64 = B64.encode(identity);
    let device_b64 = B64.encode(crate::device_registry::device_public().ok_or("locked")?);
    let (_, signature) = crate::device_registry::sign_as_device(ask_line(&identity_b64, &device_b64, at, name).as_bytes()).ok_or("locked")?;
    let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    let resp = http
        .post(format!("{}/auth/name/grant", delivery::api_url().trim_end_matches('/')))
        .json(&json!({ "identity": me, "device": device_b64, "at": at, "signature": B64.encode(signature), "name": name }))
        .send()
        .await
        .map_err(|e| format!("api_unreachable: {e}"))?;
    let ok = resp.status().is_success();
    let answer: Value = resp.json().await.unwrap_or_default();
    if !ok {
        return Err(answer.get("error").and_then(Value::as_str).unwrap_or("not answered").to_string());
    }
    accepted(&answer, identity, name, names_key).map_err(str::to_string)
}

/// Once the identity has a username and this Vault keeps no statement for
/// it, ask for one, check it and keep it. Runs with the minute's round and
/// does nothing once the statement is held.
pub(crate) async fn round(state: &Arc<AppState>) {
    // The identity and name a statement is already held for, so the round
    // reads nothing once it is.
    static SETTLED: Mutex<Option<(String, String)>> = Mutex::new(None);
    static ASKED_AT: AtomicU64 = AtomicU64::new(0);
    let Some(names_key) = names_key() else { return };
    let (Some(me), Some(name)) = (agreements::me(state), my_name(state)) else { return };
    let now = (me.clone(), name.clone());
    if SETTLED.lock().unwrap().as_ref() == Some(&now) {
        return;
    }
    let Some(identity) = format::did_key(&me) else { return };
    if held(state).await.is_some_and(|grant| grant.name == name) {
        *SETTLED.lock().unwrap() = Some(now);
        return;
    }
    let at = agreements::now_ms();
    if at.saturating_sub(ASKED_AT.load(Ordering::Relaxed)) < ASK_AGAIN_MS {
        return;
    }
    ASKED_AT.store(at, Ordering::Relaxed);
    match ask(&me, &identity, &name, &names_key).await {
        Ok(grant) => match crate::seals::store(state, GRANT_TYPE, GRANT_ID.to_string(), &grant).await {
            Ok(()) => {
                log::info!("[names] the statement that this identity holds its username is kept");
                *SETTLED.lock().unwrap() = Some(now);
            }
            Err(e) => log::info!("[names] the statement could not be kept: {}", e),
        },
        Err(why) if why == "locked" => ASKED_AT.store(0, Ordering::Relaxed),
        Err(why) => log::info!("[names] no statement this time: {}", why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::SigningKey;

    const NAMES: [u8; 32] = [1; 32];
    const DANA: [u8; 32] = [2; 32];
    const ACME: [u8; 32] = [3; 32];

    fn key(seed: &[u8; 32]) -> [u8; 32] {
        SigningKey::from_bytes(seed).verifying_key().to_bytes()
    }

    #[test]
    fn the_ask_is_signed_over_the_name() {
        let line = ask_line("identity", "device", 1_800_000_000_000, "dana");
        assert!(line.starts_with("flowsta-mail:v1:name-grant:identity:device:1800000000000:"), "{line}");
        assert_ne!(line, ask_line("identity", "device", 1_800_000_000_000, "danb"), "an ask for one name is not an ask for another");
        // The reads and clears of mail are as they were.
        assert_eq!(delivery::collect_message("waiting", "identity", "device", 1, &["x".to_string()]), "flowsta-mail:v1:waiting:identity:device:1");
    }

    #[test]
    fn a_statement_is_kept_only_when_it_is_this_identitys_name_signed_by_the_names_key() {
        let dana = key(&DANA);
        let answer = |grant: &Grant| json!({ "grant": grant });
        let good = Grant::issue(&NAMES, &dana, "dana", 1000).unwrap();
        assert_eq!(accepted(&answer(&good), &dana, "dana", &key(&NAMES)), Ok(good.clone()));
        // As the service writes it: base64 key and signature.
        let wire = json!({ "grant": { "identity": B64.encode(dana), "name": "dana", "granted_at": 1000, "signature": B64.encode(&good.signature) } });
        assert_eq!(accepted(&wire, &dana, "dana", &key(&NAMES)), Ok(good.clone()));

        assert_eq!(accepted(&json!({}), &dana, "dana", &key(&NAMES)), Err("no statement in the answer"));
        assert_eq!(accepted(&answer(&good), &key(&ACME), "dana", &key(&NAMES)), Err("the statement is for another identity"));
        assert_eq!(accepted(&answer(&good), &dana, "danb", &key(&NAMES)), Err("the statement is for another name"));
        // Signed by something that is not the names key: the identity itself, or a stranger.
        for seed in [&DANA, &ACME] {
            let forged = Grant::issue(seed, &dana, "dana", 1000).unwrap();
            assert_eq!(accepted(&answer(&forged), &dana, "dana", &key(&NAMES)), Err("the statement is not signed by the names key"));
        }
        let moved = Grant { granted_at: 999, ..good };
        assert_eq!(accepted(&answer(&moved), &dana, "dana", &key(&NAMES)), Err("the statement is not signed by the names key"));
    }

    #[test]
    fn the_names_key_is_read_from_base64() {
        assert_eq!(key_from(&B64.encode([7u8; 32])), Some([7; 32]));
        assert_eq!(key_from("not a key"), None);
        assert_eq!(key_from(&B64.encode([7u8; 31])), None);
    }
}
