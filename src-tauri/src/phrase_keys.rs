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
use flowsta_agreements as format;
use flowsta_certificates::{check_certificate, device_hash, DeviceCertificate, Lookup, Records};
use flowsta_teams as teams;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// What a person reads where this device cannot sign for a team yet.
pub(crate) const TYPE_IT_ONCE: &str = "Type your recovery phrase once, in Settings under Devices. A team counts only devices your phrase vouches for.";

/// The same, where the phrase stands behind this device and its key was not
/// kept here: it was added with a code, and is looked up once.
const NOT_LOOKED_UP: &str = "The key from your recovery phrase could not be looked up just now, and a team knows you by it. Check that you are online, then try again.";

/// The same, on an install that still runs as the identity's own key.
const NO_KEY_OF_ITS_OWN: &str = "This device does not have a key of its own yet, and a team counts only devices that do.";

/// Where the team has somebody else's phrase key down for this identity.
const KNOWN_BY_ANOTHER: &str = "This team knows you by the key from another recovery phrase than yours, so nothing you sign counts in it. Somebody may have joined it in your name. Tell the people who run the team.";

/// Keeps the key of the phrase that was just typed.
pub(crate) fn keep_own(root: &Path, key: &[u8; 32]) {
    if let Err(e) = crate::vault::write_atomic(&root.join(crate::paths::PHRASE_KEY), hex::encode(key).as_bytes()) {
        log::warn!("[phrase key] not kept: {}", e);
    }
}

/// An identity known by one phrase key and the devices of it that are off,
/// and by nothing else.
struct KnownBy<'a>(&'a [u8; 32], &'a [[u8; 32]]);

impl Records for KnownBy<'_> {
    fn enrollment_key(&self, _: &[u8; 32], _: u64) -> Lookup<Option<[u8; 32]>> {
        Lookup::Known(Some(*self.0))
    }
    fn removed_at(&self, identity: &[u8; 32], hash: &[u8; 32]) -> Lookup<Option<u64>> {
        // The identity's own key vouches for no device: every device holds it.
        Lookup::Known((self.1.contains(hash) || *hash == device_hash(identity)).then_some(0))
    }
}

/// Whether a device's certificate leads to this phrase key, by itself or
/// through the device that approved it.
pub(crate) fn leads_to(certificate: &DeviceCertificate, key: &[u8; 32]) -> bool {
    leads_to_without(certificate, key, &[])
}

/// The same, and through none of the devices that are off.
fn leads_to_without(certificate: &DeviceCertificate, key: &[u8; 32], off: &[[u8; 32]]) -> bool {
    *key != certificate.identity && certificate.device_key != certificate.identity && check_certificate(certificate, &KnownBy(key, off)).is_ok()
}

/// Whether a team counts what the device of this certificate signs for the
/// person it knows by these keys.
fn counted_with(certificate: Option<&DeviceCertificate>, keys: &teams::KnownKeys) -> bool {
    certificate.is_some_and(|certificate| leads_to_without(certificate, &keys.phrase_key, &keys.off))
}

/// Whether this team counts what this device signs for `me`. A device that
/// it does not count writes nothing there: another device of theirs would
/// take it for done. Of somebody the team has no keys for, which is never
/// one of its people, nothing is said here.
pub(crate) fn counts_in(state: &AppState, team: &teams::State, me: &str) -> bool {
    team.keys_of(me).is_none_or(|keys| counted_with(crate::certificate::held(state).as_ref(), keys))
}

/// Why this device cannot sign in a team that knows `me` by `known`, or
/// that it is about to start or join.
pub(crate) fn why_not(state: &AppState, known: Option<&teams::KnownKeys>) -> &'static str {
    match (crate::certificate::held(state), own(state)) {
        (Some(certificate), _) if certificate.device_key == certificate.identity => NO_KEY_OF_ITS_OWN,
        (Some(certificate), _) if !vouched(&certificate) => TYPE_IT_ONCE,
        (Some(_), None) => NOT_LOOKED_UP,
        (Some(_), Some(own)) if known.is_some_and(|known| known.phrase_key != own) => KNOWN_BY_ANOTHER,
        _ => TYPE_IT_ONCE,
    }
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
        if let Card::Names(key) = crate::delivery::phrase_key_of(me).await {
            offered.push(key);
        }
    }
    let key = offered.into_iter().find(|key| leads_to(&certificate, key))?;
    keep_own(&state.identity_root(), &key);
    Some(key)
}

/// What this identity names of itself when it starts a team or joins one.
pub(crate) async fn mine(state: &Arc<AppState>, me: &str) -> Result<teams::PersonKeys, String> {
    let phrase_key = own_or_found(state, me).await.ok_or_else(|| why_not(state, None))?;
    Ok(teams::PersonKeys { phrase_key, mail_key: None, devices_off: None })
}

/// What Flowsta's card of a person says of the key from their phrase.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Card {
    Names([u8; 32]),
    /// It was read, or there is none, and no key is named.
    NamesNone,
    /// It could not be read just now. That says nothing of the person.
    NotRead,
}

/// What the cards read since this Vault was started said, and when. Only
/// ever from a card: what the identity network lists is not kept here.
static READ: Mutex<Option<HashMap<String, (Option<[u8; 32]>, std::time::Instant)>>> = Mutex::new(None);

/// How long "names none" is taken from what was read before. A key that is
/// named never changes; one that was not can be any day.
const NONE_FOR: std::time::Duration = std::time::Duration::from_secs(60 * 60);

pub(crate) fn remember(did: &str, key: Option<[u8; 32]>) {
    READ.lock().unwrap().get_or_insert_with(HashMap::new).insert(did.to_string(), (key, std::time::Instant::now()));
}

fn remembered(did: &str) -> Option<Option<[u8; 32]>> {
    READ.lock().unwrap().as_ref().and_then(|have| have.get(did).copied()).filter(|(key, at)| still_said(key, at.elapsed())).map(|(key, _)| key)
}

fn still_said(key: &Option<[u8; 32]>, since: std::time::Duration) -> bool {
    key.is_some() || since < NONE_FOR
}

/// The card as it is now, and kept.
async fn card(did: &str) -> Card {
    let card = crate::delivery::phrase_key_of(did).await;
    match card {
        Card::Names(key) => remember(did, Some(key)),
        Card::NamesNone => remember(did, None),
        Card::NotRead => {}
    }
    card
}

/// The key somebody is known by, from their card and what the identity
/// network lists for them. Any device of theirs can have written what is
/// listed, a stolen one too: it is taken only where the card was read and
/// names none, and where nothing else is listed beside it.
fn known_by(identity: &[u8; 32], card: Card, listed: &[[u8; 32]]) -> Option<[u8; 32]> {
    match card {
        Card::Names(key) => Some(key),
        Card::NamesNone => listed.first().filter(|first| listed.iter().all(|key| key == *first)).copied(),
        Card::NotRead => None,
    }
    .filter(|key| key != identity)
}

/// Another person's key, or `None` where they have named none. An error
/// where it could not be asked.
pub(crate) async fn of(state: &Arc<AppState>, did: &str) -> Result<Option<[u8; 32]>, String> {
    let Some(identity) = format::did_key(did) else { return Ok(None) };
    let card = match (card(did).await, remembered(did)) {
        (Card::NotRead, Some(Some(key))) => Card::Names(key),
        (Card::NotRead, _) => return Err("could not be asked".into()),
        (card, _) => card,
    };
    let listed = if card == Card::NamesNone { crate::identity_07::enrollment_keys_of(state, &identity).await } else { Vec::new() };
    Ok(known_by(&identity, card, &listed))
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
    let asked = of(state, did).await;
    if let Ok(Some(key)) = asked {
        return Ok(key);
    }
    let name = shown(state, did).await;
    Err(match asked {
        Err(_) => format!("The key from the recovery phrase of {name} could not be looked up just now, and a team knows each person by it. Check that you are online, then try again."),
        Ok(_) => format!("No key from the recovery phrase of {name} could be found, and a team knows each person by it. Ask them to type their recovery phrase once in their own Vault, in Settings under Devices."),
    })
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
/// Whoever wrote it down would be taken for them in that team. For any other
/// word of theirs about it (`signing` false) only where it names a key for
/// them, since without one the word counts from any device.
pub(crate) async fn not_mine(state: &Arc<AppState>, me: &str, document: &Value, signing: bool) -> Result<Option<String>, String> {
    if !starts_a_team(document) || !teams::rules(document).is_ok_and(|(_, founders)| founders.iter().any(|(did, _)| did == me)) {
        return Ok(None);
    }
    if !signing && !teams::keys_named(document).is_ok_and(|named| named.iter().any(|(have, _)| have == me)) {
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

/// Whether a key named for somebody is the one on Flowsta's card of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Theirs {
    /// It is, or their card was read and names none: they are then taken at
    /// their word, and a team holds them to it from then on.
    Yes,
    /// Their card names another.
    Another,
    /// The card could not be read just now. Nothing is taken on that.
    NotAsked,
}

fn compared(named: &[u8; 32], card: Card) -> Theirs {
    match card {
        Card::Names(known) if known != *named => Theirs::Another,
        Card::Names(_) | Card::NamesNone => Theirs::Yes,
        Card::NotRead => Theirs::NotAsked,
    }
}

/// Whether someone who comes into a team names their own phrase key with
/// their signature. Somebody the team knows already is held to the key it
/// has, whatever a card says. What the identity network lists is not asked:
/// any device of theirs could have written that, and would keep them out.
pub(crate) async fn names_their_own(team: &teams::State, signature: &teams::Signature) -> Theirs {
    match &signature.keys {
        Some(named) if team.keys_of(&signature.signer).is_none() => compared(&named.phrase_key, card(&signature.signer).await),
        _ => Theirs::Yes,
    }
}

/// How many cards are asked for at once for one history; the rest wait for
/// the next round, which starts from what was read.
const CARDS_AT_ONCE: usize = 24;

/// Whether the keys of people who are new here are the ones on their cards,
/// in a history that came with a key in the mail. It is not one this Vault
/// followed: who let them in, and whether anybody compared, is not known.
pub(crate) async fn are_their_own(people: Vec<(String, [u8; 32])>) -> Theirs {
    use futures::StreamExt;
    let asked: Vec<(String, [u8; 32])> = people.into_iter().filter(|(did, key)| !remembered(did).is_some_and(|card| card.is_none_or(|known| known == *key))).collect();
    let (now, later) = asked.split_at(asked.len().min(CARDS_AT_ONCE));
    let all: Vec<Theirs> = futures::stream::iter(now.to_vec()).map(|(did, key)| async move { compared(&key, card(&did).await) }).buffer_unordered(6).collect().await;
    match () {
        () if all.contains(&Theirs::Another) => Theirs::Another,
        () if !later.is_empty() || all.contains(&Theirs::NotAsked) => Theirs::NotAsked,
        () => Theirs::Yes,
    }
}

/// The people of a history whose keys are not known here yet. `None` where
/// it names another key for somebody than the one known: a phrase key never
/// changes, so that is no history of this team.
pub(crate) fn new_in(carried: &[(String, teams::KnownKeys)], known: &[(String, teams::KnownKeys)]) -> Option<Vec<(String, [u8; 32])>> {
    let mut new = Vec::new();
    for (did, keys) in carried {
        match known.iter().find(|(have, _)| have == did) {
            Some((_, mine)) if mine.phrase_key == keys.phrase_key => {}
            Some(_) => return None,
            None => new.push((did.clone(), keys.phrase_key)),
        }
    }
    Some(new)
}

/// The others an agreement that a team starts with names keys for.
pub(crate) fn named_beside(me: &str, document: &Value) -> Vec<(String, [u8; 32])> {
    teams::keys_named(document).unwrap_or_default().into_iter().filter(|(did, _)| did != me).map(|(did, keys)| (did, keys.phrase_key)).collect()
}

/// Before a person comes into a team with these people: each is named with
/// the key on their own card. Somebody who holds the identity's key of one
/// of them could otherwise be in the team in their place.
pub(crate) async fn all_their_own(state: &Arc<AppState>, people: Vec<(String, [u8; 32])>) -> Result<(), String> {
    // As many rounds as the people need, while each of them reads more.
    let rounds = people.len().div_ceil(CARDS_AT_ONCE).clamp(1, 8);
    let mut said = Theirs::NotAsked;
    for _ in 0..rounds {
        said = are_their_own(people.clone()).await;
        if said != Theirs::NotAsked {
            break;
        }
    }
    match said {
        Theirs::Yes => Ok(()),
        Theirs::NotAsked => Err("The people in this team could not all be looked up just now. Check that you are online, then try again.".into()),
        Theirs::Another => {
            let who = people.iter().find(|(did, key)| remembered(did).flatten().is_some_and(|known| known != *key)).map(|(did, _)| did.clone()).unwrap_or_default();
            Err(format!("This team does not know {} by their own recovery phrase's key. Somebody else may be using their name. Ask them about it some other way before you go on.", shown(state, &who).await))
        }
    }
}

/// How one person is named in a message.
async fn shown(state: &Arc<AppState>, did: &str) -> String {
    let person = crate::delivery::find_person_inner(did.to_string(), state).await.ok().flatten();
    person.and_then(|person| person.username.map(|name| format!("@{name}")).or(person.display_name)).unwrap_or_else(|| "one of the people named".into())
}

/// The records about an agreement that count: of one that a team starts
/// with, an act of somebody whose keys it names only where a device of
/// theirs made it. The identity's key alone signs, declines and takes back
/// nothing there, as in the team itself. What is said beside an agreement
/// decides nothing and stays.
pub(crate) fn that_count<'a>(document: &Value, signed: &'a [Value]) -> Vec<&'a Value> {
    let named = teams::keys_named(document).unwrap_or_default();
    let beside = [format::Act::AskName.as_str(), format::Act::Comment.as_str()];
    signed
        .iter()
        .filter(|record| {
            let text = |key: &str| record.get(key).and_then(Value::as_str);
            let Some((_, keys)) = named.iter().find(|(did, _)| Some(did.as_str()) == text("signer")) else { return true };
            if text("act").is_some_and(|act| beside.contains(&act)) {
                return true;
            }
            // That the device made it is for whoever checks the signature.
            let device = text("device_key").and_then(|key| crate::commands::base64_standard_decode(key).ok());
            let certificate = record.get("certificate").and_then(|certificate| serde_json::from_value::<DeviceCertificate>(certificate.clone()).ok());
            certificate.is_some_and(|certificate| device.as_deref() == Some(certificate.device_key.as_slice()) && leads_to(&certificate, &keys.phrase_key))
        })
        .collect()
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
    fn a_device_counts_in_a_team_by_the_keys_it_knows_the_person_by() {
        let phrase = public_key(&[9; 32]);
        let known = |off: Vec<[u8; 32]>| teams::KnownKeys { phrase_key: phrase, mail_key: None, number: off.len() as u64, off };
        let typed = certificate(1, 2).with_enrollment(&[9; 32]);
        let added = certificate(1, 3).with_approval(&[2; 32], typed.clone());
        assert!(counted_with(Some(&typed), &known(vec![])) && counted_with(Some(&added), &known(vec![])));
        assert!(!counted_with(None, &known(vec![])) && !counted_with(Some(&certificate(1, 2)), &known(vec![])), "no phrase stands behind it");
        assert!(!counted_with(Some(&typed), &teams::KnownKeys { phrase_key: public_key(&[8; 32]), ..known(vec![]) }), "the team has another key down for them");
        // One that is off counts no more, nor does what it approved.
        let off = known(vec![device_hash(&public_key(&[2; 32]))]);
        assert!(!counted_with(Some(&typed), &off) && !counted_with(Some(&added), &off));
    }

    #[test]
    fn a_card_that_could_not_be_read_settles_nothing() {
        let (identity, key, other) = ([1; 32], [2; 32], [3; 32]);
        assert_eq!(known_by(&identity, Card::Names(key), &[other]), Some(key));
        // What the network lists counts only beside a card that was read, and alone.
        assert_eq!(known_by(&identity, Card::NamesNone, &[key, key]), Some(key));
        assert_eq!(known_by(&identity, Card::NamesNone, &[key, other]), None, "one of them may be a thief's");
        assert_eq!(known_by(&identity, Card::NamesNone, &[]), None);
        assert_eq!(known_by(&identity, Card::NotRead, &[key]), None);
        assert_eq!(known_by(&identity, Card::Names(identity), &[]), None, "every device holds that one");
        assert_eq!((compared(&key, Card::Names(key)), compared(&key, Card::NamesNone)), (Theirs::Yes, Theirs::Yes));
        assert_eq!((compared(&key, Card::Names(other)), compared(&key, Card::NotRead)), (Theirs::Another, Theirs::NotAsked));
    }

    #[test]
    fn a_history_that_came_by_mail_is_held_against_the_keys_known_here() {
        let keys = |seed: u8| teams::KnownKeys { phrase_key: [seed; 32], mail_key: None, number: 0, off: Vec::new() };
        let known = [("dana".to_string(), keys(1)), ("sam".to_string(), keys(2))];
        assert_eq!(new_in(&known, &known), Some(vec![]));
        assert_eq!(new_in(&[("dana".into(), keys(1)), ("erin".into(), keys(3))], &known), Some(vec![("erin".into(), [3; 32])]));
        assert_eq!(new_in(&[("dana".into(), keys(9))], &known), None, "another key for somebody known");
        assert_eq!(new_in(&known, &[]).map(|all| all.len()), Some(2), "by a link, nobody is known yet");
        // "Names none" is asked again after a while, a key that is named never.
        remember("did:test:none", None);
        assert_eq!(remembered("did:test:none"), Some(None));
        assert!(!still_said(&None, NONE_FOR) && still_said(&Some([1; 32]), NONE_FOR * 100));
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
