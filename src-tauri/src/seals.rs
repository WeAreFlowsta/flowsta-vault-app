//! Seals: the public proof that a private thing existed, and when.
//!
//! When an agreement comes into force, each party's Vault seals its own
//! signature on it, unless the agreement says no public record is wanted.
//! What goes on the public signing network is one record a day: 32 bytes
//! (the root of a hash tree of everything this identity sealed that day),
//! the identity, the time, and the writing device's signature and
//! certificate. It says "this identity sealed something on this date" and
//! nothing else: not what, not how many, not with whom.
//!
//! What each seal was for, and the proof from it to the day's root, stays
//! in the person's private data, so any of their devices can hand it over
//! later ("Prove this agreement"). The secret mixed into each sealed thing
//! comes from a key every device of the identity derives alike.
//!
//! A person in no hurry waits for the day's batch; "Seal now" writes the
//! record at once.

use crate::agreements::{self, Kept};
use crate::commands::AppState;
use crate::sealed::StoreSpec;
use flowsta_agreements as format;
use flowsta_certificates::DeviceCertificate;
use holochain_types_07::prelude::{ActionHash, AgentPubKey};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::Sha256;
use std::sync::Arc;

/// The private record type of something waiting for the day's seal.
pub(crate) const PENDING_TYPE: &str = "seal-pending";
/// The private record type of something sealed, with its proof.
pub(crate) const SEAL_TYPE: &str = "seal";
/// The oldest thing waiting is sealed once it has waited this long.
const BATCH_AFTER_MS: u64 = 24 * 60 * 60 * 1000;

/// Something this identity will seal.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Pending {
    /// The 32 bytes sealed, in hex.
    pub sealed: String,
    /// What it is: "agreement".
    pub kind: String,
    /// Which one: the agreement's key.
    pub about: String,
    pub asked_at: u64,
    /// The person asked for the public date now.
    #[serde(default)]
    pub at_once: bool,
}

/// Something this identity sealed, and the proof of it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct SealedThing {
    pub sealed: String,
    pub kind: String,
    pub about: String,
    /// The root on the public record, in hex.
    pub root: String,
    /// The time the public record states (unix ms).
    pub sealed_at: u64,
    /// The secret and the steps from this thing to the root.
    pub proof: Value,
    /// The public record's action hash, in hex.
    pub record: String,
}

/// The key the secrets of this identity's seals come from. Every device of
/// the identity derives the same one from the identity's seed.
pub(crate) fn seal_key(identity_seed: &[u8; 32]) -> [u8; 32] {
    let mut mac = Hmac::<Sha256>::new_from_slice(identity_seed).expect("HMAC accepts any key length");
    mac.update(b"flowsta-seal-key-v1");
    mac.finalize().into_bytes().into()
}

/// What is sealed for a signature on an agreement: worked out by the shared
/// checker's own function, so a proof is checked the way it was made.
pub(crate) use flowsta_agreements::sealed_of_signature;

/// What this identity seals for an agreement it holds, if anything: its
/// own signature, once the agreement has come into force, unless the
/// agreement asks for no public record.
pub(crate) fn to_seal(kept: &Kept, me: &str, now: u64) -> Option<[u8; 32]> {
    if kept.draft {
        return None;
    }
    let agreement = format::check(&kept.document).ok()?;
    if agreement.public == format::Public::Nothing {
        return None;
    }
    let records: Vec<format::Checked> = kept.signed.iter().filter_map(|record| format::check_signed(&agreement, record, &flowsta_certificates::NoRecords).ok()).collect();
    let standing = format::standing(&agreement, &records, now, &|_, _, _| None);
    if !matches!(standing.state, format::State::InForce | format::State::Ending | format::State::Ended) {
        return None;
    }
    let mine = records.iter().find(|record| record.signed.act == format::Act::Sign && record.signed.signer == me)?;
    Some(sealed_of_signature(&agreement.hash, &mine.signed.signature))
}

/// True when the things waiting should be sealed now: one was asked for at
/// once, or the oldest has waited a day.
pub(crate) fn batch_due(pending: &[Pending], now: u64) -> bool {
    pending.iter().any(|p| p.at_once) || pending.iter().map(|p| p.asked_at).min().is_some_and(|oldest| now.saturating_sub(oldest) >= BATCH_AFTER_MS)
}

/// The day's tree: its root, and each thing with its proof. Things are
/// placed by their leaf, so the order they were asked in is not kept.
pub(crate) fn build_batch(pending: &[Pending], key: &[u8; 32]) -> Option<([u8; 32], Vec<(Pending, format::SealProof)>)> {
    let mut items: Vec<(Pending, [u8; 32], [u8; 32], [u8; 32])> = Vec::new();
    for p in pending {
        let Some(sealed) = hex::decode(&p.sealed).ok().and_then(|bytes| <[u8; 32]>::try_from(bytes).ok()) else { continue };
        if items.iter().any(|(_, have, _, _)| *have == sealed) {
            continue;
        }
        let secret = format::seal_secret(key, &sealed);
        items.push((p.clone(), sealed, secret, format::seal_leaf(&sealed, &secret)));
    }
    items.sort_by(|a, b| a.3.cmp(&b.3));
    let leaves: Vec<[u8; 32]> = items.iter().map(|item| item.3).collect();
    let root = format::seal_root(&leaves)?;
    let proofs = items
        .into_iter()
        .enumerate()
        .filter_map(|(index, (p, _, secret, _))| format::seal_tree(&leaves, index).map(|(_, steps)| (p, format::SealProof { secret, steps })))
        .collect();
    Some((root, proofs))
}

/// Where an agreement's seal stands, for its page.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct SealRow {
    /// "waiting" (for the day's batch) or "sealed".
    pub state: &'static str,
    pub at: u64,
}

pub(crate) async fn records<T: serde::de::DeserializeOwned>(state: &Arc<AppState>, entry_type: &str) -> Result<Vec<(T, String)>, String> {
    Ok(crate::sealed::sealed_list_inner(state)
        .await?
        .into_iter()
        .filter(|item| item.entry_type == entry_type)
        .filter_map(|item| serde_json::from_value::<T>(item.body).ok().map(|body| (body, item.action_hash)))
        .collect())
}

/// Where the seal of one agreement stands.
pub(crate) async fn seal_of(state: &Arc<AppState>, about: &str) -> Option<SealRow> {
    if let Some((thing, _)) = records::<SealedThing>(state, SEAL_TYPE).await.ok()?.into_iter().find(|(thing, _)| thing.about == about) {
        return Some(SealRow { state: "sealed", at: thing.sealed_at });
    }
    let (pending, _) = records::<Pending>(state, PENDING_TYPE).await.ok()?.into_iter().find(|(p, _)| p.about == about)?;
    Some(SealRow { state: "waiting", at: pending.asked_at })
}

/// When this identity's seal of one thing was written, found by what was
/// sealed and its kind, never by a name alone.
pub(crate) async fn sealed_at(state: &Arc<AppState>, kind: &str, sealed: &[u8; 32]) -> Option<u64> {
    let sealed = hex::encode(sealed);
    records::<SealedThing>(state, SEAL_TYPE).await.ok()?.into_iter().find(|(thing, _)| thing.kind == kind && thing.sealed == sealed).map(|(thing, _)| thing.sealed_at)
}

pub(crate) async fn store<T: Serialize>(state: &Arc<AppState>, entry_type: &str, id: String, body: &T) -> Result<(), String> {
    let now = agreements::now_ms();
    let body = serde_json::to_value(body).map_err(|e| e.to_string())?;
    crate::sealed::sealed_store_spec(state, StoreSpec { entry_type: entry_type.to_string(), body, refs: Vec::new(), created_at: now, id: Some(id), updated_at: Some(now), deleted: false }, None).await.map(|_| ())
}

/// The seal this identity can show for an agreement, for its proof file.
pub(crate) async fn shown_seal(state: &Arc<AppState>, about: &str, me: &str) -> Option<format::ShownSeal> {
    let (thing, _) = records::<SealedThing>(state, SEAL_TYPE).await.ok()?.into_iter().find(|(thing, _)| thing.about == about)?;
    let root: [u8; 32] = hex::decode(&thing.root).ok()?.try_into().ok()?;
    Some(format::ShownSeal { signer: me.to_string(), root, sealed_at: thing.sealed_at, proof: format::SealProof::from_value(&thing.proof).ok()? })
}

/// Why the public record cannot be written yet: what is to be sealed waits.
const NOT_YET: &str = "The public signing network this Vault is on does not take seals yet.";
const NO_CERTIFICATE: &str = "This device holds no certificate of its own yet, so it cannot write a seal.";

/// A device's certificate as a seal carries it (the v1.7 DNA's
/// `SealCertificate`): the identity and the device are the seal's identity
/// and the record's author, so they are not repeated.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct SealCertificate {
    pub install_id: String,
    pub capabilities: String,
    pub issued_at: u64,
    #[serde(with = "serde_bytes")]
    pub identity_signature: Vec<u8>,
    /// The rest of the certificate, which the network does not read: the
    /// JSON of `enrollment_signature` and `approval` exactly as
    /// `flowsta-certificates` writes them in a certificate, so a reader puts
    /// the whole certificate together again and checks it.
    pub more: Option<Vec<u8>>,
}

/// The network takes 4096 bytes of `more` at most.
const MORE_MAX: usize = 4096;

/// The certificate as a seal carries it.
pub(crate) fn seal_certificate(certificate: &DeviceCertificate) -> SealCertificate {
    let whole = serde_json::to_value(certificate).unwrap_or(Value::Null);
    let part = |keys: &[&str]| {
        let kept: serde_json::Map<String, Value> = keys.iter().filter_map(|k| whole.get(*k).filter(|v| !v.is_null()).map(|v| (k.to_string(), v.clone()))).collect();
        (!kept.is_empty()).then(|| serde_json::to_vec(&Value::Object(kept)).unwrap_or_default())
    };
    // An approval holds the approving device's whole certificate; one too
    // long for the network leaves the phrase's signature, which stands alone.
    let more = part(&["enrollment_signature", "approval"]).filter(|m| m.len() <= MORE_MAX).or_else(|| part(&["enrollment_signature"]).filter(|m| m.len() <= MORE_MAX));
    SealCertificate {
        install_id: certificate.install_id.clone(),
        capabilities: certificate.capabilities.clone(),
        issued_at: certificate.issued_at,
        identity_signature: certificate.identity_signature.clone(),
        more,
    }
}

/// The whole certificate again, from a seal's record.
pub(crate) fn device_certificate(identity: &[u8; 32], writer: &[u8; 32], certificate: &SealCertificate) -> Option<DeviceCertificate> {
    let b64 = crate::key_derivation::base64_standard_encode;
    let mut whole = serde_json::json!({
        "identity": b64(identity),
        "device_key": b64(writer),
        "install_id": certificate.install_id,
        "capabilities": certificate.capabilities,
        "issued_at": certificate.issued_at,
        "identity_signature": b64(&certificate.identity_signature),
    });
    if let Some(more) = &certificate.more {
        let Value::Object(more) = serde_json::from_slice::<Value>(more).ok()? else { return None };
        for key in ["enrollment_signature", "approval"] {
            if let Some(value) = more.get(key) {
                whole[key] = value.clone();
            }
        }
    }
    serde_json::from_value(whole).ok()
}

#[derive(Serialize)]
struct SealInput {
    root: Vec<u8>,
    identity: AgentPubKey,
    sealed_at: i64,
    certificate: Option<SealCertificate>,
}

/// A seal's entry on the public signing network.
#[derive(Deserialize)]
struct SealEntry {
    root: Vec<u8>,
    identity: AgentPubKey,
    sealed_at: i64,
    signature: Vec<u8>,
    certificate: Option<SealCertificate>,
}

fn public_seal(record: &crate::hc::RecordView) -> Option<format::PublicSeal> {
    let entry: SealEntry = record.entry_as().ok()?;
    let identity: [u8; 32] = entry.identity.get_raw_32().try_into().ok()?;
    let writer: [u8; 32] = AgentPubKey::from_raw_39(record.author.clone()).get_raw_32().try_into().ok()?;
    let certificate = match &entry.certificate {
        Some(certificate) => Some(device_certificate(&identity, &writer, certificate)?),
        None => None,
    };
    Some(format::PublicSeal { root: entry.root.try_into().ok()?, identity, sealed_at: u64::try_from(entry.sealed_at).ok()?, writer, signature: entry.signature, certificate })
}

/// The identity's key and the key this device writes with.
fn keys(state: &Arc<AppState>) -> Result<([u8; 32], [u8; 32]), String> {
    let config = state.vault_config.lock().unwrap();
    let config = config.as_ref().ok_or("locked")?;
    let identity: [u8; 32] = config.device_seed.clone().and_then(|seed| seed.try_into().ok()).ok_or("locked")?;
    let writer = config.conductor_seed_bytes().ok_or("locked")?;
    Ok((crate::key_derivation::public_key_of_seed(&identity), crate::key_derivation::public_key_of_seed(&writer)))
}

/// Writes the day's record on the public signing network, and returns its
/// action hash and the time it states. A root this device has sealed
/// already is not sealed twice (a round cut short after the write finds its
/// record). Seals arrive with signing v1.7: until this device writes there,
/// what is to be sealed waits.
pub(crate) async fn publish(state: &Arc<AppState>, root: &[u8; 32], sealed_at: u64) -> Result<(String, u64), String> {
    if !crate::signing_v17::switched(&state.identity_root()) {
        return Err(NOT_YET.to_string());
    }
    let (identity, writer) = keys(state)?;
    // The identity's own key needs no certificate; a device shows its own.
    let certificate = if identity == writer {
        None
    } else {
        let held = crate::certificate::held(state).filter(|c| c.identity == identity && c.device_key == writer).ok_or(NO_CERTIFICATE)?;
        Some(seal_certificate(&held))
    };
    let (client, role) = crate::signing_v17::client(state).await?;
    let mine = client.call(&role, "signing", "get_my_seals", rmp_serde::to_vec_named(&()).map_err(|e| e.to_string())?).await?;
    for record in crate::hc::records(crate::hc::Line::V07, &mine)? {
        if let Some(seal) = public_seal(&record).filter(|seal| seal.root == *root && seal.identity == identity) {
            return Ok((hex::encode(&record.action_hash), seal.sealed_at));
        }
    }
    let input = SealInput { root: root.to_vec(), identity: AgentPubKey::from_raw_32(identity.to_vec()), sealed_at: sealed_at as i64, certificate };
    let out = client.call(&role, "signing", "seal", rmp_serde::to_vec_named(&input).map_err(|e| e.to_string())?).await?;
    let hash: ActionHash = rmp_serde::from_slice(&out).map_err(|e| format!("seal decode: {e}"))?;
    if identity != writer {
        crate::device_registry::shown_publicly(state);
    }
    Ok((hex::encode(hash.get_raw_39()), sealed_at))
}

/// The seals on record for a root, as the shared checker reads them
/// (`flowsta_agreements::check_proof` takes these): what the public signing
/// network answers, together with any this device wrote itself, which it
/// reads from its own record without the network. A device's own fresh
/// seal can take minutes to read back from the network; it is answered for
/// meanwhile, and whoever reads it still checks its signature. The second
/// value says whether the network answered: without it the list is this
/// device's own seals alone, and says nothing of anyone else's. With
/// nothing of its own to give, a network that does not answer is an error.
/// Both reads are bounded, inside the twenty seconds callers allow.
pub(crate) async fn on_record(state: &Arc<AppState>, root: &[u8; 32]) -> Result<(Vec<format::PublicSeal>, bool), String> {
    let within = |seconds| std::time::Duration::from_secs(seconds);
    let (own, read) = tokio::join!(tokio::time::timeout(within(5), own_for_root(state, root)), tokio::time::timeout(within(15), from_network(state, root)));
    let own = own.ok().and_then(Result::ok).unwrap_or_default();
    match read.unwrap_or_else(|_| Err("The public record could not be read in time.".to_string())) {
        Ok(found) => Ok((together(found, own), true)),
        Err(_) if !own.is_empty() => Ok((own, false)),
        Err(e) => Err(e),
    }
}

/// What the public signing network holds for a root. A network read.
pub(crate) async fn from_network(state: &Arc<AppState>, root: &[u8; 32]) -> Result<Vec<format::PublicSeal>, String> {
    let (client, role) = crate::signing_v17::client(state).await?;
    let out = client.call(&role, "signing", "get_seals_for_root", rmp_serde::to_vec_named(&root.to_vec()).map_err(|e| e.to_string())?).await?;
    Ok(crate::hc::records(crate::hc::Line::V07, &out)?.iter().filter_map(public_seal).collect())
}

/// The seals this device itself wrote for a root, from its own record.
async fn own_for_root(state: &Arc<AppState>, root: &[u8; 32]) -> Result<Vec<format::PublicSeal>, String> {
    let (client, role) = crate::signing_v17::client(state).await?;
    let mine = client.call(&role, "signing", "get_my_seals", rmp_serde::to_vec_named(&()).map_err(|e| e.to_string())?).await?;
    Ok(crate::hc::records(crate::hc::Line::V07, &mine)?.iter().filter_map(public_seal).filter(|seal| seal.root == *root).collect())
}

/// The network's seals, and after them this device's own that the network
/// did not give.
fn together(mut found: Vec<format::PublicSeal>, own: Vec<format::PublicSeal>) -> Vec<format::PublicSeal> {
    for seal in own {
        if !found.iter().any(|there| there.writer == seal.writer && there.signature == seal.signature) {
            found.push(seal);
        }
    }
    found
}

/// "Seal now": the agreement's seal goes on the public record in this
/// round, with whatever else is waiting, where it would have waited for
/// the day's batch.
pub(crate) async fn seal_now(state: &Arc<AppState>, about: &str) -> Result<(), String> {
    // Queued first, if this is the round that finds it in force.
    round(state).await?;
    let Some((mut pending, _)) = records::<Pending>(state, PENDING_TYPE).await?.into_iter().find(|(p, _)| p.about == about) else { return Ok(()) };
    if !pending.at_once {
        pending.at_once = true;
        store(state, PENDING_TYPE, format!("seal-pending:{}", pending.sealed), &pending).await?;
    }
    round(state).await.map(|_| ())
}

/// Seals one thing in this round, with whatever else is waiting, and gives
/// it back with its proof: for something whose time is wanted from the
/// network's nodes, which hold the seal's record. `None` while this device
/// cannot write a seal yet; asked again, it seals nothing twice.
pub(crate) async fn seal_at_once(state: &Arc<AppState>, kind: &str, about: &str, sealed: &[u8; 32]) -> Result<Option<SealedThing>, String> {
    let sealed = hex::encode(sealed);
    let done = |things: Vec<(SealedThing, String)>| things.into_iter().map(|(thing, _)| thing).find(|thing| thing.sealed == sealed);
    if let Some(thing) = done(records::<SealedThing>(state, SEAL_TYPE).await?) {
        return Ok(Some(thing));
    }
    if !records::<Pending>(state, PENDING_TYPE).await?.iter().any(|(p, _)| p.sealed == sealed && p.at_once) {
        let p = Pending { sealed: sealed.clone(), kind: kind.into(), about: about.into(), asked_at: agreements::now_ms(), at_once: true };
        store(state, PENDING_TYPE, format!("seal-pending:{sealed}"), &p).await?;
    }
    round(state).await?;
    Ok(done(records::<SealedThing>(state, SEAL_TYPE).await?))
}

/// One round: queue what has come into force, and write the day's seal when
/// it is due. True when something changed.
pub(crate) async fn round(state: &Arc<AppState>) -> Result<bool, String> {
    // One round at a time: two at once would each write a public record.
    static ROUND: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ROUND.lock().await;
    let Some(me) = agreements::me(state) else { return Ok(false) };
    let now = agreements::now_ms();
    let mut pending = records::<Pending>(state, PENDING_TYPE).await?;
    let done = records::<SealedThing>(state, SEAL_TYPE).await?;
    let mut changed = false;
    for (kept, _, _) in agreements::all(state).await? {
        let Some(sealed) = to_seal(&kept, &me, now).map(hex::encode) else { continue };
        if pending.iter().any(|(p, _)| p.sealed == sealed) || done.iter().any(|(thing, _)| thing.sealed == sealed) {
            continue;
        }
        let p = Pending { sealed: sealed.clone(), kind: "agreement".into(), about: kept.key.clone(), asked_at: now, at_once: false };
        store(state, PENDING_TYPE, format!("seal-pending:{sealed}"), &p).await?;
        pending.push((p, String::new()));
        changed = true;
    }
    // What an app left waiting is not sealed once the app is gone from this
    // Vault, or may no longer seal: it is let go.
    let apps: Vec<String> = state.linked_third_party_apps.lock().unwrap().iter().filter(|app| app.seals_allowed).filter_map(|app| app.client_id.clone()).collect();
    let mut kept = Vec::new();
    for (p, action_hash) in pending {
        if still_wanted(&p, &apps) {
            kept.push((p, action_hash));
        } else if !action_hash.is_empty() {
            crate::sealed::sealed_delete_inner(state, &action_hash).await?;
            changed = true;
        }
    }
    let pending = kept;
    // Something sealed whose waiting record outlived a round cut short is not sealed again.
    let waiting: Vec<Pending> = pending.iter().map(|(p, _)| p.clone()).filter(|p| !done.iter().any(|(thing, _)| thing.sealed == p.sealed)).collect();
    if !batch_due(&waiting, now) {
        return Ok(changed);
    }
    let seed: [u8; 32] = state.vault_config.lock().unwrap().as_ref().and_then(|c| c.device_seed.clone()).and_then(|seed| seed.try_into().ok()).ok_or("locked")?;
    let Some((root, proofs)) = build_batch(&waiting, &seal_key(&seed)) else { return Ok(changed) };
    let (record, sealed_at) = match publish(state, &root, now).await {
        Ok(written) => written,
        Err(why) if why == NOT_YET => return Ok(changed),
        Err(why) if why == NO_CERTIFICATE => {
            log::info!("[seals] {}", why);
            return Ok(changed);
        }
        Err(why) => return Err(why),
    };
    for (p, proof) in proofs {
        let thing = SealedThing { sealed: p.sealed.clone(), kind: p.kind.clone(), about: p.about.clone(), root: hex::encode(root), sealed_at, proof: proof.to_value(), record: record.clone() };
        store(state, SEAL_TYPE, format!("seal:{}", p.sealed), &thing).await?;
    }
    // The waiting records go last: a round cut short leaves both, and the
    // next one finds the thing already sealed.
    for (p, action_hash) in records::<Pending>(state, PENDING_TYPE).await? {
        if waiting.iter().any(|w| w.sealed == p.sealed) || done.iter().any(|(thing, _)| thing.sealed == p.sealed) {
            crate::sealed::sealed_delete_inner(state, &action_hash).await?;
        }
    }
    Ok(true)
}

// ── Seals a connected app asks for ──────────────────────────────────────

/// An app has this many things sealed or waiting in any one day at most.
pub(crate) const APP_A_DAY_MAX: usize = 200;
/// An app's "now" writes a public record this often at most; asked again
/// sooner, the thing waits for the next record.
const APP_AT_ONCE_EVERY_MS: u64 = 10 * 60 * 1000;
/// And this many times in any one day at most: each public record shows
/// when the person's Vault was open.
const APP_AT_ONCE_A_DAY: usize = 4;

/// What is sealed when a connected app asks: the app's own 32 bytes bound
/// to the app that asked, so no app has the person seal something that
/// reads as another app's, or as an agreement's signature.
pub(crate) fn sealed_for_app(client_id: &str, hash: &[u8; 32]) -> [u8; 32] {
    use sha2::Digest;
    let mut h = Sha256::new();
    h.update(b"flowsta-app-seal:v1:");
    h.update(client_id.as_bytes());
    h.update([0u8]);
    h.update(hash);
    h.finalize().into()
}

fn app_about(client_id: &str, hash: &[u8; 32]) -> String {
    format!("{client_id}:{}", hex::encode(hash))
}

fn of_app(kind: &str, about: &str, client_id: &str) -> bool {
    kind == "app" && about.rsplit_once(':').is_some_and(|(app, _)| app == client_id)
}

/// Whether something waiting is still to be sealed: always, unless an app
/// asked for it and that app is no longer one that may seal here.
fn still_wanted(waiting: &Pending, apps: &[String]) -> bool {
    waiting.kind != "app" || apps.iter().any(|app| of_app(&waiting.kind, &waiting.about, app))
}

/// What happens when an app asks for a seal.
#[derive(Debug, PartialEq)]
pub(crate) enum AppStep {
    /// Sealed already: here it is.
    Sealed(SealedThing),
    /// Waiting already, as it stands.
    Waiting(Pending),
    /// To be written down as waiting (new, or now wanted at once).
    Queue(Pending),
    /// The app has had too many things sealed today.
    Full,
}

/// Decides one ask from what this identity holds. Asking again for the
/// same thing changes nothing; "now" is honored when the app's last
/// record is old enough.
pub(crate) fn app_step(pending: &[Pending], done: &[SealedThing], client_id: &str, hash: &[u8; 32], now: u64, at_once: bool) -> AppStep {
    let sealed = hex::encode(sealed_for_app(client_id, hash));
    if let Some(thing) = done.iter().find(|thing| thing.sealed == sealed) {
        return AppStep::Sealed(thing.clone());
    }
    let mine_since = |ms: u64| done.iter().filter(move |thing| of_app(&thing.kind, &thing.about, client_id) && now.saturating_sub(thing.sealed_at) < ms);
    let lately = mine_since(APP_AT_ONCE_EVERY_MS).next().is_some();
    let mut records_today: Vec<&str> = mine_since(BATCH_AFTER_MS).map(|thing| thing.record.as_str()).collect();
    records_today.sort_unstable();
    records_today.dedup();
    let at_once = at_once && !lately && records_today.len() < APP_AT_ONCE_A_DAY;
    if let Some(waiting) = pending.iter().find(|p| p.sealed == sealed) {
        if at_once && !waiting.at_once {
            return AppStep::Queue(Pending { at_once: true, ..waiting.clone() });
        }
        return AppStep::Waiting(waiting.clone());
    }
    if pending.iter().filter(|p| of_app(&p.kind, &p.about, client_id)).count() + mine_since(BATCH_AFTER_MS).count() >= APP_A_DAY_MAX {
        return AppStep::Full;
    }
    AppStep::Queue(Pending { sealed, kind: "app".into(), about: app_about(client_id, hash), asked_at: now, at_once })
}

/// Where an app's seal stands, as the app is told.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct AppSeal {
    /// "waiting" (for the next public record) or "sealed".
    pub state: &'static str,
    /// The 32 bytes the app asked about, in hex.
    pub hash: String,
    /// When it was asked for, or the time the public record states (unix ms).
    pub at: u64,
    /// Once sealed: everything another person's Vault needs to check it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seal: Option<Value>,
}

/// The seal as it is handed around: any Vault checks it with `check_app_seal`.
pub(crate) fn app_seal_file(client_id: &str, hash: &[u8; 32], signer: &str, thing: &SealedThing) -> Value {
    serde_json::json!({ "v": 1, "app": client_id, "hash": hex::encode(hash), "signer": signer, "root": thing.root, "sealed_at": thing.sealed_at, "record": thing.record, "proof": thing.proof })
}

/// A connected app asks that 32 bytes be sealed. `None` when the app has
/// too many things waiting.
pub(crate) async fn ask_for_app(state: &Arc<AppState>, client_id: &str, hash: &[u8; 32], at_once: bool) -> Result<Option<AppSeal>, String> {
    // One ask at a time: what is decided here is written before the next reads.
    static ASK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ASK.lock().await;
    let me = agreements::me(state).ok_or("locked")?;
    let now = agreements::now_ms();
    let things = |rows: Vec<(SealedThing, String)>| rows.into_iter().map(|(thing, _)| thing).collect::<Vec<_>>();
    let pending: Vec<Pending> = records::<Pending>(state, PENDING_TYPE).await?.into_iter().map(|(p, _)| p).collect();
    let done = things(records::<SealedThing>(state, SEAL_TYPE).await?);
    let sealed_out = |thing: &SealedThing| AppSeal { state: "sealed", hash: hex::encode(hash), at: thing.sealed_at, seal: Some(app_seal_file(client_id, hash, &me, thing)) };
    let waiting_out = |p: &Pending| AppSeal { state: "waiting", hash: hex::encode(hash), at: p.asked_at, seal: None };
    match app_step(&pending, &done, client_id, hash, now, at_once) {
        AppStep::Full => Ok(None),
        AppStep::Sealed(thing) => Ok(Some(sealed_out(&thing))),
        AppStep::Waiting(p) => Ok(Some(waiting_out(&p))),
        AppStep::Queue(p) => {
            store(state, PENDING_TYPE, format!("seal-pending:{}", p.sealed), &p).await?;
            if p.at_once {
                // A record that cannot be written now leaves the thing waiting.
                if let Err(why) = round(state).await {
                    log::info!("[seals] an app's seal waits: {}", why);
                }
                if let Some(thing) = things(records::<SealedThing>(state, SEAL_TYPE).await?).into_iter().find(|thing| thing.sealed == p.sealed) {
                    return Ok(Some(sealed_out(&thing)));
                }
            }
            Ok(Some(waiting_out(&p)))
        }
    }
}

/// What a seal an app was handed claims: the app, its 32 bytes, and the
/// root its proof leads to. Refused when the proof does not lead to the
/// root the seal names.
pub(crate) fn app_seal_claim(seal: &Value) -> Result<(String, [u8; 32], [u8; 32], String), String> {
    let text = |key: &str| seal.get(key).and_then(Value::as_str).filter(|v| v.len() <= 256).ok_or(format!("the seal has no {key}"));
    let bytes = |key: &str| -> Result<[u8; 32], String> { hex::decode(text(key)?).ok().and_then(|b| <[u8; 32]>::try_from(b).ok()).ok_or(format!("the seal's {key} is not 32 bytes")) };
    if seal.get("v").and_then(Value::as_u64) != Some(1) {
        return Err("not a seal this Vault reads".into());
    }
    let (app, hash, root) = (text("app")?.to_string(), bytes("hash")?, bytes("root")?);
    let proof = format::SealProof::from_value(seal.get("proof").ok_or("the seal has no proof")?)?;
    if proof.root(&sealed_for_app(&app, &hash)) != root {
        return Err("the proof does not lead to the seal's record".into());
    }
    Ok((app, hash, root, text("signer")?.to_string()))
}

/// One identity that sealed the thing, and when its public record says.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct SealedBy {
    pub did: String,
    pub sealed_at: u64,
}

/// A checked seal: what it is of, and who the public record says sealed it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct AppSealChecked {
    pub app: String,
    pub hash: String,
    /// The identity the seal names, when a public record of theirs bears
    /// it out: empty otherwise. The time is the one the record states,
    /// set by the sealer's own device.
    pub sealed_by: Vec<SealedBy>,
}

/// What a set of public records says of the identity a seal names: each
/// record checked (its signature, and its device's certificate), the
/// earliest that holds. A root is public, so anyone can write a record of
/// it: only the named identity, who made the proof, is answered about.
pub(crate) fn sealers(root: &[u8; 32], signer: &str, on_record: &[format::PublicSeal]) -> Vec<SealedBy> {
    let mut out: Vec<SealedBy> = Vec::new();
    for seal in on_record.iter().filter(|seal| seal.root == *root && format::check_seal(seal, &flowsta_certificates::NoRecords).is_ok()) {
        let did = crate::names::did_of(&seal.identity);
        if agreements::written_one_way(&did) != agreements::written_one_way(signer) {
            continue;
        }
        match out.iter_mut().find(|by| by.did == did) {
            Some(by) => by.sealed_at = by.sealed_at.min(seal.sealed_at),
            None => out.push(SealedBy { did, sealed_at: seal.sealed_at }),
        }
    }
    out.sort_by(|a, b| a.sealed_at.cmp(&b.sealed_at).then(a.did.cmp(&b.did)));
    out
}

/// Checks a seal an app was handed against the public record. A network read.
pub(crate) async fn check_app_seal(state: &Arc<AppState>, seal: &Value) -> Result<Result<AppSealChecked, String>, String> {
    let (app, hash, root, signer) = match app_seal_claim(seal) {
        Ok(claim) => claim,
        Err(why) => return Ok(Err(why)),
    };
    let found = tokio::time::timeout(std::time::Duration::from_secs(20), on_record(state, &root)).await.map_err(|_| "The public record could not be read in time.".to_string())??.0;
    Ok(Ok(AppSealChecked { app, hash: hex::encode(hash), sealed_by: sealers(&root, &signer, &found) }))
}


#[cfg(test)]
mod tests {
    use super::*;

    fn pending(n: u8, asked_at: u64) -> Pending {
        Pending { sealed: hex::encode([n; 32]), kind: "agreement".into(), about: format!("agreement-{n}"), asked_at, at_once: false }
    }

    #[test]
    fn a_device_s_own_seal_is_given_once_beside_what_the_network_holds() {
        let seal = |writer: u8, signature: u8| format::PublicSeal { root: [1; 32], identity: [2; 32], sealed_at: 5, writer: [writer; 32], signature: vec![signature; 64], certificate: None };
        let (theirs, mine) = (seal(3, 3), seal(4, 4));
        // The network has not given this device's seal yet: it is added after the others.
        assert_eq!(together(vec![theirs.clone()], vec![mine.clone()]), vec![theirs.clone(), mine.clone()]);
        // The network gives it too: once, not twice.
        assert_eq!(together(vec![mine.clone(), theirs.clone()], vec![mine.clone()]), vec![mine.clone(), theirs]);
        assert_eq!(together(Vec::new(), vec![mine.clone()]), vec![mine]);
    }

    #[test]
    fn what_an_app_left_waiting_is_let_go_once_the_app_is_gone() {
        let apps = ["flowsta_app_a".to_string()];
        let of = |app: &str| Pending { kind: "app".into(), about: app_about(app, &[1; 32]), ..pending(1, 0) };
        assert!(still_wanted(&pending(1, 0), &[]), "an agreement's seal is nobody's to take away");
        assert!(still_wanted(&of("flowsta_app_a"), &apps));
        assert!(!still_wanted(&of("flowsta_app_b"), &apps));
        assert!(!still_wanted(&of("flowsta_app_a"), &[]));
        // An id that only begins like a linked one is another app.
        assert!(!still_wanted(&of("flowsta_app_a2"), &apps) && !still_wanted(&of("flowsta_app"), &apps));
    }

    #[test]
    fn every_device_of_an_identity_derives_the_same_seal_key() {
        assert_eq!(seal_key(&[7; 32]), seal_key(&[7; 32]));
        assert_ne!(seal_key(&[7; 32]), seal_key(&[8; 32]));
        assert_ne!(seal_key(&[7; 32]), [7; 32]);
        // Pinned: a change here would orphan every proof already kept.
        assert_eq!(hex::encode(seal_key(&[7; 32])), "8db211dda32cf4d0a0794f19211ed64086e804eb7ca4f99a362000455632faf7");
    }

    #[test]
    fn a_certificate_goes_into_a_seal_and_comes_out_whole() {
        let plain = crate::certificate::issue(&[7; 32], &[8; 32], "install-a", 1_790_000_000_000, None);
        let with_phrase = crate::certificate::issue(&[7; 32], &[8; 32], "install-a", 1_790_000_000_000, Some(&[9; 32]));
        let identity = crate::key_derivation::public_key_of_seed(&[7; 32]);
        let device = crate::key_derivation::public_key_of_seed(&[8; 32]);
        for certificate in [plain, with_phrase] {
            let carried = seal_certificate(&certificate);
            assert_eq!(carried.more.is_some(), certificate.enrollment_signature.is_some());
            // As the network holds it: through MessagePack and back.
            let carried: SealCertificate = rmp_serde::from_slice(&rmp_serde::to_vec_named(&carried).unwrap()).unwrap();
            let whole = device_certificate(&identity, &device, &carried).expect("the certificate again");
            assert_eq!(whole, certificate);
            flowsta_certificates::check_certificate(&whole, &flowsta_certificates::NoRecords).expect("it checks out");
            // For another device it is not this certificate.
            let other = device_certificate(&identity, &[5; 32], &carried).unwrap();
            assert!(flowsta_certificates::check_certificate(&other, &flowsta_certificates::NoRecords).is_err());
        }
    }

    #[test]
    fn the_days_seal_is_due_after_a_day_or_at_once_when_asked() {
        assert!(!batch_due(&[], 1_000_000));
        assert!(!batch_due(&[pending(1, 1000)], 1000 + BATCH_AFTER_MS - 1));
        assert!(batch_due(&[pending(1, 1000)], 1000 + BATCH_AFTER_MS));
        assert!(batch_due(&[pending(1, 500_000), pending(2, 1000)], 1000 + BATCH_AFTER_MS), "the oldest decides");
        let now = Pending { at_once: true, ..pending(3, 5000) };
        assert!(batch_due(&[pending(1, 5000), now], 5001));
    }

    #[test]
    fn each_thing_in_a_days_seal_is_proved_from_the_one_root() {
        let key = seal_key(&[7; 32]);
        let waiting = vec![pending(3, 10), pending(1, 20), pending(2, 30), pending(1, 40)];
        let (root, proofs) = build_batch(&waiting, &key).expect("a batch");
        assert_eq!(proofs.len(), 3, "the same thing asked twice is sealed once");
        for (p, proof) in &proofs {
            let sealed: [u8; 32] = hex::decode(&p.sealed).unwrap().try_into().unwrap();
            assert_eq!(proof.root(&sealed), root);
            assert_eq!(proof.secret, format::seal_secret(&key, &sealed));
            assert_ne!(proof.root(&[9; 32]), root, "a proof is for its own thing");
            let read = format::SealProof::from_value(&proof.to_value()).unwrap();
            assert_eq!(read.root(&sealed), root, "the proof as it is kept");
        }
        // The order things were asked in does not change the record.
        let again = vec![pending(2, 1), pending(1, 2), pending(3, 3)];
        assert_eq!(build_batch(&again, &key).unwrap().0, root);
        // One thing sealed by itself is a tree of one.
        let (alone, one) = build_batch(&[pending(5, 1)], &key).unwrap();
        assert!(one[0].1.steps.is_empty());
        assert_eq!(one[0].1.root(&[5; 32]), alone);
        assert!(build_batch(&[], &key).is_none());
        assert!(build_batch(&[Pending { sealed: "not hex".into(), ..pending(1, 1) }], &key).is_none());
    }

    fn thing(client: &str, hash: [u8; 32], sealed_at: u64) -> SealedThing {
        SealedThing { sealed: hex::encode(sealed_for_app(client, &hash)), kind: "app".into(), about: app_about(client, &hash), root: hex::encode([1; 32]), sealed_at, proof: Value::Null, record: "r".into() }
    }

    #[test]
    fn an_app_seals_its_own_things_and_nothing_that_reads_as_anothers() {
        assert_ne!(sealed_for_app("flowsta_app_a", &[5; 32]), sealed_for_app("flowsta_app_b", &[5; 32]));
        assert_ne!(sealed_for_app("flowsta_app_a", &[5; 32]), [5; 32], "never the app's bytes as they came");
        // Pinned: a change here would orphan every seal an app was given.
        assert_eq!(sealed_for_app("flowsta_app_a", &[5; 32]), {
            use sha2::Digest;
            let mut h = Sha256::new();
            h.update(b"flowsta-app-seal:v1:flowsta_app_a\0");
            h.update([5u8; 32]);
            <[u8; 32]>::from(h.finalize())
        });
        assert!(of_app("app", "flowsta_app_a:00", "flowsta_app_a"));
        assert!(!of_app("app", "flowsta_app_ab:00", "flowsta_app_a"), "a longer id is another app");
        assert!(!of_app("app", "flowsta_app_a:b:00", "flowsta_app_a"), "so is one that goes on after a colon");
        assert!(!of_app("agreement", "flowsta_app_a:00", "flowsta_app_a"));
    }

    #[test]
    fn an_app_asking_for_a_seal_queues_it_once_and_now_is_held_to_a_pace() {
        let (app, now) = ("flowsta_app_a", 1_000_000_000);
        // New: queued, for the day's record or at once as asked.
        let AppStep::Queue(first) = app_step(&[], &[], app, &[5; 32], now, false) else { panic!("queued") };
        assert_eq!((first.kind.as_str(), first.at_once, first.asked_at), ("app", false, now));
        assert_eq!(first.about, format!("{app}:{}", hex::encode([5; 32])));
        // Asked again: nothing changes; asked again with "now": it is raised.
        assert_eq!(app_step(&[first.clone()], &[], app, &[5; 32], now + 5, false), AppStep::Waiting(first.clone()));
        let AppStep::Queue(raised) = app_step(&[first.clone()], &[], app, &[5; 32], now + 5, true) else { panic!("raised") };
        assert!(raised.at_once && raised.asked_at == now);
        assert_eq!(app_step(&[raised.clone()], &[], app, &[5; 32], now + 6, true), AppStep::Waiting(raised));
        // Sealed: handed back, whatever else is asked.
        let sealed = thing(app, [5; 32], now + 10);
        assert_eq!(app_step(&[], &[sealed.clone()], app, &[5; 32], now + 20, true), AppStep::Sealed(sealed.clone()));
        // "Now" straight after the app's last record waits; later it does not; another app's pace is its own.
        let AppStep::Queue(soon) = app_step(&[], &[sealed.clone()], app, &[6; 32], now + 20, true) else { panic!("queued") };
        assert!(!soon.at_once);
        let AppStep::Queue(later) = app_step(&[], &[sealed.clone()], app, &[6; 32], now + 10 + APP_AT_ONCE_EVERY_MS, true) else { panic!("queued") };
        assert!(later.at_once);
        let AppStep::Queue(other) = app_step(&[], &[sealed], "flowsta_app_b", &[6; 32], now + 20, true) else { panic!("queued") };
        assert!(other.at_once);
        // "Now" a few times a day at most: after that the day's record carries it.
        let day: Vec<SealedThing> = (0..APP_AT_ONCE_A_DAY as u64).map(|n| SealedThing { record: format!("r{n}"), ..thing(app, [20 + n as u8; 32], now - 3_600_000 * (n + 1)) }).collect();
        let AppStep::Queue(capped) = app_step(&[], &day, app, &[6; 32], now, true) else { panic!("queued") };
        assert!(!capped.at_once);
        let AppStep::Queue(next_day) = app_step(&[], &day, app, &[6; 32], now + BATCH_AFTER_MS, true) else { panic!("queued") };
        assert!(next_day.at_once);
        // An app with too much sealed or waiting in a day is told so; others are not held up by it.
        let half: Vec<SealedThing> = (0..APP_A_DAY_MAX as u64 / 2).map(|n| SealedThing { sealed: format!("s{n}"), ..thing(app, [9; 32], now - 1000) }).collect();
        let rest: Vec<Pending> = (0..APP_A_DAY_MAX / 2).map(|n| Pending { sealed: format!("{n:064x}"), kind: "app".into(), about: format!("{app}:{n:064x}"), asked_at: now, at_once: false }).collect();
        assert_eq!(app_step(&rest, &half, app, &[5; 32], now, false), AppStep::Full);
        assert!(matches!(app_step(&rest, &half, app, &[5; 32], now + BATCH_AFTER_MS, false), AppStep::Queue(_)), "yesterday's do not count");
        let many: Vec<Pending> = (0..APP_A_DAY_MAX).map(|n| Pending { sealed: format!("{n:064x}"), kind: "app".into(), about: format!("{app}:{n:064x}"), asked_at: now, at_once: false }).collect();
        assert_eq!(app_step(&many, &[], app, &[5; 32], now, false), AppStep::Full);
        assert!(matches!(app_step(&many, &[], "flowsta_app_b", &[5; 32], now, false), AppStep::Queue(_)));
    }

    #[test]
    fn a_seal_an_app_hands_over_is_checked_against_the_public_record() {
        let (app, hash, key) = ("flowsta_app_a", [5u8; 32], seal_key(&[7; 32]));
        let AppStep::Queue(mine) = app_step(&[], &[], app, &hash, 1000, true) else { panic!("queued") };
        let (root, proofs) = build_batch(&[pending(1, 10), mine.clone(), pending(2, 30)], &key).unwrap();
        let proof = proofs.iter().find(|(p, _)| p.sealed == mine.sealed).unwrap().1.clone();
        let kept = SealedThing { sealed: mine.sealed.clone(), kind: mine.kind.clone(), about: mine.about.clone(), root: hex::encode(root), sealed_at: 2000, proof: proof.to_value(), record: "aa".into() };
        let file = app_seal_file(app, &hash, "did:flowsta:me", &kept);
        assert_eq!(app_seal_claim(&file).unwrap(), (app.to_string(), hash, root, "did:flowsta:me".to_string()));
        // Through JSON, as an app carries it.
        let carried: Value = serde_json::from_str(&file.to_string()).unwrap();
        assert_eq!(app_seal_claim(&carried).unwrap().2, root);
        // Said to be another app's, or of other bytes, or on another record: refused.
        for (key, value) in [("app", serde_json::json!("flowsta_app_b")), ("hash", serde_json::json!(hex::encode([6u8; 32]))), ("root", serde_json::json!(hex::encode([9u8; 32]))), ("v", serde_json::json!(2))] {
            let mut forged = file.clone();
            forged[key] = value;
            assert!(app_seal_claim(&forged).is_err(), "{key}");
        }
        assert!(app_seal_claim(&serde_json::json!({})).is_err());

        // The public record: signed by the identity itself, it counts; a
        // record another key signed in its name does not; another root is not this.
        let identity_key = ed25519_dalek::SigningKey::from_bytes(&[7; 32]);
        let identity = identity_key.verifying_key().to_bytes();
        let signed = |root: [u8; 32], at: u64, by: &ed25519_dalek::SigningKey| format::PublicSeal { root, identity, sealed_at: at, writer: identity, signature: ed25519_dalek::Signer::sign(by, format::seal_statement(&root, &identity, at).as_bytes()).to_bytes().to_vec(), certificate: None };
        let forger = ed25519_dalek::SigningKey::from_bytes(&[8; 32]);
        let me = crate::names::did_of(&identity);
        // Someone else's true record of the same root (a root is public) says nothing of who made the proof.
        let other = forger.verifying_key().to_bytes();
        let copied = format::PublicSeal { root, identity: other, sealed_at: 10, writer: other, signature: ed25519_dalek::Signer::sign(&forger, format::seal_statement(&root, &other, 10).as_bytes()).to_bytes().to_vec(), certificate: None };
        let found = sealers(&root, &me, &[signed(root, 3000, &identity_key), signed(root, 2500, &identity_key), signed(root, 100, &forger), signed([4; 32], 50, &identity_key), copied.clone()]);
        assert_eq!(found, vec![SealedBy { did: me.clone(), sealed_at: 2500 }]);
        assert!(sealers(&root, &me, &[copied]).is_empty());
        assert!(sealers(&root, &me, &[]).is_empty());
    }
}
