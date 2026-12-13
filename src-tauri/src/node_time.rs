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

/// Reads the signed list again when it is time to: one public file, asked
/// for without saying anything about this Vault. A list that does not
/// check out, or is older than the one kept, changes nothing.
pub(crate) async fn refresh(data_dir: &Path) {
    {
        let mut next = NEXT_READ.lock().unwrap();
        if next.is_some_and(|at| Instant::now() < at) {
            return;
        }
        *next = Some(Instant::now() + TRY_AGAIN);
    }
    match read(data_dir).await {
        Ok(sequence) => {
            *NEXT_READ.lock().unwrap() = Some(Instant::now() + READ_AGAIN);
            *IN_USE.lock().unwrap() = Some(kept(data_dir).map(|(_, holders)| holders));
            log::info!("[node time] the list of nodes is at #{sequence}");
        }
        Err(why) => log::info!("[node time] the list of nodes was not read: {why}"),
    }
}

async fn read(data_dir: &Path) -> Result<u64, String> {
    let (channel, trusted) = channel();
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
    let manifest: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let (sequence, _) = holders_of(&manifest, channel, trusted)?;
    if kept(data_dir).is_some_and(|(have, _)| sequence < have) {
        return Err("older than the list this Vault keeps".into());
    }
    let path = list_path(data_dir);
    let part = path.with_extension("json.part");
    std::fs::write(&part, &bytes).and_then(|_| std::fs::rename(&part, &path)).map_err(|e| e.to_string())?;
    Ok(sequence)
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

/// The held records of the nodes on the list that list one record, each
/// checked here ([`word_of`]), each node's earliest and latest. Words
/// already filed under the record are read first; then each node's chain
/// is looked up for a word (a later one, where one is filed), and what is
/// found is filed so it is read the next round.
/// `written_at` is the record's own time.
pub(crate) async fn words(state: &Arc<AppState>, holders: &Holders, record: &ActionHash, written_at: u64) -> Result<Vec<RecordView>, String> {
    let (client, role) = crate::signing_v17::client(state).await?;
    let filed = client.call(&role, "signing", "get_held_for_record", mp(record)?).await?;
    let mut found: Vec<([u8; 32], u64, RecordView)> = Vec::new();
    for view in crate::hc::records(Line::V07, &filed)? {
        let Ok((node, at)) = word_of(&view, record) else { continue };
        if !holders.nodes.contains(&node) {
            continue;
        }
        found.push((node, at, view));
    }
    // Of each node, its earliest word and its latest.
    let mut kept: Vec<([u8; 32], u64, RecordView)> = Vec::new();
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
    let found = kept;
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
        if let Err(why) = client.call(&role, "signing", "file_held", mp(&FileHeldInput { record: record.clone(), held })?).await {
            log::info!("[node time] a node's word could not be filed: {why}");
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
        serde_json::json!({ "v": 1, "channel": "staging", "sequence": 28, "issued_at": "2026-12-13T03:00:00Z", "generations": [], "holders": { "need": need, "keys": nodes.iter().map(|n| written(&node(*n))).collect::<Vec<_>>() } })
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
