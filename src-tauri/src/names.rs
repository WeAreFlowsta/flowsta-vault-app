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
//!
//! A person who chose to be found by their username has the same statement
//! on the identity network, filed under the hash of the name. Looking a
//! name up asks that network first (`on_network`) and checks the statement
//! it gives the same way, from the root key down; Flowsta's service is
//! asked when the network has no answer in a few seconds or holds nothing
//! for the name, which is the case for every name that is not published.
//!
//! Publishing is the person's choice ("People can find me by my username"),
//! on until they turn it off (their profile page already shows the same
//! name and identity to anyone), and kept in their private data so every
//! device of theirs follows it. On: the
//! kept statement is written to the network with the name beside it. Off:
//! the identity signs a release of the name there. A network keeps what was
//! written to it, so a release does not erase the earlier statement; it
//! makes every reader stop answering with it. Turning it on again takes a
//! statement dated after the release, which Flowsta's service signs when
//! asked.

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
/// How long a lookup waits for the network before Flowsta is asked.
const NETWORK_WAIT: std::time::Duration = std::time::Duration::from_secs(4);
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

/// What the identity network says of a name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum OnNetwork {
    /// This identity holds it, by a statement that checks.
    Holder([u8; 32]),
    /// The network answered and holds no statement for it: the name is not
    /// published, or nobody has it.
    Nobody,
    /// No answer to act on: no network yet, no answer in time, two
    /// identities holding the name at once, or a statement that does not
    /// check.
    NotKnown,
}

/// A grant as the identity network holds it: the hash of the name, and
/// the name beside it when the person published it.
#[derive(Deserialize)]
struct GrantOnNetwork {
    identity: holochain_types::prelude::AgentPubKey,
    name_hash: Vec<u8>,
    granted_at: i64,
    names_key: KeyOnNetwork,
    signature: Vec<u8>,
}

#[derive(Deserialize)]
struct KeyOnNetwork {
    key: Vec<u8>,
    from: i64,
    root_signature: Vec<u8>,
}

/// The identity a grant from the network gives `name` to, when the grant
/// is of that name and checks from the root key down. The network's own
/// peers checked it already; a reader checks what it acts on.
fn holder_of(grant: &GrantOnNetwork, name: &str, root: &[u8; 32]) -> Option<[u8; 32]> {
    if grant.name_hash != flowsta_names::name_hash(name) {
        return None;
    }
    let identity: [u8; 32] = grant.identity.get_raw_32().try_into().ok()?;
    let names_key = NamesKey { key: grant.names_key.key.clone().try_into().ok()?, from: u64::try_from(grant.names_key.from).ok()?, root_signature: grant.names_key.root_signature.clone() };
    let statement = Grant { identity, name: name.to_string(), granted_at: u64::try_from(grant.granted_at).ok()?, signature: grant.signature.clone() };
    statement.check_under(&names_key, root).ok()?;
    Some(identity)
}

/// Who holds a name (in the form a statement holds), by the identity
/// network.
pub(crate) async fn on_network(state: &Arc<AppState>, name: &str) -> OnNetwork {
    #[derive(Deserialize)]
    struct NameStanding {
        holder: Option<holochain_types_07::prelude::Record>,
        contested: bool,
    }
    let asked = async {
        let (client, role) = crate::identity_07::identity_client_v16(state).await.ok()?;
        let payload = rmp_serde::to_vec_named(&flowsta_names::name_hash(name).to_vec()).ok()?;
        client.call(&role, "names", "resolve_name", payload).await.ok()
    };
    let Ok(Some(bytes)) = tokio::time::timeout(NETWORK_WAIT, asked).await else { return OnNetwork::NotKnown };
    let Ok(standing) = rmp_serde::from_slice::<NameStanding>(&bytes) else { return OnNetwork::NotKnown };
    if standing.contested {
        return OnNetwork::NotKnown;
    }
    let Some(record) = standing.holder else { return OnNetwork::Nobody };
    crate::hc::view_07(&record)
        .ok()
        .and_then(|view| view.entry_as::<GrantOnNetwork>().ok())
        .and_then(|grant| holder_of(&grant, name, &names_root()))
        .map_or(OnNetwork::NotKnown, OnNetwork::Holder)
}

/// An identity's key as the address people paste and agreements name.
pub(crate) fn did_of(identity: &[u8; 32]) -> String {
    format!("did:flowsta:u{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(crate::key_derivation::construct_agent_pub_key_bytes(identity)))
}

// ── "People can find me by my username" ─────────────────────────────────

/// The private record of the choice. One record: a later choice replaces it.
const CHOICE_TYPE: &str = "name-findable";
const CHOICE_ID: &str = "name-findable";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub(crate) struct Choice {
    pub on: bool,
    /// Unix ms: when it was chosen.
    pub at: u64,
    /// Unix ms inside the release this identity last signed for its name.
    #[serde(default)]
    pub released_at: Option<u64>,
}

/// What the choice and the network's answer call for.
#[derive(Debug, PartialEq)]
enum Step {
    Nothing,
    /// Write the kept statement, or one asked for anew when the kept one
    /// is dated at or before this identity's own release.
    Publish { fresh: bool },
    Release,
}

/// What holds until the person chooses: findable.
const UNCHOSEN: Choice = Choice { on: true, at: 0, released_at: None };

fn step(choice: Option<Choice>, network: OnNetwork, me: &[u8; 32], granted_at: u64) -> Step {
    match (choice.unwrap_or(UNCHOSEN), network) {
        (Choice { on: true, released_at, .. }, OnNetwork::Nobody) => Step::Publish { fresh: released_at.is_some_and(|released| granted_at <= released) },
        (Choice { on: false, .. }, OnNetwork::Holder(holder)) if holder == *me => Step::Release,
        // Already as chosen, held by another identity (not this one's to
        // change), or no answer to act on.
        _ => Step::Nothing,
    }
}

async fn choice(state: &Arc<AppState>) -> Option<Choice> {
    crate::sealed::sealed_list_inner(state).await.ok()?.into_iter().filter(|item| item.entry_type == CHOICE_TYPE).filter_map(|item| serde_json::from_value::<Choice>(item.body).ok()).max_by_key(|c| c.at)
}

#[derive(Serialize)]
struct KeyOut {
    key: Vec<u8>,
    from: i64,
    root_signature: Vec<u8>,
}

fn agent(identity: &[u8; 32]) -> holochain_types::prelude::AgentPubKey {
    holochain_types::prelude::AgentPubKey::from_raw_39(crate::key_derivation::construct_agent_pub_key_bytes(identity).to_vec())
}

async fn write(state: &Arc<AppState>, what: &str, payload: Vec<u8>) -> Result<(), String> {
    let (client, role) = crate::identity_07::identity_client_v16(state).await?;
    client.call(&role, "names", what, payload).await?;
    Ok(())
}

/// The kept statement, written to the network with the name beside it.
async fn publish_grant(state: &Arc<AppState>, kept: &Kept) -> Result<(), String> {
    #[derive(Serialize)]
    struct GrantInput {
        identity: holochain_types::prelude::AgentPubKey,
        name_hash: Vec<u8>,
        granted_at: i64,
        names_key: KeyOut,
        signature: Vec<u8>,
        name: Option<String>,
    }
    let input = GrantInput {
        identity: agent(&kept.grant.identity),
        name_hash: flowsta_names::name_hash(&kept.grant.name).to_vec(),
        granted_at: kept.grant.granted_at as i64,
        names_key: KeyOut { key: kept.names_key.key.to_vec(), from: kept.names_key.from as i64, root_signature: kept.names_key.root_signature.clone() },
        signature: kept.grant.signature.clone(),
        name: Some(kept.grant.name.clone()),
    };
    write(state, "publish_grant", rmp_serde::to_vec_named(&input).map_err(|e| e.to_string())?).await
}

/// This identity's own release of its name, written to the network.
async fn publish_release(state: &Arc<AppState>, identity_seed: &[u8; 32], name: &str, at: u64) -> Result<(), String> {
    #[derive(Serialize)]
    struct ReleaseInput {
        identity: holochain_types::prelude::AgentPubKey,
        name_hash: Vec<u8>,
        released_at: i64,
        names_key: Option<KeyOut>,
        signature: Vec<u8>,
    }
    let identity = crate::key_derivation::public_key_of_seed(identity_seed);
    let release = flowsta_names::Release::issue(identity_seed, &identity, &flowsta_names::name_hash(name), at);
    let input = ReleaseInput { identity: agent(&identity), name_hash: release.name_hash.to_vec(), released_at: at as i64, names_key: None, signature: release.signature };
    write(state, "publish_release", rmp_serde::to_vec_named(&input).map_err(|e| e.to_string())?).await
}

/// Bring the network to the person's choice. Runs with the minute's round;
/// reads the network only until the two agree, and again after a change.
async fn follow_choice(state: &Arc<AppState>, me: &str, identity: &[u8; 32], name: &str, kept: &Kept) {
    static AGREED: Mutex<Option<(String, String, u64)>> = Mutex::new(None);
    static TRIED_AT: AtomicU64 = AtomicU64::new(0);
    const TRY_AGAIN_MS: u64 = 5 * 60 * 1000;
    let chosen = choice(state).await.unwrap_or(UNCHOSEN);
    let now = (me.to_string(), name.to_string(), chosen.at);
    if AGREED.lock().unwrap().as_ref() == Some(&now) {
        return;
    }
    let at = agreements::now_ms();
    if at.saturating_sub(TRIED_AT.load(Ordering::Relaxed)) < TRY_AGAIN_MS {
        return;
    }
    let network = on_network(state, name).await;
    let done = match step(Some(chosen), network, identity, kept.grant.granted_at) {
        // No answer is not agreement: asked again at the next round.
        Step::Nothing if network == OnNetwork::NotKnown => return,
        Step::Nothing => Ok(()),
        Step::Publish { fresh: false } => publish_grant(state, kept).await,
        Step::Publish { fresh: true } => match ask(me, identity, name, &names_root()).await {
            Ok(fresh) => match crate::seals::store(state, GRANT_TYPE, GRANT_ID.to_string(), &fresh).await {
                Ok(()) => publish_grant(state, &fresh).await,
                Err(e) => Err(e),
            },
            Err(why) => Err(why),
        },
        Step::Release => {
            let seed: Option<[u8; 32]> = state.vault_config.lock().unwrap().as_ref().and_then(|c| c.device_seed.as_deref()).and_then(|s| s.try_into().ok());
            match seed {
                Some(seed) => match publish_release(state, &seed, name, at).await {
                    Ok(()) => crate::seals::store(state, CHOICE_TYPE, CHOICE_ID.to_string(), &Choice { released_at: Some(at), ..chosen }).await,
                    Err(e) => Err(e),
                },
                None => Err("locked".to_string()),
            }
        }
    };
    match done {
        Ok(()) => *AGREED.lock().unwrap() = Some(now),
        Err(why) => {
            TRIED_AT.store(at, Ordering::Relaxed);
            log::info!("[names] the network does not follow the choice yet: {}", why.chars().take(140).collect::<String>());
        }
    }
}

/// What Settings shows: the username, and whether people can find this
/// identity by it.
#[derive(Serialize)]
pub struct Findable {
    pub name: Option<String>,
    pub on: bool,
}

#[tauri::command]
pub async fn name_findable(state: tauri::State<'_, Arc<AppState>>) -> Result<Findable, String> {
    name_findable_inner(state.inner()).await
}

pub(crate) async fn name_findable_inner(state: &Arc<AppState>) -> Result<Findable, String> {
    Ok(Findable { name: my_name(&state), on: choice(&state).await.unwrap_or(UNCHOSEN).on })
}

#[tauri::command]
pub async fn name_set_findable(on: bool, state: tauri::State<'_, Arc<AppState>>) -> Result<Findable, String> {
    name_set_findable_inner(on, state.inner()).await
}

pub(crate) async fn name_set_findable_inner(on: bool, state: &Arc<AppState>) -> Result<Findable, String> {
    let name = my_name(&state).ok_or("Choose a username first.")?;
    let before = choice(&state).await;
    crate::seals::store(&state, CHOICE_TYPE, CHOICE_ID.to_string(), &Choice { on, at: agreements::now_ms(), released_at: before.and_then(|c| c.released_at) }).await.map_err(|_| "That could not be saved just now. Try again in a minute.".to_string())?;
    Ok(Findable { name: Some(name), on })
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
    let Some(identity) = format::did_key(&me) else { return };
    // The statement is kept: what is left is the person's choice about
    // being found by the name.
    static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
    if SETTLED.lock().unwrap().as_ref() == Some(&now) {
        let kept = KEPT.lock().unwrap().clone();
        if let Some(kept) = kept {
            follow_choice(state, &me, &identity, &name, &kept).await;
        }
        return;
    }
    if let Some(kept) = held(state).await.filter(|kept| kept.grant.name == name) {
        *KEPT.lock().unwrap() = Some(kept);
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
                *KEPT.lock().unwrap() = Some(kept);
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
    fn a_grant_from_the_network_names_its_holder_only_when_it_checks() {
        const ROOT: [u8; 32] = [9; 32];
        let (dana, root) = (key(&DANA), key(&ROOT));
        let named = NamesKey::issue(&ROOT, &key(&NAMES), 500);
        let signed = Grant::issue(&NAMES, &dana, "dana", 1000).unwrap();
        let on_network = |identity: &[u8; 32], name: &str, grant: &Grant, names_key: &NamesKey| GrantOnNetwork {
            identity: holochain_types::prelude::AgentPubKey::from_raw_39(crate::key_derivation::construct_agent_pub_key_bytes(identity).to_vec()),
            name_hash: flowsta_names::name_hash(name).to_vec(),
            granted_at: grant.granted_at as i64,
            names_key: KeyOnNetwork { key: names_key.key.to_vec(), from: names_key.from as i64, root_signature: names_key.root_signature.clone() },
            signature: grant.signature.clone(),
        };
        assert_eq!(holder_of(&on_network(&dana, "dana", &signed, &named), "dana", &root), Some(dana));
        // Asked for another name, or the record filed under another name's hash.
        assert_eq!(holder_of(&on_network(&dana, "dana", &signed, &named), "danb", &root), None);
        assert_eq!(holder_of(&on_network(&dana, "danb", &signed, &named), "danb", &root), None);
        // A real grant with another identity written beside it.
        assert_eq!(holder_of(&on_network(&key(&ACME), "dana", &signed, &named), "dana", &root), None);
        // A names key the root key did not name, and another network's root key.
        let unnamed = NamesKey::issue(&ACME, &key(&NAMES), 500);
        assert_eq!(holder_of(&on_network(&dana, "dana", &signed, &unnamed), "dana", &root), None);
        assert_eq!(holder_of(&on_network(&dana, "dana", &signed, &named), "dana", &key(&ACME)), None);
        // Signed by something that is not the names key.
        let forged = Grant::issue(&ACME, &dana, "dana", 1000).unwrap();
        assert_eq!(holder_of(&on_network(&dana, "dana", &forged, &named), "dana", &root), None);
        // A time before 1970 is no time.
        let mut early = on_network(&dana, "dana", &signed, &named);
        early.granted_at = -1;
        assert_eq!(holder_of(&early, "dana", &root), None);
    }

    #[test]
    fn the_network_is_brought_to_the_choice_and_no_further() {
        let (me, other) = (key(&DANA), key(&ACME));
        let on = |released_at| Some(Choice { on: true, at: 5000, released_at });
        let off = Some(Choice { on: false, at: 5000, released_at: None });
        // Nothing chosen yet: findable, as if it had been turned on.
        assert_eq!(step(None, OnNetwork::Nobody, &me, 1000), Step::Publish { fresh: false });
        for network in [OnNetwork::Holder(me), OnNetwork::Holder(other), OnNetwork::NotKnown] {
            assert_eq!(step(None, network, &me, 1000), Step::Nothing);
        }
        assert_eq!(step(on(None), OnNetwork::Nobody, &me, 1000), Step::Publish { fresh: false });
        assert_eq!(step(on(None), OnNetwork::Holder(me), &me, 1000), Step::Nothing, "already there");
        assert_eq!(step(on(None), OnNetwork::Holder(other), &me, 1000), Step::Nothing, "another identity's statement is not this one's to change");
        assert_eq!(step(on(None), OnNetwork::NotKnown, &me, 1000), Step::Nothing, "no answer: nothing is written on a guess");
        // On again after a release: the kept statement is dated before it.
        assert_eq!(step(on(Some(2000)), OnNetwork::Nobody, &me, 1000), Step::Publish { fresh: true });
        assert_eq!(step(on(Some(2000)), OnNetwork::Nobody, &me, 2000), Step::Publish { fresh: true });
        assert_eq!(step(on(Some(2000)), OnNetwork::Nobody, &me, 2001), Step::Publish { fresh: false });
        assert_eq!(step(off, OnNetwork::Holder(me), &me, 1000), Step::Release);
        assert_eq!(step(off, OnNetwork::Holder(other), &me, 1000), Step::Nothing);
        assert_eq!(step(off, OnNetwork::Nobody, &me, 1000), Step::Nothing);
        assert_eq!(step(off, OnNetwork::NotKnown, &me, 1000), Step::Nothing);
        // A choice kept before releases were recorded still reads.
        assert_eq!(serde_json::from_value::<Choice>(json!({ "on": true, "at": 7 })).unwrap(), Choice { on: true, at: 7, released_at: None });
    }

    #[test]
    fn an_identity_is_written_as_the_address_agreements_name() {
        let dana = key(&DANA);
        assert_eq!(format::did_key(&did_of(&dana)), Some(dana));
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
