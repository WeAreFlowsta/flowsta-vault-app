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
//! Which key is a names key is a statement too, signed by a root key that
//! Flowsta keeps offline: the answer carries it beside the grant. Both are
//! checked before anything is kept (`flowsta-names`): the root key this
//! Vault was built with named the names key, the names key signed the
//! grant, and the grant names this identity and this username. Both are
//! kept, so the name can be checked from the root key down by anyone the
//! person shows them to.

use crate::agreements;
use crate::commands::AppState;
use crate::delivery;
use base64::Engine as _;
use flowsta_agreements as format;
use flowsta_names::{Grant, NamesKey};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The private record type of the statement. One record: a later statement
/// replaces it.
const GRANT_TYPE: &str = "name-grant";
const GRANT_ID: &str = "name-grant";
/// After an ask that was not answered with a statement, how long until the
/// next one.
const ASK_AGAIN_MS: u64 = 6 * 60 * 60 * 1000;
/// The root keys' public halves: they are also in the identity network's
/// own properties, one network for production and one for staging.
const ROOT_PRODUCTION: &str = "zfTi0I1e0yQg0kDEzjAmXXn0rYHAJCRg+orm2Kb57P8=";
const ROOT_STAGING: &str = "odOcJyqxQLvRjzb4C6pixYmGR3FZPinoCScHmINCE64=";
const B64: base64::engine::general_purpose::GeneralPurpose = base64::engine::general_purpose::STANDARD;

/// What this identity keeps: its grant, and the root key's naming of the
/// names key that signed it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Kept {
    pub grant: Grant,
    pub names_key: NamesKey,
}

/// The root key this build checks against: the one of the service it
/// talks to.
pub(crate) fn names_root() -> [u8; 32] {
    root_for(delivery::api_url())
}

fn root_for(api_url: &str) -> [u8; 32] {
    let encoded = if api_url.contains("staging") { ROOT_STAGING } else { ROOT_PRODUCTION };
    B64.decode(encoded).ok().and_then(|bytes| bytes.try_into().ok()).expect("a root key is 32 bytes")
}

/// What a device signs to ask for its identity's statement: the mailbox's
/// line, over the hash of the name asked for.
pub(crate) fn ask_line(identity: &str, device: &str, at: u64, name: &str) -> String {
    delivery::collect_message("name-grant", identity, device, at, &[hex::encode(flowsta_names::name_hash(name))])
}

/// What an answer holds, when the grant is for this identity and this
/// name and checks from the root key down.
pub(crate) fn accepted(answer: &Value, identity: &[u8; 32], name: &str, root: &[u8; 32]) -> Result<Kept, &'static str> {
    let grant: Grant = answer.get("grant").cloned().and_then(|g| serde_json::from_value(g).ok()).ok_or("no statement in the answer")?;
    let names_key: NamesKey = answer.get("names_key").cloned().and_then(|k| serde_json::from_value(k).ok()).ok_or("the answer does not say which key signed")?;
    if &grant.identity != identity {
        return Err("the statement is for another identity");
    }
    if grant.name != name {
        return Err("the statement is for another name");
    }
    names_key.check(root).map_err(|_| "the key that signed is not one the root key named")?;
    grant.check_under(&names_key, root).map_err(|_| "the statement is not signed by the names key")?;
    Ok(Kept { grant, names_key })
}

/// What this identity keeps, when it still checks.
pub(crate) async fn held(state: &Arc<AppState>) -> Option<Kept> {
    let me = format::did_key(&agreements::me(state)?)?;
    let root = names_root();
    crate::sealed::sealed_list_inner(state)
        .await
        .ok()?
        .into_iter()
        .filter(|item| item.entry_type == GRANT_TYPE)
        .filter_map(|item| serde_json::from_value::<Kept>(item.body).ok())
        .filter(|kept| kept.grant.identity == me && kept.grant.check_under(&kept.names_key, &root).is_ok())
        .max_by_key(|kept| kept.grant.granted_at)
}

/// The username this Vault knows its identity by, in the form a statement
/// holds.
fn my_name(state: &AppState) -> Option<String> {
    state.vault_config.lock().unwrap().as_ref().and_then(|c| c.web_username.clone()).and_then(|name| flowsta_names::normalize(&name))
}

async fn ask(me: &str, identity: &[u8; 32], name: &str, root: &[u8; 32]) -> Result<Kept, String> {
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
    accepted(&answer, identity, name, root).map_err(str::to_string)
}

/// Once the identity has a username and this Vault keeps no statement for
/// it, ask for one, check it and keep it. Runs with the minute's round and
/// does nothing once the statement is held.
pub(crate) async fn round(state: &Arc<AppState>) {
    // The identity and name a statement is already held for, so the round
    // reads nothing once it is.
    static SETTLED: Mutex<Option<(String, String)>> = Mutex::new(None);
    static ASKED_AT: AtomicU64 = AtomicU64::new(0);
    let (Some(me), Some(name)) = (agreements::me(state), my_name(state)) else { return };
    let now = (me.clone(), name.clone());
    if SETTLED.lock().unwrap().as_ref() == Some(&now) {
        return;
    }
    let Some(identity) = format::did_key(&me) else { return };
    if held(state).await.is_some_and(|kept| kept.grant.name == name) {
        *SETTLED.lock().unwrap() = Some(now);
        return;
    }
    let at = agreements::now_ms();
    if at.saturating_sub(ASKED_AT.load(Ordering::Relaxed)) < ASK_AGAIN_MS {
        return;
    }
    ASKED_AT.store(at, Ordering::Relaxed);
    match ask(&me, &identity, &name, &names_root()).await {
        Ok(kept) => match crate::seals::store(state, GRANT_TYPE, GRANT_ID.to_string(), &kept).await {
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
    fn a_statement_is_kept_only_when_it_checks_from_the_root_key_down() {
        const ROOT: [u8; 32] = [9; 32];
        let (dana, root) = (key(&DANA), key(&ROOT));
        let named = NamesKey::issue(&ROOT, &key(&NAMES), 500);
        let answer = |grant: &Grant, names_key: &NamesKey| json!({ "grant": grant, "names_key": names_key });
        let good = Grant::issue(&NAMES, &dana, "dana", 1000).unwrap();
        let kept = Kept { grant: good.clone(), names_key: named.clone() };
        assert_eq!(accepted(&answer(&good, &named), &dana, "dana", &root), Ok(kept.clone()));
        // As the service writes it: base64 keys and signatures.
        let wire = json!({
            "grant": { "identity": B64.encode(dana), "name": "dana", "granted_at": 1000, "signature": B64.encode(&good.signature) },
            "names_key": { "key": B64.encode(key(&NAMES)), "from": 500, "root_signature": B64.encode(&named.root_signature) },
        });
        assert_eq!(accepted(&wire, &dana, "dana", &root), Ok(kept.clone()));
        // And as the Vault keeps it.
        assert_eq!(serde_json::from_value::<Kept>(serde_json::to_value(&kept).unwrap()).unwrap(), kept);

        assert_eq!(accepted(&json!({}), &dana, "dana", &root), Err("no statement in the answer"));
        assert_eq!(accepted(&json!({ "grant": good }), &dana, "dana", &root), Err("the answer does not say which key signed"));
        assert_eq!(accepted(&answer(&good, &named), &key(&ACME), "dana", &root), Err("the statement is for another identity"));
        assert_eq!(accepted(&answer(&good, &named), &dana, "danb", &root), Err("the statement is for another name"));
        // A key the root key did not name: one that names itself, or named by a stranger.
        for seed in [&NAMES, &ACME] {
            let unnamed = NamesKey::issue(seed, &key(&NAMES), 500);
            assert_eq!(accepted(&answer(&good, &unnamed), &dana, "dana", &root), Err("the key that signed is not one the root key named"));
        }
        // Another build's root key (staging's answer to a production Vault).
        assert_eq!(accepted(&answer(&good, &named), &dana, "dana", &key(&ACME)), Err("the key that signed is not one the root key named"));
        // A real names key, a statement signed by something else, or changed, or from before the key began.
        for seed in [&DANA, &ACME] {
            let forged = Grant::issue(seed, &dana, "dana", 1000).unwrap();
            assert_eq!(accepted(&answer(&forged, &named), &dana, "dana", &root), Err("the statement is not signed by the names key"));
        }
        assert_eq!(accepted(&answer(&Grant { granted_at: 999, ..good.clone() }, &named), &dana, "dana", &root), Err("the statement is not signed by the names key"));
        let early = Grant::issue(&NAMES, &dana, "dana", 499).unwrap();
        assert_eq!(accepted(&answer(&early, &named), &dana, "dana", &root), Err("the statement is not signed by the names key"));
    }

    #[test]
    fn each_service_has_its_own_root_key() {
        let production = root_for("https://auth-api.flowsta.com");
        let staging = root_for("https://auth-api-staging.flowsta.com");
        assert_ne!(production, staging);
        assert_eq!(B64.encode(production), ROOT_PRODUCTION);
        assert_eq!(B64.encode(staging), ROOT_STAGING);
    }
}
