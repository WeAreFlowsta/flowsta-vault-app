//! A time that is not the writer's own: when the network's nodes held a
//! record.
//!
//! A public record states a time, and that time is its writer's clock. A
//! wait or a date cannot rest on it: whoever gains would set it. So the
//! writer asks the always-on nodes of the public signing network to hold
//! the record. Each node writes, with its own clock, that it held the
//! record, and a reader takes the time from those.
//!
//! Whose word counts is a signed list: the node manifest of this Vault's
//! channel names the nodes' keys and how many of them must agree
//! (`holders`). It is signed by Team Flowsta, checked here, and kept on
//! disk so a Vault that is offline still reads times.
//!
//! The list is asked of the nodes themselves, on the public network: each
//! node hands over the signed manifest it runs by, and the signature is
//! what counts, never the node's word. Flowsta's service is asked for it
//! only where the nodes' answers are not enough (see [`api_wanted`]). A
//! copy built into the Vault starts a new install off, and is the floor a
//! kept list never falls below.
//!
//! One node alone is never believed where the list asks for more. With
//! `need` nodes asked for, two times come out of the nodes' words:
//!
//! * `from`: the record existed no later than this, in the eyes of `need`
//!   nodes (the `need`-th earliest time). A wait is counted from it: one
//!   node that names too early a time does not start a wait early.
//! * `by`: `need` nodes held the record with their clocks at or past this
//!   (the `need`-th latest time). A date, or the end of a wait, is read
//!   from it: one node that names too late a time does not bring a date.
//!
//! A node that held the same thing twice counts with its earliest word
//! for `from` and its latest for `by`. So whatever turns up later (another
//! node's word, an older or a newer word of the same node) only moves
//! `from` earlier and `by` later: a wait that is over stays over and a
//! date that has come stays come.
//!
//! A node's word is a word on when, never on whether: a reader checks the
//! record itself before asking its time. What a record view carries is
//! checked here too (the author's signature over the action, the entry
//! against the action), so a peer that answers for the network cannot make
//! up a node's word.

use crate::commands::AppState;
use crate::hc::{AppClient, Line, RecordView};
use holochain_types_07::prelude::{ActionHash, AgentPubKey};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The signing v1.7 zome's entry kinds this module reads (zome 0).
pub(crate) const SEAL_ENTRY: u8 = 3;
pub(crate) const HELD_ENTRY: u8 = 4;

/// The identity that signs the staging channel's node manifest. Counted by
/// a Vault built for staging only; a release build never reads it.
const STAGING_SIGNERS: &[&str] = &["did:flowsta:uhCAkzvB6EaHdlZblEAVo8AcGb2PZqpd7W8GDzWyMqFq9xrlHN7pY"];

/// The most nodes a list names.
const NODES_MAX: usize = 32;
/// The most records one ask names (the node program takes no more).
pub(crate) const ASK_MAX: usize = 64;
/// How long the nodes' answers are waited for.
const NODES_ANSWER_WITHIN: Duration = Duration::from_secs(8);
/// Flowsta's service is asked at least this often whatever the nodes say,
/// so a node that holds back a newer list cannot keep a Vault on an old one.
const API_AT_LEAST_EVERY_MS: u64 = 7 * 24 * 60 * 60 * 1000;
/// Beside the list: when Flowsta's service last gave one that checked out.
const API_SEEN_FILE: &str = "node-holders.api-seen";
/// Beside the list: the secret this device's grant asks of a node that answers.
/// It sits in the identity's own folder: the grant is on that identity's cell.
const SECRET_FILE: &str = "node-answers.secret";
const GRANT_TAG: &str = "node answers";
/// The most answers looked at from one node in one ask.
const ANSWERS_FROM_ONE: usize = 4;
/// The next read is put off by up to this much more, picked by chance, so
/// Vaults that started together do not all ask the nodes in the same minute.
const READ_AGAIN_SPREAD_SECS: u64 = 30 * 60;

/// The lists built into this Vault, one per channel: where a new install
/// starts, and the least a kept list is allowed to be.
const BUILT_IN: [(&str, &str); 2] = [("staging", include_str!("node_manifests/staging.json")), ("stable", include_str!("node_manifests/stable.json"))];

/// The list is read from the network again after this long.
const READ_AGAIN: Duration = Duration::from_secs(6 * 60 * 60);
/// After a read that failed, the next try waits this long.
const TRY_AGAIN: Duration = Duration::from_secs(15 * 60);
const LIST_FILE: &str = "node-holders.json";
/// A node manifest is a few KB; more than this is not one.
const LIST_BYTES_MAX: usize = 256 * 1024;

/// The nodes whose word on a time counts, and how many must agree.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Holders {
    pub need: usize,
    /// Each node's key on the public signing network.
    pub nodes: Vec<[u8; 32]>,
}

/// The channel this build reads, and who signs it.
fn channel() -> (&'static str, &'static [&'static str]) {
    channel_for(crate::delivery::api_url())
}

fn channel_for(api_url: &str) -> (&'static str, &'static [&'static str]) {
    if api_url.contains("staging") {
        ("staging", STAGING_SIGNERS)
    } else {
        ("stable", crate::updater::SIGNERS)
    }
}

/// The list a signed node manifest carries, with the manifest's sequence.
/// Refused unless one of `trusted` signed it for this channel.
///
/// ```json
/// "holders": { "need": 2, "keys": ["uhCAk...", "uhCAk..."] }
/// ```
///
/// `need` is at least 2 wherever the list names more than one node, so one
/// node's word alone never counts unless it is the only node there is.
pub(crate) fn holders_of(manifest: &Value, channel: &str, trusted: &[&str]) -> Result<(u64, Holders), String> {
    flowsta_manifest::verify(flowsta_manifest::Kind::Node, manifest, trusted, 1).map_err(|e| format!("the list of nodes is not signed as it must be: {e}"))?;
    if manifest.get("channel").and_then(Value::as_str) != Some(channel) {
        return Err("the list of nodes is for another channel".into());
    }
    let sequence = manifest.get("sequence").and_then(Value::as_u64).ok_or("the list of nodes has no sequence")?;
    let holders = manifest.get("holders").ok_or("the node manifest names no nodes to take a time from")?;
    let keys = holders.get("keys").and_then(Value::as_array).ok_or("the list of nodes has no keys")?;
    if keys.is_empty() || keys.len() > NODES_MAX {
        return Err(format!("the list of nodes names 1 to {NODES_MAX} nodes"));
    }
    let mut nodes: Vec<[u8; 32]> = Vec::new();
    for key in keys {
        let node = key.as_str().and_then(|key| flowsta_manifest::did_key(&format!("did:flowsta:{key}"))).ok_or("a node's key in the list does not read")?;
        if nodes.contains(&node) {
            return Err("the list of nodes names a node twice".into());
        }
        nodes.push(node);
    }
    let need = holders.get("need").and_then(Value::as_u64).and_then(|need| usize::try_from(need).ok()).ok_or("the list of nodes does not say how many must agree")?;
    if need < nodes.len().min(2) || need > nodes.len() {
        return Err("the list of nodes asks for fewer than two nodes to agree, or for more than it names".into());
    }
    Ok((sequence, Holders { need, nodes }))
}

/// The two times the nodes' words give for one record.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Times {
    /// The record existed no later than this (see the module's words).
    pub from: u64,
    /// As many nodes as must agree held it at or past this.
    pub by: u64,
}

/// What the nodes' words come to: only nodes on the list, each once, and
/// nothing until as many as the list asks for have spoken. A node may have
/// held the same thing more than once: its earliest word counts for
/// `from` and its latest for `by`, so a word that turns up later can only
/// move `from` earlier and `by` later, never the other way.
pub(crate) fn agreed(words: &[([u8; 32], u64)], holders: &Holders) -> Option<Times> {
    let of = |node: &[u8; 32]| -> Vec<u64> { words.iter().filter(|(who, _)| who == node).map(|(_, at)| *at).collect() };
    let mut earliest: Vec<u64> = holders.nodes.iter().filter_map(|node| of(node).into_iter().min()).collect();
    let mut latest: Vec<u64> = holders.nodes.iter().filter_map(|node| of(node).into_iter().max()).collect();
    if holders.need == 0 || earliest.len() < holders.need {
        return None;
    }
    earliest.sort_unstable();
    latest.sort_unstable();
    Some(Times { from: earliest[holders.need - 1], by: latest[latest.len() - holders.need] })
}

fn blake2b_256(bytes: &[u8]) -> Vec<u8> {
    use blake2::Digest;
    blake2::Blake2b::<blake2::digest::consts::U32>::digest(bytes).to_vec()
}

/// A record whose own proof holds: who wrote it, and its entry's bytes.
pub(crate) struct Checked {
    pub author: [u8; 32],
    pub entry: Vec<u8>,
    /// The record's own time, its writer's clock (unix ms).
    pub written_at: u64,
    /// The record's hash, made from its action.
    pub hash: ActionHash,
}

/// Checks a record as it came from the network, trusting nobody who
/// passed it on: the action hashes to the record's hash, its author's
/// signature over it verifies, the entry hashes to the entry the action
/// names, and it is the kind of record expected.
pub(crate) fn checked(view: &RecordView, entry_index: u8) -> Result<Checked, String> {
    use holochain_types_07::prelude::{Action, AppEntryBytes, Entry, EntryHash, EntryType, SerializedBytes, SignedActionHashed, UnsafeBytes};
    if view.line != Line::V07 {
        return Err("the record is from another line".into());
    }
    let sah: SignedActionHashed = rmp_serde::from_slice(&view.signed_action).map_err(|e| format!("the record's action does not decode: {e}"))?;
    let action: &Action = sah.action();
    let bytes = holochain_types_07::prelude::encode(action).map_err(|e| format!("the record's action does not encode: {e}"))?;
    // The hash is made here from the action, never parsed from what was
    // handed over: bytes that are no hash at all are only a mismatch.
    let hash = ActionHash::from_raw_32(blake2b_256(&bytes));
    if hash.get_raw_39() != view.action_hash.as_slice() {
        return Err("the record's action does not hash to its hash".into());
    }
    let author: [u8; 32] = action.author().get_raw_32().try_into().map_err(|_| "an agent key is 32 bytes".to_string())?;
    let verifies = ed25519_dalek::VerifyingKey::from_bytes(&author).map(|key| key.verify_strict(&bytes, &ed25519_dalek::Signature::from_bytes(&sah.signature().0)).is_ok()).unwrap_or(false);
    if !verifies {
        return Err("the record's author did not sign it".into());
    }
    let Some((entry_hash, EntryType::App(def))) = action.entry_data() else { return Err("the record carries no entry".into()) };
    if (def.zome_index.0, def.entry_index.0) != (0, entry_index) {
        return Err("the record is another kind of record".into());
    }
    let entry = view.entry.clone().ok_or("the record came without its entry")?;
    let hashed = EntryHash::with_data_sync(&Entry::App(AppEntryBytes(SerializedBytes::from(UnsafeBytes::from(entry.clone())))));
    if hashed != *entry_hash {
        return Err("the record's entry is not the one its action names".into());
    }
    let written_at = u64::try_from(action.timestamp().as_micros() / 1000).map_err(|_| "the record's time does not read".to_string())?;
    Ok(Checked { author, entry, written_at, hash })
}

/// A node's held record on the public signing network.
#[derive(Deserialize)]
struct HeldEntry {
    held_at: i64,
    records: Vec<ActionHash>,
}

/// A seal's root, from its record's entry.
#[derive(Deserialize)]
struct SealRoot {
    #[serde(with = "serde_bytes")]
    root: Vec<u8>,
}

/// How far a held record's stated time may be from the record's own time
/// (the network's rule, checked again here).
const HELD_CLOCK_MS: u64 = 10 * 60 * 1000;

/// One node's word on `record`, from a held record that checks out and
/// lists it: the node and its time.
pub(crate) fn word_of(view: &RecordView, record: &ActionHash) -> Result<([u8; 32], u64), String> {
    let held = checked(view, HELD_ENTRY)?;
    let entry: HeldEntry = rmp_serde::from_slice(&held.entry).map_err(|e| format!("a held record does not decode: {e}"))?;
    if !entry.records.contains(record) {
        return Err("the held record does not list this record".into());
    }
    let at = u64::try_from(entry.held_at).map_err(|_| "a held record's time does not read".to_string())?;
    if at.abs_diff(held.written_at) > HELD_CLOCK_MS {
        return Err("a held record's time is not its own record's time".into());
    }
    Ok((held.author, at))
}

fn list_path(data_dir: &Path) -> PathBuf {
    data_dir.join(LIST_FILE)
}

/// The list this Vault last read and checked, from disk.
pub(crate) fn kept(data_dir: &Path) -> Option<(u64, Holders)> {
    let (channel, trusted) = channel();
    let bytes = std::fs::read(list_path(data_dir)).ok()?;
    holders_of(&serde_json::from_slice(&bytes).ok()?, channel, trusted).ok()
}

/// When the list may next be read from the network.
static NEXT_READ: Mutex<Option<Instant>> = Mutex::new(None);

/// A list that was offered: its sequence, its bytes as kept on disk, and
/// how many nodes offered that same sequence.
#[derive(Debug, PartialEq)]
pub(crate) struct Picked {
    pub sequence: u64,
    pub bytes: Vec<u8>,
    pub nodes_agree: usize,
}

/// The list to go by, from what was offered: each offer is a manifest's
/// bytes and the node it came from (`None` for Flowsta's service). An
/// offer counts only if it is signed for this channel and is no older
/// than the list kept (`have`); the highest sequence wins. A node counts
/// once, however often it answered.
pub(crate) fn pick(offers: &[(Option<[u8; 32]>, Vec<u8>)], have: Option<u64>, channel: &str, trusted: &[&str]) -> Option<Picked> {
    let mut good: Vec<(Option<[u8; 32]>, u64, &Vec<u8>)> = Vec::new();
    for (from, bytes) in offers {
        if bytes.len() > LIST_BYTES_MAX {
            continue;
        }
        let Ok(manifest) = serde_json::from_slice::<Value>(bytes) else { continue };
        let Ok((sequence, _)) = holders_of(&manifest, channel, trusted) else { continue };
        if have.is_none_or(|have| sequence >= have) {
            good.push((*from, sequence, bytes));
        }
    }
    let sequence = good.iter().map(|(_, sequence, _)| *sequence).max()?;
    let mut nodes: Vec<[u8; 32]> = good.iter().filter(|(_, at, _)| *at == sequence).filter_map(|(from, _, _)| *from).collect();
    nodes.sort_unstable();
    nodes.dedup();
    let bytes = good.iter().find(|(_, at, _)| *at == sequence).map(|(_, _, bytes)| (*bytes).clone())?;
    Some(Picked { sequence, bytes, nodes_agree: nodes.len() })
}

/// Whether Flowsta's service is asked for the list as well. Not when as
/// many nodes as the list in force asks for (`need`) handed over the same
/// newest list. Always while the list kept is only the one built in, and
/// once the service has not been heard from for a week: one node, or a
/// few that were retired, must not be able to keep a Vault on an old list.
pub(crate) fn api_wanted(picked: Option<&Picked>, need: usize, only_built_in: bool, api_seen: Option<u64>, now: u64) -> bool {
    let enough = picked.is_some_and(|picked| need > 0 && picked.nodes_agree >= need);
    let lately = api_seen.is_some_and(|seen| seen <= now && now - seen < API_AT_LEAST_EVERY_MS);
    !enough || only_built_in || !lately
}

/// The list built into this Vault for a channel, where it names nodes
/// and is signed as it must be.
fn built_in(channel: &str, trusted: &[&str]) -> Option<(u64, &'static str)> {
    let text = BUILT_IN.iter().find(|(name, _)| *name == channel)?.1;
    let (sequence, _) = holders_of(&serde_json::from_str(text).ok()?, channel, trusted).ok()?;
    Some((sequence, text))
}

fn keep(data_dir: &Path, bytes: &[u8]) -> Result<(), String> {
    let path = list_path(data_dir);
    let part = path.with_extension("json.part");
    std::fs::write(&part, bytes).and_then(|_| std::fs::rename(&part, &path)).map_err(|e| e.to_string())
}

/// What a node's answer holds: the manifest it runs by, as bytes to keep.
/// `None` for anything that is not an answer to the ask that carried
/// `nonce`: an answer kept from an earlier ask is not one to this ask.
pub(crate) fn answer_manifest(signal: &[u8], nonce: &[u8; 16]) -> Option<Vec<u8>> {
    if signal.len() > LIST_BYTES_MAX + 128 {
        return None;
    }
    let answer: Value = serde_json::from_slice(signal).ok()?;
    if answer.get("kind").and_then(Value::as_str) != Some("manifest") || answer.get("nonce").and_then(Value::as_str) != Some(hex::encode(nonce).as_str()) {
        return None;
    }
    let bytes = serde_json::to_vec(answer.get("manifest").filter(|manifest| manifest.is_object())?).ok()?;
    (bytes.len() <= LIST_BYTES_MAX).then_some(bytes)
}

/// What a node is asked: the channel, a nonce new with this ask that its
/// answer must give back, and the secret its answer must carry.
pub(crate) fn list_ask_bytes(channel: &str, nonce: &[u8; 16], secret: &[u8; 64]) -> Vec<u8> {
    format!(r#"{{"channel":{},"kind":"manifest","nonce":"{}","secret":"{}"}}"#, Value::from(channel), hex::encode(nonce), hex::encode(secret)).into_bytes()
}

fn grant_tag(secret: &[u8; 64]) -> String {
    use sha2::Digest;
    format!("{GRANT_TAG} {}", hex::encode(&sha2::Sha256::digest(secret)[..8]))
}

/// Whether this install's conductor runs under a key of its own. One that
/// runs as the identity's key (the identity's first device, or an install
/// from before devices had their own) may share that key with another
/// install: it writes no grant, so it never asks the nodes, and takes the
/// list from Flowsta's service.
fn own_key(state: &Arc<AppState>) -> bool {
    state.vault_config.lock().unwrap().as_ref().is_some_and(|config| config.has_own_conductor_key())
}

/// The secret a node's answer must carry, with the grant for it on this
/// device's chain. The grant is looked for on the chain each time, never
/// taken as made: a conductor whose data was made again has none. A new
/// secret is made only when the one kept has no grant; earlier grants of
/// this kind are then taken back, so a secret given out before stops working.
async fn answer_secret(state: &Arc<AppState>, client: &AppClient, role: &str, ws: &holochain_client_07::AppWebsocket, cell: &holochain_types_07::prelude::CellId) -> Result<[u8; 64], String> {
    use holochain_types_07::prelude::{CapSecret, Capability, GrantConstraint};
    let (admin_port, _) = crate::hc::line_ports(state, Line::V07)?;
    let admin = holochain_client_07::AdminWebsocket::connect(format!("localhost:{admin_port}"), Some(crate::conductor::node_origin())).await.map_err(|e| format!("the conductor did not answer: {e}"))?;
    let grants = admin.list_capability_grants(crate::signing_v17::app_id(), false).await.map_err(|e| format!("the grants could not be read: {e:?}"))?;
    let path = state.identity_root().join(SECRET_FILE);
    let kept: Option<[u8; 64]> = std::fs::read_to_string(&path).ok().and_then(|text| hex::decode(text.trim()).ok()).and_then(|bytes| bytes.try_into().ok());
    let ours = || grants.0.iter().filter(|(of, _)| of == cell).flat_map(|(_, infos)| infos.iter()).filter(|info| info.revoked_at.is_none() && info.cap_grant.capability == Capability::DirectSignal && info.cap_grant.tag.starts_with(GRANT_TAG));
    if let Some(secret) = kept.filter(|secret| ours().any(|info| info.cap_grant.tag == grant_tag(secret))) {
        // A grant beside the one in use (one made just before a Vault was
        // stopped, say) is taken back when nothing else is being written.
        let tag = grant_tag(&secret);
        if ours().any(|info| info.cap_grant.tag != tag) {
            if let Ok(_one_write_at_a_time) = state.commit_serial.try_lock() {
                for other in ours().filter(|info| info.cap_grant.tag != tag) {
                    let _ = admin.revoke_zome_call_capability(cell.clone(), other.action_hash.clone()).await;
                }
            }
        }
        return Ok(secret);
    }
    // One write to this device's chains at a time; when another is under
    // way the nodes are simply not asked this time.
    let _one_write_at_a_time = state.commit_serial.try_lock().map_err(|_| "this device is writing something else just now")?;
    // A cell takes signals only once it has been called: a read of this
    // device's own records there (its first call may itself write).
    client.call(role, "signing", "get_my_seals", mp(&())?).await?;
    let mut secret = [0u8; 64];
    lair_keystore_api::dependencies::sodoken::random::randombytes_buf(&mut secret).map_err(|e| e.to_string())?;
    // Kept before the grant is written, so a file that cannot be written
    // never leaves one grant after another on the chain.
    let part = path.with_extension("secret.part");
    let _ = std::fs::remove_file(&part);
    {
        use std::io::Write as _;
        let mut open = std::fs::OpenOptions::new();
        open.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            open.mode(0o600);
        }
        open.open(&part).and_then(|mut file| file.write_all(hex::encode(secret).as_bytes())).map_err(|e| e.to_string())?;
    }
    ws.grant_direct_signal_capability(cell.clone(), grant_tag(&secret), GrantConstraint::Transferable { secret: CapSecret::from(secret) }).await.map_err(|e| format!("the grant could not be written: {e:?}"))?;
    std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
    for earlier in ours() {
        if let Err(why) = admin.revoke_zome_call_capability(cell.clone(), earlier.action_hash.clone()).await {
            log::info!("[node time] an earlier grant for the nodes' answers was not taken back: {why:?}");
        }
    }
    Ok(secret)
}

/// Asks every node on the list for the manifest it runs by, and gives
/// what came back within a few seconds: each answer with the node it came
/// from. An answer from anyone not asked is not looked at.
async fn from_nodes(state: &Arc<AppState>, holders: &Holders, channel: &str) -> Result<Vec<(Option<[u8; 32]>, Vec<u8>)>, String> {
    use holochain_client_07::CellInfo;
    use holochain_types_07::signal::Signal;
    if !own_key(state) {
        return Err("this device runs as the identity's key".into());
    }
    let (client, role) = crate::signing_v17::client(state).await?;
    let AppClient::V07(ws) = &client else { return Err("the public signing network is on another line".into()) };
    let cell = ws
        .cached_app_info()
        .cell_info
        .get(&role)
        .and_then(|cells| {
            cells.iter().find_map(|cell| match cell {
                CellInfo::Provisioned(cell) => Some(cell.cell_id.clone()),
                _ => None,
            })
        })
        .ok_or("the public signing network's cell is not there")?;
    let secret = Box::pin(answer_secret(state, &client, &role, ws, &cell)).await?;
    let mut nonce = [0u8; 16];
    lair_keystore_api::dependencies::sodoken::random::randombytes_buf(&mut nonce).map_err(|e| e.to_string())?;
    let asked: Vec<[u8; 32]> = holders.nodes.clone();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<([u8; 32], Vec<u8>)>(asked.len().max(1) * ANSWERS_FROM_ONE);
    let (listening, on_cell) = (asked.clone(), cell.clone());
    // Counted here, before anything is queued: one node cannot fill the
    // queue and crowd the others' answers out.
    let queued: Mutex<BTreeMap<[u8; 32], usize>> = Mutex::new(BTreeMap::new());
    ws.on_signal(move |signal| {
        if let Signal::AppDirect { cell_id, from_agent, signal } = signal {
            if let Ok(from) = <[u8; 32]>::try_from(from_agent.get_raw_32()) {
                if cell_id == on_cell && listening.contains(&from) && signal.len() <= LIST_BYTES_MAX + 128 {
                    let mut queued = queued.lock().unwrap();
                    let times = queued.entry(from).or_insert(0);
                    if *times < ANSWERS_FROM_ONE {
                        *times += 1;
                        let _ = tx.try_send((from, signal));
                    }
                }
            }
        }
    })
    .await;
    ws.send_direct_signal(cell.dna_hash().clone(), asked.iter().map(agent).collect(), list_ask_bytes(channel, &nonce, &secret), None).await.map_err(|e| format!("the nodes could not be asked: {e:?}"))?;
    // Every answer to this ask is looked at, a few from each node at most:
    // `pick` goes by the newest list and counts a node once.
    let mut offers: Vec<(Option<[u8; 32]>, Vec<u8>)> = Vec::new();
    let mut heard: std::collections::BTreeSet<[u8; 32]> = Default::default();
    let until = Instant::now() + NODES_ANSWER_WITHIN;
    while heard.len() < asked.len() {
        let Ok(Some((from, signal))) = tokio::time::timeout_at(until.into(), rx.recv()).await else { break };
        let Some(bytes) = answer_manifest(&signal, &nonce) else { continue };
        heard.insert(from);
        offers.push((Some(from), bytes));
    }
    Ok(offers)
}

/// Reads the signed list again when it is time to: from the nodes, and
/// from Flowsta's service where their answers are not enough. A list that
/// does not check out, or is older than the one kept, changes nothing.
pub(crate) async fn refresh(state: &Arc<AppState>) {
    let data_dir = state.data_dir.clone();
    {
        let mut next = NEXT_READ.lock().unwrap();
        if next.is_some_and(|at| Instant::now() < at) {
            return;
        }
        *next = Some(Instant::now() + TRY_AGAIN);
    }
    // Boxed, here and below: these futures are large, and this runs deep
    // inside the round that called it.
    match Box::pin(read(state, &data_dir)).await {
        Ok(Read { sequence, .. }) => {
            let mut chance = [0u8; 2];
            let _ = lair_keystore_api::dependencies::sodoken::random::randombytes_buf(&mut chance);
            let spread = Duration::from_secs(u64::from(u16::from_le_bytes(chance)) % READ_AGAIN_SPREAD_SECS);
            *NEXT_READ.lock().unwrap() = Some(Instant::now() + READ_AGAIN + spread);
            *IN_USE.lock().unwrap() = Some(kept(&data_dir).map(|(_, holders)| holders));
            log::info!("[node time] the list of nodes is at #{sequence}");
        }
        Err(why) => log::info!("[node time] the list of nodes was not read: {why}"),
    }
}

async fn from_api(channel: &str) -> Result<Vec<u8>, String> {
    let http = reqwest::Client::builder().timeout(Duration::from_secs(30)).build().map_err(|e| e.to_string())?;
    let url = format!("{}/api/v1/vault/node/manifest?channel={channel}", crate::delivery::api_url().trim_end_matches('/'));
    let answer = http.get(url).send().await.map_err(|e| e.to_string())?;
    if !answer.status().is_success() {
        return Err(format!("HTTP {}", answer.status()));
    }
    let bytes = answer.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > LIST_BYTES_MAX {
        return Err("too long to be a node manifest".into());
    }
    Ok(bytes.to_vec())
}

/// What a read of the list came to.
#[derive(Serialize, Debug)]
pub(crate) struct Read {
    pub sequence: u64,
    /// How many nodes handed over the list at that sequence.
    pub nodes_agree: usize,
    /// Whether Flowsta's service was asked as well.
    pub api_asked: bool,
}

async fn read(state: &Arc<AppState>, data_dir: &Path) -> Result<Read, String> {
    read_from(state, data_dir, true).await
}

/// A read now, whatever the time of the last one, for the runs between
/// test Vaults: with `api` false Flowsta's service is left out, as if it
/// could not be reached.
pub(crate) async fn read_now(state: &Arc<AppState>, api: bool) -> Result<Read, String> {
    let data_dir = state.data_dir.clone();
    let read = Box::pin(read_from(state, &data_dir, api)).await?;
    *IN_USE.lock().unwrap() = Some(kept(&data_dir).map(|(_, holders)| holders));
    Ok(read)
}

async fn read_from(state: &Arc<AppState>, data_dir: &Path, api: bool) -> Result<Read, String> {
    let (channel, trusted) = channel();
    // The list built in is the floor: a newer one than the list kept replaces it.
    // A kept list that is there but could not be read just now is left alone.
    let built = built_in(channel, trusted);
    if let Err(why) = std::fs::read(list_path(data_dir)) {
        if why.kind() != std::io::ErrorKind::NotFound {
            return Err(format!("the list kept could not be read: {why}"));
        }
    }
    if let Some((sequence, text)) = built {
        if kept(data_dir).is_none_or(|(have, _)| sequence > have) {
            keep(data_dir, text.as_bytes())?;
            *IN_USE.lock().unwrap() = Some(kept(data_dir).map(|(_, holders)| holders));
        }
    }
    let have = kept(data_dir);
    let only_built_in = matches!((&have, built), (Some((have, _)), Some((sequence, _))) if *have == sequence);
    let mut offers = match &have {
        Some((_, holders)) => Box::pin(from_nodes(state, holders, channel)).await.unwrap_or_else(|why| {
            log::info!("[node time] the nodes were not asked for the list: {why}");
            Vec::new()
        }),
        None => Vec::new(),
    };
    let at = |offers: &[(Option<[u8; 32]>, Vec<u8>)]| pick(offers, have.as_ref().map(|(sequence, _)| *sequence), channel, trusted);
    let seen_path = data_dir.join(API_SEEN_FILE);
    let api_seen = std::fs::read_to_string(&seen_path).ok().and_then(|text| text.trim().parse::<u64>().ok());
    let now = crate::agreements::now_ms();
    let mut api_said = None;
    let mut api_asked = false;
    if api && api_wanted(at(&offers).as_ref(), have.as_ref().map_or(0, |(_, holders)| holders.need), only_built_in, api_seen, now) {
        api_asked = true;
        match from_api(channel).await {
            Ok(bytes) => {
                // Heard from only when what it gave is a list signed for this channel.
                if pick(&[(None, bytes.clone())], None, channel, trusted).is_some() {
                    let _ = std::fs::write(&seen_path, now.to_string());
                }
                offers.push((None, bytes));
            }
            Err(why) => api_said = Some(why),
        }
    }
    let Some(picked) = at(&offers) else {
        return Err(api_said.unwrap_or_else(|| "nothing offered was a list signed for this channel and no older than the one kept".into()));
    };
    if have.as_ref().is_none_or(|(have, _)| picked.sequence > *have) {
        keep(data_dir, &picked.bytes)?;
    }
    log::info!("[node time] list #{} offered by {} of the nodes{}", picked.sequence, picked.nodes_agree, if api_said.is_some() { ", Flowsta's service not reached" } else { "" });
    Ok(Read { sequence: picked.sequence, nodes_agree: picked.nodes_agree, api_asked })
}

fn mp<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    rmp_serde::to_vec_named(value).map_err(|e| e.to_string())
}

fn agent(node: &[u8; 32]) -> AgentPubKey {
    AgentPubKey::from_raw_32(node.to_vec())
}

/// What an ask says, as the node program reads it.
pub(crate) fn ask_bytes(records: &[ActionHash]) -> Vec<u8> {
    use base64::Engine as _;
    let records: Vec<String> = records.iter().map(|hash| format!("u{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(hash.get_raw_39()))).collect();
    serde_json::json!({ "kind": "hold", "records": records }).to_string().into_bytes()
}

/// Asks every node on the list to hold these records. Nothing comes back:
/// a node that got the ask writes its word within its next rounds, and
/// [`words`] finds it. Asked again each round until then.
pub(crate) async fn ask(state: &Arc<AppState>, holders: &Holders, records: &[ActionHash]) -> Result<(), String> {
    let (client, role) = crate::signing_v17::client(state).await?;
    let AppClient::V07(ws) = &client else { return Err("the public signing network is on another line".into()) };
    use holochain_client_07::CellInfo;
    let dna = ws
        .cached_app_info()
        .cell_info
        .get(&role)
        .and_then(|cells| {
            cells.iter().find_map(|cell| match cell {
                CellInfo::Provisioned(cell) => Some(cell.cell_id.dna_hash().clone()),
                _ => None,
            })
        })
        .ok_or("the public signing network's cell is not there")?;
    let nodes: Vec<AgentPubKey> = holders.nodes.iter().map(agent).collect();
    for some in records.chunks(ASK_MAX) {
        ws.send_direct_signal(dna.clone(), nodes.clone(), ask_bytes(some), None).await.map_err(|e| format!("the nodes could not be asked: {e:?}"))?;
    }
    Ok(())
}

#[derive(Serialize)]
struct HeldByInput {
    node: AgentPubKey,
    record: ActionHash,
    since: i64,
}

#[derive(Serialize)]
struct FileHeldInput {
    record: ActionHash,
    held: ActionHash,
}

/// How long before a record's own time a node's word on it is looked for:
/// a held record's time is a node's clock, which may run a little behind
/// the writer's.
const SINCE_BEFORE_MS: u64 = 60 * 60 * 1000;

/// Of the records filed under one record, the words of the nodes on the
/// list: each node's earliest and latest, with whose it is and its time.
fn filed_words(filed: Vec<RecordView>, holders: &Holders, record: &ActionHash) -> Vec<([u8; 32], u64, RecordView)> {
    let found: Vec<([u8; 32], u64, RecordView)> = filed
        .into_iter()
        .filter_map(|view| word_of(&view, record).ok().map(|(node, at)| (node, at, view)))
        .filter(|(node, _, _)| holders.nodes.contains(node))
        .collect();
    let mut kept = Vec::new();
    for node in &holders.nodes {
        let mut of: Vec<&([u8; 32], u64, RecordView)> = found.iter().filter(|(who, _, _)| who == node).collect();
        of.sort_by_key(|(_, at, _)| *at);
        if let (Some(first), Some(last)) = (of.first(), of.last()) {
            kept.push((*first).clone());
            if first.2.action_hash != last.2.action_hash {
                kept.push((*last).clone());
            }
        }
    }
    kept
}

/// The held records of the nodes on the list that list one record, each
/// checked here ([`word_of`]), each node's earliest and latest. Words
/// already filed under the record are read first; then each node's chain
/// is looked up for a word (a later one, where one is filed). What is found
/// is filed, and then read with the rest at once: a word left for the next
/// look would be a whole wait late.
/// `written_at` is the record's own time.
pub(crate) async fn words(state: &Arc<AppState>, holders: &Holders, record: &ActionHash, written_at: u64) -> Result<Vec<RecordView>, String> {
    let (client, role) = crate::signing_v17::client(state).await?;
    let filed = || async { Ok::<_, String>(filed_words(crate::hc::records(Line::V07, &client.call(&role, "signing", "get_held_for_record", mp(record)?).await?)?, holders, record)) };
    let mut found = filed().await?;
    let mut more = false;
    let since = written_at.saturating_sub(SINCE_BEFORE_MS) as i64;
    for node in &holders.nodes {
        // A node that has a word filed is asked for a later one: the
        // latest word is what says a wait is over or a date has come.
        let since = found.iter().filter(|(who, _, _)| who == node).map(|(_, at, _)| (*at as i64).saturating_add(1)).max().unwrap_or(since);
        let input = HeldByInput { node: agent(node), record: record.clone(), since };
        let answer = match client.call(&role, "signing", "held_by", mp(&input)?).await {
            Ok(answer) => answer,
            Err(why) => {
                log::info!("[node time] a node's word could not be looked for: {why}");
                continue;
            }
        };
        // Only where to look comes from the answer: the time is read from
        // the held record itself, once it is filed and checked.
        let Some((held, _)): Option<(ActionHash, i64)> = rmp_serde::from_slice(&answer).map_err(|e| format!("held_by decode: {e}"))? else { continue };
        match client.call(&role, "signing", "file_held", mp(&FileHeldInput { record: record.clone(), held })?).await {
            Ok(_) => more = true,
            Err(why) => log::info!("[node time] a node's word could not be filed: {why}"),
        }
    }
    if more {
        // What was read before still stands when this reading fails.
        match filed().await {
            Ok(now) => found = now,
            Err(why) => log::info!("[node time] the words just filed are read the next round: {why}"),
        }
    }
    Ok(found.into_iter().map(|(_, _, view)| view).collect())
}

/// A seal's record by its hash: from this device's own chain, or, when
/// another device of this identity wrote it, from the network by its root.
pub(crate) async fn seal_view(state: &Arc<AppState>, record: &ActionHash, root: &[u8; 32]) -> Result<Option<RecordView>, String> {
    let (client, role) = crate::signing_v17::client(state).await?;
    let mine = client.call(&role, "signing", "get_my_seals", mp(&())?).await?;
    if let Some(view) = crate::hc::records(Line::V07, &mine)?.into_iter().find(|view| view.action_hash == record.get_raw_39()) {
        return Ok(Some(view));
    }
    let out = client.call(&role, "signing", "get_seals_for_root", mp(&root.to_vec())?).await?;
    Ok(crate::hc::records(Line::V07, &out)?.into_iter().find(|view| view.action_hash == record.get_raw_39()))
}

/// A record as it is shown to someone who was not there: its hash, the
/// action its author signed with the signature, and its entry. Checked by
/// whoever reads it ([`checked`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Shown {
    pub hash: String,
    pub action: String,
    pub entry: String,
}

const B64: base64::engine::general_purpose::GeneralPurpose = base64::engine::general_purpose::STANDARD;

impl Shown {
    pub(crate) fn of(view: &RecordView) -> Option<Shown> {
        use base64::Engine as _;
        Some(Shown { hash: B64.encode(&view.action_hash), action: B64.encode(&view.signed_action), entry: B64.encode(view.entry.as_ref()?) })
    }

    fn view(&self) -> Option<RecordView> {
        use base64::Engine as _;
        // The author and time are read from the action once it is checked.
        Some(RecordView { action_hash: B64.decode(&self.hash).ok()?, author: Vec::new(), timestamp_us: 0, entry: Some(B64.decode(&self.entry).ok()?), signed_action: B64.decode(&self.action).ok()?, line: Line::V07 })
    }
}

/// The most held records one proof of a time carries.
const TIMED_HELD_MAX: usize = 2 * NODES_MAX;

/// The proof of when something private existed, whole: anyone holding it
/// and the list of nodes reads the time with no network and no trust in
/// whoever passed it on.
///
/// The thing (`about`) is sealed: `proof` leads from it to the root of a
/// seal, `seal` is that seal's public record, and `held` are the nodes'
/// held records that list the seal's record. Each step is a hash or a
/// signature checked in [`Timed::words`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Timed {
    pub about: String,
    pub proof: Value,
    pub seal: Shown,
    pub held: Vec<Shown>,
}

/// What is sealed for a thing whose time is wanted.
pub(crate) fn sealed_for(about: &str) -> [u8; 32] {
    use sha2::Digest;
    let mut hash = sha2::Sha256::new();
    hash.update(b"flowsta-timed-v1\0");
    hash.update(about.as_bytes());
    hash.finalize().into()
}

impl Timed {
    /// The words this proof holds: for each held record that checks out,
    /// was written by a node on the list and lists the seal's record, the
    /// node and its time. Empty when the proof does not lead from `about`
    /// to the seal.
    pub(crate) fn words(&self, holders: &Holders) -> Vec<([u8; 32], u64)> {
        let seal_hash = || -> Option<ActionHash> {
            let proof = flowsta_agreements::SealProof::from_value(&self.proof).ok()?;
            let view = self.seal.view()?;
            let seal = checked(&view, SEAL_ENTRY).ok()?;
            let entry: SealRoot = rmp_serde::from_slice(&seal.entry).ok()?;
            (entry.root == proof.root(&sealed_for(&self.about))).then_some(seal.hash)
        };
        let all = || -> Vec<([u8; 32], u64)> {
            let Some(seal_hash) = seal_hash() else { return Vec::new() };
            self.held.iter().take(TIMED_HELD_MAX).filter_map(Shown::view).filter_map(|view| word_of(&view, &seal_hash).ok()).collect()
        };
        // A proof is checked once: it is read at every reading of its team,
        // and checking it is some dozens of signatures.
        let Ok(bytes) = serde_json::to_vec(self) else { return Vec::new() };
        let key: [u8; 32] = {
            use sha2::Digest;
            sha2::Sha256::digest(bytes).into()
        };
        let cached = CHECKED.lock().unwrap().get(&key).cloned();
        let words = cached.unwrap_or_else(|| {
            let words = all();
            let mut checked = CHECKED.lock().unwrap();
            if checked.len() >= CHECKED_MAX {
                checked.clear();
            }
            checked.insert(key, words.clone());
            words
        });
        words.into_iter().filter(|(node, _)| holders.nodes.contains(node)).collect()
    }
}

/// The words each proof checked so far holds, by the proof's own hash.
static CHECKED: Mutex<BTreeMap<[u8; 32], Vec<([u8; 32], u64)>>> = Mutex::new(BTreeMap::new());
const CHECKED_MAX: usize = 8192;

/// The list in use, read from disk once and after each new read.
static IN_USE: Mutex<Option<Option<Holders>>> = Mutex::new(None);

/// The list of nodes this Vault counts, if it holds one.
pub(crate) fn holders(data_dir: &Path) -> Option<Holders> {
    let mut in_use = IN_USE.lock().unwrap();
    if in_use.is_none() {
        *in_use = Some(kept(data_dir).map(|(_, holders)| holders));
    }
    in_use.clone().flatten()
}

/// The list in use, where the Vault's folder is not at hand: none until
/// [`holders`] has read it once.
pub(crate) fn in_use() -> Option<Holders> {
    IN_USE.lock().unwrap().clone().flatten()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use holochain_types_07::prelude::{Action, ActionData, ActionHeader, AppEntryBytes, AppEntryDef, CreateData, Entry, EntryHash, EntryType, EntryVisibility, SerializedBytes, Signature, SignedActionHashed, Timestamp, UnsafeBytes};

    fn key(n: u8) -> SigningKey {
        SigningKey::from_bytes(&[n; 32])
    }

    pub(crate) fn node(n: u8) -> [u8; 32] {
        key(n).verifying_key().to_bytes()
    }

    /// A record as the network would hand it over, written and signed by
    /// key `n`.
    fn record(n: u8, entry_index: u8, entry: Vec<u8>, at_ms: i64) -> RecordView {
        let entry_hash = EntryHash::with_data_sync(&Entry::App(AppEntryBytes(SerializedBytes::from(UnsafeBytes::from(entry.clone())))));
        let action = Action {
            header: ActionHeader { author: agent(&node(n)), timestamp: Timestamp::from_micros(at_ms * 1000), action_seq: 5, prev_action: Some(ActionHash::from_raw_32(vec![1; 32])) },
            data: ActionData::Create(CreateData { entry_type: EntryType::App(AppEntryDef::new(entry_index.into(), 0.into(), EntryVisibility::Public)), entry_hash }),
        };
        let bytes = holochain_types_07::prelude::encode(&action).unwrap();
        let signature = Signature(key(n).sign(&bytes).to_bytes());
        let action_hash = ActionHash::from_raw_32(blake2b_256(&bytes));
        let sah = SignedActionHashed::with_presigned(holochain_types_07::prelude::ActionHashed::with_pre_hashed(action, action_hash.clone()), signature);
        RecordView { action_hash: action_hash.get_raw_39().to_vec(), author: agent(&node(n)).get_raw_39().to_vec(), timestamp_us: at_ms * 1000, entry: Some(entry), signed_action: rmp_serde::to_vec_named(&sah).unwrap(), line: Line::V07 }
    }

    #[derive(Serialize)]
    struct HeldOut {
        held_at: i64,
        records: Vec<ActionHash>,
    }

    fn held(n: u8, held_at: i64, records: &[ActionHash], written_ms: i64) -> RecordView {
        record(n, HELD_ENTRY, rmp_serde::to_vec_named(&HeldOut { held_at, records: records.to_vec() }).unwrap(), written_ms)
    }

    fn hash(n: u8) -> ActionHash {
        ActionHash::from_raw_32(vec![n; 32])
    }

    #[test]
    fn a_nodes_word_is_read_only_from_a_record_that_node_signed() {
        let at = 1_800_000_000_000;
        let good = held(1, at, &[hash(7), hash(8)], at + 5);
        assert_eq!(word_of(&good, &hash(7)).unwrap(), (node(1), at as u64));
        assert!(word_of(&good, &hash(9)).unwrap_err().contains("does not list"));

        // Another entry under the same action: someone changed what was held.
        let mut swapped = good.clone();
        swapped.entry = held(1, at - 99_000, &[hash(7)], at).entry;
        assert!(word_of(&swapped, &hash(7)).unwrap_err().contains("not the one its action names"));

        // Bytes that are no hash at all are refused, not read.
        for junk in [vec![0u8; 39], vec![1, 2, 3], Vec::new()] {
            assert!(word_of(&RecordView { action_hash: junk, ..good.clone() }, &hash(7)).unwrap_err().contains("does not hash"));
        }
        // The record of key 2, said to be node 1's: the hash no longer fits.
        let other = held(2, at, &[hash(7)], at);
        let mut forged = other.clone();
        forged.action_hash = good.action_hash.clone();
        assert!(word_of(&forged, &hash(7)).unwrap_err().contains("does not hash"));
        // As itself it is key 2's word, which the list then counts or not.
        assert_eq!(word_of(&other, &hash(7)).unwrap().0, node(2));

        // A signature that is not the author's.
        let mut sah: SignedActionHashed = rmp_serde::from_slice(&good.signed_action).unwrap();
        sah = SignedActionHashed::with_presigned(sah.hashed.clone(), Signature([9; 64]));
        let unsigned = RecordView { signed_action: rmp_serde::to_vec_named(&sah).unwrap(), ..good.clone() };
        assert!(word_of(&unsigned, &hash(7)).unwrap_err().contains("did not sign"));

        // A stated time far from the record's own is no word (the network
        // refuses it too).
        assert!(word_of(&held(1, at - 3_600_000, &[hash(7)], at), &hash(7)).unwrap_err().contains("not its own record's time"));
        // Another kind of record does not read as a held one.
        let seal = record(1, SEAL_ENTRY, good.entry.clone().unwrap(), at);
        assert!(word_of(&seal, &hash(7)).unwrap_err().contains("another kind"));
        assert!(checked(&seal, SEAL_ENTRY).is_ok());
    }

    #[test]
    fn of_what_is_filed_each_listed_nodes_first_and_last_word_are_kept() {
        let at = 1_800_000_000_000;
        let word = |n: u8, after: i64| held(n, at + after, &[hash(7)], at + after);
        let list = holders(2, &[1, 2]);
        let filed = vec![word(1, 9_000), word(1, 1_000), word(1, 5_000), word(3, 2_000), held(2, at, &[hash(8)], at)];
        let times = |views: Vec<RecordView>| filed_words(views, &list, &hash(7)).into_iter().map(|(node, at, _)| (node, at)).collect::<Vec<_>>();
        let (first, last) = ((node(1), at as u64 + 1_000), (node(1), at as u64 + 9_000));
        assert_eq!(times(filed.clone()), [first, last], "a node off the list, and a word on another record, are left out");
        // The second node's word is filed: the same reading has both nodes' words, and so a time.
        let both = times([filed, vec![word(2, 3_000)]].concat());
        assert_eq!(both, [first, last, (node(2), at as u64 + 3_000)]);
        assert!(agreed(&both, &list).is_some());
        assert!(times(Vec::new()).is_empty());
    }

    fn holders(need: usize, nodes: &[u8]) -> Holders {
        Holders { need, nodes: nodes.iter().map(|n| node(*n)).collect() }
    }

    #[test]
    fn a_time_counts_once_enough_listed_nodes_agree_and_one_alone_cannot_move_it() {
        let two = holders(2, &[1, 2, 3]);
        assert_eq!(agreed(&[], &two), None);
        assert_eq!(agreed(&[(node(1), 100)], &two), None, "one node alone is not believed");
        assert_eq!(agreed(&[(node(1), 100), (node(1), 90)], &two), None, "the same node twice is one node");
        // A node that held it twice: its earliest word for `from`, its
        // latest for `by`. An old word turning up cannot pull `by` back,
        // nor a new one push `from` on.
        let once = agreed(&[(node(1), 100), (node(2), 160)], &two).unwrap();
        let twice = agreed(&[(node(1), 100), (node(2), 160), (node(1), 5), (node(2), 7), (node(1), 900), (node(2), 950)], &two).unwrap();
        assert_eq!(twice, Times { from: 7, by: 900 });
        assert!(twice.from <= once.from && twice.by >= once.by);
        assert_eq!(agreed(&[(node(1), 100), (node(9), 100)], &two), None, "a node off the list does not count");
        assert_eq!(agreed(&[(node(1), 100), (node(2), 160)], &two), Some(Times { from: 160, by: 100 }));

        // One node naming a time far too early cannot start a wait early,
        // and one naming a time far too late cannot bring a date.
        let honest = [(node(1), 1000), (node(2), 1010)];
        let early = agreed(&[honest[0], honest[1], (node(3), 1)], &two).unwrap();
        assert_eq!(early.from, 1000);
        let late = agreed(&[honest[0], honest[1], (node(3), 999_999)], &two).unwrap();
        assert_eq!(late.by, 1010);

        // Later news only confirms: `from` never moves later, `by` never
        // earlier, as more nodes answer.
        let first = agreed(&honest, &two).unwrap();
        for third in [1, 1005, 999_999] {
            let more = agreed(&[honest[0], honest[1], (node(3), third)], &two).unwrap();
            assert!(more.from <= first.from && more.by >= first.by);
        }

        // Where the network has one node, its word is the time.
        assert_eq!(agreed(&[(node(1), 500)], &holders(1, &[1])), Some(Times { from: 500, by: 500 }));
        assert_eq!(agreed(&[(node(1), 500)], &holders(0, &[1])), None);
    }

    fn b64(bytes: &[u8]) -> String {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    /// An agent key as it is written: `u` and the 39 bytes in base64url.
    fn written(public: &[u8; 32]) -> String {
        use base64::Engine as _;
        format!("u{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(agent(public).get_raw_39()))
    }

    fn signed(signer: u8, mut manifest: Value) -> Value {
        let did = format!("did:flowsta:{}", written(&node(signer)));
        let statement = flowsta_manifest::statement(flowsta_manifest::Kind::Node, &manifest).unwrap();
        let sig = b64(&key(signer).sign(statement.as_bytes()).to_bytes());
        flowsta_manifest::attach(flowsta_manifest::Kind::Node, &mut manifest, &did, &sig).unwrap();
        manifest
    }

    fn list(need: u64, nodes: &[u8]) -> Value {
        list_at(28, need, nodes)
    }

    fn list_at(sequence: u64, need: u64, nodes: &[u8]) -> Value {
        serde_json::json!({ "v": 1, "channel": "staging", "sequence": sequence, "issued_at": "2026-12-13T03:00:00Z", "generations": [], "holders": { "need": need, "keys": nodes.iter().map(|n| written(&node(*n))).collect::<Vec<_>>() } })
    }

    #[test]
    fn the_list_is_taken_from_the_nodes_by_its_signature_and_the_service_is_asked_when_that_is_not_enough() {
        let trusted_did = format!("did:flowsta:{}", written(&node(50)));
        let trusted = [trusted_did.as_str()];
        let bytes = |manifest: &Value| serde_json::to_vec(manifest).unwrap();
        let from = |n: u8, manifest: &Value| (Some(node(n)), bytes(manifest));
        let (old, now, new) = (signed(50, list_at(27, 2, &[1, 2, 3])), signed(50, list_at(28, 2, &[1, 2, 3])), signed(50, list_at(29, 2, &[1, 2, 4])));

        // Two nodes hand over the list kept: it stands, and two agree.
        let same = pick(&[from(1, &now), from(2, &now)], Some(28), "staging", &trusted).unwrap();
        assert_eq!((same.sequence, same.nodes_agree), (28, 2));
        // The highest sequence wins, whoever offered it; a node counts once however often it answered.
        let newer = pick(&[from(1, &now), from(2, &new), from(2, &new), (None, bytes(&new))], Some(28), "staging", &trusted).unwrap();
        assert_eq!((newer.sequence, newer.nodes_agree, newer.bytes == bytes(&new)), (29, 1, true));
        // An older list than the one kept is no answer: nodes that were retired cannot bring it back.
        assert_eq!(pick(&[from(1, &old), from(2, &old), from(3, &old)], Some(28), "staging", &trusted), None);
        assert_eq!(pick(&[from(1, &old)], None, "staging", &trusted).unwrap().sequence, 27, "with none kept, any signed list is a start");
        // Nothing unsigned, signed by someone else, changed after signing, for another channel, or too long.
        let mut changed = now.clone();
        changed["holders"]["need"] = serde_json::json!(3);
        let mut long = bytes(&now);
        long.extend(std::iter::repeat_n(b' ', LIST_BYTES_MAX));
        for wrong in [bytes(&list_at(30, 2, &[1, 2, 3])), bytes(&signed(51, list_at(30, 2, &[1, 2, 3]))), bytes(&changed), b"not json".to_vec(), long] {
            assert_eq!(pick(&[(Some(node(1)), wrong)], Some(28), "staging", &trusted), None);
        }
        assert_eq!(pick(&[from(1, &now)], Some(28), "stable", &trusted), None);
        assert_eq!(pick(&[], Some(28), "staging", &trusted), None);

        // Flowsta's service is not asked when as many nodes as the list asks for agree, and it was heard from within the week.
        const NOW: u64 = 1_800_000_000_000;
        let week = API_AT_LEAST_EVERY_MS;
        assert!(!api_wanted(Some(&same), 2, false, Some(NOW - 1000), NOW));
        // It is asked when too few agree, when no node answered, while only the built-in list is kept, and once a week whatever the nodes say.
        assert!(api_wanted(Some(&newer), 2, false, Some(NOW - 1000), NOW), "one node alone offering a newer list is checked");
        assert!(api_wanted(None, 2, false, Some(NOW - 1000), NOW));
        assert!(api_wanted(Some(&same), 2, true, Some(NOW - 1000), NOW));
        assert!(api_wanted(Some(&same), 2, false, Some(NOW - week), NOW) && !api_wanted(Some(&same), 2, false, Some(NOW - week + 1), NOW));
        assert!(api_wanted(Some(&same), 2, false, None, NOW) && api_wanted(Some(&same), 2, false, Some(NOW + 5), NOW), "never heard from, or a time from ahead");
        assert!(api_wanted(Some(&same), 0, false, Some(NOW - 1000), NOW), "with no list in force nothing says how many are enough");

        // A node's answer is the manifest as it was signed, with the nonce of this ask, and nothing else reads as one.
        let nonce: [u8; 16] = [0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef];
        let said = hex::encode(nonce);
        let answer = serde_json::to_vec(&serde_json::json!({ "kind": "manifest", "nonce": said, "manifest": now })).unwrap();
        assert_eq!(pick(&[(Some(node(1)), answer_manifest(&answer, &nonce).unwrap())], Some(28), "staging", &trusted).unwrap().sequence, 28);
        // An answer to another ask, however well signed its list, is no answer to this one.
        assert_eq!(answer_manifest(&answer, &[7; 16]), None);
        assert_eq!(answer_manifest(&serde_json::to_vec(&serde_json::json!({ "kind": "manifest", "manifest": now })).unwrap(), &nonce), None);
        for wrong in [
            "not json".to_string(),
            format!(r#"{{"kind":"hold","nonce":"{said}","manifest":{{}}}}"#),
            format!(r#"{{"kind":"manifest","nonce":"{said}"}}"#),
            format!(r#"{{"kind":"manifest","nonce":"{said}","manifest":"text"}}"#),
            format!(r#"{{"nonce":"{said}","manifest":{{}}}}"#),
            r#"{"kind":"manifest","nonce":5,"manifest":{}}"#.to_string(),
        ] {
            assert_eq!(answer_manifest(wrong.as_bytes(), &nonce), None, "{wrong}");
        }
        let padded = |pad: usize| format!(r#"{{"kind":"manifest","nonce":"{said}","manifest":{{}}}}{}"#, " ".repeat(pad));
        assert!(answer_manifest(padded(10).as_bytes(), &nonce).is_some());
        assert_eq!(answer_manifest(padded(LIST_BYTES_MAX + 129).as_bytes(), &nonce), None, "too long to be read at all");

        // The list built in goes through an answer whole, numbers with fractions and all.
        let (built_at, text) = built_in("staging", STAGING_SIGNERS).unwrap();
        let handed = format!(r#"{{"kind":"manifest","nonce":"{said}","manifest":{text}}}"#);
        assert_eq!(pick(&[(Some(node(1)), answer_manifest(handed.as_bytes(), &nonce).unwrap())], None, "staging", STAGING_SIGNERS).unwrap().sequence, built_at);

        // Two lists signed under one number: neither is taken over the list kept at that number, and the first offered is the one kept.
        let twin = signed(50, { let mut other = list_at(28, 2, &[1, 2, 4]); other["note"] = "another".into(); other });
        let both = pick(&[(Some(node(1)), serde_json::to_vec(&now).unwrap()), (Some(node(2)), serde_json::to_vec(&twin).unwrap())], Some(28), "staging", &trusted).unwrap();
        assert_eq!((both.sequence, both.bytes, both.nodes_agree), (28, serde_json::to_vec(&now).unwrap(), 2));

        // The ask, byte for byte as the node program's own tests read it.
        assert_eq!(String::from_utf8(list_ask_bytes("staging", &nonce, &[0xab; 64])).unwrap(), format!(r#"{{"channel":"staging","kind":"manifest","nonce":"{said}","secret":"{}"}}"#, "ab".repeat(64)));
        assert_ne!(grant_tag(&[1; 64]), grant_tag(&[2; 64]));
        assert!(!grant_tag(&[1; 64]).contains(&hex::encode([1u8; 64])), "the tag is on the chain; the secret is not in it");
    }

    #[test]
    fn the_lists_built_in_are_signed_for_their_channels_by_who_this_build_trusts() {
        // Staging's names nodes; where a channel's list names none yet, there is no built-in start and nothing breaks.
        let (sequence, text) = built_in("staging", STAGING_SIGNERS).expect("the staging list built in checks out");
        assert!(sequence >= 31 && holders_of(&serde_json::from_str(text).unwrap(), "staging", STAGING_SIGNERS).unwrap().1.need >= 2);
        assert!(built_in("staging", crate::updater::SIGNERS).is_none(), "not as signed by anyone else");
        let stable: Value = serde_json::from_str(BUILT_IN[1].1).unwrap();
        flowsta_manifest::verify(flowsta_manifest::Kind::Node, &stable, crate::updater::SIGNERS, 1).expect("the stable manifest built in is signed by the release signers");
        assert_eq!(built_in("stable", crate::updater::SIGNERS).is_some(), stable.get("holders").is_some());
        assert!(built_in("elsewhere", STAGING_SIGNERS).is_none());
    }

    #[test]
    fn the_list_of_nodes_counts_only_as_signed_for_this_channel() {
        let trusted_did = format!("did:flowsta:{}", written(&node(50)));
        let trusted = [trusted_did.as_str()];
        let (sequence, holders) = holders_of(&signed(50, list(2, &[1, 2, 3])), "staging", &trusted).unwrap();
        assert_eq!((sequence, holders.need), (28, 2));
        assert_eq!(holders.nodes, vec![node(1), node(2), node(3)]);

        // Signed by someone else, or changed after signing, or for another
        // channel: no list.
        assert!(holders_of(&signed(51, list(2, &[1, 2, 3])), "staging", &trusted).is_err());
        let mut changed = signed(50, list(2, &[1, 2, 3]));
        changed["holders"]["need"] = 1.into();
        assert!(holders_of(&changed, "staging", &trusted).is_err());
        assert!(holders_of(&signed(50, list(2, &[1, 2, 3])), "stable", &trusted).unwrap_err().contains("another channel"));

        // One node's word alone only where one node is all there is.
        assert!(holders_of(&signed(50, list(1, &[1, 2])), "staging", &trusted).unwrap_err().contains("fewer than two"));
        assert_eq!(holders_of(&signed(50, list(1, &[1])), "staging", &trusted).unwrap().1.need, 1);
        assert!(holders_of(&signed(50, list(3, &[1, 2])), "staging", &trusted).is_err());
        assert!(holders_of(&signed(50, list(2, &[1, 1])), "staging", &trusted).unwrap_err().contains("twice"));
        let mut none = list(2, &[1, 2]);
        none.as_object_mut().unwrap().remove("holders");
        assert!(holders_of(&signed(50, none), "staging", &trusted).unwrap_err().contains("names no nodes"));
    }

    fn seal_out(root: &[u8; 32]) -> Vec<u8> {
        #[derive(Serialize)]
        struct Seal {
            #[serde(with = "serde_bytes")]
            root: Vec<u8>,
            sealed_at: i64,
        }
        rmp_serde::to_vec_named(&Seal { root: root.to_vec(), sealed_at: 5 }).unwrap()
    }

    /// A whole proof of a time for `about`, sealed by key 40 with one other
    /// thing in the same seal, and held by each of `nodes` at its time.
    pub(crate) fn timed(about: &str, nodes: &[(u8, i64)]) -> Timed {
        use flowsta_agreements as format;
        let (sealed, other) = (sealed_for(about), [3u8; 32]);
        let mut leaves: Vec<([u8; 32], [u8; 32])> = [sealed, other].iter().map(|thing| (format::seal_leaf(thing, &format::seal_secret(&[4; 32], thing)), *thing)).collect();
        leaves.sort();
        let only: Vec<[u8; 32]> = leaves.iter().map(|(leaf, _)| *leaf).collect();
        let index = leaves.iter().position(|(_, thing)| *thing == sealed).unwrap();
        let (root, steps) = format::seal_tree(&only, index).unwrap();
        let proof = format::SealProof { secret: format::seal_secret(&[4; 32], &sealed), steps };
        let at = nodes.first().map_or(1_800_000_000_000, |(_, at)| *at);
        let seal = record(40, SEAL_ENTRY, seal_out(&root), at - 60_000);
        let seal_hash = ActionHash::from_raw_39(seal.action_hash.clone());
        let held = nodes.iter().map(|(n, at)| Shown::of(&held(*n, *at, &[hash(2), seal_hash.clone()], *at + 9)).unwrap()).collect();
        Timed { about: about.into(), proof: proof.to_value(), seal: Shown::of(&seal).unwrap(), held }
    }

    #[test]
    fn a_time_is_read_from_a_whole_proof_with_no_network() {
        let at = 1_800_000_000_000;
        let list = holders(2, &[1, 2, 3]);
        let proof = timed("change-a", &[(1, at), (2, at + 400_000), (9, at)]);
        // As it is kept: through JSON and back.
        let proof: Timed = serde_json::from_value(serde_json::to_value(&proof).unwrap()).unwrap();
        let words = proof.words(&list);
        assert_eq!(words, vec![(node(1), at as u64), (node(2), at as u64 + 400_000)], "the node off the list says nothing");
        assert_eq!(agreed(&words, &list), Some(Times { from: at as u64 + 400_000, by: at as u64 }));

        // A seal whose hash is not a hash times nothing, and breaks nothing.
        let mut junk = proof.clone();
        junk.seal.hash = { use base64::Engine as _; B64.encode([7u8; 39]) };
        assert!(junk.words(&list).is_empty());
        // The same proof said to be about something else times nothing.
        assert!(Timed { about: "change-b".into(), ..proof.clone() }.words(&list).is_empty());
        // Another seal's record under this proof: its root is not the one
        // the proof leads to.
        let other = timed("change-b", &[(1, at)]);
        assert!(Timed { seal: other.seal.clone(), ..proof.clone() }.words(&list).is_empty());
        // Held records that list another seal's record say nothing of this one.
        assert!(Timed { held: other.held.clone(), ..proof.clone() }.words(&list).is_empty());
        // A held record changed after the node signed it is dropped; the
        // rest still count.
        let mut one_bad = proof.clone();
        one_bad.held[0].entry = other.held[0].entry.clone();
        assert_eq!(one_bad.words(&list), vec![(node(2), at as u64 + 400_000)]);
    }

    /// A signed node manifest as the tool that publishes it wrote it, read
    /// the way this Vault reads it: `NODE_MANIFEST_FILE=<path>` and
    /// `NODE_MANIFEST_API=<the API it is for>`, run by hand before a
    /// manifest that names nodes is published.
    #[test]
    #[ignore]
    fn a_signed_manifest_from_the_publishing_tool_reads_here() {
        let path = std::env::var("NODE_MANIFEST_FILE").expect("NODE_MANIFEST_FILE");
        let (channel, trusted) = channel_for(&std::env::var("NODE_MANIFEST_API").expect("NODE_MANIFEST_API"));
        let manifest: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let (sequence, holders) = holders_of(&manifest, channel, trusted).expect("the list reads");
        println!("{channel} #{sequence}: {} of {} nodes", holders.need, holders.nodes.len());
    }

    #[test]
    fn a_release_build_never_counts_the_staging_signer() {
        let (channel, signers) = channel_for("https://auth-api.flowsta.com");
        assert_eq!(channel, "stable");
        assert_eq!(signers, crate::updater::SIGNERS);
        assert!(!signers.contains(&STAGING_SIGNERS[0]));
        assert_eq!(channel_for("https://auth-api-staging.flowsta.com"), ("staging", STAGING_SIGNERS));
    }

    #[test]
    fn an_ask_is_written_as_the_node_program_reads_it() {
        let ask: Value = serde_json::from_slice(&ask_bytes(&[hash(7)])).unwrap();
        assert_eq!(ask["kind"], "hold");
        let text = ask["records"][0].as_str().unwrap();
        assert!(text.starts_with("uhCkk"), "an action hash as it is written: {text}");
        assert_eq!(text.len(), 53);
    }
}
