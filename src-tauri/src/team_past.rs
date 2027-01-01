//! When this identity is no longer in a team, and when that is settled.
//!
//! What the team's agreement says happens to the data then can only be
//! done once, so nothing is done on the word of a list that came out
//! shorter, or of a history that may still change. Three things have to
//! hold first. The departure is read from the signed history, by this
//! device for itself ([`past_of`]). Some days go by, counted from when
//! this device first saw it ([`Wait`]). And somebody who is in the team
//! answers, over a fresh value, that they hold the same change and that it
//! stands: after a departure the team moves to a home this identity has no
//! key for, so nothing that happens there would ever reach it, and it asks
//! by mail.
//!
//! When in doubt nothing is done: a home that did not read, a newer one
//! held, no answer, a clock that went back. This module decides and asks.
//! It removes nothing.

use crate::commands::AppState;
use crate::team_home::{Held, History, Pieces, Taken};
use flowsta_teams as teams;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The mail that asks whether a departure stands, and the one that answers.
pub(crate) const ASK_KIND: &str = "team-stands-ask";
pub(crate) const ANSWER_KIND: &str = "team-stands";

const DAY_MS: u64 = 24 * 60 * 60 * 1000;
/// The days a departure waits on a device where nobody pressed Leave.
const WAIT_MS: u64 = DAY_MS;
/// The days it waits when the team ended.
const WAIT_ENDED_MS: u64 = 7 * DAY_MS;
/// An answer is acted on this long after it came; then it is asked again.
const ANSWER_GOOD_MS: u64 = 2 * DAY_MS;
/// The same question goes out again after this long without an answer.
const ASK_AGAIN_MS: u64 = DAY_MS;
/// A question older than this is not answered, and one about a change that
/// has not arrived here is left waiting no longer.
const ASK_OPEN_MS: u64 = 14 * DAY_MS;
/// How far ahead of this device's clock the time on a question or an answer may be.
const AHEAD_MS: u64 = 10 * 60 * 1000;
/// How many people one question goes to. One answer is enough; where
/// nobody answers, the next question goes to others.
const MAX_ASKED: usize = 8;

/// How someone came to be no longer in a team.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum How {
    /// By their own change, or their membership came to its day.
    Left,
    /// By someone else's: a removal, or a new version or a later step
    /// without the role they had. They did not choose it.
    Removed,
    /// The team ended. Everyone is still in it, so this is its own case.
    Ended,
}

/// A departure as the history has it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Past {
    pub team: String,
    pub how: How,
    /// The change that did it, by its hash and by its proposal's.
    pub change: String,
    pub proposal: String,
    /// The answers in force before that change: a version that leaves
    /// someone out does not also decide what they keep.
    pub copy: bool,
    pub keeps: bool,
    /// The team's homes up to then, by their cause.
    pub homes: Vec<String>,
    /// The people who can say whether it stands: in the team before the
    /// change and after it, able to act, and not this identity.
    pub ask: Vec<String>,
}

/// The departure of `me` in this history, if they are no longer in the
/// team or the team ended. `None` for someone who is in it, who is
/// suspended or away, and for someone who never was.
pub(crate) fn past_of(pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>, me: &str, records: &impl flowsta_certificates::Records) -> Option<Past> {
    let here = |state: &teams::State| state.member(me).is_some_and(|member| matches!(member.kind, teams::Kind::Person | teams::Kind::ByLink));
    if here(&record.state) && !record.state.ended {
        return None;
    }
    let mut state = teams::found(pieces.founding.as_ref()?, &pieces.founding_signed, records).ok()?;
    let mut found: Option<(teams::State, teams::State, &teams::Applied, How)> = None;
    for applied in &record.applied {
        // A history that does not read to its end says nothing here.
        let next = teams::apply(&state, &applied.entry, records, &|hash: &str| known.get(hash).copied()).ok()?;
        let how = match (here(&state), here(&next)) {
            (true, false) => Some(match &applied.entry.proposal.act {
                teams::Act::Leave if applied.entry.proposal.by == me => How::Left,
                teams::Act::EndMember { member, .. } if member == me => How::Left,
                _ => How::Removed,
            }),
            (true, true) if next.ended && !state.ended => Some(How::Ended),
            _ => None,
        };
        if let Some(how) = how {
            found = Some((state.clone(), next.clone(), applied, how));
        }
        state = next;
    }
    let (before, after, applied, how) = found?;
    let (copy, keeps) = match how {
        How::Left => (before.rules.added, before.rules.received),
        How::Removed => before.rules.on_removal(),
        // What a person holds when the team ends, their own and the rest, is one answer.
        How::Ended => (teams::Added::TeamKeeps, before.rules.when_ended),
    };
    let homes: Vec<String> = pieces.homes(record, known, records).into_iter().map(|(_, cause)| cause).collect();
    let upto = if how == How::Ended { homes.len() } else { homes.iter().position(|cause| *cause == applied.hash)? };
    let acts = |state: &teams::State, did: &str| state.person(did).is_some() && !state.is_suspended(did);
    Some(Past {
        team: record.state.team.clone(),
        how,
        change: applied.hash.clone(),
        proposal: applied.entry.proposal.hash(),
        copy: copy == teams::Added::TeamKeepsAndCopy,
        keeps: keeps == teams::Rights::Keep,
        homes: homes[..upto].to_vec(),
        ask: after.members.iter().map(|member| member.did.clone()).filter(|did| did != me && acts(&before, did) && acts(&after, did)).collect(),
    })
}

/// True when this device holds a home the departure does not cover: it was
/// given the key of a newer one and has not read yet why.
pub(crate) fn holds_newer(past: &Past, held: &Held) -> bool {
    held.generations.iter().any(|home| !past.homes.contains(&home.cause))
}

/// A question this device asked, and the answer it got.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct Question {
    /// A fresh random value, 64 hex characters.
    pub nonce: String,
    pub at: u64,
    /// Who it was left in the mailbox for.
    #[serde(default)]
    pub to: Vec<String>,
}

/// An answer that it stands: whose, and when it came here.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Heard {
    pub by: String,
    pub at: u64,
}

/// A departure as this device keeps it while it waits.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Waiting {
    pub past: Past,
    /// When this device first saw it, by its own clock. The time written
    /// in the change is its writer's and is not used.
    pub seen: u64,
    /// Leave was pressed on this device.
    #[serde(default)]
    pub pressed: bool,
    #[serde(default)]
    pub question: Option<Question>,
    #[serde(default)]
    pub heard: Option<Heard>,
    /// "Remove now", pressed on this device.
    #[serde(default)]
    pub now: bool,
    /// "This wasn't me, keep everything", pressed on this device.
    #[serde(default)]
    pub keep: bool,
    /// Histories of people who were asked and hold another one, by who
    /// sent each. Never a statement: it counts as far as it reads.
    #[serde(default)]
    pub told: BTreeMap<String, History>,
    /// With those histories this identity is in the team: who sent one.
    #[serde(default)]
    pub withdrawn: Option<String>,
}

/// Where a departure stands on this device.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case", tag = "state")]
pub(crate) enum Wait {
    /// The person said to keep everything.
    Kept,
    /// It does not stand: whose history says so.
    Withdrawn { by: String },
    /// The days are not over: until when, by this device's clock.
    Days { until: u64 },
    /// The days are over and nobody has answered. `since`: when it was asked.
    Answer { since: Option<u64> },
    /// Nobody is left to ask: only the person's own yes.
    Yes,
    Due,
}

impl Waiting {
    /// How long it waits on this device.
    fn days(&self) -> u64 {
        match self.past.how {
            How::Ended => WAIT_ENDED_MS,
            How::Left if self.pressed => 0,
            How::Left | How::Removed => WAIT_MS,
        }
    }

    /// True while an answer that it stands can be acted on. One dated
    /// ahead of this device's clock is not: the clock went back.
    fn answered(&self, now: u64) -> bool {
        self.heard.as_ref().is_some_and(|heard| heard.at <= now && now - heard.at <= ANSWER_GOOD_MS)
    }

    pub(crate) fn wait(&self, now: u64) -> Wait {
        if self.keep {
            return Wait::Kept;
        }
        if let Some(by) = &self.withdrawn {
            return Wait::Withdrawn { by: by.clone() };
        }
        if self.now {
            return Wait::Due;
        }
        // A clock that went back starts no wait over and ends none early.
        let gone = now.saturating_sub(self.seen);
        if gone < self.days() {
            return Wait::Days { until: self.seen.saturating_add(self.days()) };
        }
        if self.past.ask.is_empty() {
            return Wait::Yes;
        }
        if !self.answered(now) {
            return Wait::Answer { since: self.question.as_ref().map(|question| question.at) };
        }
        Wait::Due
    }

    /// True when the question goes out now: it was not asked, or nobody
    /// answered for a day, or the answer is too old to act on. Asked from
    /// the first round on, so that the answer is there when the days are over.
    fn asks(&self, now: u64) -> bool {
        if self.keep || self.now || self.withdrawn.is_some() || self.past.ask.is_empty() || self.answered(now) {
            return false;
        }
        self.question.as_ref().is_none_or(|question| question.at > now || now - question.at >= ASK_AGAIN_MS)
    }
}

/// What a device keeps of departures after looking at a team again. The
/// same change goes on waiting; another one begins its own wait; none at
/// all (in the team again, or the change lost its place) takes it away.
pub(crate) fn looked(kept: Option<Waiting>, past: Option<Past>, pressed: bool, now: u64) -> Option<Waiting> {
    let past = past?;
    match kept {
        Some(mut kept) if kept.past.change == past.change => {
            kept.past = past;
            Some(kept)
        }
        _ => Some(Waiting { past, seen: now, pressed, question: None, heard: None, now: false, keep: false, told: BTreeMap::new(), withdrawn: None }),
    }
}

/// Where a departure stands after the team was read on this device: from
/// what its homes hold, and then with what it was told. A told history
/// that puts this identity back in the team withdraws the departure; one
/// by which they went with another change puts that one in its place.
pub(crate) fn weighed(kept: Option<Waiting>, pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>, me: &str, pressed: &[String], now: u64, records: &impl flowsta_certificates::Records) -> Option<Waiting> {
    let own = past_of(pieces, record, known, me, records)?;
    let told = kept.as_ref().map(|kept| kept.told.clone()).unwrap_or_default();
    let mut past = Some(own.clone());
    if !told.is_empty() {
        let all = told.values().fold(pieces.clone(), |all, history| all.with(history));
        if let Ok((record, known)) = all.read_timed(&own.team, records) {
            past = past_of(&all, &record, &known, me, records);
        }
    }
    let withdrawn = if past.is_none() { told.keys().next().cloned() } else { None };
    let past = past.unwrap_or(own);
    let mine = pressed.contains(&past.proposal);
    let mut waiting = looked(kept, Some(past), mine, now)?;
    waiting.told = told;
    waiting.withdrawn = withdrawn;
    Some(waiting)
}

/// What a question is about, as both sides sign it. `device`: the device
/// that asks, since each of a person's devices asks for itself and the
/// mail of an answer reaches only one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Asked {
    pub team: String,
    pub change: String,
    pub nonce: String,
    pub device: String,
}

/// The words whoever asks signs. Both begin with `flowsta-`, which no app
/// can have signed through the Vault.
pub(crate) fn ask_text(asked: &Asked, by: &str, at: u64) -> String {
    format!("flowsta-team-stands-ask:v1:{}:{}:{}:{}:{by}:{at}", asked.team, asked.change, asked.nonce, asked.device)
}

/// The words of the answer that the change stands. It names who it is for,
/// so it says nothing to anyone else.
pub(crate) fn stands_text(asked: &Asked, to: &str, by: &str, at: u64) -> String {
    format!("flowsta-team-stands:v1:{}:{}:{}:{}:{to}:{by}:{at}", asked.team, asked.change, asked.nonce, asked.device)
}

fn read_asked(mail: &Value) -> Option<Asked> {
    let hex = |key: &str| mail.get(key)?.as_str().filter(|text| text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))).map(str::to_string);
    let plain = |key: &str| mail.get(key)?.as_str().filter(|text| !text.is_empty() && text.len() <= 200 && !text.contains(':')).map(str::to_string);
    Some(Asked { team: plain("team")?, change: plain("change")?, nonce: hex("nonce")?, device: hex("device")? })
}

fn with_asked(kind: &str, asked: &Asked, rest: Value) -> Value {
    let mut mail = json!({ "mail": crate::delivery::MAIL_FORMAT, "kind": kind, "team": asked.team, "change": asked.change, "nonce": asked.nonce, "device": asked.device });
    if let (Some(mail), Value::Object(rest)) = (mail.as_object_mut(), rest) {
        mail.extend(rest);
    }
    mail
}

/// A question as it reads: what about, and who asks. Needs nothing of the
/// team, so mail that fails it is dropped before any history is read.
pub(crate) fn read_question(mail: &Value, me: &str, now: u64, records: &impl flowsta_certificates::Records) -> Option<(Asked, String, u64)> {
    let asked = read_asked(mail)?;
    let signed = teams::Signature::from_value(mail.get("signed")?).ok()?;
    if signed.signer == me || signed.at > now.saturating_add(AHEAD_MS) || now.saturating_sub(signed.at) > ASK_OPEN_MS {
        return None;
    }
    signed.holds(&ask_text(&asked, &signed.signer, signed.at), records).ok()?;
    Some((asked, signed.signer.clone(), signed.at))
}

/// What a member's Vault answers.
#[derive(Debug, PartialEq)]
pub(crate) enum Reply {
    /// It holds that change, and it stands.
    Stands,
    /// It does not: the history that says so, for them to read.
    Otherwise(Box<History>),
    /// The change has not arrived here. Said later, or never.
    NotYet,
    /// Not for this identity to answer, or not theirs to ask.
    Nothing,
}

/// What `me` answers `who`, who asks about `change`, by this history.
pub(crate) fn reply(pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>, me: &str, who: &str, change: &str, records: &impl flowsta_certificates::Records) -> Reply {
    // Only a person who takes part answers: not an AI, not a device that
    // keeps copies, not someone who came in through a link, nor someone
    // who is out of the team themselves.
    if record.state.person(me).is_none() || record.state.is_suspended(me) {
        return Reply::Nothing;
    }
    let past = past_of(pieces, record, known, who, records);
    if let Some(past) = past.as_ref().filter(|past| past.change == change) {
        return if past.ask.iter().any(|did| did == me) { Reply::Stands } else { Reply::Nothing };
    }
    if !record.applied.iter().map(|applied| &applied.hash).chain(record.set_aside.iter().map(|aside| &aside.hash)).any(|hash| hash == change) {
        return Reply::NotYet;
    }
    let Some(whole) = History::of(pieces, record) else { return Reply::Nothing };
    if record.state.member(who).is_some() {
        return Reply::Otherwise(Box::new(whole));
    }
    // Out of the team by another change: what the team did after it is not
    // theirs to read.
    let Some(upto) = past.and_then(|past| record.applied.iter().position(|applied| applied.hash == past.change)) else { return Reply::Nothing };
    let short = teams::Record { applied: record.applied[..=upto].to_vec(), ..record.clone() };
    History::of(pieces, &short).map_or(Reply::Nothing, |history| Reply::Otherwise(Box::new(history)))
}

/// The words of the answer that it does not stand, with the history.
pub(crate) fn otherwise_text(asked: &Asked, to: &str, by: &str, at: u64) -> String {
    format!("flowsta-team-stands-not:v1:{}:{}:{}:{}:{to}:{by}:{at}", asked.team, asked.change, asked.nonce, asked.device)
}

/// True when `mail` answers this device's question about a departure it
/// waits for, by someone it asked: who, and the history where they hold
/// another one. Their own time is not read for anything but that it is not
/// ahead.
pub(crate) fn answered_by(waiting: &Waiting, mail: &Value, me: &str, device: &str, now: u64, records: &impl flowsta_certificates::Records) -> Option<(String, Option<History>)> {
    let asked = read_asked(mail)?;
    let question = waiting.question.as_ref()?;
    if asked != (Asked { team: waiting.past.team.clone(), change: waiting.past.change.clone(), nonce: question.nonce.clone(), device: device.to_string() }) {
        return None;
    }
    let signed = teams::Signature::from_value(mail.get("signed")?).ok()?;
    if signed.at > now.saturating_add(AHEAD_MS) || !waiting.past.ask.contains(&signed.signer) {
        return None;
    }
    let history = match mail.get("history") {
        Some(history) => Some(serde_json::from_value::<History>(history.clone()).ok()?),
        None => None,
    };
    let words = if history.is_some() { otherwise_text } else { stands_text };
    signed.holds(&words(&asked, me, &signed.signer, signed.at), records).ok()?;
    Some((signed.signer.clone(), history))
}

// ── On this device ───────────────────────────────────────────────────────

/// What this device keeps of departures. Its own: another device of the
/// same person saw the change at another time and waits for itself.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
struct Book {
    /// By team.
    #[serde(default)]
    waiting: BTreeMap<String, Waiting>,
    /// The proposals of leavings pressed on this device.
    #[serde(default)]
    pressed: Vec<String>,
}

const MAX_PRESSED: usize = 200;

/// One change to the file at a time.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn file(at: &crate::news::Place) -> std::path::PathBuf {
    at.root.join("teams_past.bin")
}

/// Changes what this device keeps and gives what `change` gives. A file
/// that does not open reads as nothing kept: every wait then begins again,
/// which removes nothing early.
fn with_book<T>(state: &AppState, change: impl FnOnce(&mut Book) -> T) -> Option<T> {
    let at = crate::news::place(state)?;
    let _one = ONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut book: Book = std::fs::read(file(&at)).ok().and_then(|bytes| crate::news::opened(&bytes, at.key())).and_then(|plain| serde_json::from_slice(&plain).ok()).unwrap_or_default();
    let before = book.clone();
    let given = change(&mut book);
    if book != before {
        let bytes = serde_json::to_vec(&book).ok().and_then(|plain| crate::news::sealed(&plain, at.key()))?;
        if let Err(why) = crate::news::put_whole(&file(&at), &bytes) {
            log::info!("[team past] what waits could not be written down: {}", why);
            return None;
        }
    }
    Some(given)
}

/// Leave was pressed on this device, for this proposal.
pub(crate) fn pressed(state: &AppState, proposal: &str) {
    with_book(state, |book| {
        if !book.pressed.iter().any(|have| have == proposal) {
            book.pressed.push(proposal.to_string());
            let over = book.pressed.len().saturating_sub(MAX_PRESSED);
            book.pressed.drain(..over);
        }
    });
}

/// Looks at one team after its history was read: keeps, begins or ends the
/// wait of a departure, and asks the team. Quiet: what could not be done
/// is done next round.
pub(crate) async fn follow(state: &Arc<AppState>, me: &str, held: &Held, pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>) {
    let records = flowsta_certificates::NoRecords;
    let now = crate::agreements::now_ms();
    // In doubt: nothing begins, and what waits goes on waiting.
    let in_team = record.state.member(me).is_some() && !record.state.ended;
    if pieces.missed && !in_team {
        return;
    }
    let to_ask = with_book(state, |book| {
        let kept = book.waiting.remove(&held.team);
        let waiting = weighed(kept, pieces, record, known, me, &book.pressed, now, &records).filter(|waiting| !holds_newer(&waiting.past, held))?;
        let asks = waiting.asks(now).then(|| waiting.clone());
        book.waiting.insert(held.team.clone(), waiting);
        asks
    })
    .flatten();
    let (Some(waiting), Some(device)) = (to_ask, crate::device_registry::device_public()) else { return };
    let Some(nonce) = fresh() else { return };
    let asked = Asked { team: waiting.past.team.clone(), change: waiting.past.change.clone(), nonce, device: hex::encode(device) };
    let Ok(signed) = crate::team_home::sign_as(state, me, &ask_text(&asked, me, now), now) else { return };
    let mail = with_asked(ASK_KIND, &asked, json!({ "signed": signed.to_value() })).to_string().into_bytes();
    // Written down before it goes: an answer that comes at once is known.
    let change = waiting.past.change.clone();
    let kept = with_book(state, |book| {
        let waiting = book.waiting.get_mut(&held.team).filter(|waiting| waiting.past.change == change)?;
        waiting.question = Some(Question { nonce: asked.nonce.clone(), at: now, to: Vec::new() });
        Some(())
    });
    if kept.flatten().is_none() {
        return;
    }
    let mut to: Vec<String> = Vec::new();
    for did in whom(&waiting.past.ask, asked.nonce.as_bytes()) {
        match crate::delivery::leave(did, &mail).await {
            Ok(_) => to.push(did.clone()),
            Err(why) => log::info!("[team past] a question was not left in the mailbox: {}", why),
        }
    }
    with_book(state, |book| {
        let Some(waiting) = book.waiting.get_mut(&held.team).filter(|waiting| waiting.past.change == change) else { return };
        // Nobody could be asked: asked again next round, not tomorrow.
        if to.is_empty() && waiting.heard.is_none() {
            waiting.question = None;
        } else if let Some(question) = &mut waiting.question {
            question.to = to;
        }
    });
}

/// The people a question goes to: as many as it takes, from a place in the
/// list its own random value picks. Everyone asks at once when a team ends,
/// and not everyone should ask the same few.
fn whom<'a>(ask: &'a [String], nonce: &[u8]) -> Vec<&'a String> {
    if ask.is_empty() {
        return Vec::new();
    }
    let from = nonce.iter().fold(0usize, |sum, byte| (sum * 31 + *byte as usize) % 1_000_003) % ask.len();
    ask.iter().cycle().skip(from).take(ask.len().min(MAX_ASKED)).collect()
}

/// 32 random bytes as hex.
fn fresh() -> Option<String> {
    let mut bytes = [0u8; 32];
    lair_keystore_api::dependencies::sodoken::random::randombytes_buf(&mut bytes).ok()?;
    Some(hex::encode(bytes))
}

/// How many questions of one person about one team are answered in an hour.
const ANSWERS_AN_HOUR: usize = 6;
static ANSWERED: std::sync::Mutex<Vec<(String, u64)>> = std::sync::Mutex::new(Vec::new());

/// True when one more answer to `who` about `team` is not one too many.
fn may_answer(given: &mut Vec<(String, u64)>, who: &str, team: &str, now: u64) -> bool {
    given.retain(|(_, at)| now.saturating_sub(*at) < 60 * 60 * 1000);
    let key = format!("{team}:{who}");
    if given.iter().filter(|(have, _)| *have == key).count() >= ANSWERS_AN_HOUR {
        return false;
    }
    given.push((key, now));
    true
}

/// Answers someone who asks whether their departure stands, when this
/// identity is in the team and holds the change. The person is not asked:
/// it says nothing the one who asks did not know already.
pub(crate) async fn take_question(state: &Arc<AppState>, me: &str, mail: &Value) -> Result<Taken, String> {
    let records = flowsta_certificates::NoRecords;
    let now = crate::agreements::now_ms();
    let Some((asked, who, _)) = read_question(mail, me, now, &records) else { return Ok(Taken::No) };
    let Some(held) = crate::team_home::held_all(state).await?.into_iter().map(|(held, _)| held).find(|held| held.team == asked.team) else { return Ok(Taken::No) };
    let Ok(pieces) = crate::team_home::read(state, &held).await else { return Ok(Taken::NotYet) };
    if pieces.missed {
        return Ok(Taken::NotYet);
    }
    let Ok((record, known)) = pieces.read_timed(&held.team, &records) else { return Ok(Taken::NotYet) };
    let history = match reply(&pieces, &record, &known, me, &who, &asked.change, &records) {
        Reply::Stands => None,
        Reply::Otherwise(history) => Some(history),
        Reply::NotYet => return Ok(Taken::NotYet),
        Reply::Nothing => return Ok(Taken::No),
    };
    if !may_answer(&mut ANSWERED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()), &who, &asked.team, now) {
        return Ok(Taken::No);
    }
    let words = if history.is_some() { otherwise_text } else { stands_text };
    let signed = crate::team_home::sign_as(state, me, &words(&asked, &who, me, now), now)?;
    let mut rest = json!({ "signed": signed.to_value() });
    if let Some(history) = history {
        rest["history"] = serde_json::to_value(*history).map_err(|e| e.to_string())?;
    }
    match crate::delivery::leave(&who, with_asked(ANSWER_KIND, &asked, rest).to_string().as_bytes()).await {
        Ok(_) => Ok(Taken::Yes),
        Err(why) => {
            log::info!("[team past] an answer was not left in the mailbox (tried again next round): {}", why);
            Ok(Taken::NotYet)
        }
    }
}

/// Takes in an answer. One for another device of this identity is left in
/// the mailbox for that one.
pub(crate) fn take_answer(state: &Arc<AppState>, me: &str, mail: &Value) -> Result<Taken, String> {
    let Some(asked) = read_asked(mail) else { return Ok(Taken::No) };
    let Some(device) = crate::device_registry::device_public().map(hex::encode) else { return Ok(Taken::NotYet) };
    if asked.device != device {
        return Ok(Taken::NotYet);
    }
    let now = crate::agreements::now_ms();
    let taken = with_book(state, |book| {
        let waiting = book.waiting.get_mut(&asked.team)?;
        let (by, history) = answered_by(waiting, mail, me, &device, now, &flowsta_certificates::NoRecords)?;
        match history {
            None => waiting.heard = Some(Heard { by, at: now }),
            Some(history) => {
                waiting.told.insert(by, history);
            }
        }
        Some(())
    });
    Ok(match taken {
        Some(Some(())) => Taken::Yes,
        Some(None) => Taken::No,
        None => Taken::NotYet,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::team_home::tests::{change, did, group, group_with, sign};

    const NONE: flowsta_certificates::NoRecords = flowsta_certificates::NoRecords;
    const NOW: u64 = 1_800_000_000_000;

    fn team_of(pieces: &Pieces) -> String {
        flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash
    }

    fn read(pieces: &Pieces) -> (teams::Record, BTreeMap<String, u64>) {
        let (record, known) = pieces.read_timed(&team_of(pieces), &NONE).unwrap();
        assert!(record.set_aside.iter().all(|aside| aside.went_first.is_some()), "{:?}", record.set_aside.iter().map(|aside| &aside.why).collect::<Vec<_>>());
        (record, known)
    }

    fn past(pieces: &Pieces, me: u8) -> Option<Past> {
        let (record, known) = read(pieces);
        past_of(pieces, &record, &known, &did(me), &NONE)
    }

    fn remove(pieces: &mut Pieces, member: u8) {
        let (one, two) = if member == 1 { (2, 3) } else if member == 2 { (1, 3) } else { (1, 2) };
        change(pieces, teams::Act::Remove { member: did(member) }, one, &[one, two], one);
    }

    fn add(pieces: &mut Pieces, member: u8) {
        let hash = read(pieces).0.state.rules.hash.clone();
        change(pieces, teams::Act::Add { member: did(member), kind: teams::Kind::Person, roles: vec!["member".into()], answers_to: None, answers_to_role: None, until: None, agreement: hash }, 1, &[1, member], 1);
    }

    fn waiting(past: Past) -> Waiting {
        looked(None, Some(past), false, NOW).unwrap()
    }

    fn asked(waiting: &Waiting, nonce: &str, device: &str) -> Asked {
        Asked { team: waiting.past.team.clone(), change: waiting.past.change.clone(), nonce: nonce.into(), device: device.into() }
    }

    #[test]
    fn a_departure_is_read_from_the_history_with_the_answers_in_force_before_it() {
        let keeps = |added: &str, received: &str| {
            let (added, received) = (added.to_string(), received.to_string());
            move |document: &mut Value| {
                document["blocks"][3]["custom"]["added"] = json!(added);
                document["blocks"][3]["custom"]["received"] = json!(received);
            }
        };
        let start = group_with(&[1, 2, 3], &[], &keeps("team_keeps", "no_rights"));
        assert_eq!(past(&start, 3), None, "in the team");
        assert_eq!(past(&start, 9), None, "never in it");
        let mut left = start.clone();
        change(&mut left, teams::Act::Leave, 3, &[3], 3);
        let gone = past(&left, 3).unwrap();
        assert_eq!((gone.how, gone.copy, gone.keeps, gone.homes.clone()), (How::Left, false, false, vec![team_of(&start)]));
        assert_eq!((gone.change.clone(), gone.proposal.clone()), (left.entries[0].hash(), left.entries[0].proposal.hash()));
        let mut ask = vec![did(1), did(2)];
        ask.sort();
        let mut asks = gone.ask.clone();
        asks.sort();
        assert_eq!(asks, ask);
        assert_eq!(past(&left, 1), None, "someone else left");

        // By someone else's change, and what follows changes nothing of it.
        let mut out = group(&[1, 2, 3]);
        remove(&mut out, 3);
        let gone = past(&out, 3).unwrap();
        assert_eq!((gone.how, gone.copy, gone.keeps), (How::Removed, true, true));
        change(&mut out, teams::Act::Leave, 2, &[2], 2);
        let later = past(&out, 3).unwrap();
        assert_eq!((later.change, later.homes), (gone.change, gone.homes));
        let two = past(&out, 2).unwrap();
        assert_eq!((two.ask, two.homes.len()), (vec![did(1)], 2));

        // In the team again: there is none. Gone again: another one.
        let mut back = start.clone();
        change(&mut back, teams::Act::Leave, 3, &[3], 3);
        add(&mut back, 3);
        assert_eq!(past(&back, 3), None);
        change(&mut back, teams::Act::Leave, 3, &[3], 3);
        let again = past(&back, 3).unwrap();
        assert_eq!((again.change, again.homes.len()), (back.entries[2].hash(), 2));

        // The team ended: everyone is still in it, and everything is one answer.
        let mut ended = start.clone();
        change(&mut ended, teams::Act::EndTeam, 1, &[1, 2, 3], 1);
        let gone = past(&ended, 2).unwrap();
        assert_eq!((gone.how, gone.copy, gone.keeps, gone.ask.len(), gone.homes.len()), (How::Ended, false, true, 2, 1));
    }

    #[test]
    fn a_device_that_holds_a_newer_home_does_nothing_until_it_reads_why() {
        let mut out = group(&[1, 2, 3]);
        remove(&mut out, 3);
        let gone = past(&out, 3).unwrap();
        let team = team_of(&out);
        let home = |generation, cause: &str| crate::team_home::Secrets { cause: cause.into(), ..crate::team_home::Secrets::new(&team, generation) };
        let mut held = Held { team: team.clone(), generations: vec![home(1, &team)], ..Default::default() };
        assert!(!holds_newer(&gone, &held));
        held.generations.push(home(2, &gone.change));
        assert!(holds_newer(&gone, &held), "the home made for their own removal: they are in the team again, and it has not read here yet");
    }

    #[test]
    fn a_wait_takes_its_days_and_an_answer_and_a_clock_that_goes_back_ends_none() {
        let mut out = group(&[1, 2, 3]);
        remove(&mut out, 3);
        let gone = past(&out, 3).unwrap();
        let mut one = waiting(gone.clone());
        assert_eq!(one.wait(NOW), Wait::Days { until: NOW + DAY_MS });
        assert!(one.asks(NOW), "asked at once, so the answer is there when the days are over");
        one.question = Some(Question { nonce: "ab".repeat(32), at: NOW, to: vec![did(1)] });
        assert!(!one.asks(NOW + DAY_MS - 1) && one.asks(NOW + DAY_MS) && one.asks(NOW - 1));
        assert_eq!(one.wait(NOW + DAY_MS), Wait::Answer { since: Some(NOW) });
        one.heard = Some(Heard { by: did(1), at: NOW + 1000 });
        assert_eq!(one.wait(NOW + DAY_MS - 1), Wait::Days { until: NOW + DAY_MS }, "an answer does not shorten the days");
        assert_eq!(one.wait(NOW + DAY_MS), Wait::Due);
        // Off for months: the answer is old, and it asks again.
        assert_eq!(one.wait(NOW + 90 * DAY_MS), Wait::Answer { since: Some(NOW) });
        assert!(one.asks(NOW + 90 * DAY_MS));
        // The clock went back behind the answer, and behind the start.
        assert_eq!(one.wait(NOW + 999), Wait::Days { until: NOW + DAY_MS });
        assert_eq!(one.wait(NOW - 50 * DAY_MS), Wait::Days { until: NOW + DAY_MS });

        // By hand: now, or never. "Keep everything" goes before "now".
        assert_eq!(Waiting { now: true, ..waiting(gone.clone()) }.wait(NOW), Wait::Due);
        let kept = Waiting { now: true, keep: true, ..one.clone() };
        assert!(kept.wait(NOW + DAY_MS) == Wait::Kept && !kept.asks(NOW + 90 * DAY_MS));
        // Leave pressed here: no days, and still an answer.
        let mut left = group(&[1, 2, 3]);
        change(&mut left, teams::Act::Leave, 3, &[3], 3);
        let gone_by_self = past(&left, 3).unwrap();
        let pressed = looked(None, Some(gone_by_self.clone()), true, NOW).unwrap();
        assert_eq!((pressed.wait(NOW), waiting(gone_by_self).wait(NOW)), (Wait::Answer { since: None }, Wait::Days { until: NOW + DAY_MS }));
        // A removal is never one's own, whatever is written down.
        assert_eq!(looked(None, Some(gone.clone()), true, NOW).unwrap().wait(NOW), Wait::Days { until: NOW + DAY_MS });
        // The team ended: a week. Nobody left to ask: only the person's yes.
        assert_eq!(waiting(Past { how: How::Ended, ..gone.clone() }).wait(NOW), Wait::Days { until: NOW + 7 * DAY_MS });
        let alone = waiting(Past { ask: Vec::new(), ..gone });
        assert!(alone.wait(NOW + 90 * DAY_MS) == Wait::Yes && !alone.asks(NOW + 90 * DAY_MS));
    }

    #[test]
    fn a_member_answers_that_it_stands_and_only_to_the_question_asked() {
        let mut out = group(&[1, 2, 3]);
        remove(&mut out, 3);
        let (record, known) = read(&out);
        let change_hash = record.applied[0].hash.clone();
        let says = |me: u8, who: u8, change: &str| reply(&out, &record, &known, &did(me), &did(who), change, &NONE);
        assert_eq!(says(1, 3, &change_hash), Reply::Stands);
        assert_eq!(says(1, 3, "not here"), Reply::NotYet);
        assert_eq!(says(3, 3, &change_hash), Reply::Nothing, "someone out of the team says nothing of it");
        assert_eq!(says(1, 9, &change_hash), Reply::Nothing, "someone who never was in it");

        let (nonce, device) = ("ab".repeat(32), "cd".repeat(32));
        let mut one = waiting(past(&out, 3).unwrap());
        one.question = Some(Question { nonce: nonce.clone(), at: NOW, to: vec![did(1)] });
        let about = asked(&one, &nonce, &device);
        // The question reads for the member, signed by the one who asks.
        let question = |at: u64, by: u8| with_asked(ASK_KIND, &about, json!({ "signed": sign(by, &ask_text(&about, &did(by), at), at).to_value() }));
        assert_eq!(read_question(&question(NOW, 3), &did(1), NOW, &NONE), Some((about.clone(), did(3), NOW)));
        assert_eq!(read_question(&question(NOW, 1), &did(1), NOW, &NONE), None, "their own");
        assert_eq!(read_question(&question(NOW, 3), &did(1), NOW + ASK_OPEN_MS + 1, &NONE), None, "too old");
        assert_eq!(read_question(&question(NOW + AHEAD_MS + 1, 3), &did(1), NOW, &NONE), None);
        let mut bent = question(NOW, 3);
        bent["change"] = json!("another");
        assert_eq!(read_question(&bent, &did(1), NOW, &NONE), None);

        let answer = |about: &Asked, by: u8, to: u8| with_asked(ANSWER_KIND, about, json!({ "signed": sign(by, &stands_text(about, &did(to), &did(by), NOW), NOW).to_value() }));
        let heard = |mail: &Value| answered_by(&one, mail, &did(3), &device, NOW, &NONE);
        assert_eq!(heard(&answer(&about, 1, 3)), Some((did(1), None)));
        assert_eq!(heard(&answer(&about, 1, 2)), None, "said to someone else");
        assert_eq!(heard(&answer(&about, 9, 3)), None, "by someone who is not in the team");
        assert_eq!(heard(&answer(&about, 3, 3)), None, "by themselves");
        assert_eq!(heard(&answer(&Asked { nonce: "ef".repeat(32), ..about.clone() }, 1, 3)), None, "an answer to another question");
        assert_eq!(heard(&answer(&Asked { device: "ef".repeat(32), ..about.clone() }, 1, 3)), None, "to another device");
        // The question's own signature is no answer.
        let mut passed = question(NOW, 1);
        passed["kind"] = json!(ANSWER_KIND);
        assert_eq!(heard(&passed), None);
        // "It stands" with a history put beside it is not what was signed.
        let mut beside = answer(&about, 1, 3);
        beside["history"] = serde_json::to_value(History::of(&out, &record).unwrap()).unwrap();
        assert_eq!(heard(&beside), None);
    }

    #[test]
    fn a_history_that_says_otherwise_withdraws_it_and_goes_no_further_than_is_theirs() {
        let start = group(&[1, 2, 3]);
        let mut mine = start.clone();
        remove(&mut mine, 3);
        let change_hash = mine.entries[0].hash();
        let (record, known) = read(&mine);
        let first = weighed(None, &mine, &record, &known, &did(3), &[], NOW, &NONE).unwrap();

        // Let in again: the whole history goes to them, and withdraws it.
        let mut back = mine.clone();
        add(&mut back, 3);
        let (theirs, times) = read(&back);
        let Reply::Otherwise(history) = reply(&back, &theirs, &times, &did(1), &did(3), &change_hash, &NONE) else { panic!("they are in the team") };
        assert_eq!(history.entries.len(), 2);
        let mut told = first.clone();
        told.told.insert(did(1), *history);
        let withdrawn = weighed(Some(told), &mine, &record, &known, &did(3), &[], NOW + DAY_MS, &NONE).unwrap();
        assert_eq!(withdrawn.wait(NOW + 90 * DAY_MS), Wait::Withdrawn { by: did(1) });
        assert_eq!(withdrawn.seen, NOW);
        // A history that adds nothing withdraws nothing.
        let mut same = first.clone();
        same.told.insert(did(1), History::of(&mine, &record).unwrap());
        let same = weighed(Some(same), &mine, &record, &known, &did(3), &[], NOW + DAY_MS, &NONE).unwrap();
        assert_eq!((same.withdrawn.clone(), same.wait(NOW + DAY_MS)), (None, Wait::Answer { since: None }));

        // Their own leaving at the same point: one of the two stands. By
        // the other, the wait is that one's, and what came after is kept back.
        let mut left = start;
        change(&mut left, teams::Act::Leave, 3, &[3], 3);
        let mut both = mine.clone();
        both.entries.extend(left.entries.clone());
        let stands = read(&both).0.applied[0].hash.clone();
        let (lost, gone) = if stands == change_hash { (left, both.entries[1].hash()) } else { (mine, change_hash) };
        let after_it = if read(&both).0.state.person(&did(2)).is_some() { 2 } else { 1 };
        change(&mut both, teams::Act::Leave, after_it, &[after_it], after_it);
        let (theirs, times) = read(&both);
        assert_eq!(theirs.applied.len(), 2);
        let Reply::Otherwise(history) = reply(&both, &theirs, &times, &did(1), &did(3), &gone, &NONE) else { panic!("by another change") };
        assert_eq!(history.entries.len(), 1, "nothing of what the team did after they went");
        let (record, known) = read(&lost);
        let mut one = weighed(None, &lost, &record, &known, &did(3), &[], NOW, &NONE).unwrap();
        assert_eq!(one.past.change, gone);
        one.told.insert(did(1), *history);
        let moved = weighed(Some(one), &lost, &record, &known, &did(3), &[], NOW + DAY_MS, &NONE).unwrap();
        assert_eq!((moved.past.change, moved.seen, moved.withdrawn), (stands, NOW + DAY_MS, None));
    }

    #[test]
    fn a_wait_goes_on_for_the_same_change_and_one_person_is_answered_so_often() {
        let mut out = group(&[1, 2, 3]);
        remove(&mut out, 3);
        let gone = past(&out, 3).unwrap();
        let first = Waiting { heard: Some(Heard { by: did(1), at: NOW }), ..waiting(gone.clone()) };
        let on = looked(Some(first.clone()), Some(gone.clone()), true, NOW + DAY_MS).unwrap();
        assert_eq!((on.seen, on.heard.clone(), on.pressed), (NOW, first.heard.clone(), false));
        let other = looked(Some(first), Some(Past { change: "another".into(), ..gone }), false, NOW + DAY_MS).unwrap();
        assert_eq!((other.seen, other.heard), (NOW + DAY_MS, None));
        assert_eq!(looked(Some(on), None, false, NOW), None, "in the team again");

        let many: Vec<String> = (0..30).map(|n| format!("person {n}")).collect();
        let some = whom(&many, b"a nonce");
        let once: std::collections::BTreeSet<_> = some.iter().collect();
        assert_eq!((some.len(), once.len()), (MAX_ASKED, MAX_ASKED));
        assert_ne!(some, whom(&many, b"another"));
        assert_eq!((whom(&many[..3], b"x").len(), whom(&[], b"x").len()), (3, 0));

        let mut given = Vec::new();
        assert!((0..ANSWERS_AN_HOUR).all(|_| may_answer(&mut given, "a", "t", NOW)));
        assert!(!may_answer(&mut given, "a", "t", NOW) && may_answer(&mut given, "b", "t", NOW) && may_answer(&mut given, "a", "t", NOW + 60 * 60 * 1000));
    }
}
