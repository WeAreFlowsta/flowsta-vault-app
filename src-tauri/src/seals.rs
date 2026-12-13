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

async fn records<T: serde::de::DeserializeOwned>(state: &Arc<AppState>, entry_type: &str) -> Result<Vec<(T, String)>, String> {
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
    Ok((hex::encode(hash.get_raw_39()), sealed_at))
}

/// The seals the public signing network holds for a root, as the shared
/// checker reads them (`flowsta_agreements::check_proof` takes these). A
/// network read.
pub(crate) async fn on_record(state: &Arc<AppState>, root: &[u8; 32]) -> Result<Vec<format::PublicSeal>, String> {
    let (client, role) = crate::signing_v17::client(state).await?;
    let out = client.call(&role, "signing", "get_seals_for_root", rmp_serde::to_vec_named(&root.to_vec()).map_err(|e| e.to_string())?).await?;
    Ok(crate::hc::records(crate::hc::Line::V07, &out)?.iter().filter_map(public_seal).collect())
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
    let waiting: Vec<Pending> = pending.iter().map(|(p, _)| p.clone()).collect();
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
        if waiting.iter().any(|w| w.sealed == p.sealed) {
            crate::sealed::sealed_delete_inner(state, &action_hash).await?;
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pending(n: u8, asked_at: u64) -> Pending {
        Pending { sealed: hex::encode([n; 32]), kind: "agreement".into(), about: format!("agreement-{n}"), asked_at, at_once: false }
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
}
