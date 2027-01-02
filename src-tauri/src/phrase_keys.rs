//! The public key from a person's recovery phrase: this identity's own, and
//! the ones of the people it starts a team with.
//!
//! Every device of a person holds their identity's key, also one that was
//! stolen. None of them holds this one's secret half, so a team knows each
//! person by it (`flowsta_teams::PersonKeys`): what a device signs counts in
//! a team only with a certificate that leads to it.
//!
//! This identity's own is kept beside its files from the moment the phrase
//! is typed. A device that was added with a code was never given it, so it
//! looks for it on the identity network and at Flowsta's service, and takes
//! what it finds only if its own certificate leads there. Of another person
//! it is a hint and nothing more: their own Vault compares it with its own
//! before it signs.
//!
//! Nothing here is secret.

use crate::commands::AppState;
use flowsta_certificates::{check_certificate, device_hash, DeviceCertificate, Lookup, Records};
use flowsta_teams as teams;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// What a person reads where this device cannot sign for a team yet.
pub(crate) const TYPE_IT_ONCE: &str = "Type your recovery phrase once, in Settings under Devices. A team counts only devices your phrase vouches for.";

/// Keeps the key of the phrase that was just typed.
pub(crate) fn keep_own(root: &Path, key: &[u8; 32]) {
    if let Err(e) = crate::vault::write_atomic(&root.join(crate::paths::PHRASE_KEY), hex::encode(key).as_bytes()) {
        log::warn!("[phrase key] not kept: {}", e);
    }
}

/// An identity known by one phrase key, and by nothing else.
struct KnownBy<'a>(&'a [u8; 32]);

impl Records for KnownBy<'_> {
    fn enrollment_key(&self, _: &[u8; 32], _: u64) -> Lookup<Option<[u8; 32]>> {
        Lookup::Known(Some(*self.0))
    }
    fn removed_at(&self, identity: &[u8; 32], hash: &[u8; 32]) -> Lookup<Option<u64>> {
        // The identity's own key vouches for no device: every device holds it.
        Lookup::Known((*hash == device_hash(identity)).then_some(0))
    }
}

/// Whether a device's certificate leads to this phrase key, by itself or
/// through the device that approved it.
pub(crate) fn leads_to(certificate: &DeviceCertificate, key: &[u8; 32]) -> bool {
    *key != certificate.identity && certificate.device_key != certificate.identity && check_certificate(certificate, &KnownBy(key)).is_ok()
}

/// Whether a recovery phrase stands behind this device at all: typed on it,
/// or on the device that approved it. Which phrase is another question.
pub(crate) fn vouched(certificate: &DeviceCertificate) -> bool {
    certificate.enrollment_signature.is_some() || certificate.approval.as_ref().is_some_and(|approval| vouched(&approval.certificate))
}

fn key_in(text: &str) -> Option<[u8; 32]> {
    hex::decode(text.trim()).ok()?.try_into().ok()
}

/// This identity's own key as it is kept here, where this device's
/// certificate leads to it.
pub(crate) fn own(state: &AppState) -> Option<[u8; 32]> {
    let key = key_in(&std::fs::read_to_string(state.identity_root().join(crate::paths::PHRASE_KEY)).ok()?)?;
    leads_to(&crate::certificate::held(state)?, &key).then_some(key)
}

/// This identity's own key, looked for where it is not kept here yet.
async fn own_or_found(state: &Arc<AppState>, me: &str) -> Option<[u8; 32]> {
    if let Some(key) = own(state) {
        return Some(key);
    }
    let certificate = crate::certificate::held(state)?;
    // The one that waits for this device's first public record is at hand.
    let mut offered: Vec<[u8; 32]> = crate::device_registry::pending_enrollment_key(state).into_iter().collect();
    if !offered.iter().any(|key| leads_to(&certificate, key)) {
        offered.extend(crate::identity_07::enrollment_keys_of(state, &certificate.identity).await);
    }
    if !offered.iter().any(|key| leads_to(&certificate, key)) {
        offered.extend(crate::delivery::phrase_key_of(me).await);
    }
    let key = offered.into_iter().find(|key| leads_to(&certificate, key))?;
    keep_own(&state.identity_root(), &key);
    Some(key)
}

/// What this identity names of itself when it starts a team or joins one.
pub(crate) async fn mine(state: &Arc<AppState>, me: &str) -> Result<teams::PersonKeys, String> {
    let phrase_key = own_or_found(state, me).await.ok_or(TYPE_IT_ONCE)?;
    Ok(teams::PersonKeys { phrase_key, mail_key: None, devices_off: None })
}

/// Keys of other people this Vault has come across since it was started.
static OTHERS: Mutex<Option<HashMap<String, [u8; 32]>>> = Mutex::new(None);

pub(crate) fn remember(did: &str, key: [u8; 32]) {
    OTHERS.lock().unwrap().get_or_insert_with(HashMap::new).insert(did.to_string(), key);
}

/// Another person's key: as this Vault has met it, as Flowsta's card of them
/// says, or as their own statement on the identity network does.
pub(crate) async fn of(state: &Arc<AppState>, did: &str) -> Option<[u8; 32]> {
    if let Some(key) = OTHERS.lock().unwrap().as_ref().and_then(|have| have.get(did).copied()) {
        return Some(key);
    }
    let identity = flowsta_agreements::did_key(did)?;
    let key = match crate::delivery::phrase_key_of(did).await {
        Some(key) => key,
        None => crate::identity_07::enrollment_keys_of(state, &identity).await.into_iter().next_back()?,
    };
    if key == identity {
        return None;
    }
    remember(did, key);
    Some(key)
}

/// Whether an agreement is the one a team starts with: it holds a team's
/// rules, and is no later version of another.
pub(crate) fn starts_a_team(document: &Value) -> bool {
    document.get("replaces").is_none_or(Value::is_null) && teams::rules(document).is_ok()
}

/// A team's founding agreement with the keys of everyone who starts it
/// named in it, before anybody signs: a team is made of people known by
/// them. Each person's own Vault compares theirs before it signs. Any other
/// agreement comes back as it is.
pub(crate) async fn with_founders(state: &Arc<AppState>, me: &str, mut document: Value) -> Result<Value, String> {
    if !starts_a_team(&document) {
        return Ok(document);
    }
    let (_, founders) = teams::rules(&document).map_err(|_| "The team's agreement does not read.")?;
    if !founders.iter().any(|(did, _)| did == me) {
        return Err("Whoever makes a team's agreement is one of the people who start the team.".into());
    }
    teams::without_keys(&mut document);
    for (did, _) in &founders {
        let keys = if did == me { mine(state, me).await? } else { teams::PersonKeys { phrase_key: found_of(state, did).await?, mail_key: None, devices_off: None } };
        teams::name_keys(&mut document, did, &keys);
    }
    with_those_named(state, document, &|did| founders.iter().any(|(founder, _)| founder == did)).await
}

async fn found_of(state: &Arc<AppState>, did: &str) -> Result<[u8; 32], String> {
    if let Some(key) = of(state, did).await {
        return Ok(key);
    }
    let person = crate::delivery::find_person_inner(did.to_string(), state).await.ok().flatten();
    let name = person.and_then(|person| person.username.map(|name| format!("@{name}")).or(person.display_name)).unwrap_or_else(|| "one of the people named".into());
    Err(format!("The key from the recovery phrase of {name} could not be found, and a team knows each person by it. Check that you are online. If you are, ask them to type their recovery phrase once in their own Vault, in Settings under Devices."))
}

/// An agreement with the phrase key written beside each person it names to
/// take over or to settle a tie whom the team does not know yet.
pub(crate) async fn with_those_named(state: &Arc<AppState>, mut document: Value, known: &(dyn Fn(&str) -> bool + Sync)) -> Result<Value, String> {
    let mut unknown = Vec::new();
    named_to_act(&mut document, &mut |who, choice| {
        if !known(who) && !choice.contains_key("phrase_key") && !unknown.contains(&who.to_string()) {
            unknown.push(who.to_string());
        }
    });
    for who in unknown {
        let key = hex::encode(found_of(state, &who).await?);
        named_to_act(&mut document, &mut |named, choice| {
            if named == who && !choice.contains_key("phrase_key") {
                choice.insert("phrase_key".into(), Value::from(key.as_str()));
            }
        });
    }
    Ok(document)
}

/// Every place where an agreement names somebody to act for the team, now
/// or in a stage that is still to come.
fn named_to_act(value: &mut Value, each: &mut dyn FnMut(&str, &mut serde_json::Map<String, Value>)) {
    match value {
        Value::Array(all) => all.iter_mut().for_each(|one| named_to_act(one, each)),
        Value::Object(map) => {
            for (key, inner) in map.iter_mut() {
                let who = match key.as_str() {
                    "if_someone_cannot_act" => inner.get("named"),
                    "tie_breaker" => inner.get("who"),
                    _ => None,
                }
                .and_then(Value::as_str)
                .map(str::to_string);
                match (who, inner.as_object_mut()) {
                    (Some(who), Some(choice)) => each(&who, choice),
                    _ => named_to_act(inner, each),
                }
            }
        }
        _ => {}
    }
}

/// Why this identity does not sign the agreement a team starts with: it is
/// one of the people who start it, and the key named for it is not its own.
/// Whoever wrote it down would be taken for them in that team.
pub(crate) async fn not_mine(state: &Arc<AppState>, me: &str, document: &Value) -> Result<Option<String>, String> {
    if !starts_a_team(document) || !teams::rules(document).is_ok_and(|(_, founders)| founders.iter().any(|(did, _)| did == me)) {
        return Ok(None);
    }
    let own = mine(state, me).await?;
    Ok(names_as(document, me, &own).then_some(()).map_or(Some(NOT_MINE.to_string()), |()| None))
}

const NOT_MINE: &str = "This agreement does not name the key from your recovery phrase, so the team would not know your devices as yours. Ask whoever made it to make it again.";

/// Whether the agreement names these keys for someone, and no others.
fn names_as(document: &Value, did: &str, keys: &teams::PersonKeys) -> bool {
    teams::keys_named(document).is_ok_and(|named| named.iter().any(|(have, theirs)| have == did && theirs == keys))
}

/// Whether someone names another phrase key with their signature than the
/// one on Flowsta's card of them. Where it has none, or cannot be reached,
/// they are taken at their word: a team holds them to what they name from
/// then on. What the identity network lists is not asked: any device of
/// theirs could have written that, and would keep them out.
pub(crate) async fn names_another(signature: &teams::Signature) -> bool {
    let Some(named) = &signature.keys else { return false };
    crate::delivery::phrase_key_of(&signature.signer).await.is_some_and(|known| known != named.phrase_key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flowsta_certificates::{public_key, Capability};

    const ALL: [Capability; 4] = [Capability::Approve, Capability::Login, Capability::Read, Capability::Sign];

    fn certificate(identity: u8, device: u8) -> DeviceCertificate {
        DeviceCertificate::issue(&[identity; 32], public_key(&[device; 32]), "0123456789abcdef0123456789abcdef", &ALL, 1_800_000_000_000)
    }

    #[test]
    fn a_device_takes_only_the_phrase_key_its_own_certificate_leads_to() {
        let phrase = public_key(&[9; 32]);
        let typed = certificate(1, 2).with_enrollment(&[9; 32]);
        assert!(leads_to(&typed, &phrase));
        assert!(!leads_to(&typed, &public_key(&[8; 32])), "another key, whoever offered it");
        // Added with a code: through the device that approved it.
        assert!(leads_to(&certificate(1, 3).with_approval(&[2; 32], typed.clone()), &phrase));
        assert!(vouched(&typed) && vouched(&certificate(1, 3).with_approval(&[2; 32], typed.clone())));
        assert!(!vouched(&certificate(1, 2)) && !vouched(&certificate(1, 3).with_approval(&[2; 32], certificate(1, 2))));
        // Signed by the identity alone, which a stolen device could do too.
        assert!(!leads_to(&certificate(1, 2), &phrase));
        assert!(!leads_to(&certificate(1, 3).with_approval(&[2; 32], certificate(1, 2)), &phrase));
        // The identity's own key is nobody's phrase key, and no device of its own.
        assert!(!leads_to(&certificate(1, 2).with_enrollment(&[1; 32]), &public_key(&[1; 32])));
        assert!(!leads_to(&certificate(1, 1).with_enrollment(&[9; 32]), &phrase));
    }

    #[test]
    fn a_person_is_asked_to_sign_only_what_names_their_own_key() {
        let (dana, sam) = (flowsta_agreements::did_of(&public_key(&[1; 32])), flowsta_agreements::did_of(&public_key(&[2; 32])));
        let keys = |seed: u8| teams::PersonKeys { phrase_key: public_key(&[seed; 32]), mail_key: None, devices_off: None };
        let mut document = teams::group_agreement("The club", &[dana.clone(), sam.clone()], "2027-01-10T09:00:00Z", "2027-02-10T09:00:00Z", &[]);
        assert!(starts_a_team(&document) && !names_as(&document, &dana, &keys(8)));
        teams::name_keys(&mut document, &dana, &keys(8));
        teams::name_keys(&mut document, &sam, &keys(9));
        assert!(names_as(&document, &dana, &keys(8)) && names_as(&document, &sam, &keys(9)));
        assert!(!names_as(&document, &dana, &keys(9)), "somebody else's");
        let more = teams::PersonKeys { mail_key: Some([3; 32]), ..keys(8) };
        assert!(!names_as(&document, &dana, &more) && { teams::name_keys(&mut document, &dana, &more); !names_as(&document, &dana, &keys(8)) }, "a key they did not ask for");
        document["replaces"] = serde_json::json!("ab".repeat(32));
        assert!(!starts_a_team(&document), "a later version");
    }

    #[test]
    fn whoever_an_agreement_names_to_act_is_found_in_every_stage() {
        let mut document = serde_json::json!({ "blocks": [
            { "block": "parties", "roles": { "tie_breaker": ["did:flowsta:x"] } },
            { "block": "who_may", "custom": {
                "if_someone_cannot_act": { "named": "a", "after_days": 7 },
                "later": [{ "then": { "who_may": { "tie_breaker": { "who": "b", "after_days": 3 }, "if_someone_cannot_act": { "the_others": "remove_count", "after_days": 7 } } } }],
            } },
        ] });
        let mut seen = Vec::new();
        named_to_act(&mut document, &mut |who, choice| {
            seen.push(who.to_string());
            choice.insert("phrase_key".into(), "k".into());
        });
        seen.sort();
        assert_eq!(seen, ["a", "b"]);
        assert_eq!(document["blocks"][1]["custom"]["if_someone_cannot_act"]["phrase_key"], "k");
        assert_eq!(document["blocks"][1]["custom"]["later"][0]["then"]["who_may"]["tie_breaker"]["phrase_key"], "k");
    }

    #[test]
    fn what_is_kept_reads_back_and_nothing_else_does() {
        let root = tempfile::tempdir().expect("a folder");
        keep_own(root.path(), &[7; 32]);
        let read = std::fs::read_to_string(root.path().join(crate::paths::PHRASE_KEY)).unwrap();
        assert_eq!(key_in(&read), Some([7; 32]));
        assert!(key_in("").is_none() && key_in("zz").is_none() && key_in(&hex::encode([7; 31])).is_none());
    }
}
