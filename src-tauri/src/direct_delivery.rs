//! Mail handed straight to another Vault that is open, and taken from one.
//!
//! `direct_mail` says what is sent and in what form; `delivery` decides
//! what to send and handles what arrives. This module is the part between:
//! the grant that lets a signal through, the connection that listens, the
//! reach notes kept for the people this identity deals with, and one try
//! at handing a sealed mail to one device with its receipt.
//!
//! Nothing here replaces Flowsta's mailbox. A try that brings no receipt
//! in a few seconds is not a send: the caller leaves the same mail in the
//! mailbox, as it always did.
//!
//! Only an install whose conductor runs a key of its own listens or
//! sends. One that runs as the identity's key may share that key with
//! another install, and would be reachable by anyone who knows the
//! identity: it keeps to the mailbox.

use crate::commands::AppState;
use crate::direct_mail::{self, Frame, ReachNote, SECRET_BYTES};
use crate::hc::{AppClient, Line};
use crate::sealed::StoreSpec;
use base64::Engine as _;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const B64: base64::engine::general_purpose::GeneralPurpose = base64::engine::general_purpose::STANDARD;
/// The start of the tag of this device's grant for mail.
const GRANT_TAG: &str = "mail";
/// Where the grant's secret is kept, beside the identity's files.
const SECRET_FILE: &str = "mail-reach.secret";
/// The private record a reach note is kept in.
pub(crate) const NOTE_TYPE: &str = "reach-note";
/// How long a receipt is waited for before the mailbox is used.
const RECEIPT_WAIT: Duration = Duration::from_secs(10);
/// How many devices of one person are tried for one mail.
const DEVICES_TRIED: usize = 2;
/// A note from a device already known is written again only when it is
/// this much newer than the one kept: mail does not cost a write each time.
const NOTE_KEPT_AGAIN_MS: u64 = 24 * 60 * 60 * 1000;
/// A note with another secret is written once it is an hour newer: a
/// person cannot make this device write a record with every mail.
const SECRET_KEPT_AGAIN_MS: u64 = 60 * 60 * 1000;
/// The most devices of one person whose notes are kept.
const NOTES_PER_PERSON: usize = 8;
/// The largest signal looked at: one part and its frame.
const SIGNAL_BYTES_MAX: usize = direct_mail::PART_BYTES + 64;
/// Signals waiting to be looked at; more than this are let go.
const QUEUE: usize = 32;
/// Receipts this device gives in a minute, at most.
const RECEIPTS_A_MINUTE: usize = 30;
/// And to any one device.
const RECEIPTS_A_MINUTE_FOR_ONE: usize = 10;

fn now_ms() -> u64 {
    crate::agreements::now_ms()
}

/// The connection this device listens on, for one identity.
pub(crate) struct Open {
    root: PathBuf,
    app_port: u16,
    client: AppClient,
    cell: holochain_types_07::prelude::CellId,
    secret: [u8; SECRET_BYTES],
    /// This device's key on the network, as text.
    device: String,
}

static OPEN: Mutex<Option<Arc<Open>>> = Mutex::new(None);
/// Who waits for a receipt, by the device that was signalled.
static RECEIPTS: Mutex<Option<HashMap<String, tokio::sync::mpsc::Sender<Vec<u8>>>>> = Mutex::new(None);
static ARRIVING: Mutex<Option<direct_mail::Arriving>> = Mutex::new(None);
/// When this device last gave receipts (for the limit per minute).
static GIVEN: Mutex<Vec<(u64, String)>> = Mutex::new(Vec::new());
/// How many mails went directly and how many through the mailbox since
/// the Vault started (read by the tests' status route).
static COUNTS: Mutex<(u64, u64)> = Mutex::new((0, 0));

/// How many of the mails handed over went in more than one part.
static IN_PARTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(crate) fn in_parts() -> u64 {
    IN_PARTS.load(std::sync::atomic::Ordering::Relaxed)
}

pub(crate) fn counts() -> (u64, u64) {
    *COUNTS.lock().unwrap()
}

pub(crate) fn count(direct: bool) {
    let mut counts = COUNTS.lock().unwrap();
    if direct {
        counts.0 += 1;
    } else {
        counts.1 += 1;
    }
}

/// Lets go of the connection (a lock, another identity, a line stopped).
pub(crate) fn close() {
    *OPEN.lock().unwrap() = None;
    *RECEIPTS.lock().unwrap() = None;
    *ARRIVING.lock().unwrap() = None;
}

/// Forgets the secret this device gave out, so the next round writes a
/// new grant and takes the earlier ones back: someone blocked can no
/// longer signal this device with the secret they were told.
pub(crate) fn new_secret_next(state: &AppState) {
    let _ = std::fs::remove_file(state.identity_root().join(SECRET_FILE));
    close();
}

fn device_text(public: &[u8; 32]) -> String {
    crate::key_derivation::construct_agent_pub_key_string(public)
}

/// A device's key as the conductor names it. Built from the 32 bytes, so
/// the last four are the conductor's own: a key that differs there names
/// no cell, and a signal to it is dropped without a word.
fn agent_of(device: &[u8; 32]) -> holochain_types_07::prelude::AgentPubKey {
    holochain_types_07::prelude::AgentPubKey::from_raw_32(device.to_vec())
}

fn device_key(text: &str) -> Option<[u8; 32]> {
    let raw = crate::key_derivation::decode_agent_pub_key_flexible(text)?;
    raw[3..35].try_into().ok()
}

/// This device's own key, when its conductor runs one.
fn own_device(state: &AppState) -> Option<[u8; 32]> {
    let config = state.vault_config.lock().unwrap();
    let cfg = config.as_ref()?;
    if !cfg.has_own_conductor_key() {
        return None;
    }
    Some(crate::key_derivation::public_key_of_seed(&cfg.conductor_seed_bytes()?))
}

fn grant_tag(secret: &[u8; SECRET_BYTES]) -> String {
    use sha2::Digest;
    format!("{GRANT_TAG} {}", hex::encode(&sha2::Sha256::digest(secret)[..8]))
}

/// The secret a signal to this device must carry, with the grant for it
/// on this device's chain. The grant is looked for on the chain each
/// time, never taken as made. A new secret is made only when the one kept
/// has no grant; earlier grants of this kind are then taken back, so a
/// secret given out before stops working.
async fn grant_secret(state: &Arc<AppState>, client: &AppClient, role: &str, ws: &holochain_client_07::AppWebsocket, cell: &holochain_types_07::prelude::CellId) -> Result<[u8; SECRET_BYTES], String> {
    use holochain_types_07::prelude::{CapSecret, Capability, GrantConstraint};
    let (admin_port, _) = crate::hc::line_ports(state, Line::V07)?;
    let admin = holochain_client_07::AdminWebsocket::connect(format!("localhost:{admin_port}"), Some(crate::conductor::node_origin())).await.map_err(|e| format!("the conductor did not answer: {e}"))?;
    let grants = admin.list_capability_grants(crate::identity_07::APP_ID_V16.to_string(), false).await.map_err(|e| format!("the grants could not be read: {e:?}"))?;
    let path = state.identity_root().join(SECRET_FILE);
    let kept: Option<[u8; SECRET_BYTES]> = std::fs::read_to_string(&path).ok().and_then(|text| hex::decode(text.trim()).ok()).and_then(|bytes| bytes.try_into().ok());
    let ours = || grants.0.iter().filter(|(of, _)| of == cell).flat_map(|(_, infos)| infos.iter()).filter(|info| info.revoked_at.is_none() && info.cap_grant.capability == Capability::DirectSignal && info.cap_grant.tag.starts_with(GRANT_TAG));
    if let Some(secret) = kept.filter(|secret| ours().any(|info| info.cap_grant.tag == grant_tag(secret))) {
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
    // way this device listens from the next round.
    let _one_write_at_a_time = state.commit_serial.try_lock().map_err(|_| "this device is writing something else just now")?;
    // A cell takes signals only once it has been called: a read there.
    if let Some(identity) = crate::delivery::identity_seed(state).map(|seed| crate::key_derivation::public_key_of_seed(&seed)) {
        let me = holochain_types_07::prelude::AgentPubKey::from_raw_39(crate::key_derivation::construct_agent_pub_key_bytes(&identity).to_vec());
        if let Ok(payload) = rmp_serde::to_vec_named(&me) {
            let _ = tokio::time::timeout(Duration::from_secs(20), client.call(role, "devices", "get_enrollment_keys", payload)).await;
        }
    }
    let mut secret = [0u8; SECRET_BYTES];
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
            log::info!("[direct mail] an earlier grant was not taken back: {}", format!("{why:?}").chars().take(160).collect::<String>());
        }
    }
    Ok(secret)
}

/// The connection this device listens on, opened when it is not: for an
/// unlocked install with a key of its own whose 0.7 line runs. `None`
/// when this device does not listen now (the mailbox carries its mail).
pub(crate) async fn open(state: &Arc<AppState>, app: &tauri::AppHandle) -> Option<Arc<Open>> {
    use holochain_client_07::CellInfo;
    use holochain_types_07::signal::Signal;
    let root = state.identity_root();
    let Some(device) = own_device(state) else {
        close();
        return None;
    };
    let Ok((_, app_port)) = crate::hc::line_ports(state, Line::V07) else {
        close();
        return None;
    };
    let held = OPEN.lock().unwrap().clone().filter(|open| open.root == root && open.app_port == app_port);
    if let Some(open) = held {
        // A conductor that started again on the same port leaves this
        // connection dead: it is asked something small before it is trusted.
        let answers = match &open.client {
            AppClient::V07(ws) => tokio::time::timeout(Duration::from_secs(5), ws.app_info()).await.is_ok_and(|info| info.is_ok()),
            _ => false,
        };
        if answers {
            return Some(open);
        }
    }
    close();
    let (client, role) = crate::identity_07::identity_client_v16(state).await.ok()?;
    let AppClient::V07(ws) = &client else { return None };
    let cell = ws.cached_app_info().cell_info.get(&role).and_then(|cells| {
        cells.iter().find_map(|cell| match cell {
            CellInfo::Provisioned(cell) => Some(cell.cell_id.clone()),
            _ => None,
        })
    })?;
    let secret = match Box::pin(grant_secret(state, &client, &role, ws, &cell)).await {
        Ok(secret) => secret,
        Err(why) => {
            log::info!("[direct mail] this device does not listen yet: {}", why.chars().take(140).collect::<String>());
            return None;
        }
    };
    let (tx, mut rx) = tokio::sync::mpsc::channel::<(String, Vec<u8>)>(QUEUE);
    let on_cell = cell.clone();
    ws.on_signal(move |signal| {
        if let Signal::AppDirect { cell_id, from_agent, signal } = signal {
            #[cfg(debug_assertions)]
            log::info!("[direct mail] a signal of {} bytes came in (this cell: {})", signal.len(), cell_id == on_cell);
            if cell_id == on_cell && signal.len() <= SIGNAL_BYTES_MAX {
                if let Ok(from) = <[u8; 32]>::try_from(from_agent.get_raw_32()) {
                    // A full queue lets the signal go: its sender uses the mailbox.
                    let _ = tx.try_send((device_text(&from), signal));
                }
            }
        }
    })
    .await;
    let open = Arc::new(Open { root: root.clone(), app_port, client, cell, secret, device: device_text(&device) });
    *OPEN.lock().unwrap() = Some(open.clone());
    let (state, app) = (state.clone(), app.clone());
    tauri::async_runtime::spawn(async move {
        // Ends with the connection: the sender half lives in its listener.
        while let Some((from, signal)) = rx.recv().await {
            if state.identity_root() != root {
                break;
            }
            arrived(&state, &app, from, signal).await;
        }
    });
    #[cfg(debug_assertions)]
    log::info!("[direct mail] listening as {} ({}), cell {:?}", open.device, grant_tag(&open.secret), open.cell);
    log::info!("[direct mail] this device takes mail directly from the people it deals with");
    Some(open)
}

/// One signal that came in: a receipt goes to whoever waits for it, a
/// part is held until its mail is whole, and a whole mail is handled as
/// one collected from the mailbox is.
async fn arrived(state: &Arc<AppState>, app: &tauri::AppHandle, from: String, signal: Vec<u8>) {
    match direct_mail::read_frame(&signal) {
        Some(Frame::Receipt(receipt)) => {
            let waiting = RECEIPTS.lock().unwrap().as_ref().and_then(|waiting| waiting.get(&from).cloned());
            if let Some(waiting) = waiting {
                let _ = waiting.try_send(receipt);
            }
        }
        Some(Frame::Part { whole, index, count, bytes }) => {
            let sealed = ARRIVING.lock().unwrap().get_or_insert_with(Default::default).take(&from, whole, index, count, bytes, now_ms());
            if let Some(sealed) = sealed {
                Box::pin(crate::delivery::arrived_directly(state, app, &from, sealed)).await;
            }
        }
        None => log::info!("[direct mail] a signal that is not mail was let go"),
    }
}

/// The reach note this device gives one identity, as mail carries it:
/// who it is from and the note in its box. `None` when this device does
/// not listen.
pub(crate) fn own_note_for(state: &AppState, me: &str, to: &[u8; 32]) -> Option<Value> {
    let open = OPEN.lock().unwrap().clone().filter(|open| open.root == state.identity_root())?;
    let seed = crate::delivery::identity_seed(state)?;
    let note = ReachNote::new(&open.device, &open.secret, now_ms());
    Some(json!({ "from": me, "note": B64.encode(note.boxed_for(&seed, to)?) }))
}

/// The mail with this device's reach note for its reader added, when the
/// mail is an object and this device listens; the mail as it is otherwise.
pub(crate) fn with_note(state: &AppState, me: &str, to: &[u8; 32], plain: &[u8]) -> Vec<u8> {
    let Some(reach) = own_note_for(state, me, to) else { return plain.to_vec() };
    match serde_json::from_slice::<Value>(plain) {
        Ok(Value::Object(mut mail)) => {
            mail.insert("reach".into(), reach);
            serde_json::to_vec(&Value::Object(mail)).unwrap_or_else(|_| plain.to_vec())
        }
        _ => plain.to_vec(),
    }
}

/// The reach note an opened mail carries: who wrote it (their identity,
/// as text and as a key) and the note, when its box opens under that
/// identity's key and it stands now.
pub(crate) fn note_in(seed: &[u8; 32], plain: &[u8]) -> Option<(String, [u8; 32], ReachNote)> {
    let mail: Value = serde_json::from_slice(plain).ok()?;
    let reach = mail.get("reach")?;
    let from = reach.get("from").and_then(Value::as_str).filter(|from| from.len() <= 128)?;
    let key = flowsta_agreements::did_key(from)?;
    let boxed = B64.decode(reach.get("note").and_then(Value::as_str).filter(|note| note.len() <= 4096)?).ok()?;
    let note = ReachNote::read(seed, &key, &boxed, now_ms())?;
    Some((crate::agreements::written_one_way(from), key, note))
}

fn note_id(did: &str, device: &str) -> String {
    format!("reach:{did}:{device}")
}

/// The notes kept for one identity that stand now, newest first, each
/// with its record's address.
pub(crate) async fn notes_for(state: &Arc<AppState>, did: &str) -> Result<Vec<(ReachNote, String)>, String> {
    let now = now_ms();
    let mut notes: Vec<(ReachNote, String)> = crate::sealed::sealed_list_inner(state)
        .await?
        .into_iter()
        .filter(|item| item.entry_type == NOTE_TYPE && item.body.get("did").and_then(Value::as_str) == Some(did))
        .filter_map(|item| Some((serde_json::from_value::<ReachNote>(item.body.get("note")?.clone()).ok()?, item.action_hash)))
        .filter(|(note, _)| note.stands(now))
        .collect();
    notes.sort_by(|a, b| b.0.at.cmp(&a.0.at));
    Ok(notes)
}

/// Whether a note that arrived is worth a write: a device not known yet
/// (while there is room for one), or a note a day newer than the one
/// kept. An older note never replaces a newer one.
pub(crate) fn worth_keeping(kept: &[ReachNote], arrived: &ReachNote) -> bool {
    match kept.iter().find(|note| note.device == arrived.device) {
        Some(have) => arrived.at >= have.at.saturating_add(NOTE_KEPT_AGAIN_MS) || (arrived.at >= have.at.saturating_add(SECRET_KEPT_AGAIN_MS) && arrived.secret != have.secret),
        None => kept.len() < NOTES_PER_PERSON,
    }
}

/// Keeps a note in this person's private data. The caller has checked
/// that this identity deals with its writer and has not blocked them.
pub(crate) async fn keep_note(state: &Arc<AppState>, did: &str, note: &ReachNote) -> Result<(), String> {
    let kept: Vec<ReachNote> = notes_for(state, did).await?.into_iter().map(|(note, _)| note).collect();
    if !worth_keeping(&kept, note) {
        return Ok(());
    }
    let now = now_ms();
    crate::sealed::sealed_store_spec(
        state,
        StoreSpec { entry_type: NOTE_TYPE.to_string(), body: json!({ "did": did, "note": note }), refs: Vec::new(), created_at: now, id: Some(note_id(did, &note.device)), updated_at: Some(now), deleted: false },
        None,
    )
    .await
    .map(|_| ())
}

/// Whether a try at handing mail to this identity directly can be made
/// now: this device listens (a receipt has to come back to it).
pub(crate) fn listening(state: &AppState) -> bool {
    OPEN.lock().unwrap().as_ref().is_some_and(|open| open.root == state.identity_root())
}

/// One try at handing a sealed mail to one identity directly. True only
/// when a device of theirs answered that the mail is kept. A device the
/// identity has removed is never signalled, and its note is dropped; a
/// device whose removal cannot be read now is not signalled either.
pub(crate) async fn hand_over(state: &Arc<AppState>, to: &str, sealed: &[u8]) -> bool {
    use holochain_types_07::prelude::CapSecret;
    let Some(open) = OPEN.lock().unwrap().clone().filter(|open| open.root == state.identity_root()) else { return false };
    let AppClient::V07(ws) = &open.client else { return false };
    let (Some(to_key), Some(seed)) = (flowsta_agreements::did_key(to), crate::delivery::identity_seed(state)) else { return false };
    // A mail larger than one signal goes in a few parts; one larger than
    // the mailbox itself takes is not handed over at all.
    let Some(frames) = direct_mail::frames_of(sealed).filter(|frames| !frames.is_empty() && frames.len() <= direct_mail::MAX_PARTS) else { return false };
    let Ok(notes) = notes_for(state, to).await else { return false };
    let mut tried = 0;
    for (note, record) in notes {
        if tried >= DEVICES_TRIED {
            break;
        }
        let (Some(device), Some(secret)) = (device_key(&note.device), note.secret_bytes()) else { continue };
        match crate::identity_07::removed_by(state, &to_key, &device).await {
            Some(false) => {}
            Some(true) => {
                log::info!("[direct mail] a device its identity has removed is not signalled; its note is dropped");
                let _ = crate::sealed::sealed_delete_inner(state, &record).await;
                continue;
            }
            None => {
                log::info!("[direct mail] whether a device was removed could not be read: it is not signalled now");
                continue;
            }
        }
        tried += 1;
        let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(4);
        RECEIPTS.lock().unwrap().get_or_insert_with(Default::default).insert(note.device.clone(), tx);
        let agent = agent_of(&device);
        #[cfg(debug_assertions)]
        log::info!("[direct mail] signalling {} ({}), {} part(s), on {}", note.device, grant_tag(&secret), frames.len(), open.cell.dna_hash());
        let mut sent = Ok(());
        for frame in &frames {
            sent = ws.send_direct_signal(open.cell.dna_hash().clone(), vec![agent.clone()], frame.clone(), Some(CapSecret::from(secret))).await;
            if sent.is_err() {
                break;
            }
        }
        let mut kept = false;
        if let Err(why) = &sent {
            log::info!("[direct mail] a device could not be signalled (the mailbox is used): {}", format!("{why:?}").chars().take(160).collect::<String>());
        }
        if sent.is_ok() {
            let until = tokio::time::Instant::now() + RECEIPT_WAIT;
            while let Ok(Some(receipt)) = tokio::time::timeout_at(until, rx.recv()).await {
                if direct_mail::receipt_holds(&seed, &to_key, &receipt, sealed, &note.device, &note.device, now_ms()) {
                    kept = true;
                    break;
                }
            }
        }
        if let Some(waiting) = RECEIPTS.lock().unwrap().as_mut() {
            waiting.remove(&note.device);
        }
        if kept {
            if frames.len() > 1 {
                IN_PARTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            return true;
        }
        log::info!("[direct mail] a device did not answer in {} s (the mailbox is used)", RECEIPT_WAIT.as_secs());
    }
    false
}

/// Tells the device a mail came from that it is kept. Only where that
/// device's own note says how to reach it, and a few in a minute at most.
pub(crate) async fn give_receipt(state: &Arc<AppState>, from_device: &str, sender: &[u8; 32], note: &ReachNote, sealed: &[u8]) {
    use holochain_types_07::prelude::CapSecret;
    if note.device != from_device {
        return;
    }
    let Some(open) = OPEN.lock().unwrap().clone().filter(|open| open.root == state.identity_root()) else { return };
    let AppClient::V07(ws) = &open.client else { return };
    let (Some(device), Some(secret), Some(seed)) = (device_key(from_device), note.secret_bytes(), crate::delivery::identity_seed(state)) else { return };
    let now = now_ms();
    {
        let mut given = GIVEN.lock().unwrap();
        given.retain(|(at, _)| at.saturating_add(60_000) > now);
        if given.len() >= RECEIPTS_A_MINUTE || given.iter().filter(|(_, device)| device == from_device).count() >= RECEIPTS_A_MINUTE_FOR_ONE {
            return;
        }
        given.push((now, from_device.to_string()));
    }
    let Some(receipt) = direct_mail::receipt_for(&seed, sender, sealed, &open.device, now) else { return };
    let agent = agent_of(&device);
    if let Err(why) = ws.send_direct_signal(open.cell.dna_hash().clone(), vec![agent], direct_mail::receipt_frame(&receipt), Some(CapSecret::from(secret))).await {
        log::info!("[direct mail] a receipt was not sent (the sender uses the mailbox): {}", format!("{why:?}").chars().take(160).collect::<String>());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(device: &str, at: u64, secret: u8) -> ReachNote {
        ReachNote::new(device, &[secret; SECRET_BYTES], at)
    }

    #[test]
    fn a_note_is_written_for_a_new_device_or_once_it_is_a_day_newer() {
        let device = "u".repeat(53);
        let other = "v".repeat(53);
        let day = NOTE_KEPT_AGAIN_MS;
        // Nothing kept: the first note is.
        assert!(worth_keeping(&[], &note(&device, 1000, 1)));
        let kept = vec![note(&device, 1000, 1)];
        // The same device again within a day: no write.
        assert!(!worth_keeping(&kept, &note(&device, 1000 + day - 1, 1)));
        // A day on, or with a new secret (its grant was made again): written.
        assert!(worth_keeping(&kept, &note(&device, 1000 + day, 1)));
        assert!(!worth_keeping(&kept, &note(&device, 1001, 2)));
        assert!(worth_keeping(&kept, &note(&device, 1000 + SECRET_KEPT_AGAIN_MS, 2)));
        // An older note that arrives later never replaces the one kept.
        assert!(!worth_keeping(&kept, &note(&device, 999, 2)));
        // Another device of the same person: kept beside it, up to the bound.
        assert!(worth_keeping(&kept, &note(&other, 5, 1)));
        let full: Vec<ReachNote> = (0..NOTES_PER_PERSON).map(|n| note(&format!("{}{n:02}", "w".repeat(51)), 1000, 1)).collect();
        assert!(!worth_keeping(&full, &note(&other, 2000, 1)));
    }

    #[test]
    fn a_note_rides_in_mail_and_is_read_only_by_the_one_it_is_for() {
        let (ann, ben, cat) = ([1u8; 32], [2u8; 32], [3u8; 32]);
        let public = |seed: &[u8; 32]| crate::key_derivation::public_key_of_seed(seed);
        let did = |seed: &[u8; 32]| format!("did:flowsta:{}", device_text(&public(seed)));
        let written = note(&device_text(&[9u8; 32]), now_ms(), 7);
        let reach = json!({ "from": did(&ann), "note": B64.encode(written.boxed_for(&ann, &public(&ben)).unwrap()) });
        let mail = serde_json::to_vec(&json!({ "mail": "flowsta.mail.v1", "kind": "agreement", "file": "x", "reach": reach })).unwrap();
        // Ben reads it, and learns who it is from by the box alone.
        let (from, key, read) = note_in(&ben, &mail).unwrap();
        assert_eq!((from, key, read), (crate::agreements::written_one_way(&did(&ann)), public(&ann), written.clone()));
        // Cat cannot, and neither can Ann read her own back.
        assert!(note_in(&cat, &mail).is_none());
        assert!(note_in(&ann, &mail).is_none());
        // A note said to be from someone who did not box it is not read.
        let lied = json!({ "from": did(&cat), "note": reach["note"] });
        let mail = serde_json::to_vec(&json!({ "mail": "flowsta.mail.v1", "kind": "agreement", "file": "x", "reach": lied })).unwrap();
        assert!(note_in(&ben, &mail).is_none());
        // Mail without one reads as before.
        assert!(note_in(&ben, br#"{"mail":"flowsta.mail.v1","kind":"agreement","file":"x"}"#).is_none());
    }
}
