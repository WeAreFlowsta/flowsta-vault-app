//! The signature allowance for agreements.
//!
//! A signature on an agreement counts as one, when the agreement comes
//! into force: one that is declined, withdrawn or runs out costs nobody
//! anything. It counts on the signer's own allowance, or on the maker's
//! when the agreement carries the maker's cover and the signer had none
//! left (or the maker covers everyone). `flowsta_agreements::counted`
//! says which, from the signed records alone, so every Vault works out the
//! same answer and counts only its own rows. No server is told who
//! covered whom.
//!
//! What the API is told: a key for each signature this identity counts.
//! The key is a keyed hash made from the identity's seed, the agreement
//! and the signer, so each of the identity's devices makes the same key
//! and the API counts it once; nobody without the seed can tell which
//! agreement a key is for.
//!
//! Until an agreement is in force nothing is counted, so what is promised
//! is set aside ([`reserved`]): this identity's own signatures on
//! agreements still open, and the covers it gave as a maker.

use crate::agreements::{self, Kept};
use crate::commands::AppState;
use crate::quota_cache::QuotaCache;
use flowsta_agreements as format;
use flowsta_certificates::NoRecords;
use hmac::{Hmac, Mac};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::sync::Arc;

type HmacSha256 = Hmac<Sha256>;

fn no_team_rule(_: &str, _: format::Act, _: &[&format::Checked]) -> Option<u64> {
    None
}

fn checked(agreement: &format::Agreement, signed: &[serde_json::Value]) -> Vec<format::Checked> {
    signed.iter().filter_map(|record| format::check_signed(agreement, record, &NoRecords).ok()).collect()
}

/// The key the identity's count keys are made with.
pub(crate) fn allowance_key(identity_seed: &[u8; 32]) -> [u8; 32] {
    let mut mac = <HmacSha256 as Mac>::new_from_slice(identity_seed).expect("any key length");
    mac.update(b"flowsta-allowance-key-v1");
    mac.finalize().into_bytes().into()
}

/// The key reported for one signature this identity counts.
pub(crate) fn count_key(allowance_key: &[u8; 32], agreement_hash: &str, signer: &str) -> String {
    let mut mac = <HmacSha256 as Mac>::new_from_slice(allowance_key).expect("any key length");
    mac.update(format!("flowsta-allowance:v1:{agreement_hash}:{signer}").as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

/// What the device signs to report keys. The API writes the same line (`countMessage`).
pub(crate) fn count_message(agent: &str, at: u64, keys: &[String]) -> String {
    format!("flowsta-quota-count:v1:{agent}:{at}:{}", hex::encode(Sha256::digest(keys.join(",").as_bytes())))
}

/// The keys of the signatures on an agreement that count on `me`, once it
/// has come into force. Empty before that.
pub(crate) fn keys_owed(kept: &Kept, me: &str, allowance_key: &[u8; 32]) -> Vec<String> {
    if kept.draft {
        return Vec::new();
    }
    let Ok(agreement) = format::check(&kept.document) else { return Vec::new() };
    format::counted(&agreement, &checked(&agreement, &kept.signed), &no_team_rule).into_iter().filter(|row| row.payer == me).map(|row| count_key(allowance_key, &agreement.hash, &row.signer)).collect()
}

/// How many signatures `me` has promised on agreements that are still
/// open, and so not counted yet: its own signatures that it will pay for,
/// and what its covers as a maker can still come to.
pub(crate) fn reserved(held: &[Kept], me: &str, now: u64) -> u32 {
    held.iter().filter(|kept| !kept.draft).map(|kept| reserved_on(kept, me, now)).sum()
}

fn reserved_on(kept: &Kept, me: &str, now: u64) -> u32 {
    let Ok(agreement) = format::check(&kept.document) else { return 0 };
    let records = checked(&agreement, &kept.signed);
    let standing = format::standing(&agreement, &records, now, &no_team_rule);
    if !matches!(standing.state, format::State::Waiting | format::State::PartlySigned) {
        return 0;
    }
    let i_made_it = agreement.made_by.as_deref() == Some(me);
    let signature_of = |did: &str| records.iter().find(|c| c.signed.act == format::Act::Sign && c.signed.team().is_none() && c.signed.signer == did);
    let mut reserved = 0;
    // My own signature, already made, that will count on me.
    if let Some(mine) = signature_of(me) {
        let on_the_maker = !i_made_it && agreement.cover.as_ref().is_some_and(|cover| cover.everyone || mine.signed.covered);
        if !on_the_maker {
            reserved += 1;
        }
    }
    // What my cover can still come to: everyone else who has not signed on
    // their own, up to the cover's limit.
    if let (true, Some(cover)) = (i_made_it, &agreement.cover) {
        let could_draw = standing
            .parties
            .iter()
            .filter(|(party, _)| match party {
                format::Party::Person(did) if did != me => cover.everyone || signature_of(did).is_none_or(|c| c.signed.covered),
                format::Party::Person(_) => false,
                format::Party::Team(_) | format::Party::Open(_) => true,
            })
            .count() as u32;
        reserved += could_draw.min(cover.up_to);
    }
    reserved
}

/// An agreement this identity has signatures set aside for.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct Holding {
    pub key: String,
    pub title: String,
    pub held: u32,
}

/// The open agreements `me` has signatures set aside for, so a person who
/// is told their signatures are held can see for what.
pub(crate) fn holding(held: &[Kept], me: &str, now: u64) -> Vec<Holding> {
    held.iter()
        .filter(|kept| !kept.draft)
        .filter_map(|kept| {
            let count = reserved_on(kept, me, now);
            let title = kept.document.get("title").and_then(serde_json::Value::as_str).map(str::trim).filter(|t| !t.is_empty()).unwrap_or("Untitled").chars().take(200).collect();
            (count > 0).then(|| Holding { key: kept.key.clone(), title, held: count })
        })
        .collect()
}

/// What `me`'s own signature on an agreement comes to on the allowance:
/// "own" (counted on theirs), "covered" (on the maker's cover, counted or
/// promised), "held" (set aside on theirs until everyone has answered), or
/// "none" (the agreement never came into force, or they have not signed).
pub(crate) fn counts_of(kept: &Kept, me: &str, now: u64) -> &'static str {
    let Ok(agreement) = format::check(&kept.document) else { return "none" };
    let records = checked(&agreement, &kept.signed);
    if let Some(row) = format::counted(&agreement, &records, &no_team_rule).into_iter().find(|row| row.signer == me) {
        return if row.payer == me { "own" } else { "covered" };
    }
    let standing = format::standing(&agreement, &records, now, &no_team_rule);
    if !matches!(standing.state, format::State::Waiting | format::State::PartlySigned) {
        return "none";
    }
    match records.iter().find(|c| c.signed.act == format::Act::Sign && c.signed.team().is_none() && c.signed.signer == me) {
        None => "none",
        Some(mine) if agreement.made_by.as_deref() != Some(me) && agreement.cover.as_ref().is_some_and(|cover| cover.everyone || mine.signed.covered) => "covered",
        Some(_) => "held",
    }
}

/// What this identity has left: what the last word from the API says,
/// less what is set aside. `None` when there is no limit, or none is known
/// (the API still counts; a signature is never refused on a guess).
pub(crate) fn free(cache: Option<&QuotaCache>, reserved: u32) -> Option<u32> {
    cache.and_then(crate::quota_cache::left).map(|left| left.saturating_sub(reserved))
}

/// What signing an agreement costs the person about to sign it.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Cost {
    /// One of the signer's own, counted when everyone has signed.
    Own { left: Option<u32>, limit: u32 },
    /// The maker's cover pays. `marked`: the signature says so, because
    /// the signer had none left (a cover for everyone needs no mark).
    Covered { by: String, marked: bool },
    /// The signer has none free and no cover reaches them. `held`: how many
    /// of theirs are not used but set aside for agreements they have signed
    /// that still wait on an answer.
    /// `holding`: the agreements they are set aside for.
    Out { maker: String, i_am_the_maker: bool, limit: u32, period_end: Option<String>, held: u32, holding: Vec<Holding> },
}

impl Cost {
    /// Names the agreements the held signatures are set aside for.
    pub(crate) fn naming(self, all: Vec<Holding>) -> Cost {
        match self {
            Cost::Out { maker, i_am_the_maker, limit, period_end, held, .. } if held > 0 => Cost::Out { maker, i_am_the_maker, limit, period_end, held, holding: all },
            other => other,
        }
    }
}

pub(crate) fn cost_to_sign(agreement: &format::Agreement, me: &str, cache: Option<&QuotaCache>, reserved: u32) -> Cost {
    let maker = agreement.made_by.clone().unwrap_or_default();
    let i_am_the_maker = maker == me;
    if let (false, Some(cover)) = (i_am_the_maker, &agreement.cover) {
        if cover.everyone {
            return Cost::Covered { by: maker, marked: false };
        }
    }
    let limit = cache.map(|c| c.limit).unwrap_or(0);
    match free(cache, reserved) {
        Some(0) if !i_am_the_maker && agreement.cover.is_some() => Cost::Covered { by: maker, marked: true },
        Some(0) => Cost::Out { maker, i_am_the_maker, limit, period_end: cache.and_then(|c| c.period_end.clone()), held: cache.and_then(crate::quota_cache::left).unwrap_or(0), holding: Vec::new() },
        left => Cost::Own { left, limit },
    }
}

/// The cover a maker's Vault writes into an agreement when sending it.
///
/// `others`: the parties besides the maker. `for_everyone`: the maker
/// switched on "I cover everyone's signatures". Without it the cover is
/// for a signer who has run out, for as many of the others as the maker
/// has signatures free, and none at all when that is zero. `own`: 1 when
/// the maker is a party and so signs too.
///
/// Setting signatures aside for other people is what a paid plan does. On
/// the free plan, and while the plan is not known, an agreement carries no
/// cover: each person's signature uses one of their own.
pub(crate) fn cover_to_write(for_everyone: bool, others: u32, own: u32, cache: Option<&QuotaCache>, reserved: u32) -> Result<Option<(bool, u32)>, String> {
    if others == 0 {
        return Ok(None);
    }
    let spare = free(cache, reserved).map(|free| free.saturating_sub(own));
    if for_everyone {
        if cache.is_some_and(|c| c.tier == "free") {
            return Err("Covering everyone's signatures is part of a paid plan.".into());
        }
        return match spare {
            Some(spare) if spare < others => Err(format!(
                "Covering everyone takes up to {others} of your signatures and you have {spare} free this month. Upgrade, or send it without covering everyone."
            )),
            _ => Ok(Some((true, others))),
        };
    }
    if !cache.is_some_and(|c| c.tier != "free") {
        return Ok(None);
    }
    Ok(match spare {
        Some(0) => None,
        Some(spare) => Some((false, others.min(spare))),
        None => Some((false, others)),
    })
}

/// The day of a moment as a person in `zone` writes it ("January 20"),
/// the way the pages write it: the day it falls on where they are.
fn written_day<Tz: chrono::TimeZone>(moment: &str, zone: &Tz) -> Option<String>
where
    Tz::Offset: std::fmt::Display,
{
    let at = chrono::DateTime::parse_from_rfc3339(moment).ok()?;
    Some(at.with_timezone(zone).format("%B %-d").to_string())
}

/// What a person who cannot sign for want of signatures is told. `maker`
/// is the maker's name as they gave it, or the short form of their identity.
pub(crate) fn out_message(maker: &str, i_am_the_maker: bool, period_end: Option<&str>, held: u32) -> String {
    let from = period_end.and_then(|end| written_day(end, &chrono::Local)).map(|day| format!(", or sign from {day}")).unwrap_or_default();
    // Not used: set aside for what this person has signed and is waiting on.
    if held > 0 {
        let which = if held == 1 { "The signature you have left this month is" } else { "The signatures you have left this month are" };
        return format!("{which} held for agreements still waiting on an answer. Sign when one of them is answered, or upgrade to sign now{from}.");
    }
    if i_am_the_maker {
        format!("You have used this month's signatures. Upgrade to sign now{from}.")
    } else {
        format!("You have used this month's signatures, and {maker} has none set aside for you. Upgrade to sign now{from}.")
    }
}

/// This identity's allowance as last heard, and what it has set aside.
pub(crate) async fn now(state: &Arc<AppState>, me: &str) -> Result<(Option<QuotaCache>, u32), String> {
    let held: Vec<Kept> = agreements::all(state).await?.into_iter().map(|(kept, _, _)| kept).collect();
    let cache = crate::quota_cache::read(&state.identity_root()).ok().flatten();
    Ok((cache, reserved(&held, me, agreements::now_ms())))
}

/// Whether the builder offers "I cover everyone's signatures": a paid plan.
#[tauri::command]
pub fn agreement_can_cover_everyone(state: tauri::State<'_, Arc<AppState>>) -> bool {
    crate::quota_cache::read(&state.identity_root()).ok().flatten().is_some_and(|cache| cache.tier != "free")
}

/// Counts what has come to count, on this device, and reports it.
///
/// Returns true when something changed. Run with the other rounds; it
/// does nothing while the Vault is locked.
pub(crate) async fn round(state: &Arc<AppState>) -> Result<bool, String> {
    let Some(me) = agreements::me(state) else { return Ok(false) };
    let seed: [u8; 32] = state.vault_config.lock().unwrap().as_ref().and_then(|c| c.device_seed.clone()).and_then(|seed| seed.try_into().ok()).ok_or("locked")?;
    let key = allowance_key(&seed);
    let mut changed = false;
    let mut to_report: Vec<Kept> = Vec::new();
    for (mut kept, _, _) in agreements::all(state).await? {
        let fresh: Vec<String> = keys_owed(&kept, &me, &key).into_iter().filter(|k| !kept.counted.contains(k)).collect();
        if !fresh.is_empty() {
            // Shown at once, online or not; the API's own count replaces it at the next read.
            for _ in &fresh {
                let _ = crate::quota_cache::increment_used(&state.identity_root());
            }
            kept.counted.extend(fresh);
            kept.count_reported = false;
            agreements::keep(state, &kept).await?;
            changed = true;
        }
        if !kept.counted.is_empty() && !kept.count_reported {
            to_report.push(kept);
        }
    }
    for kept in to_report {
        match report(state, &seed, &kept.counted).await {
            Ok(()) => {
                agreements::keep(state, &Kept { count_reported: true, ..kept }).await?;
                changed = true;
            }
            // Offline, or the API is not there yet: asked again next round.
            Err(why) => {
                log::info!("[allowance] not reported yet: {why}");
                break;
            }
        }
    }
    if changed {
        let _ = crate::commands::current_sign_quota(state, crate::delivery::api_url(), None).await;
    }
    Ok(changed)
}

async fn report(state: &Arc<AppState>, seed: &[u8; 32], keys: &[String]) -> Result<(), String> {
    let (agent, lookup) = {
        let config = state.vault_config.lock().unwrap();
        let config = config.as_ref().ok_or("locked")?;
        (config.agent_pub_key_raw_b64.clone().ok_or("no agent key")?, config.recovery_lookup_hash.clone().ok_or("no lookup hash")?)
    };
    for keys in keys.chunks(50) {
        let at = agreements::now_ms();
        let signature = crate::key_derivation::sign_with_device_seed(seed, count_message(&agent, at, keys).as_bytes());
        let response = reqwest::Client::new()
            .post(format!("{}/api/v1/sign-it/quota/count-by-agent", crate::delivery::api_url()))
            .timeout(std::time::Duration::from_secs(15))
            .json(&serde_json::json!({ "desktop_agent_key": agent, "recovery_lookup_hash": lookup, "keys": keys, "timestamp": at, "signature": hex::encode(signature) }))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err(format!("HTTP {}", response.status().as_u16()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agreements::Came;
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::{json, Value};

    const MAKER: [u8; 32] = [1; 32];
    const DANA: [u8; 32] = [2; 32];
    const NOW: u64 = 1_799_200_000_000;

    fn did(seed: &[u8; 32]) -> String {
        flowsta_agreements::did_of(&SigningKey::from_bytes(seed).verifying_key().to_bytes())
    }

    fn document(cover: Option<Value>) -> Value {
        let mut document = json!({
            "format": "flowsta.agreement.v1",
            "title": "Freelance web design",
            "made_by": did(&MAKER),
            "made_at": "2027-01-05T09:00:00Z",
            "open_until": "2027-02-04T09:00:00Z",
            "blocks": [
                { "block": "parties", "roles": { "client": [did(&MAKER)], "contractor": [did(&DANA)] } },
                { "block": "clause", "text": "Dana delivers the site design in three stages." }
            ]
        });
        if let Some(cover) = cover {
            document["cover"] = cover;
        }
        document
    }

    fn sign(document: &Value, seed: &[u8; 32], covered: bool, at: u64) -> Value {
        record(document, format::Act::Sign, seed, covered, at)
    }

    /// The maker's record that the agreement is theirs.
    fn made(document: &Value) -> Value {
        record(document, format::Act::Made, &MAKER, false, NOW - 1000)
    }

    fn record(document: &Value, act: format::Act, seed: &[u8; 32], covered: bool, at: u64) -> Value {
        let agreement = format::check(document).unwrap();
        let signer = did(seed);
        let mut signed = format::Signed { act, party: signer.clone(), signer, at, username: None, stated_name: None, note: None, covered, promise: None, handed: None, answers: None, asks: None, comment: None, phrase_key: None, device_key: None, certificate: None, signature: Vec::new() };
        signed.signature = SigningKey::from_bytes(seed).sign(signed.statement(&agreement.hash).as_bytes()).to_bytes().to_vec();
        signed.to_value()
    }

    fn kept(document: Value, signed: Vec<Value>) -> Kept {
        Kept { key: format::check(&document).unwrap().hash, draft: false, document, signed, came: Came::Here, sent_at: None, sent: Vec::new(), request: false, link: None, proposal: None, counted: Vec::new(), count_reported: false, seen: Vec::new(), brought_from: None }
    }

    fn cache(used: u32, limit: u32, tier: &str) -> QuotaCache {
        QuotaCache { tier: tier.into(), used, limit, period_end: Some("2027-02-01T00:00:00Z".into()), last_synced_at: 0, write_counter: 0 }
    }

    #[test]
    fn the_keys_are_the_same_on_every_device_and_say_nothing() {
        let key = allowance_key(&[7; 32]);
        assert_eq!(hex::encode(key), hex::encode(allowance_key(&[7; 32])));
        assert_ne!(key, allowance_key(&[8; 32]));
        let one = count_key(&key, &"ab".repeat(32), "did:flowsta:x");
        assert_eq!(one.len(), 64);
        assert_eq!(one, count_key(&key, &"ab".repeat(32), "did:flowsta:x"));
        assert_ne!(one, count_key(&key, &"ab".repeat(32), "did:flowsta:y"), "one key for each signature");
        assert_ne!(one, count_key(&allowance_key(&[8; 32]), &"ab".repeat(32), "did:flowsta:x"), "another identity's key for the same agreement is unrelated");
        assert!(!one.contains(&"ab".repeat(8)));
        // The line the API also writes (its test pins the same one).
        assert_eq!(count_message("A", 1, &["00".repeat(32), "11".repeat(32)]), "flowsta-quota-count:v1:A:1:b233bcd4c7537fa1886294129ff8cd1a3fe7187fa46dbda8b7a2935b360d4725");
    }

    #[test]
    fn nothing_is_owed_until_the_agreement_is_in_force() {
        let (key, doc) = (allowance_key(&MAKER), document(None));
        let open = kept(doc.clone(), vec![sign(&doc, &MAKER, false, NOW)]);
        assert!(keys_owed(&open, &did(&MAKER), &key).is_empty());
        assert_eq!(reserved(&[open], &did(&MAKER), NOW), 1, "my signature on an open agreement is set aside");
        let done = kept(doc.clone(), vec![made(&doc), sign(&doc, &MAKER, false, NOW), sign(&doc, &DANA, false, NOW + 1)]);
        assert_eq!(keys_owed(&done, &did(&MAKER), &key).len(), 1);
        assert_eq!(keys_owed(&done, &did(&DANA), &allowance_key(&DANA)).len(), 1);
        assert_eq!(reserved(&[done], &did(&MAKER), NOW + 2), 0, "in force: counted, no longer set aside");
    }

    #[test]
    fn a_covered_signature_is_owed_by_the_maker() {
        let doc = document(Some(json!({ "when": "signer_is_out", "up_to": 1 })));
        let done = kept(doc.clone(), vec![made(&doc), sign(&doc, &MAKER, false, NOW), sign(&doc, &DANA, true, NOW + 1)]);
        assert_eq!(keys_owed(&done, &did(&MAKER), &allowance_key(&MAKER)).len(), 2);
        assert!(keys_owed(&done, &did(&DANA), &allowance_key(&DANA)).is_empty());
    }

    #[test]
    fn what_a_maker_sets_aside_for_a_cover() {
        let me = did(&MAKER);
        let doc = document(Some(json!({ "when": "signer_is_out", "up_to": 1 })));
        // Sent, nobody signed: the cover is set aside.
        assert_eq!(reserved(&[kept(doc.clone(), vec![])], &me, NOW), 1);
        // The maker signed too: their own and the cover.
        assert_eq!(reserved(&[kept(doc.clone(), vec![sign(&doc, &MAKER, false, NOW)])], &me, NOW), 2);
        // For the signer: nothing while unsigned; their own once signed uncovered; nothing when covered.
        let dana = did(&DANA);
        assert_eq!(reserved(&[kept(doc.clone(), vec![])], &dana, NOW), 0);
        assert_eq!(reserved(&[kept(doc.clone(), vec![sign(&doc, &DANA, false, NOW)])], &dana, NOW), 1);
        assert_eq!(reserved(&[kept(doc.clone(), vec![sign(&doc, &DANA, true, NOW)])], &dana, NOW), 0);
        // The signer signed on their own: the maker's cover is no longer needed for them.
        assert_eq!(reserved(&[kept(doc.clone(), vec![sign(&doc, &DANA, false, NOW)])], &me, NOW), 0);
        // An agreement that ran out sets nothing aside.
        let after = format::check(&doc).unwrap().open_until.unwrap().ms + 1;
        assert_eq!(reserved(&[kept(doc.clone(), vec![sign(&doc, &MAKER, false, NOW)])], &me, after), 0);
    }

    #[test]
    fn what_signing_costs() {
        let (maker, dana) = (did(&MAKER), did(&DANA));
        let plain = format::check(&document(None)).unwrap();
        let covered = format::check(&document(Some(json!({ "when": "signer_is_out", "up_to": 1 })))).unwrap();
        let everyone = format::check(&document(Some(json!({ "when": "always", "up_to": 1 })))).unwrap();
        // Room of her own: her own, whatever the cover.
        assert_eq!(cost_to_sign(&covered, &dana, Some(&cache(1, 2, "free")), 0), Cost::Own { left: Some(1), limit: 2 });
        // None left, a cover: the maker's, and the signature says so.
        assert_eq!(cost_to_sign(&covered, &dana, Some(&cache(2, 2, "free")), 0), Cost::Covered { by: maker.clone(), marked: true });
        // One left, already promised elsewhere: the same.
        assert_eq!(cost_to_sign(&covered, &dana, Some(&cache(1, 2, "free")), 1), Cost::Covered { by: maker.clone(), marked: true });
        // None left and no cover: the upgrade moment.
        assert!(matches!(cost_to_sign(&plain, &dana, Some(&cache(2, 2, "free")), 0), Cost::Out { i_am_the_maker: false, limit: 2, .. }));
        // The maker never draws on their own cover.
        assert!(matches!(cost_to_sign(&covered, &maker, Some(&cache(2, 2, "free")), 0), Cost::Out { i_am_the_maker: true, .. }));
        // A cover for everyone: no mark, nothing of hers.
        assert_eq!(cost_to_sign(&everyone, &dana, Some(&cache(0, 2, "free")), 0), Cost::Covered { by: maker.clone(), marked: false });
        // No limit, or nothing known: never refused on a guess.
        assert_eq!(cost_to_sign(&plain, &dana, Some(&cache(900, 0, "unlimited")), 0), Cost::Own { left: None, limit: 0 });
        assert_eq!(cost_to_sign(&plain, &dana, None, 5), Cost::Own { left: None, limit: 0 });
    }

    #[test]
    fn the_cover_a_maker_writes() {
        // Two others, one signature spare after the maker's own: a cover of one.
        assert_eq!(cover_to_write(false, 2, 1, Some(&cache(0, 2, "free")), 0), Ok(None), "the free plan sets nothing aside for others");
        assert_eq!(cover_to_write(false, 2, 1, Some(&cache(0, 3, "premium")), 0), Ok(Some((false, 2))));
        assert_eq!(cover_to_write(false, 2, 1, Some(&cache(1, 3, "premium")), 0), Ok(Some((false, 1))));
        assert_eq!(cover_to_write(false, 2, 1, Some(&cache(1, 3, "premium")), 1), Ok(None));
        // Nothing spare: no cover, and sending is not refused.
        assert_eq!(cover_to_write(false, 2, 1, Some(&cache(1, 2, "free")), 0), Ok(None));
        assert_eq!(cover_to_write(false, 2, 1, Some(&cache(0, 2, "free")), 1), Ok(None));
        // Plenty: everyone else, and no more.
        assert_eq!(cover_to_write(false, 2, 1, Some(&cache(0, 100, "premium")), 0), Ok(Some((false, 2))));
        assert_eq!(cover_to_write(false, 2, 1, None, 0), Ok(None), "a plan not known yet is not taken for a paid one");
        // "I cover everyone": a paid plan, and enough for all of them.
        assert!(cover_to_write(true, 2, 1, Some(&cache(0, 2, "free")), 0).unwrap_err().contains("paid plan"));
        assert_eq!(cover_to_write(true, 2, 1, Some(&cache(0, 100, "premium")), 0), Ok(Some((true, 2))));
        assert!(cover_to_write(true, 12, 1, Some(&cache(95, 100, "premium")), 0).unwrap_err().contains("up to 12"));
        // Nobody else to cover.
        assert_eq!(cover_to_write(false, 0, 1, Some(&cache(0, 2, "free")), 0), Ok(None));
    }

    #[test]
    fn what_someone_out_of_signatures_is_told() {
        // The day is written as the person's own: the same moment is a day later east of UTC.
        assert_eq!(written_day("2027-01-19T18:30:00Z", &chrono::Utc).as_deref(), Some("January 19"));
        assert_eq!(written_day("2027-01-19T18:30:00Z", &chrono::FixedOffset::east_opt(11 * 3600).unwrap()).as_deref(), Some("January 20"));
        assert_eq!(written_day("2027-02-01T00:00:00.000Z", &chrono::FixedOffset::west_opt(5 * 3600).unwrap()).as_deref(), Some("January 31"));
        assert_eq!(written_day("soon", &chrono::Utc), None);
        let day = written_day("2027-02-01T12:00:00Z", &chrono::Local).unwrap();
        assert_eq!(out_message("@dana", false, Some("2027-02-01T12:00:00Z"), 0), format!("You have used this month's signatures, and @dana has none set aside for you. Upgrade to sign now, or sign from {day}."));
        assert_eq!(out_message("@dana", true, None, 0), "You have used this month's signatures. Upgrade to sign now.");
        assert_eq!(out_message("@dana", false, None, 2), "The signatures you have left this month are held for agreements still waiting on an answer. Sign when one of them is answered, or upgrade to sign now.");
        assert_eq!(out_message("", true, Some("2027-02-01T12:00:00Z"), 1), format!("The signature you have left this month is held for agreements still waiting on an answer. Sign when one of them is answered, or upgrade to sign now, or sign from {day}."));
        // Used up is not held; one signed and waiting holds the last one.
        let (plain, dana) = (format::check(&document(None)).unwrap(), did(&DANA));
        assert!(matches!(cost_to_sign(&plain, &dana, Some(&cache(2, 2, "free")), 0), Cost::Out { held: 0, .. }));
        assert!(matches!(cost_to_sign(&plain, &dana, Some(&cache(0, 2, "free")), 2), Cost::Out { held: 2, .. }));
    }
}
