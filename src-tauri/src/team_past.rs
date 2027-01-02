//! When this identity is no longer in a team, and when that is settled.
//!
//! What the team's agreement says happens to the data then can only be
//! done once, so nothing is done on the word of a list that came out
//! shorter, or of a history that may still change. Three things have to
//! hold first. The departure is read from the signed history, by this
//! device for itself ([`past_of`]). Some days go by, counted from when
//! this device first saw it ([`Wait`]). And then somebody who is in the
//! team answers, over a fresh value, that they hold the same change and
//! that it stands: after a departure the team moves to a home this identity has no
//! key for, so nothing that happens there would ever reach it, and it asks
//! by mail.
//!
//! When in doubt nothing is done: a home that did not read, a newer one
//! held or on its way, no answer, someone who says otherwise, a clock that
//! went back. This module decides and asks. It removes nothing.
//!
//! The days are not taken from this device's clock alone. The question
//! goes out only once they are over, and a member's Vault answers none
//! that is dated ahead of its own clock ([`AHEAD_MS`]), with its own time
//! on the answer: a clock set forward ends no wait. One that was behind
//! when this device saw the change does not either, where the change or
//! the network's nodes say a later time ([`Past::at`]).
//!
//! The page is still to come.

use crate::commands::AppState;
use crate::team_home::{Held, History, Invite, Pieces, Taken};
use flowsta_teams as teams;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The mail that asks whether a departure stands, and the one that answers.
pub(crate) const ASK_KIND: &str = "team-stands-ask";
pub(crate) const ANSWER_KIND: &str = "team-stands";

const DAY_MS: u64 = 24 * 60 * 60 * 1000;
/// The days a departure waits on a device where nobody pressed Leave.
const WAIT_DAYS: u64 = 1;
/// The days it waits when the team ended.
const WAIT_ENDED_DAYS: u64 = 7;
/// An answer is acted on this long after it was given; then it is asked
/// again. Not after it came: one that lay in the mailbox while the device
/// was off is as old as it says.
const ANSWER_GOOD_MS: u64 = 2 * DAY_MS;
/// The question goes out again after a day, then after two, four and so on.
const ASK_AGAIN_DAYS: u64 = 1;
const ASK_AGAIN_MOST: u32 = 5;
/// An app that asked what to do is waited for this long: the next time it
/// is opened there should be an answer that is still good.
const WANTED_MS: u64 = 30 * DAY_MS;
/// The Vault's own part rests on an answer given this lately.
const FRESH_MS: u64 = 60 * 60 * 1000;
const ASKED_LONG_MS: u64 = 7 * DAY_MS;
/// Homes that were let go of run on this long where someone in the team may
/// still have to learn something there.
const RUNS_ON_MS: u64 = 90 * DAY_MS;
/// A key taken in from the mail is remembered this long by itself.
const TAKEN_KEPT_MS: u64 = 7 * DAY_MS;
/// An answer to one of this many questions asked last is taken.
const QUESTIONS_KEPT: usize = 3;
/// A member's Vault answers this long after its first look at a team: what
/// the others did while it was off has to arrive first.
const CATCH_UP: std::time::Duration = std::time::Duration::from_secs(10 * 60);
/// A device that had no word from the mailbox for this long was asleep or
/// without a network, and has to catch up again.
const AWAY_MS: u64 = 15 * 60 * 1000;
/// Nothing acts on a departure unless every home of the team read within this.
const READ_LATELY: std::time::Duration = std::time::Duration::from_secs(15 * 60);
/// A leaving pressed on this device is known as that for this long. Until
/// the team has it, or another change goes first: the same words placed
/// again later, by a device that was stolen, are not this press.
const PRESSED_KEPT_MS: u64 = 30 * DAY_MS;
/// An accepted invite says someone may be in the team again, this long.
const INVITE_COUNTS_MS: u64 = 30 * DAY_MS;
/// How many questions, and how many answers for another device, wait in the
/// mailbox for one team.
const MOST_WAITING: usize = 20;
/// A question older than this is not answered, and one about a change that
/// has not arrived here is left waiting no longer.
const ASK_OPEN_MS: u64 = 14 * DAY_MS;
/// The time its writer put on a change makes a wait this much longer at
/// most: a clock far ahead, or a lie, does not put the end years away.
const PLACED_COUNTS_MS: u64 = 30 * DAY_MS;
/// How far ahead of this device's clock the time on a question or an answer may be.
const AHEAD_MS: u64 = 10 * 60 * 1000;
/// How many people one question goes to. One answer is enough; where
/// nobody answers, the next question goes to others.
const MAX_ASKED: usize = 8;

/// How someone came to be no longer in a team.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum How {
    /// By their own change.
    Left,
    /// Their membership came to its day. Anyone in the team can place that.
    Day,
    /// By someone else's: a removal, or a new version or a later step
    /// without the role they had. They did not choose it.
    Removed,
    /// The team ended, or its last person left. Everyone is still in a
    /// team that ended, so this is its own case.
    Ended,
}

/// A departure as the history has it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Past {
    pub team: String,
    pub how: How,
    /// The time the network's nodes give for the change, 0 where they give
    /// none, and the one whoever placed it wrote. They can only make the
    /// wait longer.
    #[serde(default)]
    pub at: u64,
    #[serde(default)]
    pub placed: u64,
    /// The change that did it, by its hash and by its proposal's.
    pub change: String,
    pub proposal: String,
    /// The answers in force before that change: a version that leaves
    /// someone out does not also decide what they keep.
    pub copy: bool,
    pub keeps: bool,
    /// The team's homes up to then, by their cause.
    pub homes: Vec<String>,
    /// When those answers last became what they are, 0 where the team began
    /// with them: a team can make them stricter and remove someone then.
    #[serde(default)]
    pub answered: u64,
    /// The people who can say whether it stands: in the team before the
    /// change and after it, able to act, and not this identity.
    pub ask: Vec<String>,
}

/// Someone who takes part themselves, and not an AI or a computer that keeps copies.
fn takes_part(state: &teams::State, did: &str) -> bool {
    state.member(did).is_some_and(|member| matches!(member.kind, teams::Kind::Person | teams::Kind::ByLink))
}

/// What the agreement leaves someone who goes this way.
fn answers(rules: &teams::Rules, how: How) -> (teams::Added, teams::Rights) {
    match how {
        How::Left | How::Day => (rules.added, rules.received),
        How::Removed => rules.on_removal(),
        // What a person holds when the team ends, their own and the rest, is one answer.
        How::Ended => (teams::Added::TeamKeeps, rules.when_ended),
    }
}

/// The departure of `me` in this history, if they are no longer in the
/// team or the team ended. `None` for someone who is in it, who is
/// suspended or away, and for someone who never was.
pub(crate) fn past_of(pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>, me: &str, records: &impl flowsta_certificates::Records) -> Option<Past> {
    let here = |state: &teams::State| takes_part(state, me);
    if here(&record.state) && !record.state.ended {
        return None;
    }
    let mut state = teams::found(pieces.founding.as_ref()?, &pieces.founding_signed, records).ok()?;
    let mut found: Option<(teams::State, teams::State, &teams::Applied, How, u64)> = None;
    let mut answered = [0; 4];
    for applied in &record.applied {
        // A history that does not read to its end says nothing here.
        let next = teams::apply(&state, &applied.entry, records, &|hash: &str| known.get(hash).copied()).ok()?;
        let how = match (here(&state), here(&next)) {
            (true, false) if !next.members.iter().any(|member| member.kind == teams::Kind::Person) => Some(How::Ended),
            (true, false) => Some(match &applied.entry.proposal.act {
                teams::Act::Leave if applied.entry.proposal.by == me => How::Left,
                teams::Act::EndMember { member, .. } if member == me => How::Day,
                _ => How::Removed,
            }),
            (true, true) if next.ended && !state.ended => Some(How::Ended),
            _ => None,
        };
        if let Some(how) = how {
            found = Some((state.clone(), next.clone(), applied, how, answered[how as usize]));
        }
        for how in [How::Left, How::Day, How::Removed, How::Ended] {
            if answers(&state.rules, how) != answers(&next.rules, how) {
                answered[how as usize] = known.get(&applied.hash).copied().unwrap_or(applied.entry.placed.at);
            }
        }
        state = next;
    }
    let (before, after, applied, how, answered) = found?;
    let (copy, keeps) = answers(&before.rules, how);
    let homes: Vec<String> = pieces.homes(record, known, records).into_iter().map(|(_, cause)| cause).collect();
    let upto = homes.iter().position(|cause| *cause == applied.hash).or((how == How::Ended).then_some(homes.len()))?;
    let acts = |state: &teams::State, did: &str| state.person(did).is_some() && !state.is_suspended(did);
    Some(Past {
        team: record.state.team.clone(),
        how,
        at: known.get(&applied.hash).copied().unwrap_or_default(),
        placed: applied.entry.placed.at,
        change: applied.hash.clone(),
        proposal: applied.entry.proposal.hash(),
        copy: copy == teams::Added::TeamKeepsAndCopy,
        keeps: keeps == teams::Rights::Keep,
        homes: homes[..upto].to_vec(),
        answered,
        ask: after.members.iter().map(|member| member.did.clone()).filter(|did| did != me && acts(&before, did) && acts(&after, did)).collect(),
    })
}

/// The homes this device holds that the departure does not cover, by their
/// cause: it was given the key of a newer one and has not read yet why. Not
/// one whose change lost its place to another.
pub(crate) fn newer_homes(past: &Past, held: &Held, lost: &[String]) -> Vec<String> {
    held.generations.iter().filter(|home| !past.homes.contains(&home.cause) && !lost.contains(&home.cause)).map(|home| home.cause.clone()).collect()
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

/// An answer that it stands: whose, and when it was given ([`given_at`]).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Heard {
    pub by: String,
    pub at: u64,
}

/// A history that says otherwise, and when it was given ([`given_at`]).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Told {
    pub at: u64,
    pub history: History,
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
    /// The questions asked last, newest first.
    #[serde(default)]
    pub questions: Vec<Question>,
    /// How many were asked.
    #[serde(default)]
    pub asked: u32,
    #[serde(default)]
    pub heard: Option<Heard>,
    /// "Remove now", pressed on this device: with what on the screen.
    #[serde(default)]
    pub now: Option<Shown>,
    /// "This wasn't me, keep everything" ([`Keep`]), as of the last round.
    #[serde(default)]
    pub keep: bool,
    /// Why the person may be in the team again: each newer home held here,
    /// its key on the way, each invite they accepted.
    #[serde(default)]
    pub newer: BTreeSet<String>,
    /// Homes this device holds whose change lost its place: the team is in
    /// none of them, and what an app was given from one goes with the rest.
    #[serde(default)]
    pub lost: Vec<String>,
    /// When an app that holds something of this team last asked what to do
    /// with it, to the day.
    #[serde(default)]
    pub wanted: Option<u64>,
    /// What this device had written down could not be read: only the
    /// person's own yes counts.
    #[serde(default)]
    pub unsure: bool,
    /// Histories of people who were asked and hold another one, by who
    /// sent each. Never a statement: it counts as far as it reads.
    #[serde(default)]
    pub told: BTreeMap<String, Told>,
    /// When each of them last said it stands: an answer from before it is
    /// not taken again, whoever posts it.
    #[serde(default)]
    pub stood: BTreeMap<String, u64>,
    /// With those histories this identity is in the team: who sent one.
    #[serde(default)]
    pub withdrawn: Option<String>,
    /// Someone who was asked holds a history that says otherwise, and with
    /// what is here it does not: whose.
    #[serde(default)]
    pub doubt: Option<String>,
    /// When the Vault did its own part. From then on it stays due: an app
    /// opened a year later is told so, once the team was asked again.
    #[serde(default)]
    pub gone: Option<u64>,
    /// How many saves that named the team were removed here.
    #[serde(default)]
    pub saves_removed: usize,
    /// How many stay until the app they are of handed over a copy of what
    /// the person added.
    #[serde(default)]
    pub saves_waiting: usize,
}

/// "This wasn't me, keep everything", or that it was taken back: in the
/// record a person's devices share, so that what one of them is told holds
/// for all. The word given last counts.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct Keep {
    pub on: bool,
    /// The change it was said about.
    pub change: String,
    pub at: u64,
}

impl Keep {
    /// Of two at one moment, the one that keeps. One dated more than a day
    /// ahead of this device's clock is not heard: nothing said after it
    /// would ever count again.
    pub(crate) fn last(one: Option<&Keep>, other: Option<&Keep>, now: u64) -> Option<Keep> {
        one.into_iter().chain(other).filter(|keep| keep.at <= now.saturating_add(DAY_MS)).max_by_key(|keep| (keep.at, keep.on)).cloned()
    }

    /// It is over: a word of its own, right after it.
    fn ends(&mut self) {
        if self.on {
            (self.on, self.at) = (false, self.at.saturating_add(1));
        }
    }
}

/// It as this device wrote it down, with the keys it held by then. Another
/// device that had not heard yet can write over the shared record, and
/// this one puts both back.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
struct Kept {
    keep: Keep,
    #[serde(default)]
    homes: Vec<crate::team_home::Secrets>,
}

/// What spoke against a departure when the person said to remove anyway.
/// Their yes covers that and nothing that came after it: not another
/// history, by someone else or by the same person, nor another reason to
/// think they are in the team again.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct Shown {
    #[serde(default)]
    pub withdrawn: Option<String>,
    #[serde(default)]
    pub doubt: Option<String>,
    #[serde(default)]
    pub newer: BTreeSet<String>,
    /// Who sent a history, and when.
    #[serde(default)]
    pub told: BTreeMap<String, u64>,
}

/// Where a departure stands on this device.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case", tag = "state")]
pub(crate) enum Wait {
    /// By the agreement everything stays on this device.
    Nothing,
    /// The person said to keep everything.
    Kept,
    /// The person may be in the team again: a newer home is held or on its way.
    Newer,
    /// Someone who was asked says otherwise, and it is not settled.
    Doubt { by: String },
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

/// How long a day of waiting is. A test build can be told a shorter one
/// (`VAULT_TEST_WAIT_DAY_SECS`), so that a run between two Vaults sees what
/// happens once the days are over; no released build has this.
fn waited_day() -> u64 {
    #[cfg(debug_assertions)]
    if let Some(secs) = std::env::var("VAULT_TEST_WAIT_DAY_SECS").ok().and_then(|secs| secs.parse::<u64>().ok()) {
        return secs * 1000;
    }
    DAY_MS
}

impl Waiting {
    /// How long it waits on this device.
    fn days(&self) -> u64 {
        match self.past.how {
            How::Ended => WAIT_ENDED_DAYS * waited_day(),
            How::Left if self.pressed => 0,
            How::Left | How::Day | How::Removed => WAIT_DAYS * waited_day(),
        }
    }

    /// When the days are counted from, by this device's clock.
    fn began(&self) -> u64 {
        self.seen.max(self.past.at).max(self.past.placed.min(self.seen.saturating_add(PLACED_COUNTS_MS)))
    }

    /// When the days are over, by this device's clock.
    fn until(&self) -> u64 {
        self.began().saturating_add(self.days())
    }

    /// True while an answer that it stands can be acted on: given since the
    /// days were over, and not long ago. One dated ahead of this device's
    /// clock is not: the clock went back.
    fn answered(&self, now: u64) -> bool {
        self.heard.as_ref().is_some_and(|heard| heard.at >= self.until() && heard.at <= now && now - heard.at <= ANSWER_GOOD_MS)
    }

    /// What speaks against it now: what a page shows beside "Remove now",
    /// and hands back with the press.
    pub(crate) fn shown(&self) -> Shown {
        Shown { withdrawn: self.withdrawn.clone(), doubt: self.doubt.clone(), newer: self.newer.clone(), told: self.told.iter().map(|(by, told)| (by.clone(), told.at)).collect() }
    }

    /// True when the person said to remove it, and nothing speaks against
    /// it that they had not seen then.
    fn said_now(&self) -> bool {
        self.now.as_ref().is_some_and(|shown| (self.withdrawn.is_none() || self.withdrawn == shown.withdrawn) && (self.doubt.is_none() || self.doubt == shown.doubt) && self.newer.is_subset(&shown.newer) && self.told.iter().all(|(by, told)| shown.told.get(by) == Some(&told.at)))
    }

    pub(crate) fn wait(&self, now: u64) -> Wait {
        if self.past.keeps {
            return Wait::Nothing;
        }
        if self.keep {
            return Wait::Kept;
        }
        if self.said_now() {
            return Wait::Due;
        }
        if let Some(by) = &self.withdrawn {
            return Wait::Withdrawn { by: by.clone() };
        }
        if !self.newer.is_empty() {
            return Wait::Newer;
        }
        if self.gone.is_some() {
            if let Some(by) = &self.doubt {
                return Wait::Doubt { by: by.clone() };
            }
            // Long after, the team is asked once more: a change can lose its
            // place. Nobody answers for two days: it stands as it did.
            let last = self.questions.first().map(|question| question.at).filter(|at| now.abs_diff(*at) < WANTED_MS);
            let settled = last.is_some_and(|at| self.heard.as_ref().is_some_and(|heard| heard.at >= at) || now >= at.saturating_add(ANSWER_GOOD_MS));
            return if settled { Wait::Due } else { Wait::Answer { since: last } };
        }
        // A clock that went back starts no wait over and ends none early.
        // Someone who said "now" is told of the doubt that came since, and not of days.
        if now < self.until() && self.now.is_none() {
            return Wait::Days { until: self.until() };
        }
        if let Some(by) = &self.doubt {
            return Wait::Doubt { by: by.clone() };
        }
        if self.unsure || self.past.ask.is_empty() {
            return Wait::Yes;
        }
        if !self.answered(now) {
            return Wait::Answer { since: self.questions.first().map(|question| question.at) };
        }
        Wait::Due
    }

    /// True when the question goes out now: only where something would come
    /// off and an answer could still decide it, and less and less often.
    /// Not before the days are over: the answer is what shows that they are.
    /// While an app waits for the answer it goes out again after a day.
    fn asks(&self, now: u64) -> bool {
        if self.past.keeps || self.keep || self.past.ask.is_empty() {
            return false;
        }
        let since = |ms: u64| self.questions.first().is_none_or(|question| question.at > now || now - question.at >= ms);
        let wanted = self.wanted.is_some_and(|at| now.abs_diff(at) < WANTED_MS);
        // "Remove now" with no word from the team yet: it may not know of
        // the leaving, and the home runs on until it does.
        if self.gone.is_some() && self.past.how == How::Left && self.runs_on(now) {
            return since((ASK_AGAIN_DAYS * waited_day()) << self.asked.saturating_sub(1).min(ASK_AGAIN_MOST));
        }
        if self.gone.is_some() {
            return wanted && since(WANTED_MS);
        }
        if self.said_now() || self.unsure {
            return false;
        }
        // The Vault does its part on a fresh answer only.
        if self.answered(now) && self.withdrawn.is_none() && self.doubt.is_none() {
            return !self.fresh(now) && since(ASK_AGAIN_DAYS * waited_day());
        }
        if now < self.until() && self.now.is_none() {
            return false;
        }
        since(if wanted { ASK_AGAIN_DAYS * waited_day() } else { (ASK_AGAIN_DAYS * waited_day()) << self.asked.saturating_sub(1).min(ASK_AGAIN_MOST) })
    }

    /// Whether the word it rests on is new enough for the Vault's own part:
    /// what it drops, it drops for the person's other devices too, and one
    /// of them may know since that they are in the team again.
    fn fresh(&self, now: u64) -> bool {
        // Two people who are never there in the same hour: after a week of
        // asking, an answer that an app may act on is enough here too.
        let long_asked = now >= self.until().saturating_add(ASKED_LONG_MS) && self.answered(now);
        self.said_now() || long_asked || self.heard.as_ref().is_some_and(|heard| heard.at <= now && now - heard.at <= FRESH_MS)
    }

    /// Whether the homes run on after they were let go of, unread. Someone
    /// who was away learns there that the team ended; and where the person
    /// left and nobody said they know, the leaving may be nowhere else yet.
    fn runs_on(&self, now: u64) -> bool {
        self.gone.is_some_and(|at| now < at.saturating_add(RUNS_ON_MS)) && (self.past.how == How::Ended || (self.past.how == How::Left && self.heard.is_none()))
    }

    /// As what acts on it reads it.
    pub(crate) fn departure(&self, now: u64, caught_up: bool) -> Departure {
        // "Remove now" said it with the warning on the screen.
        let here = self.past.how == How::Left && self.pressed && self.now.is_none();
        let a_day = self.began().saturating_add(WAIT_DAYS * waited_day());
        Departure { past: self.past.clone(), homes: self.past.homes.iter().chain(&self.lost).cloned().collect(), wait: self.wait(now), unless_shared: (here && now < a_day).then_some(a_day), caught_up }
    }

    fn asked_now(&mut self, question: Question) {
        self.questions.insert(0, question);
        self.questions.truncate(QUESTIONS_KEPT);
        self.asked = self.asked.saturating_add(1);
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
        _ => Some(Waiting { past, seen: now, pressed, questions: Vec::new(), asked: 0, heard: None, now: None, keep: false, newer: BTreeSet::new(), lost: Vec::new(), wanted: None, unsure: false, told: BTreeMap::new(), stood: BTreeMap::new(), withdrawn: None, doubt: None, gone: None, saves_removed: 0, saves_waiting: 0 }),
    }
}

/// Where a departure stands after the team was read on this device: from
/// what its homes hold, and then with what it was told. A told history
/// that puts this identity back in the team withdraws the departure; one
/// by which they went with another change puts that one in its place. One
/// that says something else by itself, and does not hold beside what is
/// here, leaves it in doubt until whoever sent it says it stands.
pub(crate) fn weighed(kept: Option<Waiting>, pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>, me: &str, pressed: &[String], now: u64, records: &impl flowsta_certificates::Records) -> Option<Waiting> {
    let own = past_of(pieces, record, known, me, records)?;
    let told = kept.as_ref().map(|kept| kept.told.clone()).unwrap_or_default();
    let mut past = Some(own.clone());
    if !told.is_empty() {
        let all = told.values().fold(pieces.clone(), |all, told| all.with(&told.history));
        if let Ok((record, known)) = all.read_timed(&own.team, records) {
            past = past_of(&all, &record, &known, me, records);
        }
    }
    // What each of them says by itself: the change they went with by it.
    let alone = |history: &History| {
        let pieces = history.pieces();
        let (record, known) = pieces.read_timed(&own.team, records).ok()?;
        Some(past_of(&pieces, &record, &known, me, records).map(|past| past.change))
    };
    let (mut withdrawn, mut doubt) = (None, None);
    match &past {
        None => withdrawn = told.iter().find(|(_, told)| alone(&told.history) == Some(None)).or(told.iter().next()).map(|(by, _)| by.clone()),
        Some(past) => doubt = told.iter().find(|(_, told)| alone(&told.history).is_some_and(|change| change.as_ref() != Some(&past.change))).map(|(by, _)| by.clone()),
    }
    let (stays, copied) = (own.keeps, own.copy);
    let mut past = past.unwrap_or(own);
    // What stays by the history held here stays, whatever one that was sent says.
    (past.keeps, past.copy) = (past.keeps || stays, past.copy || copied);
    let mine = pressed.contains(&past.proposal);
    let mut waiting = looked(kept, Some(past), mine, now)?;
    waiting.told = told;
    waiting.withdrawn = withdrawn;
    waiting.doubt = doubt;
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

/// Everyone this history could have had in the team, and nobody else whose
/// question has to be looked at: who is in it, who was let in, and who made
/// a change that counts. [`reply`] says who of them is answered.
fn ever_in(pieces: &Pieces, record: &teams::Record, records: &impl flowsta_certificates::Records) -> BTreeSet<String> {
    let mut all: BTreeSet<String> = record.state.members.iter().map(|member| member.did.clone()).collect();
    for applied in &record.applied {
        all.insert(applied.entry.proposal.by.clone());
        match &applied.entry.proposal.act {
            teams::Act::Add { member, .. } => {
                all.insert(member.clone());
            }
            // Who takes over comes in with no change of their own.
            teams::Act::ReplaceStart { takes, .. } => all.extend(takes.iter().cloned()),
            _ => {}
        }
    }
    let founding = pieces.founding.as_ref().and_then(|document| teams::found(document, &pieces.founding_signed, records).ok());
    all.extend(founding.into_iter().flat_map(|state| state.members).map(|member| member.did));
    all
}

/// A history to send, with what each of `people` last vouched for in it:
/// whoever receives it settles two changes at one point as it is settled here.
fn with_votes(mut history: History, pieces: &Pieces, state: &teams::State, people: &dyn Fn(&str) -> bool) -> History {
    let placed: BTreeSet<String> = history.pieces().entries.iter().map(teams::Entry::hash).collect();
    let mut last: BTreeMap<&str, &teams::Head> = BTreeMap::new();
    for head in pieces.heads.iter().filter(|head| placed.contains(&head.head) && people(&head.signed.signer) && state.counts(&head.signed, &head.text(), &flowsta_certificates::NoRecords).is_ok()) {
        let have = last.entry(head.signed.signer.as_str()).or_insert(head);
        if (have.number, have.signed.at) < (head.number, head.signed.at) {
            *have = head;
        }
    }
    for head in last.into_values().map(crate::team_home::head_value) {
        if !history.heads.contains(&head) {
            history.heads.push(head);
        }
    }
    history
}

/// What `me` answers `who`, who asks about `change`, by this history.
pub(crate) fn reply(pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>, me: &str, who: &str, change: &str, records: &impl flowsta_certificates::Records) -> Reply {
    // Only a person who takes part answers: not an AI, not a device that
    // keeps copies, not someone who came in through a link, nor someone
    // who is out of the team themselves. And only someone who takes part,
    // or did, is answered: a computer that keeps copies reads nothing of
    // the team, and can know a change by its hash.
    if record.state.person(me).is_none() || record.state.is_suspended(me) {
        return Reply::Nothing;
    }
    let past = past_of(pieces, record, known, who, records);
    if past.is_none() && !takes_part(&record.state, who) {
        return Reply::Nothing;
    }
    if let Some(past) = past.as_ref().filter(|past| past.change == change) {
        return if past.ask.iter().any(|did| did == me) { Reply::Stands } else { Reply::Nothing };
    }
    if !record.applied.iter().map(|applied| &applied.hash).chain(record.set_aside.iter().map(|aside| &aside.hash)).any(|hash| hash == change) {
        return Reply::NotYet;
    }
    if takes_part(&record.state, who) {
        return History::of(pieces, record).map_or(Reply::Nothing, |whole| Reply::Otherwise(Box::new(with_votes(whole, pieces, &record.state, &|_| true))));
    }
    // Out of the team by another change: what the team did after it is not
    // theirs to read, nor the notes that name it.
    let Some(past) = past else { return Reply::Nothing };
    let Some(upto) = record.applied.iter().position(|applied| applied.hash == past.change) else { return Reply::Nothing };
    let short = teams::Record { applied: record.applied[..=upto].to_vec(), ..record.clone() };
    let mut theirs = pieces.clone();
    theirs.heads.retain(|head| short.applied.iter().any(|applied| applied.hash == head.head));
    History::of(&theirs, &short).map_or(Reply::Nothing, |history| Reply::Otherwise(Box::new(with_votes(history, &theirs, &record.state, &|did| past.ask.iter().any(|one| one == did)))))
}

/// The words of the answer that it does not stand, with the history.
pub(crate) fn otherwise_text(asked: &Asked, to: &str, by: &str, at: u64) -> String {
    format!("flowsta-team-stands-not:v1:{}:{}:{}:{}:{to}:{by}:{at}", asked.team, asked.change, asked.nonce, asked.device)
}

/// An answer whose signature holds and that is for `me`: who gives it and
/// when, and the history where they hold another one. Needs nothing of the team.
fn read_answer(mail: &Value, me: &str, now: u64, records: &impl flowsta_certificates::Records) -> Option<(Asked, String, u64, Option<History>)> {
    let asked = read_asked(mail)?;
    let signed = teams::Signature::from_value(mail.get("signed")?).ok()?;
    if signed.signer == me || signed.at > now.saturating_add(AHEAD_MS) {
        return None;
    }
    let history = match mail.get("history") {
        Some(history) => Some(serde_json::from_value::<History>(history.clone()).ok()?),
        None => None,
    };
    let words = if history.is_some() { otherwise_text } else { stands_text };
    signed.holds(&words(&asked, me, &signed.signer, signed.at), records).ok()?;
    Some((asked, signed.signer, signed.at, history))
}

/// Whether an answer was signed with a device of the person the team knows.
fn answered_by(team: &teams::State, mail: &Value, asked: &Asked, me: &str, otherwise: bool) -> bool {
    let words = if otherwise { otherwise_text } else { stands_text };
    mail.get("signed").and_then(|signed| teams::Signature::from_value(signed).ok()).is_some_and(|signed| team.counts(&signed, &words(asked, me, &signed.signer, signed.at), &flowsta_certificates::NoRecords).is_ok())
}

/// When the question went out that this answers, if it is one of this
/// device's about the departure it waits for and goes to someone it asks.
fn asked_at(waiting: &Waiting, asked: &Asked, by: &str, device: &str) -> Option<u64> {
    if asked.team != waiting.past.team || asked.change != waiting.past.change || asked.device != device || !waiting.past.ask.iter().any(|did| did == by) {
        return None;
    }
    waiting.questions.iter().find(|question| question.nonce == asked.nonce).map(|question| question.at)
}

/// When an answer counts as given: when it says, by its giver's clock, and
/// not before the question it answers went out nor later than now.
fn given_at(asked: u64, said: u64, now: u64) -> u64 {
    said.min(now).max(asked)
}

/// Takes an answer in. False for one that changes nothing: a history that
/// does not read, or that says what is known here, and any answer older
/// than what the same person said since. Their mail can be read, and left
/// again, by a device that was stolen.
fn take_in(waiting: &mut Waiting, by: String, at: u64, history: Option<History>, me: &str, records: &impl flowsta_certificates::Records) -> bool {
    if waiting.told.get(&by).is_some_and(|told| told.at >= at) || (history.is_some() && waiting.stood.get(&by).is_some_and(|stood| *stood >= at)) {
        return false;
    }
    let Some(history) = history else {
        waiting.told.remove(&by);
        let stood = waiting.stood.entry(by.clone()).or_default();
        *stood = at.max(*stood);
        if waiting.heard.as_ref().is_none_or(|heard| heard.at <= at) {
            waiting.heard = Some(Heard { by, at });
        }
        return true;
    };
    let pieces = history.pieces();
    let Ok((record, known)) = pieces.read_timed(&waiting.past.team, records) else { return false };
    if past_of(&pieces, &record, &known, me, records).is_some_and(|past| past.change == waiting.past.change) || (!waiting.told.contains_key(&by) && waiting.told.len() >= MAX_ASKED) {
        return false;
    }
    waiting.told.insert(by, Told { at, history });
    true
}

// ── On this device ───────────────────────────────────────────────────────

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct TakenKey {
    at: u64,
    secrets: crate::team_home::Secrets,
}

/// What this device keeps of departures. Its own: another device of the
/// same person saw the change at another time and waits for itself.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
struct Book {
    /// How it is written. One of a later Vault is left as it is.
    #[serde(default)]
    version: u32,
    /// By team.
    #[serde(default)]
    waiting: BTreeMap<String, Waiting>,
    /// The leavings pressed on this device: each by its proposal, and when.
    #[serde(default)]
    pressed: BTreeMap<String, u64>,
    /// The teams whose data the person said to keep, until they are in the
    /// team again. Apart from the waits: another leaving, written by a
    /// device that was stolen, does not end it.
    #[serde(default)]
    keeps: BTreeMap<String, Kept>,
    /// An earlier file could not be opened. What it said is gone, "keep
    /// everything" with it, so nothing goes by itself on this device.
    #[serde(default)]
    unsure: bool,
    /// The keys of homes that came in the mail of late.
    #[serde(default)]
    taken: Vec<TakenKey>,
}

const BOOK_VERSION: u32 = 1;

/// The book as its file has it. `None` for one a later Vault wrote: it is
/// not read here and not written over. One that can't be read at all is
/// gone, and that is written down.
fn book_of(plain: Option<Vec<u8>>) -> Option<Book> {
    let value: Option<Value> = plain.and_then(|plain| serde_json::from_slice(&plain).ok());
    if value.as_ref().and_then(|value| value.get("version")?.as_u64()).is_some_and(|version| version > u64::from(BOOK_VERSION)) {
        return None;
    }
    Some(value.and_then(|value| serde_json::from_value(value).ok()).unwrap_or(Book { unsure: true, ..Default::default() }))
}

impl Book {
    /// What was said last of keeping what this device holds of a team.
    fn keeps_all(&self, team: &str) -> bool {
        self.keeps.get(team).is_some_and(|kept| kept.keep.on)
    }

    /// The same, where the record the devices share may have a later word.
    fn said(&self, held: &Held, now: u64) -> Option<Keep> {
        Keep::last(self.keeps.get(&held.team).map(|kept| &kept.keep), held.keep.as_ref(), now)
    }

    /// What no longer counts is let go, by a whole reading of a team's
    /// history: a pressed leaving once it is waited for, lost its place or
    /// is long ago.
    fn let_go(&mut self, team: &str, record: &teams::Record, now: u64) {
        let waited = self.waiting.get(team).filter(|waiting| waiting.pressed).map(|waiting| waiting.past.proposal.clone());
        let aside: BTreeSet<String> = record.set_aside.iter().filter(|aside| self.pressed.contains_key(&aside.entry.proposal.hash())).map(|aside| aside.entry.proposal.hash()).collect();
        self.pressed.retain(|proposal, at| waited.as_ref() != Some(proposal) && !aside.contains(proposal) && now.abs_diff(*at) < PRESSED_KEPT_MS);
    }
}

/// One change to the file at a time.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn file(at: &crate::news::Place) -> std::path::PathBuf {
    at.root.join("teams_past.bin")
}

/// Changes what this device keeps and gives what `change` gives. `None`
/// when it could not be read or written just now.
fn with_book<T>(state: &AppState, change: impl FnOnce(&mut Book) -> T) -> Option<T> {
    let at = crate::news::place(state)?;
    let _one = ONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut book: Book = match std::fs::read(file(&at)) {
        Ok(bytes) => match book_of(crate::news::opened(&bytes, at.key())) {
            Some(book) => book,
            None => {
                log::info!("[team past] what waits was written by a later version of this Vault, and is left as it is");
                return None;
            }
        },
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Book::default(),
        Err(why) => {
            log::info!("[team past] what waits could not be read: {}", why);
            return None;
        }
    };
    let before = book.clone();
    let given = change(&mut book);
    if book != before {
        book.version = BOOK_VERSION;
        let bytes = serde_json::to_vec(&book).ok().and_then(|plain| crate::news::sealed(&plain, at.key()))?;
        if let Err(why) = crate::news::put_whole(&file(&at), &bytes) {
            log::info!("[team past] what waits could not be written down: {}", why);
            return None;
        }
    }
    Some(given)
}

/// Leave was pressed on this device, for this proposal. It may still be
/// refused, wait or lose its place, so what was said to keep of this team
/// stands until this leaving is due ([`keep_over`]).
pub(crate) fn pressed(state: &AppState, proposal: &str) {
    with_book(state, |book| {
        book.pressed.insert(proposal.to_string(), crate::agreements::now_ms());
    });
}

/// A team as it was looked at last.
struct Look {
    /// The first look since this device began to catch up.
    since: std::time::Instant,
    /// Whose questions are worth a reading of the history ([`ever_in`]).
    /// None while it has not read whole: then nobody is turned away.
    people: Option<BTreeSet<String>>,
    /// When every home of it read, the last time.
    whole: Option<std::time::Instant>,
}

/// Each team's look, and when mail with a home's key last waited for a team.
static LOOKED: std::sync::Mutex<BTreeMap<String, Look>> = std::sync::Mutex::new(BTreeMap::new());
static KEY_WAITS: std::sync::Mutex<BTreeMap<String, std::time::Instant>> = std::sync::Mutex::new(BTreeMap::new());

fn of(me: &str, team: &str) -> String {
    format!("{me} {team}")
}

/// The homes of every team start again: they have to catch up again too.
pub(crate) fn forget_conductor() {
    LOOKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clear();
}

/// The mailbox answered for this identity, at this time by this device's
/// clock. After a long silence, asleep or without a network, and where
/// another identity was open in between, every team has to catch up again.
pub(crate) fn mailbox_answered(me: &str, now: u64) {
    let mut last = MAILBOX.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !hears(last.as_ref(), me, now) {
        // Before the new time is there to be read.
        forget_conductor();
    }
    *last = Some((me.to_string(), now));
}

/// For whom the mailbox answered last, and when, by this device's clock.
static MAILBOX: std::sync::Mutex<Option<(String, u64)>> = std::sync::Mutex::new(None);

/// An app that holds something of this team asked what to do with it: the
/// team is asked again, where the last question is a day old.
pub(crate) fn wanted(state: &AppState, team: &str, now: u64) {
    with_book(state, |book| {
        if let Some(waiting) = book.waiting.get_mut(team).filter(|waiting| waiting.wanted.is_none_or(|at| now.abs_diff(at) >= DAY_MS)) {
            waiting.wanted = Some(now);
        }
    });
}

/// The key of a home this device has no reason for yet waits in the mail.
pub(crate) fn key_waits(me: &str, team: &str) {
    KEY_WAITS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(of(me, team), std::time::Instant::now());
}

/// Looks at one team after its history was read: keeps, begins or ends the
/// wait of a departure, and asks the team. Quiet: what could not be done
/// is done next round.
pub(crate) async fn follow(state: &Arc<AppState>, me: &str, held: &Held, pieces: &Pieces, record: &teams::Record, known: &BTreeMap<String, u64>, accepted: &[Invite]) {
    let records = flowsta_certificates::NoRecords;
    let now = crate::agreements::now_ms();
    let people = (!pieces.missed).then(|| ever_in(pieces, record, &records));
    {
        let mut looked = LOOKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let look = looked.entry(of(me, &held.team)).or_insert_with(|| Look { since: std::time::Instant::now(), people: None, whole: None });
        look.people = people.or(look.people.take());
        if !pieces.missed {
            look.whole = Some(std::time::Instant::now());
        }
    }
    // In doubt: nothing begins or ends, and what waits goes on waiting. And
    // with another identity open by now, what is written down is not this one's.
    if pieces.missed || crate::agreements::me(state).as_deref() != Some(me) {
        return;
    }
    // A key on its way is read about every minute, so an hour is long past it.
    let on_its_way = KEY_WAITS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(&of(me, &held.team)).is_some_and(|at| at.elapsed() < std::time::Duration::from_secs(60 * 60));
    let invited = accepted.iter().filter(|invite| invite.team == held.team && !invite.used_in(record) && now.saturating_sub(invite.at) < INVITE_COUNTS_MS).map(|invite| format!("invite {}", invite.at));
    let maybe_in: Vec<String> = invited.chain(on_its_way.then(|| "key".to_string())).collect();
    // A home that did not read says nothing of what is in it, so its change is not said to be lost.
    let lost = pieces.lost(record, held.generations.iter().filter(|home| !pieces.unread.contains(&home.cause)).map(|home| home.cause.as_str()));
    let mut back = false;
    let to_ask = with_book(state, |book| {
        book.let_go(&held.team, record, now);
        let kept = book.waiting.remove(&held.team);
        let had_gone = kept.as_ref().is_some_and(|kept| kept.gone.is_some());
        let pressed: Vec<String> = book.pressed.keys().cloned().collect();
        let waiting = weighed(kept, pieces, record, known, me, &pressed, now, &records);
        back = had_gone && waiting.is_none();
        let mut waiting = waiting?;
        waiting.newer = maybe_in.into_iter().chain(newer_homes(&waiting.past, held, &lost)).collect();
        // One that was let go of is held no more, and an app can still hold something of it.
        let before: Vec<String> = held.left.iter().flat_map(|left| left.causes()).filter(|home| !waiting.past.homes.contains(home) && !lost.contains(home)).collect();
        waiting.lost = lost.into_iter().chain(before).collect();
        // As it was said last, and not as it was when this round began.
        waiting.keep = waiting.kept_by(book.said(held, now).as_ref());
        waiting.unsure = book.unsure;
        let asks = waiting.asks(now).then(|| waiting.clone());
        book.waiting.insert(held.team.clone(), waiting);
        asks
    })
    .flatten();
    // In the team again: the copies of other devices' saves are kept again too.
    if back {
        crate::backup_sync::copies_wanted_again(&state.identity_root(), &held.team);
    }
    let (Some(waiting), Some(device)) = (to_ask, crate::device_registry::device_public()) else { return };
    let Some(nonce) = fresh() else { return };
    let asked = Asked { team: waiting.past.team.clone(), change: waiting.past.change.clone(), nonce, device: hex::encode(device) };
    let Ok(signed) = crate::team_home::sign_in(state, &record.state, me, &ask_text(&asked, me, now), now) else { return };
    let mail = with_asked(ASK_KIND, &asked, json!({ "signed": signed.to_value() })).to_string().into_bytes();
    // Written down before it goes: an answer that comes at once is known.
    let change = waiting.past.change.clone();
    let kept = with_book(state, |book| {
        let waiting = book.waiting.get_mut(&held.team).filter(|waiting| waiting.past.change == change)?;
        waiting.asked_now(Question { nonce: asked.nonce.clone(), at: now, to: Vec::new() });
        Some(())
    });
    if kept.flatten().is_none() {
        return;
    }
    let mut to: Vec<String> = Vec::new();
    for did in whom(&waiting.past.ask, asked.nonce.as_bytes(), waiting.withdrawn.as_deref().or(waiting.doubt.as_deref())) {
        match crate::delivery::leave(did, &mail).await {
            Ok(_) => to.push(did.clone()),
            Err(why) => log::info!("[team past] a question was not left in the mailbox: {}", why),
        }
    }
    with_book(state, |book| {
        let Some(waiting) = book.waiting.get_mut(&held.team).filter(|waiting| waiting.past.change == change) else { return };
        // Nobody could be asked: asked again next round, not tomorrow.
        if to.is_empty() {
            waiting.questions.retain(|question| question.nonce != asked.nonce);
            waiting.asked = waiting.asked.saturating_sub(1);
        } else if let Some(question) = waiting.questions.iter_mut().find(|question| question.nonce == asked.nonce) {
            question.to = to;
        }
    });
}

/// A departure as what acts on it reads it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Departure {
    pub past: Past,
    /// The homes it covers: those up to it, and those that lost their place.
    pub homes: Vec<String>,
    pub wait: Wait,
    /// Leave was pressed here, so no days are waited. But what the person
    /// added last may have reached nobody yet: until this time nothing is
    /// removed unless the app says that the team has it.
    pub unless_shared: Option<u64>,
    /// This device had the time to hear what the team did while it was
    /// off, and hears it now. Until then nothing acts on a departure,
    /// however due.
    pub caught_up: bool,
}

/// Every departure this device keeps, as it stands now.
pub(crate) fn departures(state: &AppState, me: &str, now: u64) -> Result<Vec<Departure>, String> {
    let all = with_book(state, |book| book.waiting.values().cloned().collect::<Vec<_>>()).ok_or("Your Vault could not read this just now. Try again in a moment.")?;
    Ok(all.into_iter().map(|waiting| waiting.departure(now, caught_up(me, &waiting.past.team, now))).collect())
}

pub(crate) fn caught_up(me: &str, team: &str, now: u64) -> bool {
    // Asleep, or without a network: what was due then is not known to be due now.
    hears(MAILBOX.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref(), me, now)
        && LOOKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(&of(me, team)).is_some_and(|look| look.whole.is_some_and(|at| at.elapsed() < READ_LATELY) && look.since.elapsed() >= CATCH_UP)
}

/// What the Vault does of its own part now.
#[derive(Debug, PartialEq)]
pub(crate) struct ToLetGo {
    pub past: Past,
    /// The homes it covers, as [`Departure::homes`].
    pub homes: Vec<String>,
    /// This device did it before: done again where a key came back.
    pub gone: bool,
    /// The histories it was told that count beside its own.
    pub told: Vec<History>,
    pub saves: bool,
    /// The homes run on for now, unread.
    pub runs_on: bool,
}

impl Waiting {
    /// Whether this word keeps what this departure would take. One said
    /// about another leaving, before the person pressed Leave here
    /// themselves, does not.
    fn kept_by(&self, keep: Option<&Keep>) -> bool {
        let own = self.pressed && self.past.how == How::Left;
        keep.is_some_and(|keep| keep.on && !(own && keep.change != self.past.change && keep.at <= self.seen))
    }

    fn to_let_go(&self, now: u64, caught_up: bool) -> Option<ToLetGo> {
        let departure = self.departure(now, caught_up);
        // Not for a day after Leave was pressed here: a save may hold what
        // the team has not got yet, and the person's other devices lose the
        // keys with this one.
        let due = departure.caught_up && departure.wait == Wait::Due && departure.unless_shared.is_none() && self.fresh(now);
        let gone = self.gone.is_some() && !matches!(departure.wait, Wait::Kept | Wait::Nothing);
        let against = matches!(departure.wait, Wait::Newer | Wait::Doubt { .. } | Wait::Withdrawn { .. });
        // The saves only by what this device knows now: after a sleep the
        // person may be in the team again, and an app saved for it since.
        (due || gone).then(|| ToLetGo { saves: due || (gone && departure.caught_up && !against), past: departure.past, homes: departure.homes, gone, told: self.told.values().map(|told| told.history.clone()).collect(), runs_on: self.gone.is_none() && Waiting { gone: Some(now), ..self.clone() }.runs_on(now) || self.runs_on(now) })
    }
}

/// The Vault's own part of a departure, once it is due. By the word given
/// last, in the record too: it may not have been written down here yet.
pub(crate) fn to_let_go(state: &AppState, me: &str, held: &Held, now: u64) -> Option<ToLetGo> {
    let waiting = with_book(state, |book| {
        let waiting = book.waiting.get(&held.team)?;
        Some(Waiting { keep: waiting.kept_by(book.said(held, now).as_ref()), ..waiting.clone() })
    })??;
    waiting.to_let_go(now, caught_up(me, &held.team, now))
}

/// A leaving the person pressed themselves is due: what they said before
/// it about another one is over. Dated right after that word, so that it
/// ends no later one. False where everything is still kept, or where that
/// could not be written down.
pub(crate) fn keep_over(state: &AppState, held: &mut Held) -> bool {
    settle_keep_with(state, held, |book, held| earlier_ends(book, held, crate::agreements::now_ms())).is_some() && !held.keeps_all()
}

fn earlier_ends(book: &Book, held: &mut Held, now: u64) {
    let Some(mut keep) = book.said(held, now) else { return };
    if book.waiting.get(&held.team).is_some_and(|waiting| !waiting.kept_by(Some(&keep))) {
        keep.ends();
        held.keep = Some(keep);
    }
}

/// Writes down that it was done. False where it could not be, or where
/// what waits is another departure by now.
pub(crate) fn has_let_go(state: &AppState, team: &str, change: &str, now: u64) -> bool {
    with_book(state, |book| {
        // No key of it is kept for the record to lose.
        book.taken.retain(|taken| taken.secrets.team != team);
        book.waiting.get_mut(team).filter(|waiting| waiting.past.change == change).map(|waiting| waiting.gone = Some(now))
    })
    .flatten()
    .is_some()
}

/// Brings the shared record of a team and what this device wrote down of
/// "keep everything" to the word given last, and puts the keys back that
/// the record lost since. True when the record has to be written.
pub(crate) fn settle_keep(state: &AppState, held: &mut Held) -> bool {
    settle_keep_with(state, held, |_, _| ()).unwrap_or(false)
}

/// The same, after `change` was made in both. None when this device could
/// not write it down.
fn settle_keep_with(state: &AppState, held: &mut Held, change: impl FnOnce(&mut Book, &mut Held)) -> Option<bool> {
    let (new, turned_on) = with_book(state, |book| {
        let was = book.keeps_all(&held.team);
        change(book, held);
        let new = settled(book, held, crate::agreements::now_ms());
        (new, !was && book.keeps_all(&held.team))
    })?;
    // The copies of other devices' saves that went already are kept again.
    if turned_on {
        crate::backup_sync::copies_wanted_again(&state.identity_root(), &held.team);
    }
    Some(new)
}

fn settled(book: &mut Book, held: &mut Held, now: u64) -> bool {
    let Some(keep) = book.said(held, now) else { return false };
    let here = book.keeps.get(&held.team).cloned();
    // At once, and not with the next look at the team: what acts on a
    // departure reads it here. An earlier "Remove now" is over with it.
    if let Some(waiting) = book.waiting.get_mut(&held.team) {
        waiting.keep = waiting.kept_by(Some(&keep));
        if waiting.keep {
            waiting.now = None;
        }
    }
    let before = held.clone();
    held.keep = Some(keep.clone());
    let mut homes = Vec::new();
    if keep.on {
        for home in here.map(|kept| kept.homes).unwrap_or_default() {
            held.take(home);
        }
        homes = held.generations.clone();
    }
    book.keeps.insert(held.team.clone(), Kept { keep, homes });
    !held.same_as(&before)
}

/// "Keep everything" ends once the person is in the team again after the
/// change it was said about. True when it did just now. Dated right after
/// that word, so that it ends no later one this device has not heard yet.
pub(crate) fn keep_ends(held: &mut Held, record: &teams::Record, me: &str) -> bool {
    let back = takes_part(&record.state, me) && !record.state.ended;
    let Some(keep) = held.keep.as_mut().filter(|keep| keep.on && back && record.applied.iter().any(|applied| applied.hash == keep.change)) else { return false };
    keep.ends();
    true
}

/// Writes down here what the record says now. True when it is.
pub(crate) fn settle_keep_now(state: &AppState, held: &mut Held) -> bool {
    settle_keep_with(state, held, |_, _| ()).is_some()
}

/// The person said it on this device, about the change they went with.
/// Later than every word heard so far, the one written down here too: the
/// record can have lost that. False when it could not be written down.
pub(crate) fn say_keep(state: &AppState, held: &mut Held, on: bool, change: &str) -> bool {
    let now = crate::agreements::now_ms();
    settle_keep_with(state, held, |book, held| {
        let last = book.said(held, now).map_or(0, |keep| keep.at.saturating_add(1));
        held.keep = Some(Keep { on, change: change.to_string(), at: now.max(last) });
    })
    .is_some()
}

const NOT_NOW: &str = "Your Vault could not write this down just now. Try again in a moment.";

/// "Remove now", with what the page said speaks against it. What came
/// since is not in it, and holds it back.
pub(crate) fn remove_now(state: &AppState, team: &str, change: &str, shown: Shown) -> Result<(), String> {
    with_book(state, |book| {
        let waiting = book.waiting.get_mut(team).filter(|waiting| waiting.past.change == change).ok_or("This changed meanwhile. Look at it again.")?;
        if waiting.past.keeps || waiting.keep {
            return Err("Everything of this team stays on this device.".to_string());
        }
        waiting.now = Some(shown);
        Ok(())
    })
    .ok_or(NOT_NOW)?
}

/// What waits for a team, as it is kept here. An error when it can't be read.
pub(crate) fn waits(state: &AppState, team: &str) -> Result<Option<Waiting>, String> {
    with_book(state, |book| book.waiting.get(team).cloned()).ok_or_else(|| NOT_NOW.to_string())
}

/// A home's key came in the mail.
pub(crate) fn took_key(state: &AppState, secrets: crate::team_home::Secrets) {
    with_book(state, |book| {
        let now = crate::agreements::now_ms();
        book.taken.retain(|taken| now.abs_diff(taken.at) < TAKEN_KEPT_MS);
        if !book.taken.iter().any(|taken| taken.secrets == secrets) {
            book.taken.push(TakenKey { at: now, secrets });
        }
    });
}

/// The keys that came in the mail lately.
pub(crate) fn keys_taken(state: &AppState) -> Vec<crate::team_home::Secrets> {
    let now = crate::agreements::now_ms();
    with_book(state, |book| {
        book.taken.retain(|taken| now.abs_diff(taken.at) < TAKEN_KEPT_MS);
        book.taken.iter().map(|taken| taken.secrets.clone()).collect()
    })
    .unwrap_or_default()
}

/// Counts what was removed and what waits, for the page.
pub(crate) fn saves_removed(state: &AppState, team: &str, removed: usize, waiting_for_a_copy: usize) {
    with_book(state, |book| {
        if let Some(waiting) = book.waiting.get_mut(team) {
            waiting.saves_removed += removed;
            waiting.saves_waiting = waiting_for_a_copy;
        }
    });
}

impl Departure {
    /// Whether nothing more of the team is saved. Not where everything
    /// stays, nor where the person may be in the team, now or again.
    pub(crate) fn closes_saves(&self) -> bool {
        self.caught_up
            && match self.wait {
                Wait::Days { .. } | Wait::Answer { .. } | Wait::Yes | Wait::Due => true,
                Wait::Nothing | Wait::Kept | Wait::Newer | Wait::Doubt { .. } | Wait::Withdrawn { .. } => false,
            }
    }
}

/// Whether the mailbox answered this identity lately enough to have said what happened.
fn hears(last: Option<&(String, u64)>, me: &str, now: u64) -> bool {
    last.is_some_and(|(whose, at)| whose == me && now.abs_diff(*at) <= AWAY_MS)
}

/// The people a question goes to: as many as it takes, from a place in the
/// list its own random value picks. Everyone asks at once when a team ends,
/// and not everyone should ask the same few. `first`: whoever said
/// otherwise is asked each time, since only they can take it back.
fn whom<'a>(ask: &'a [String], nonce: &[u8], first: Option<&str>) -> Vec<&'a String> {
    if ask.is_empty() {
        return Vec::new();
    }
    let from = nonce.iter().fold(0usize, |sum, byte| (sum * 31 + *byte as usize) % 1_000_003) % ask.len();
    let first = ask.iter().find(|did| Some(did.as_str()) == first);
    first.into_iter().chain(ask.iter().cycle().skip(from).take(ask.len()).filter(|did| Some(*did) != first)).take(MAX_ASKED).collect()
}

/// 32 random bytes as hex.
fn fresh() -> Option<String> {
    let mut bytes = [0u8; 32];
    lair_keystore_api::dependencies::sodoken::random::randombytes_buf(&mut bytes).ok()?;
    Some(hex::encode(bytes))
}

/// How many questions of one person about one team are looked at in an
/// hour, and how many about one team: each reads the team's history.
const ANSWERS_AN_HOUR: usize = 6;
const ANSWERS_A_TEAM: usize = 60;
static ANSWERED: std::sync::Mutex<Vec<(String, String, u64)>> = std::sync::Mutex::new(Vec::new());

/// True when looking at one more question of `who` about `team` is not one
/// too many.
fn may_answer(given: &mut Vec<(String, String, u64)>, who: &str, team: &str, now: u64) -> bool {
    given.retain(|(_, _, at)| now.saturating_sub(*at) < 60 * 60 * 1000);
    let about = given.iter().filter(|(of, _, _)| of == team).count();
    if about >= ANSWERS_A_TEAM || given.iter().filter(|(of, by, _)| of == team && by == who).count() >= ANSWERS_AN_HOUR {
        return false;
    }
    given.push((team.to_string(), who.to_string(), now));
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
    let later = || Ok(Taken::Waits { from: format!("asks whether it stands {}", asked.team), most: MOST_WAITING });
    // What the team did while this device was off is not all here yet.
    let look = LOOKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(&of(me, &asked.team)).filter(|look| look.since.elapsed() >= CATCH_UP).and_then(|look| Some(look.people.as_ref()?.contains(&who)));
    // Someone the team never knew costs no reading and takes nobody's place.
    if look == Some(false) {
        return Ok(Taken::No);
    }
    if look.is_none() || !may_answer(&mut ANSWERED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()), &who, &asked.team, now) {
        return later();
    }
    let Ok(pieces) = crate::team_home::read(state, &held).await else { return later() };
    if pieces.missed {
        return later();
    }
    let Ok((record, known)) = pieces.read_timed(&held.team, &records) else { return later() };
    // Asked by a device of theirs, as far as the team knows them.
    let theirs = mail.get("signed").and_then(|signed| teams::Signature::from_value(signed).ok()).is_some_and(|signed| record.state.counts(&signed, &ask_text(&asked, &signed.signer, signed.at), &records).is_ok());
    if !theirs {
        return Ok(Taken::No);
    }
    let history = match reply(&pieces, &record, &known, me, &who, &asked.change, &records) {
        Reply::Stands => None,
        Reply::Otherwise(history) => Some(history),
        Reply::NotYet => return later(),
        Reply::Nothing => return Ok(Taken::No),
    };
    let words = if history.is_some() { otherwise_text } else { stands_text };
    let signed = crate::team_home::sign_in(state, &record.state, me, &words(&asked, &who, me, now), now)?;
    let mut rest = json!({ "signed": signed.to_value() });
    if let Some(history) = history {
        rest["history"] = serde_json::to_value(*history).map_err(|e| e.to_string())?;
    }
    match crate::delivery::leave(&who, with_asked(ANSWER_KIND, &asked, rest).to_string().as_bytes()).await {
        Ok(_) => Ok(Taken::Yes),
        Err(why) => {
            log::info!("[team past] an answer was not left in the mailbox (tried again): {}", why);
            later()
        }
    }
}

/// Takes in an answer. One for another device of this identity is left in
/// the mailbox for that one.
pub(crate) async fn take_answer(state: &Arc<AppState>, me: &str, mail: &Value) -> Result<Taken, String> {
    let records = flowsta_certificates::NoRecords;
    let now = crate::agreements::now_ms();
    let Some((asked, by, said, history)) = read_answer(mail, me, now, &records) else { return Ok(Taken::No) };
    let Some(device) = crate::device_registry::device_public().map(hex::encode) else { return Ok(Taken::NotYet) };
    if asked.device != device {
        // Those for a device known to be this person's, by someone who can
        // be asked, are counted apart: made-up ones do not take their place.
        let keys = match flowsta_agreements::did_key(me) {
            Some(identity) => crate::device_registry::account_device_keys(&state.identity_root(), &identity),
            None => Vec::new(),
        };
        let can_say = with_book(state, |book| book.waiting.get(&asked.team).is_some_and(|waiting| waiting.past.ask.contains(&by))).unwrap_or(false);
        let own = keys.iter().chain(crate::devices::known_device_keys(state).iter()).any(|key| hex::encode(key) == asked.device);
        let held = crate::team_home::held_all(state).await?.iter().any(|(held, _)| held.team == asked.team);
        // A team this device holds no more can still wait on another one of theirs.
        if !own && !held {
            return Ok(Taken::No);
        }
        return Ok(Taken::Waits { from: counted_as(&asked.team, own && can_say, held), most: MOST_WAITING });
    }
    // By a device of theirs, as far as the team knows them: an answer either
    // way made with their identity's key alone is none. Read only for a
    // question this device asked.
    if with_book(state, |book| book.waiting.get(&asked.team).is_some_and(|waiting| asked_at(waiting, &asked, &by, &device).is_some())) == Some(true) {
        let Some(held) = crate::team_home::held_all(state).await?.into_iter().map(|(held, _)| held).find(|held| held.team == asked.team) else { return Ok(Taken::Waits { from: NOT_HELD.into(), most: MOST_WAITING }) };
        let later = || Ok(Taken::Waits { from: format!("it stands, not taken in yet, {}", asked.team), most: MOST_WAITING });
        let Ok(pieces) = crate::team_home::read(state, &held).await else { return later() };
        // With what others answered: who is asked may have come in by a change only they hold.
        let told: Vec<History> = with_book(state, |book| book.waiting.get(&asked.team).map(|waiting| waiting.told.values().map(|told| told.history.clone()).collect())).flatten().unwrap_or_default();
        let all = told.iter().fold(pieces, |all, history| all.with(history));
        let Ok(record) = all.read(&held.team, &records) else { return later() };
        if record.state.keys_of(&by).is_none() {
            return later();
        }
        if !answered_by(&record.state, mail, &asked, me, history.is_some()) {
            return Ok(Taken::No);
        }
    }
    let taken = with_book(state, |book| {
        let waiting = book.waiting.get_mut(&asked.team)?;
        let at = given_at(asked_at(waiting, &asked, &by, &device)?, said, now);
        take_in(waiting, by, at, history, me, &records).then_some(())
    });
    Ok(match taken {
        Some(Some(())) => Taken::Yes,
        Some(None) => Taken::No,
        // What waits here could not be read or written just now.
        None => {
            let held = crate::team_home::held_all(state).await?.iter().any(|(held, _)| held.team == asked.team);
            Taken::Waits { from: if held { format!("it stands, not taken in yet, {}", asked.team) } else { NOT_HELD.into() }, most: MOST_WAITING }
        }
    })
}

/// Answers about teams this device does not hold are counted together: a
/// team named only by the mail could be made up, and each one would get
/// places of its own.
const NOT_HELD: &str = "it stands, for a team not held here";

/// What an answer for another device of this person is counted with:
/// `can_say` when it is by someone this device asks about the team too.
fn counted_as(team: &str, can_say: bool, held: bool) -> String {
    match (can_say, held) {
        (true, _) => format!("it stands, for {team}"),
        (false, true) => format!("it stands, by someone unknown, {team}"),
        (false, false) => NOT_HELD.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::team_home::tests::{change, did, group, group_with, sign};

    const NONE: flowsta_certificates::NoRecords = flowsta_certificates::NoRecords;
    const NOW: u64 = 1_800_000_000_000;

    #[test]
    fn teams_named_only_by_the_mail_share_one_place_in_the_mailbox() {
        assert_eq!(counted_as("made up", false, false), counted_as("made up too", false, false));
        assert_ne!(counted_as("a", false, true), counted_as("b", false, true));
        assert_ne!(counted_as("a", true, false), counted_as("a", false, true), "a stranger's do not take the place of one who was asked");
    }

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

    /// What was received comes off, so that there is something to wait for.
    fn waiting(past: Past) -> Waiting {
        looked(None, Some(Past { keeps: false, ..past }), false, NOW).unwrap()
    }

    /// A group whose agreement takes off what was received, whoever's change it is.
    fn strict(seeds: &[u8]) -> Pieces {
        group_with(seeds, &[], &|document| {
            document["blocks"][3]["custom"]["received"] = json!("no_rights");
            document["blocks"][3]["custom"]["when_ended"] = json!("no_rights");
        })
    }

    fn question(nonce: &str, at: u64) -> Question {
        Question { nonce: nonce.into(), at, to: vec![did(1)] }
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

        // The answers were made stricter before someone was removed: since when.
        let mut stricter = group(&[1, 2, 3]);
        let last: u8 = if did(1) > did(2) { 1 } else { 2 };
        let mut next = stricter.founding.clone().unwrap();
        teams::without_keys(&mut next);
        next["replaces"] = json!(team_of(&stricter));
        next["made_by"] = json!(did(last));
        next["blocks"][3]["custom"]["received"] = json!("no_rights");
        change(&mut stricter, teams::Act::ChangeAgreement { document: next, stage: None }, last, &[1, 2, 3], 2);
        remove(&mut stricter, 3);
        let gone = past(&stricter, 3).unwrap();
        assert_eq!((gone.how, gone.keeps, gone.answered), (How::Removed, false, stricter.entries[0].placed.at));

        // By someone else's change, and what follows changes nothing of it.
        let mut out = group(&[1, 2, 3]);
        remove(&mut out, 3);
        let gone = past(&out, 3).unwrap();
        assert_eq!((gone.how, gone.copy, gone.keeps, gone.answered), (How::Removed, true, true, 0));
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
        // The last person leaves: the team ends with them, and nobody is left to ask.
        let mut alone = group(&[1, 2]);
        change(&mut alone, teams::Act::Leave, 2, &[2], 2);
        change(&mut alone, teams::Act::Leave, 1, &[1], 1);
        let last = past(&alone, 1).unwrap();
        assert_eq!((last.how, last.ask.len(), last.homes.len()), (How::Ended, 0, 2));
        assert_eq!(past(&alone, 2).unwrap().how, How::Left);
    }

    #[test]
    fn a_device_that_holds_a_newer_home_does_nothing_until_it_reads_why() {
        let mut out = group(&[1, 2, 3]);
        remove(&mut out, 3);
        let gone = past(&out, 3).unwrap();
        let team = team_of(&out);
        let home = |generation, cause: &str| crate::team_home::Secrets { cause: cause.into(), ..crate::team_home::Secrets::new(&team, generation) };
        let mut held = Held { team: team.clone(), generations: vec![home(1, &team)], ..Default::default() };
        assert!(newer_homes(&gone, &held, &[]).is_empty());
        held.generations.push(home(2, &gone.change));
        assert_eq!(newer_homes(&gone, &held, &[]), [gone.change.clone()], "the home made for their own removal: they are in the team again, and it has not read here yet");
        assert!(newer_homes(&gone, &held, &[gone.change.clone()]).is_empty(), "a home whose change lost its place is no newer one");
        // "Remove now" covers what was on the screen, and nothing that came after.
        let why = |of: &[&str]| of.iter().map(|why| why.to_string()).collect::<BTreeSet<String>>();
        let (seen, none) = (Shown { newer: why(&["key"]), ..Default::default() }, Shown::default());
        assert_eq!(Waiting { newer: why(&["key"]), now: Some(none.clone()), ..waiting(gone.clone()) }.wait(NOW + 90 * DAY_MS), Wait::Newer);
        assert_eq!(Waiting { newer: why(&["key"]), now: Some(seen.clone()), ..waiting(gone.clone()) }.wait(NOW), Wait::Due);
        assert_eq!(Waiting { newer: why(&["key", "invite 7"]), now: Some(seen), ..waiting(gone.clone()) }.wait(NOW), Wait::Newer, "accepted since");
        // A second history, or another one by the same person, was not on the screen.
        let sent = |at: u64| Told { at, history: History::default() };
        let mut one = Waiting { told: [(did(1), sent(5))].into(), doubt: Some(did(1)), ..waiting(gone.clone()) };
        one.now = Some(one.shown());
        assert_eq!(one.wait(NOW), Wait::Due);
        for (by, at) in [(2, 5), (1, 6)] {
            let mut more = one.clone();
            more.told.insert(did(by), sent(at));
            assert_eq!(more.wait(NOW), Wait::Doubt { by: did(1) });
        }
        let by = |who: u8| Some(did(who));
        let said = |shown: Shown, withdrawn: Option<String>, doubt: Option<String>| Waiting { now: Some(shown), withdrawn, doubt, ..waiting(gone.clone()) };
        assert_eq!(said(none.clone(), by(1), None).wait(NOW), Wait::Withdrawn { by: did(1) });
        assert_eq!(said(Shown { withdrawn: by(1), ..none.clone() }, by(1), None).wait(NOW), Wait::Due);
        assert_eq!(said(none.clone(), None, by(2)).wait(NOW), Wait::Doubt { by: did(2) });
        assert!(said(none.clone(), None, by(2)).asks(NOW), "and it asks again");
        assert_eq!(said(Shown { doubt: by(2), ..none.clone() }, None, by(2)).wait(NOW), Wait::Due);
        assert_eq!(said(Shown { doubt: by(2), ..none }, None, by(1)).wait(NOW), Wait::Doubt { by: did(1) });
    }

    #[test]
    fn a_wait_takes_its_days_and_an_answer_and_a_clock_that_goes_back_ends_none() {
        let mut out = group(&[1, 2, 3]);
        remove(&mut out, 3);
        let gone = past(&out, 3).unwrap();
        let mut one = waiting(gone.clone());
        assert_eq!(one.wait(NOW), Wait::Days { until: NOW + DAY_MS });
        assert!(!one.asks(NOW + DAY_MS - 1) && one.asks(NOW + DAY_MS), "asked once the days are over");
        // A change dated later than this device saw it: its clock was behind.
        let dated = |at: u64, placed: u64| Waiting { past: Past { at, placed, ..one.past.clone() }, ..one.clone() }.wait(NOW);
        assert_eq!(dated(NOW + 40 * DAY_MS, 0), Wait::Days { until: NOW + 41 * DAY_MS }, "as the nodes say");
        assert_eq!(dated(0, NOW + 9 * DAY_MS), Wait::Days { until: NOW + 10 * DAY_MS });
        assert_eq!(dated(0, u64::MAX), Wait::Days { until: NOW + 31 * DAY_MS }, "its writer puts it off a month at most");
        one.asked_now(question("first", NOW));
        // Less and less often, and the last few questions are still known.
        let mut often = one.clone();
        let mut at = NOW;
        for days in [1, 2, 4, 8, 16, 32, 32] {
            assert!(!often.asks(at + days * DAY_MS - 1) && often.asks(at + days * DAY_MS), "{days}");
            at += days * DAY_MS;
            often.asked_now(question(&format!("at {days}"), at));
        }
        assert_eq!(often.questions.len(), QUESTIONS_KEPT);
        assert_eq!(one.wait(NOW + DAY_MS), Wait::Answer { since: Some(NOW) });
        // An answer from before the days were over is none: here the clock was set forward since.
        one.heard = Some(Heard { by: did(1), at: NOW + DAY_MS - 1 });
        assert_eq!(one.wait(NOW + DAY_MS - 1), Wait::Days { until: NOW + DAY_MS }, "an answer does not shorten the days");
        assert!(one.wait(NOW + DAY_MS) == Wait::Answer { since: Some(NOW) } && one.asks(NOW + DAY_MS));
        one.heard = Some(Heard { by: did(1), at: NOW + DAY_MS });
        assert_eq!(one.wait(NOW + DAY_MS), Wait::Due);
        // Off for months: the answer is old, and it asks again.
        assert_eq!(one.wait(NOW + 90 * DAY_MS), Wait::Answer { since: Some(NOW) });
        assert!(one.asks(NOW + 90 * DAY_MS));
        // The clock went back behind the answer, and behind the start.
        assert_eq!(one.wait(NOW + 999), Wait::Days { until: NOW + DAY_MS });
        assert_eq!(one.wait(NOW - 50 * DAY_MS), Wait::Days { until: NOW + DAY_MS });

        // Someone says otherwise: in doubt, whoever else said it stands, and it asks on.
        let doubt = Waiting { doubt: Some(did(2)), ..one.clone() };
        assert!(doubt.wait(NOW + DAY_MS) == Wait::Doubt { by: did(2) } && doubt.asks(NOW + DAY_MS));
        // What was written down here could not be read: only their own yes.
        let unsure = Waiting { unsure: true, ..one.clone() };
        assert!(unsure.wait(NOW + DAY_MS) == Wait::Yes && !unsure.asks(NOW + DAY_MS));
        // Nothing comes off by the agreement: nothing to wait or ask for.
        let nothing = looked(None, Some(Past { keeps: true, ..gone.clone() }), false, NOW).unwrap();
        assert!(nothing.wait(NOW + 90 * DAY_MS) == Wait::Nothing && !nothing.asks(NOW));

        // By hand: now, or never. "Keep everything" goes before "now".
        assert_eq!(Waiting { now: Some(Shown::default()), ..waiting(gone.clone()) }.wait(NOW), Wait::Due);
        let kept = Waiting { now: Some(Shown::default()), keep: true, ..one.clone() };
        assert!(kept.wait(NOW + DAY_MS) == Wait::Kept && !kept.asks(NOW + 90 * DAY_MS));
        // An app waits for the answer: asked again after a day, however often it was.
        let often = Waiting { asked: 9, heard: None, ..one.clone() };
        assert!(!often.asks(NOW + 2 * DAY_MS) && Waiting { wanted: Some(NOW + DAY_MS), ..often.clone() }.asks(NOW + 2 * DAY_MS));
        assert!(!Waiting { wanted: Some(NOW - WANTED_MS), ..often }.asks(NOW + 2 * DAY_MS), "an app that was not opened for a month");
        // Leave pressed here: no days, and still an answer.
        let mut left = group(&[1, 2, 3]);
        change(&mut left, teams::Act::Leave, 3, &[3], 3);
        let gone_by_self = past(&left, 3).unwrap();
        let pressed = looked(None, Some(Past { keeps: false, ..gone_by_self.clone() }), true, NOW).unwrap();
        assert_eq!((pressed.wait(NOW), waiting(gone_by_self).wait(NOW)), (Wait::Answer { since: None }, Wait::Days { until: NOW + DAY_MS }));
        // What was added last may have reached nobody: a day, unless the app
        // says the team has it, or the person said "now".
        assert_eq!(pressed.departure(NOW, true).unless_shared, Some(NOW + DAY_MS));
        assert_eq!(pressed.departure(NOW + DAY_MS, true).unless_shared, None);
        assert_eq!(Waiting { now: Some(Shown::default()), ..pressed.clone() }.departure(NOW, true).unless_shared, None);
        let lost = Waiting { lost: vec!["lost".into()], ..waiting(gone.clone()) }.departure(NOW, true);
        assert_eq!((lost.unless_shared, lost.homes.last().map(String::as_str)), (None, Some("lost")));
        // The Vault does its own part when it is due, and not before this
        // device caught up; the saves a day after Leave was pressed.
        let heard = Waiting { heard: Some(Heard { by: did(1), at: NOW }), ..pressed.clone() };
        assert_eq!(pressed.to_let_go(NOW, true), None);
        assert_eq!(heard.to_let_go(NOW, false), None);
        assert_eq!(heard.to_let_go(NOW, true), None, "the keys are the other devices' too: their day");
        // An answer from yesterday lets an app act, and not the Vault: it asks again first.
        let later = NOW + DAY_MS;
        assert!(heard.departure(later, true).wait == Wait::Due && heard.to_let_go(later, true).is_none() && heard.asks(later));
        let week = NOW + ASKED_LONG_MS;
        let slow = Waiting { heard: Some(Heard { by: did(1), at: week - DAY_MS }), ..heard.clone() };
        assert!(slow.to_let_go(week, true).is_some() && slow.to_let_go(week - 1, true).is_none(), "asked for a week");
        let again = Waiting { heard: Some(Heard { by: did(1), at: later }), questions: vec![question("again", later)], asked: 2, ..heard.clone() };
        let going = again.to_let_go(later, true).unwrap();
        assert!(going.saves && !going.gone && !going.runs_on && !again.asks(later + FRESH_MS + 1));
        // "Remove now" needs neither. With no word from the team the homes
        // run on and it is asked on, for a while.
        let now = Waiting { now: Some(Shown::default()), ..pressed.clone() };
        assert!(now.to_let_go(NOW, true).unwrap().runs_on);
        let by_hand = Waiting { gone: Some(NOW), ..now };
        assert!(by_hand.asks(NOW) && by_hand.runs_on(NOW + RUNS_ON_MS - 1) && !by_hand.runs_on(NOW + RUNS_ON_MS));
        assert!(!Waiting { heard: heard.heard.clone(), ..by_hand.clone() }.runs_on(NOW) && by_hand.wait(NOW + 900 * DAY_MS) == Wait::Due);
        // Done: it stays due. An app that asks long after has the team asked
        // once more, and waits two days for what it says.
        let done = Waiting { gone: Some(later), ..again };
        assert!(done.wait(later + DAY_MS) == Wait::Due && !done.asks(later + DAY_MS));
        let long = later + 400 * DAY_MS;
        assert!(done.wait(long) == Wait::Answer { since: None } && !done.asks(long), "no app wants to know");
        let mut wants = Waiting { wanted: Some(long), ..done.clone() };
        assert!(wants.asks(long));
        wants.asked_now(question("long after", long));
        assert!(wants.wait(long + 1) == Wait::Answer { since: Some(long) } && !wants.asks(long + DAY_MS) && wants.wait(long + 2 * DAY_MS) == Wait::Due);
        assert_eq!(Waiting { heard: Some(Heard { by: did(1), at: long + 1 }), ..wants.clone() }.wait(long + 1), Wait::Due);
        assert_eq!(Waiting { doubt: Some(did(1)), ..wants }.wait(long + 2 * DAY_MS), Wait::Doubt { by: did(1) });
        // Not once they may be in the team again; a key that comes back goes again either way.
        assert!(done.to_let_go(long, true).unwrap().saves && !done.to_let_go(long, false).unwrap().saves);
        let maybe = Waiting { newer: ["key".to_string()].into(), ..done.clone() };
        assert!(maybe.wait(later) == Wait::Newer && !maybe.to_let_go(later, true).unwrap().saves);
        assert_eq!(Waiting { keep: true, ..done }.to_let_go(later, true), None);
        // No more is saved of it, unless this device was off and may not know.
        assert!(pressed.departure(NOW, true).closes_saves() && waiting(gone.clone()).departure(NOW, true).closes_saves());
        assert!(!pressed.departure(NOW, false).closes_saves());
        assert!(!nothing.departure(NOW, true).closes_saves() && !kept.departure(NOW, true).closes_saves());
        // No word from the mailbox for a while: asleep, or no network.
        let last = (did(3), NOW);
        let at = |now: u64| hears(Some(&last), &did(3), now);
        assert!(at(NOW + AWAY_MS) && !at(NOW + AWAY_MS + 1) && !at(NOW - AWAY_MS - 1) && !hears(None, &did(3), NOW));
        assert!(!hears(Some(&last), &did(1), NOW), "another identity was open");
        // A removal is never one's own, whatever is written down.
        assert_eq!(Waiting { pressed: true, ..waiting(gone.clone()) }.wait(NOW), Wait::Days { until: NOW + DAY_MS });
        // The team ended: a week. Nobody left to ask: only the person's yes.
        let ended = waiting(Past { how: How::Ended, ..gone.clone() });
        assert_eq!(ended.wait(NOW), Wait::Days { until: NOW + 7 * DAY_MS });
        assert!(!ended.asks(NOW + 7 * DAY_MS - 1) && ended.asks(NOW + 7 * DAY_MS));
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
        assert_eq!(says(1, 9, "not here"), Reply::Nothing, "nor is their question left waiting");

        // A computer that keeps copies knows a change by its hash, and an AI
        // may: neither is told anything of the team.
        let mut helped = group(&[1, 2, 3]);
        let (keeper, ai) = (7, 8);
        let hash = read(&helped).0.state.rules.hash.clone();
        change(&mut helped, teams::Act::Add { member: did(keeper), kind: teams::Kind::Keeper, roles: Vec::new(), answers_to: None, answers_to_role: None, until: None, agreement: hash }, 1, &[1], 1);
        remove(&mut helped, 3);
        let (mut theirs, times) = read(&helped);
        // A group's own agreement has no role an AI can hold, so one is put in by hand.
        let as_ai = teams::Member { did: did(ai), kind: teams::Kind::Ai, answers_to: Some(did(1)), ..theirs.state.member(&did(keeper)).expect("the one that keeps copies is in").clone() };
        theirs.state.members.push(as_ai);
        assert_eq!(theirs.state.members.len(), 4);
        for who in [keeper, ai] {
            for applied in &theirs.applied {
                assert_eq!(reply(&helped, &theirs, &times, &did(1), &did(who), &applied.hash, &NONE), Reply::Nothing);
            }
        }

        // Whose questions are worth reading the history for: nobody is missed.
        let all = ever_in(&helped, &theirs, &NONE);
        assert!([1, 2, 3, keeper, ai].iter().all(|who| all.contains(&did(*who))) && !all.contains(&did(9)));

        let (nonce, device) = ("ab".repeat(32), "cd".repeat(32));
        let mut one = waiting(past(&out, 3).unwrap());
        one.asked_now(question(&nonce, NOW));
        let about = asked(&one, &nonce, &device);
        // The question reads for the member, signed by the one who asks.
        let asks = |at: u64, by: u8| with_asked(ASK_KIND, &about, json!({ "signed": sign(by, &ask_text(&about, &did(by), at), at).to_value() }));
        assert_eq!(read_question(&asks(NOW, 3), &did(1), NOW, &NONE), Some((about.clone(), did(3), NOW)));
        assert_eq!(read_question(&asks(NOW, 1), &did(1), NOW, &NONE), None, "their own");
        assert_eq!(read_question(&asks(NOW, 3), &did(1), NOW + ASK_OPEN_MS + 1, &NONE), None, "too old");
        assert_eq!(read_question(&asks(NOW + AHEAD_MS + 1, 3), &did(1), NOW, &NONE), None);
        let mut bent = asks(NOW, 3);
        bent["change"] = json!("another");
        assert_eq!(read_question(&bent, &did(1), NOW, &NONE), None);

        let answer = |about: &Asked, by: u8, to: u8| with_asked(ANSWER_KIND, about, json!({ "signed": sign(by, &stands_text(about, &did(to), &did(by), NOW), NOW).to_value() }));
        let heard = |mail: &Value| {
            let (asked, by, _, history) = read_answer(mail, &did(3), NOW, &NONE)?;
            asked_at(&one, &asked, &by, &device).map(|at| (at, by, history))
        };
        assert_eq!(heard(&answer(&about, 1, 3)), Some((NOW, did(1), None)));
        // By a device of theirs the team knows, and not by their identity's key alone.
        let alone = with_asked(ANSWER_KIND, &about, json!({ "signed": crate::team_home::tests::sign_with_identity_alone(1, &stands_text(&about, &did(3), &did(1), NOW), NOW).to_value() }));
        let by_theirs = |mail: &Value, otherwise: bool| answered_by(&record.state, mail, &about, &did(3), otherwise);
        assert!(by_theirs(&answer(&about, 1, 3), false) && !by_theirs(&answer(&about, 1, 3), true) && !by_theirs(&alone, false));
        assert!(record.state.keys_of(&did(9)).is_none(), "nobody the team knows: left for later");
        assert_eq!(heard(&answer(&about, 1, 2)), None, "said to someone else");
        assert_eq!(heard(&answer(&about, 9, 3)), None, "by someone who is not in the team");
        assert_eq!(heard(&answer(&about, 3, 3)), None, "by themselves");
        assert_eq!(heard(&answer(&Asked { nonce: "ef".repeat(32), ..about.clone() }, 1, 3)), None, "an answer to another question");
        assert_eq!(heard(&answer(&Asked { device: "ef".repeat(32), ..about.clone() }, 1, 3)), None, "to another device");
        // The question's own signature is no answer.
        let mut passed = asks(NOW, 1);
        passed["kind"] = json!(ANSWER_KIND);
        assert_eq!(heard(&passed), None);
        // "It stands" with a history put beside it is not what was signed.
        let mut beside = answer(&about, 1, 3);
        beside["history"] = serde_json::to_value(History::of(&out, &record).unwrap()).unwrap();
        assert_eq!(heard(&beside), None);
        // An answer is as old as it says, whenever it came: one that lay in
        // the mailbox is asked for again, one given a week after its
        // question is as good as any.
        let mut later = one.clone();
        later.asked_now(question(&"ef".repeat(32), NOW + 25 * DAY_MS));
        let went_out = asked_at(&later, &about, &did(1), &device).unwrap();
        assert_eq!(went_out, NOW);
        let here = NOW + 25 * DAY_MS;
        for (said, counts) in [(NOW, false), (here - 3 * DAY_MS, false), (here - DAY_MS, true), (here + AHEAD_MS, true), (NOW - DAY_MS, false)] {
            let mut later = later.clone();
            assert!(take_in(&mut later, did(1), given_at(went_out, said, here), None, &did(3), &NONE));
            assert_eq!(later.wait(here) == Wait::Due, counts, "{said}");
        }
    }

    #[test]
    fn a_history_that_says_otherwise_withdraws_it_and_goes_no_further_than_is_theirs() {
        let start = strict(&[1, 2, 3]);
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
        assert!(take_in(&mut told, did(1), NOW, Some(*history), &did(3), &NONE));
        let withdrawn = weighed(Some(told), &mine, &record, &known, &did(3), &[], NOW + DAY_MS, &NONE).unwrap();
        assert_eq!(withdrawn.wait(NOW + 90 * DAY_MS), Wait::Withdrawn { by: did(1) });
        assert_eq!(withdrawn.seen, NOW);
        assert!(withdrawn.asks(NOW + DAY_MS), "and it goes on asking now and then");
        // A history that adds nothing is not kept, nor one that does not read.
        let mut same = first.clone();
        assert!(!take_in(&mut same, did(1), NOW, Some(History::of(&mine, &record).unwrap()), &did(3), &NONE) && !take_in(&mut same, did(1), NOW, Some(History::default()), &did(3), &NONE));
        assert!(same.told.is_empty());
        same.told.insert(did(1), Told { at: NOW, history: History::of(&mine, &record).unwrap() });
        let same = weighed(Some(same), &mine, &record, &known, &did(3), &[], NOW + DAY_MS, &NONE).unwrap();
        assert_eq!((same.withdrawn.clone(), same.doubt.clone(), same.wait(NOW + DAY_MS)), (None, None, Wait::Answer { since: None }));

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
        // A note on what came after names it, so it is kept back too.
        let last = teams::Head { team: team_of(&both), number: theirs.state.number, head: theirs.state.head.clone(), signed: sign(1, &teams::head_text(&team_of(&both), theirs.state.number, &theirs.state.head, &did(1), NOW), NOW) };
        both.heads.push(last);
        let Reply::Otherwise(history) = reply(&both, &theirs, &times, &did(1), &did(3), &gone, &NONE) else { panic!("by another change") };
        assert_eq!(history.entries.len(), 1, "nothing of what the team did after they went");
        assert!(history.heads.is_empty() && history.timed.is_empty());
        let (record, known) = read(&lost);
        let mut one = weighed(None, &lost, &record, &known, &did(3), &[], NOW, &NONE).unwrap();
        assert_eq!(one.past.change, gone);
        one.told.insert(did(1), Told { at: NOW, history: *history });
        let moved = weighed(Some(one), &lost, &record, &known, &did(3), &[], NOW + DAY_MS, &NONE).unwrap();
        assert_eq!((moved.past.change, moved.seen, moved.withdrawn, moved.doubt), (stands, NOW + DAY_MS, None, None));
    }

    #[test]
    fn what_stays_by_the_history_held_here_stays_whatever_was_sent() {
        // By what is held here it all stays; what came says another change did it.
        let start = group(&[1, 2, 3]);
        let mut mine = start.clone();
        remove(&mut mine, 3);
        let (record, known) = read(&mine);
        let first = weighed(None, &mine, &record, &known, &did(3), &[], NOW, &NONE).unwrap();
        assert!(first.past.keeps && first.past.copy);
        let mut back = mine.clone();
        add(&mut back, 3);
        change(&mut back, teams::Act::Leave, 3, &[3], 3);
        let (theirs, _) = read(&back);
        let mut told = first.clone();
        told.told.insert(did(1), Told { at: NOW, history: History::of(&back, &theirs).unwrap() });
        let moved = weighed(Some(told), &mine, &record, &known, &did(3), &[], NOW + DAY_MS, &NONE).unwrap();
        assert_ne!(moved.past.change, first.past.change);
        assert!(moved.past.keeps && moved.past.copy);
    }

    #[test]
    fn someone_who_says_otherwise_and_is_not_borne_out_leaves_it_in_doubt_until_they_say_it_stands() {
        let start = strict(&[1, 2, 3]);
        let mut mine = start.clone();
        remove(&mut mine, 3);
        // By another's history the same point has another change, and 3 is in the team.
        let mut theirs = start.clone();
        change(&mut theirs, teams::Act::Leave, 2, &[2], 2);
        let removal = mine.entries[0].hash();
        // Here two people stand behind the removal.
        for voucher in [1, 2] {
            mine.heads.push(teams::Head { team: team_of(&mine), number: 1, head: removal.clone(), signed: sign(voucher, &teams::head_text(&team_of(&mine), 1, &removal, &did(voucher), NOW), NOW) });
        }
        let (record, known) = read(&mine);
        let mut one = weighed(None, &mine, &record, &known, &did(3), &[], NOW, &NONE).unwrap();
        let (other, _) = read(&theirs);
        assert!(take_in(&mut one, did(1), NOW, Some(History::of(&theirs, &other).unwrap()), &did(3), &NONE));
        assert!(take_in(&mut one, did(2), NOW, None, &did(3), &NONE));
        let mut one = weighed(Some(one), &mine, &record, &known, &did(3), &[], NOW + DAY_MS, &NONE).unwrap();
        assert_eq!((one.past.change.clone(), one.wait(NOW + DAY_MS)), (removal, Wait::Doubt { by: did(1) }));
        // What they said before that does not take it back, whoever leaves it
        // in the mailbox again; what they say after it does, and then the
        // history from before counts no more.
        assert!(!take_in(&mut one, did(1), NOW - 1, None, &did(3), &NONE) && !take_in(&mut one, did(1), NOW, None, &did(3), &NONE));
        assert_eq!(one.told.len(), 1);
        assert!(take_in(&mut one, did(1), NOW + DAY_MS, None, &did(3), &NONE));
        assert!(!take_in(&mut one, did(1), NOW, Some(History::of(&theirs, &other).unwrap()), &did(3), &NONE) && one.told.is_empty());
        let one = weighed(Some(one), &mine, &record, &known, &did(3), &[], NOW + DAY_MS, &NONE).unwrap();
        assert_eq!(one.wait(NOW + DAY_MS), Wait::Due);

        // What someone sends carries who stands behind it, so both settle it alike.
        let (record, known) = read(&mine);
        let Reply::Otherwise(sent) = reply(&mine, &record, &known, &did(1), &did(2), &record.applied[0].hash, &NONE) else { panic!("2 is in the team") };
        assert_eq!(sent.heads.len(), 2);
    }

    #[test]
    fn what_was_said_to_keep_outlives_another_departure_and_a_lost_file() {
        let mut out = group(&[1, 2, 3]);
        let team = team_of(&out);
        remove(&mut out, 3);
        let went = past(&out, 3).unwrap();
        let mut book = Book { version: BOOK_VERSION, ..Default::default() };
        let keep = Keep { on: true, change: went.change.clone(), at: NOW };
        let home = crate::team_home::Secrets::new(&team, 1);
        book.keeps.insert(team.clone(), Kept { keep: keep.clone(), homes: vec![home.clone()] });
        let written = |book: &Book| Some(serde_json::to_vec(book).unwrap());
        assert_eq!(book_of(written(&book)), Some(book.clone()));
        assert_eq!(book_of(Some(b"{}".to_vec())), Some(Book::default()));
        // One that can't be opened or read: nothing goes by itself. One a later Vault wrote is left alone.
        for bad in [None, Some(b"not it".to_vec()), Some(br#"{"version":1,"waiting":7}"#.to_vec())] {
            assert_eq!(book_of(bad), Some(Book { unsure: true, ..Default::default() }));
        }
        assert_eq!(book_of(Some(br#"{"version":2,"waiting":7}"#.to_vec())), None);

        // Gone: it stands. In the team by a history from before they went: it
        // stands too. They went and are in the team again: it is over.
        let before = group(&[1, 2, 3]);
        let mut held = Held { team: team.clone(), keep: Some(keep.clone()), ..Default::default() };
        assert!(!keep_ends(&mut held, &read(&out).0, &did(3)) && !keep_ends(&mut held, &read(&before).0, &did(3)));
        // Another device wrote over it: put back, with the key this one had.
        let mut over = Held { team: team.clone(), ..Default::default() };
        assert!(settled(&mut book, &mut over, NOW) && over.keeps_all() && over.generations == [home.clone()]);
        assert!(!settled(&mut book, &mut over, NOW), "and nothing more to say");
        let mut back = out.clone();
        add(&mut back, 3);
        assert!(keep_ends(&mut over, &read(&back).0, &did(3)) && !over.keeps_all());
        assert!(!settled(&mut book, &mut over, NOW) && book.keeps[&team].homes.is_empty());
        // The word given last, on whichever device.
        held.keep = Some(Keep { at: NOW + 9, ..keep.clone() });
        assert!(!settled(&mut book, &mut held, NOW) && held.keeps_all() && book.keeps[&team].keep.on);

        // It counts at once for what waits here, over an earlier "Remove now".
        book.waiting.insert(team.clone(), Waiting { now: Some(Shown::default()), ..waiting(went.clone()) });
        let mut same = held.clone();
        settled(&mut book, &mut same, NOW);
        assert!(book.keeps_all(&team) && book.waiting[&team].keep && book.waiting[&team].now.is_none());
        // One dated far ahead is not heard, and what is said after it counts.
        let far = Keep { on: false, at: u64::MAX, change: went.change.clone() };
        let mut other = Held { team: team.clone(), keep: Some(far.clone()), ..Default::default() };
        assert!(settled(&mut book, &mut other, NOW) && other.keeps_all() && book.waiting[&team].keep);
        let mut ended = far;
        ended.on = true;
        ended.ends();
        assert!(!ended.on && ended.at == u64::MAX);
        // The end of an earlier word does not end a later one.
        let mut early = Held { team: team.clone(), keep: Some(keep.clone()), ..Default::default() };
        assert!(keep_ends(&mut early, &read(&back).0, &did(3)) && early.keep.as_ref().is_some_and(|keep| keep.at == NOW + 1));
        assert!(settled(&mut book, &mut early, NOW) && early.keeps_all());

        // Said about a leaving that was not theirs, and then they pressed
        // Leave themselves. Pressing ends nothing: it may be refused. Once
        // theirs is what waits, the earlier word does not hold it, and it
        // ends when that is due, here and in the record.
        let mut gone = group(&[1, 2, 3]);
        change(&mut gone, teams::Act::Leave, 3, &[3], 3);
        let theirs = past(&gone, 3).unwrap();
        let word = Keep { on: true, change: "another".into(), at: NOW - DAY_MS };
        let mut mine = Held { team: team.clone(), generations: vec![home.clone()], keep: Some(word.clone()), ..Default::default() };
        let mut book = Book { version: BOOK_VERSION, pressed: [(theirs.proposal.clone(), NOW)].into(), ..Default::default() };
        earlier_ends(&book, &mut mine, NOW);
        assert!(mine.keeps_all(), "nothing waits: a refused Leave ends no word");
        settled(&mut book, &mut mine, NOW);
        assert!(mine.keeps_all() && book.keeps_all(&team) && mine.generations == [home.clone()]);
        let waits = |pressed: bool| Waiting { pressed, ..waiting(theirs.clone()) };
        assert!(!waits(true).kept_by(Some(&word)) && waits(false).kept_by(Some(&word)), "only where it was pressed here");
        assert!(waits(true).kept_by(Some(&Keep { at: NOW + 1, ..word.clone() })) && waits(true).kept_by(Some(&Keep { change: theirs.change.clone(), ..word.clone() })), "said since, or about this one");
        assert!(Waiting { pressed: true, ..waiting(went.clone()) }.kept_by(Some(&word)), "a removal is never one's own");
        book.waiting.insert(team.clone(), waits(false));
        earlier_ends(&book, &mut mine, NOW);
        assert!(mine.keeps_all());
        book.waiting.insert(team.clone(), waits(true));
        settled(&mut book, &mut mine, NOW);
        assert!(mine.keeps_all() && !book.waiting[&team].keep, "it stands until the leaving is due, and does not hold it");
        earlier_ends(&book, &mut mine, NOW);
        assert!(mine.keep == Some(Keep { on: false, at: word.at + 1, ..word.clone() }));
        settled(&mut book, &mut mine, NOW);
        assert!(!mine.keeps_all() && !book.keeps_all(&team));
        // The record's later word counts before it is written down here.
        let heard = Held { team: team.clone(), keep: Some(Keep { at: NOW, ..word.clone() }), ..Default::default() };
        assert!(Book::default().said(&heard, NOW).is_some_and(|keep| keep.on) && book.said(&heard, NOW).is_some_and(|keep| keep.on));

        // A pressed leaving: until it is waited for, lost its place, or is long ago.
        let mut left = group(&[1, 2, 3]);
        change(&mut left, teams::Act::Leave, 3, &[3], 3);
        let own = past(&left, 3).unwrap();
        let pressed = Book { pressed: [(own.proposal.clone(), NOW)].into(), ..Default::default() };
        let after = |mut book: Book, record: &teams::Record, now: u64| {
            book.let_go(&team, record, now);
            !book.pressed.is_empty()
        };
        assert!(after(pressed.clone(), &read(&before).0, NOW + DAY_MS) && after(pressed.clone(), &read(&left).0, NOW));
        assert!(!after(pressed.clone(), &read(&before).0, NOW + PRESSED_KEPT_MS));
        let waits = Waiting { pressed: true, ..waiting(own.clone()) };
        assert!(!after(Book { waiting: [(team.clone(), waits)].into(), ..pressed.clone() }, &read(&left).0, NOW));
        let mut both = out.clone();
        both.entries.extend(left.entries.clone());
        let record = read(&both).0;
        let went_first = record.applied[0].entry.proposal.hash() != own.proposal;
        assert_eq!(after(pressed, &record, NOW), !went_first);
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
        let some = whom(&many, b"a nonce", None);
        let once: std::collections::BTreeSet<_> = some.iter().collect();
        assert_eq!((some.len(), once.len()), (MAX_ASKED, MAX_ASKED));
        assert_ne!(some, whom(&many, b"another", None));
        assert_eq!((whom(&many[..3], b"x", None).len(), whom(&[], b"x", None).len()), (3, 0));
        // Whoever said otherwise is always among them, once.
        for who in &many {
            let some = whom(&many, b"a nonce", Some(who));
            assert!(some[0] == who && some.iter().filter(|did| **did == who).count() == 1 && some.len() == MAX_ASKED);
        }
        assert_eq!(whom(&many, b"a nonce", Some("nobody here")), whom(&many, b"a nonce", None));

        let mut given = Vec::new();
        assert!((0..ANSWERS_AN_HOUR).all(|_| may_answer(&mut given, "a", "t", NOW)));
        assert!(!may_answer(&mut given, "a", "t", NOW) && may_answer(&mut given, "b", "t", NOW) && may_answer(&mut given, "a", "t", NOW + 60 * 60 * 1000));
        // And one team so often, whoever asks.
        let mut given = Vec::new();
        assert_eq!((0..200).filter(|n| may_answer(&mut given, &format!("person {n}"), "t", NOW)).count(), ANSWERS_A_TEAM);
        assert!(may_answer(&mut given, "a", "another team", NOW));
    }
}
