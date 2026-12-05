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
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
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

/// What is sealed for a signature on an agreement: the agreement and that
/// one signature, so the seal proves both existed at its date.
pub(crate) fn sealed_of_signature(agreement_hash: &str, signature: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"flowsta-sealed-signature:v1:");
    hasher.update(agreement_hash.as_bytes());
    hasher.update(b":");
    hasher.update(hex::encode(signature).as_bytes());
    hasher.finalize().into()
}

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

async fn store<T: Serialize>(state: &Arc<AppState>, entry_type: &str, id: String, body: &T) -> Result<(), String> {
    let now = agreements::now_ms();
    let body = serde_json::to_value(body).map_err(|e| e.to_string())?;
    crate::sealed::sealed_store_spec(state, StoreSpec { entry_type: entry_type.to_string(), body, refs: Vec::new(), created_at: now, id: Some(id), updated_at: Some(now), deleted: false }, None).await.map(|_| ())
}

/// Why the public record cannot be written yet.
const NOT_YET: &str = "The public signing network this Vault is on does not take seals yet.";

/// Writes the day's record on the public signing network and returns its
/// action hash. Seals arrive with signing v1.7; until this Vault has moved
/// to it, what is to be sealed waits.
async fn publish(_state: &Arc<AppState>, _root: &[u8; 32], _sealed_at: u64) -> Result<String, String> {
    Err(NOT_YET.to_string())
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
    let record = match publish(state, &root, now).await {
        Ok(record) => record,
        Err(why) if why == NOT_YET => return Ok(changed),
        Err(why) => return Err(why),
    };
    for (p, proof) in proofs {
        let thing = SealedThing { sealed: p.sealed.clone(), kind: p.kind.clone(), about: p.about.clone(), root: hex::encode(root), sealed_at: now, proof: proof.to_value(), record: record.clone() };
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
    fn what_is_sealed_names_the_agreement_and_the_one_signature() {
        let a = sealed_of_signature("aa", &[1, 2, 3]);
        assert_eq!(a, sealed_of_signature("aa", &[1, 2, 3]));
        assert_ne!(a, sealed_of_signature("ab", &[1, 2, 3]));
        assert_ne!(a, sealed_of_signature("aa", &[1, 2, 4]));
        assert_eq!(hex::encode(a), hex::encode(Sha256::digest(b"flowsta-sealed-signature:v1:aa:010203")));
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
