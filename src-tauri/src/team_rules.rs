//! A team's rules as sentences, and the templates a team starts from.
//!
//! The words a person reads about a team are made here from the rules the
//! library read, never taken from the words written beside them in the
//! agreement: a document from another program could say one thing in its
//! words and another in its rules. The same sentences are what this Vault
//! writes into a new version of the agreement, so the page and the signed
//! words are one thing.

use flowsta_agreements::{Needed, Share};
use flowsta_teams as teams;
use serde::Serialize;
use serde_json::{json, Value};
use teams::{Added, Asking, End, IfSomeoneCannotAct, Life, Look, May, Objection, Rights, Rules, StepOf, Term, TermLength, Then, WhoMayPause};

/// One rule of a team as a sentence, with the name the page and a change
/// know it by.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct Sentence {
    pub id: String,
    pub says: String,
}

/// One rule of a team as a label and a few words: what a page shows
/// first, before anyone opens the full sentences. `id` is its sentence's.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct Fact {
    pub id: String,
    pub label: &'static str,
    pub short: String,
}

/// The few rules a page shows first: who runs the team, what inviting,
/// removing and changing the agreement take, and whether a change is
/// shown to the team before it is made. Each says in a few words what
/// its sentence says in full.
pub(crate) fn facts(rules: &Rules) -> Vec<Fact> {
    let mut all = Vec::new();
    let (run, everyone) = holders(rules, May::ChangeAgreement);
    all.push(Fact { id: "run".into(), label: "Who runs it", short: if run.is_empty() { "Nobody".into() } else if everyone { "Everyone in the team".into() } else { format!("Whoever holds the role {}", list(&run)) } });
    if let Some(who) = &rules.who_can_be {
        let again = who.again_every_months.map(|months| format!(" (looked at again every {})", months_words(months))).unwrap_or_default();
        all.push(Fact { id: "who_can_be".into(), label: "Who can be a member", short: format!("{}{again}", who.says) });
    }
    for (id, label, may) in [("needed.add_member", "Inviting someone", May::AddMember), ("needed.remove_member", "Removing someone", May::RemoveMember), ("needed.change_agreement", "Changing this agreement", May::ChangeAgreement)] {
        let (held, everyone) = holders(rules, may);
        if let Some(path) = rules.path(may.as_str()) {
            let short = join_steps(&path.steps.iter().map(|step| step_words(step, true)).collect::<Vec<_>>());
            all.push(Fact { id: id.into(), label, short: format!("{}{}", short[..1].to_uppercase(), &short[1..]) });
            continue;
        }
        let Some(needed) = rules.needed(may).filter(|_| !held.is_empty()) else { continue };
        let role = list(&held);
        let short = match (needed, everyone) {
            (Needed::Count(1), true) => "Any one person".to_string(),
            (Needed::Count(1), false) => format!("Anyone with the role {role}"),
            (Needed::Count(count), true) => format!("{count} people in the team"),
            (Needed::Count(count), false) => format!("{count} of those with the role {role}"),
            (Needed::All, true) => "Everyone in the team".to_string(),
            (Needed::All, false) => format!("Everyone with the role {role}"),
            (Needed::Share(share), everyone) => {
                let words = share_words(share);
                let words = format!("{}{}", words[..1].to_uppercase(), &words[1..]);
                if everyone { format!("{words} of the team") } else { format!("{words} of those with the role {role}") }
            }
        };
        all.push(Fact { id: id.into(), label, short });
    }
    all.push(Fact {
        id: "objection".into(),
        label: "Before a change",
        short: match rules.objection {
            Objection::Said => "Made as soon as enough have signed".into(),
            Objection::Holds { notice_days, .. } | Objection::Stops { notice_days } => format!("Shown to the team for {notice_days} {}", if notice_days == 1 { "day" } else { "days" }),
        },
    });
    if let Some(notice) = &rules.leave_notice {
        all.push(Fact { id: "leave_notice".into(), label: "Before leaving", short: format!("{} {} of notice", notice.days, if notice.days == 1 { "day" } else { "days" }) });
    }
    if rules.team_ends != teams::TeamEnds::default() {
        let on = rules.team_ends.on.map(|on| format!("After {}", moment_words(on)));
        let below = rules.team_ends.below.map(|(people, _)| format!("With fewer than {people} people"));
        all.push(Fact { id: "team_ends".into(), label: "The team ends", short: [on, below].into_iter().flatten().collect::<Vec<_>>().join(", or ") });
    }
    if let Some(tie) = &rules.tie_breaker {
        all.push(Fact { id: "tie_breaker".into(), label: "A tie", short: format!("Settled by one person after {} {}", tie.after_days, if tie.after_days == 1 { "day" } else { "days" }) });
    }
    if let Some(days) = rules.removal_notice {
        all.push(Fact { id: "removal_notice".into(), label: "Before a removal", short: format!("Shown to the team for {days} {}", if days == 1 { "day" } else { "days" }) });
    }
    all
}

pub(crate) fn list(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => role_says(one),
        [most @ .., last] => format!("{} or {}", most.iter().map(|word| role_says(word)).collect::<Vec<_>>().join(", "), role_says(last)),
    }
}

/// A role's name as a sentence says it: "night watch" for `night_watch`.
/// A name never holds a space, so no two roles read the same.
pub(crate) fn role_says(role: &str) -> String {
    role.replace('_', " ")
}

/// The agreement with its roles named as [`role_says`] does in the words of
/// its blocks. An earlier build wrote a name there as the rules spell it,
/// and an agreement written that way still reads. `None` where no role's
/// name is spelled differently.
pub(crate) fn roles_said(document: &Value) -> Option<Value> {
    let mut names: Vec<String> = document["blocks"].as_array()?.iter().find(|block| block["block"] == "roles")?["custom"]["roles"].as_object()?.keys().filter(|name| name.contains('_')).cloned().collect();
    if names.is_empty() {
        return None;
    }
    // The longest first: one name can be part of another.
    names.sort_by_key(|name| std::cmp::Reverse(name.len()));
    let mut said = document.clone();
    for block in said["blocks"].as_array_mut()? {
        // Words people wrote are never touched.
        if !["roles", "who_may", "keeping"].contains(&block["block"].as_str().unwrap_or_default()) {
            continue;
        }
        if let Some(text) = block["text"].as_str() {
            block["text"] = names.iter().fold(text.to_string(), |text, name| text.replace(name.as_str(), &role_says(name))).into();
        }
    }
    Some(said)
}

/// The roles that hold a power, and whether that is every role.
fn holders(rules: &Rules, may: May) -> (Vec<String>, bool) {
    let held: Vec<String> = rules.roles.iter().filter(|(_, can)| can.contains(&may)).map(|(role, _)| role.clone()).collect();
    let everyone = held.len() == rules.roles.len();
    (held, everyone)
}

/// The people a count is taken among, as a sentence names them.
fn among(rules: &Rules, may: May) -> String {
    match holders(rules, may) {
        (_, true) => "the people in the team".into(),
        (held, false) => format!("those who hold the role {}", list(&held)),
    }
}

pub(crate) fn share_words(share: Share) -> &'static str {
    match share.as_str() {
        "more_than_half" => "more than half",
        "two_thirds" => "two thirds",
        _ => "three quarters",
    }
}

/// One step of a change counted by steps, in words: how many of whom,
/// and for people who confirm, what they confirm. `short` for the few
/// words a page shows first.
fn step_words(step: &teams::Step, short: bool) -> String {
    let many = match step.needed {
        Needed::Count(1) => "one".to_string(),
        Needed::Count(count) => count.to_string(),
        Needed::All => "all".to_string(),
        Needed::Share(share) => share_words(share).to_string(),
    };
    let holding = |roles: &[String]| if short { format!("with the role {}", list(roles)) } else { format!("of those who hold the role {}", list(roles)) };
    match &step.of {
        StepOf::Role(role) => format!("{many} {}", holding(std::slice::from_ref(role))),
        StepOf::Confirmed(who) => {
            let whom = match who {
                WhoMayPause::EveryPerson => if short { "in the team".to_string() } else { "of the people in the team".to_string() },
                WhoMayPause::Named { roles, people } if people.is_empty() => holding(roles),
                WhoMayPause::Named { roles, people } if roles.is_empty() => format!("of {} people the agreement names", people.len()),
                WhoMayPause::Named { roles, people } => format!("{} and of {} people the agreement names", holding(roles), people.len()),
            };
            if short {
                format!("{many} {whom} to confirm")
            } else {
                format!("{many} {whom} to confirm this: \u{201c}{}\u{201d}", step.says.as_deref().unwrap_or_default())
            }
        }
    }
}

/// "a", "a and b", "a, b and c".
pub(crate) fn join_steps(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// The words of a change counted by steps: "... takes more than half
/// of those who hold the role a and all of those who hold the role b."
/// Each step of people who confirm has a sentence of its own after it,
/// ending with what they confirm as the agreement words it.
fn steps_sentence(path: &teams::Path, doing: &str) -> String {
    let (roles, confirms): (Vec<&teams::Step>, Vec<&teams::Step>) = path.steps.iter().partition(|step| matches!(step.of, StepOf::Role(_)));
    let mut confirms = confirms.into_iter().map(|step| step_words(step, false));
    let mut says = if roles.is_empty() {
        format!("{doing} takes {}", confirms.next().unwrap_or_default())
    } else {
        let share = roles.iter().any(|step| matches!(step.needed, Needed::Share(_)));
        format!("{doing} takes {}{}.", join_steps(&roles.iter().map(|step| step_words(step, false)).collect::<Vec<_>>()), if share { ", counted as they are that day" } else { "" })
    };
    for confirm in confirms {
        says.push_str(&format!(" It also takes {confirm}"));
    }
    says
}

/// A counted power's sentence, by one number or by steps. `kind` is the
/// power's name, `tighten` or `name`.
fn counted_as(rules: &Rules, kind: &str, may: May, needed: Option<Needed>, can: &str, doing: &str) -> Option<String> {
    match rules.path(kind) {
        Some(path) => Some(steps_sentence(path, doing)),
        None => counted(rules, may, needed, can, doing),
    }
}

/// "Any one of them can ..." or "... takes N of them.", for a counted
/// power: `can` after "can", `doing` as the sentence's subject.
fn counted(rules: &Rules, may: May, needed: Option<Needed>, can: &str, doing: &str) -> Option<String> {
    let (held, _) = holders(rules, may);
    if held.is_empty() {
        return None;
    }
    let among = among(rules, may);
    Some(match needed? {
        Needed::Count(1) => format!("Any one of {among} can {can}."),
        Needed::Count(count) => format!("{doing} takes {count} of {among}."),
        Needed::All => format!("{doing} takes all of {among}."),
        Needed::Share(share) => format!("{doing} takes {} of {among}, counted as they are that day.", share_words(share)),
    })
}

fn who_pauses(rules: &Rules, who: &WhoMayPause, what: &str) -> String {
    match who {
        WhoMayPause::EveryPerson => format!("Any person in the team can pause {what}."),
        WhoMayPause::Named { roles, people } => {
            let mut named = Vec::new();
            if !roles.is_empty() {
                named.push(format!("whoever holds the role {}", list(roles)));
            }
            if !people.is_empty() {
                named.push(if people.len() == 1 { "one person named in this agreement".to_string() } else { format!("{} people named in this agreement", people.len()) });
            }
            let _ = rules;
            let who = named.join(", and ");
            let mut says = format!("{who} can pause {what}.");
            if let Some(first) = says.get_mut(0..1) {
                first.make_ascii_uppercase();
            }
            says
        }
    }
}

fn added_words(added: Added, how: &str) -> String {
    match added {
        Added::TeamKeepsAndCopy => format!("What someone added stays with the team when they {how}, and they may keep and use a copy of it."),
        Added::TeamKeeps => format!("What someone added stays with the team when they {how}, and they have no rights to it any more."),
    }
}

fn received_words(rights: Rights, who: &str) -> String {
    match rights {
        Rights::Keep => format!("{who} keeps whatever they had already received."),
        Rights::NoRights => format!("{who} has no rights to what they had already received."),
    }
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// The year, month and day a count of days since 1970 falls on.
fn day_of(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + u64::from(month <= 2), month, doy - (153 * mp + 2) / 5 + 1)
}

/// The count of days since 1970 of a day written "2027-06-30": `None`
/// for anything else, or a day no calendar has.
fn days_to(date: &str) -> Option<u64> {
    let mut parts = date.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || year.len() != 4 || month.len() != 2 || day.len() != 2 || !date.bytes().all(|c| c.is_ascii_digit() || c == b'-') {
        return None;
    }
    let (year, month, day): (u64, u64, u64) = (year.parse().ok()?, month.parse().ok()?, day.parse().ok()?);
    if year < 1970 || !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    let y = if month <= 2 { year - 1 } else { year };
    let (era, yoe) = (y / 400, y % 400);
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let days = (era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy).checked_sub(719_468)?;
    (day_of(days) == (year, month, day)).then_some(days)
}

/// The start of the day a moment written in an agreement is on.
pub(crate) fn day_start(written: &str) -> Option<u64> {
    written.get(..10).and_then(days_to)?.checked_mul(teams::DAY_MS)
}

/// The last whole day before a moment, as "2027-06-30", by the clock
/// every Vault shares (UTC): the day a role held until that moment is
/// last held on.
pub(crate) fn last_day(until: u64) -> String {
    let (year, month, day) = day_of(until.saturating_sub(1) / teams::DAY_MS);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Whether a role's time is one a page states in full: a number of days
/// from when it is given, or until the end of a day a calendar can show;
/// and kept, marked as ended, after it.
fn plain_term(term: &Term) -> bool {
    !term.lapses
        && match term.length {
            TermLength::Days(_) => true,
            TermLength::Until(until) => until % teams::DAY_MS == 0 && days_to(&last_day(until)).is_some(),
        }
}

/// The end of a day, UTC, for one that an agreement can name.
pub(crate) fn until_end_of(day: &str) -> Option<u64> {
    (days_to(day)? + 1).checked_mul(teams::DAY_MS).filter(|until| (teams::MIN_TERM_MOMENT..=teams::MAX_MOMENT).contains(until))
}

/// How long a role is held for, and what becomes of it then, in words.
fn term_words(term: &Term) -> String {
    let held = match term.length {
        TermLength::Until(until) => {
            let (year, month, day) = day_of(until.saturating_sub(1) / teams::DAY_MS);
            let on = format!("{} {day}, {year}", MONTHS[(month - 1) as usize]);
            let into = until % teams::DAY_MS;
            match (into, into % 60_000) {
                (0, _) => format!("It is held until the end of {on}, UTC."),
                (_, 0) => format!("It is held until {on} at {:02}:{:02} UTC.", into / 3_600_000, into / 60_000 % 60),
                (_, rest) => format!("It is held until {on} at {:02}:{:02} and {rest} milliseconds UTC.", into / 3_600_000, into / 60_000 % 60),
            }
        }
        TermLength::Days(1) => "It is held for 1 day from when it is given.".to_string(),
        TermLength::Days(days) => format!("It is held for {days} days from when it is given."),
    };
    let after = match (term.lapses, term.length) {
        (true, _) => "From then anyone in the team can have it end for whoever holds it, unless it is the only role they hold.",
        (false, TermLength::Until(_)) => "After that, whoever holds it keeps it, marked as ended, until this agreement sets a new date.",
        (false, TermLength::Days(_)) => "After that, whoever holds it keeps it, marked as ended, until it is renewed or given again.",
    };
    format!("{held} {after}")
}

/// A moment as a sentence says it: the end of a day, or a time on one.
fn moment_words(at: u64) -> String {
    let (year, month, day) = day_of(at.saturating_sub(1) / teams::DAY_MS);
    let on = format!("{} {day}, {year}", MONTHS[(month - 1) as usize]);
    match at % teams::DAY_MS {
        0 => format!("the end of {on}, UTC"),
        into => format!("{on} at {:02}:{:02} UTC", into / 3_600_000, into / 60_000 % 60),
    }
}

/// True for an end the page can show and change: on a day's end.
fn plain_end(end: &End) -> bool {
    end.at % teams::DAY_MS == 0 && days_to(&last_day(end.at)).is_some()
}

/// A rule that holds until a day, in words: the sentence that holds
/// until then, and the one that holds after.
fn end_words(rules: &Rules, rule: &str, end: &End) -> String {
    match end_sides(rules, rule) {
        Some((now, then)) => format!("Until {}, this holds: \u{201c}{now}\u{201d} After that: \u{201c}{then}\u{201d}", moment_words(end.at)),
        None => format!("The rule {rule} changes after {}.", moment_words(end.at)),
    }
}

/// The sentence of a rule that holds until a day, and the one that holds
/// after. Nothing where either has no sentence of its own: such an end
/// cannot be read, so it is not shown as readable and not signed.
fn end_sides(rules: &Rules, rule: &str) -> Option<(String, String)> {
    let of = |rules: &Rules| written_plain(rules).into_iter().find(|sentence| sentence.id == rule).map(|sentence| sentence.says);
    Some((of(rules)?, rules.after_end(rule).as_ref().and_then(of)?))
}

/// How many asking has the agreement looked at again, in words.
fn look_words(look: &Look) -> String {
    let from = match &look.from {
        None => "the people in the team".to_string(),
        Some(role) => format!("those who hold the role {}", role_says(role)),
    };
    let many = match look.needed {
        Asking::OneIn(parts) => format!("one in {parts} of {from} ask"),
        Asking::Needed(Needed::Count(1)) => format!("any one of {from} asks"),
        Asking::Needed(Needed::Count(count)) => format!("{count} of {from} ask"),
        Asking::Needed(Needed::All) => format!("all of {from} ask"),
        Asking::Needed(Needed::Share(share)) => format!("{} of {from} ask", share_words(share)),
    };
    format!("If {many}, those who can change this agreement look at it again: they say they have, or they change it.")
}

/// What each role may do beside running the team, in words, and how
/// long it is held for where the agreement says.
const HOW_MANY: &str = "Say how many hold the role as a number from 1 to 500, the least no more than the most, or leave it empty.";

/// Sets how many hold a role from an answer: both numbers together, an
/// empty one is no number, and with neither the role says nothing of it.
pub(crate) fn set_holders(rules: &mut Rules, role: &str, choice: &serde_json::Map<String, Value>) -> Result<(), String> {
    let number = |key: &str| match choice.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(n) => n.as_u64().filter(|n| (1..=teams::MAX_MEMBERS as u64).contains(n)).map(|n| Some(n as u32)).ok_or(HOW_MANY),
    };
    let (at_least, at_most) = (number("at_least")?, number("at_most")?);
    if matches!((at_least, at_most), (Some(least), Some(most)) if least > most) {
        return Err(HOW_MANY.into());
    }
    rules.holders.retain(|(name, _)| name != role);
    if at_least.is_some() || at_most.is_some() {
        rules.holders.push((role.to_string(), teams::Holders { at_least, at_most }));
        rules.holders.sort_by(|one, other| one.0.cmp(&other.0));
    }
    Ok(())
}

/// The powers of a role that a page lets a team tick, each with what it
/// lets someone do, in the order a sentence says them.
const POWERS: [(May, &str); 13] = [(May::Read, "read what the team shares"), (May::Contribute, "add to it"), (May::AddMember, "invite people"), (May::RemoveMember, "remove people"), (May::GiveRole, "give and take away roles"), (May::ChangeAgreement, "change this agreement"), (May::EndTeam, "end the team"), (May::Sign, "sign for the team"), (May::Pool, "pool what they learn"), (May::Train, "train on what the team shares"), (May::SetKeeping, "set how long things are kept"), (May::Delete, "delete what the team holds"), (May::Delegate, "let someone act for the team")];

/// Sets what a role lets its holders do, and has the counts follow: a
/// kind of change that nobody could make any more has no count, and one
/// that somebody can make now takes any one of them until the team says
/// otherwise.
fn set_may(rules: &mut Rules, role: &str, chosen: &Value) -> Result<(), String> {
    let mut may: Vec<May> = Vec::new();
    for power in chosen.as_array().ok_or("Say what the role lets someone do.")? {
        let power = power.as_str().and_then(May::parse).ok_or("Say what the role lets someone do.")?;
        if !may.contains(&power) {
            may.push(power);
        }
    }
    may.sort_by_key(|power| May::ALL.iter().position(|one| one == power));
    // The same powers again, in whatever order they are written, are no change.
    let same = rules.roles.iter().any(|(name, held)| name == role && held.len() == may.len() && held.iter().all(|power| may.contains(power)));
    if same {
        return Ok(());
    }
    let before = rules.clone();
    if rules.join_open.as_deref() == Some(role) && may.iter().any(|power| teams::COUNTED.contains(power)) {
        return Err("Anyone with the link joins with this role, so it can only be one that reads and adds. Change how people join first.".into());
    }
    match rules.roles.iter_mut().find(|(name, _)| name == role) {
        Some((_, held)) => *held = may,
        None => {
            rules.roles.push((role.to_string(), may));
            rules.roles.sort_by(|one, other| one.0.cmp(&other.0));
        }
    }
    let held = |rules: &Rules, power: May| rules.roles.iter().any(|(_, may)| may.contains(&power));
    if !held(rules, May::ChangeAgreement) {
        return Err("Someone has to be able to change this agreement. Leave that with at least one role.".into());
    }
    if !held(rules, May::RemoveMember) && matches!(rules.if_someone_cannot_act, IfSomeoneCannotAct::TheOthers { .. }) {
        return Err("If someone can no longer take part, it is those who can remove people who mark them away. Leave removing people with at least one role.".into());
    }
    if rules.roles.iter().any(|(name, _)| out_of_reach(rules, name) && !out_of_reach(&before, name)) {
        return Err(OUT_OF_REACH.into());
    }
    for power in teams::COUNTED {
        let kind = power.as_str();
        match (held(rules, power), rules.needed(power).is_some() || rules.path(kind).is_some()) {
            (false, true) => {
                rules.set_needed(kind, None);
                set_end(rules, &format!("needed.{kind}"), None);
            }
            (true, false) => rules.set_needed(kind, Some(Needed::Count(1))),
            _ => {}
        }
    }
    lets_in(rules, role)
}

/// Whether nobody could remove someone who holds this role: some role
/// removes people, and none of those holds everything this one does.
/// Counted by steps, it is the roles of the steps together that have to.
fn out_of_reach(rules: &Rules, role: &str) -> bool {
    if let Some(path) = rules.path(May::RemoveMember.as_str()) {
        return !rules.covered(&[role], &path.counted_roles());
    }
    let mut removers = rules.roles.iter().filter(|(_, may)| may.contains(&May::RemoveMember)).peekable();
    removers.peek().is_some() && !removers.any(|(remover, _)| rules.within(role, remover))
}

/// Whoever may invite people lets in those who ask by the link, where
/// people can: a role that may now does, one that no longer may does not.
fn lets_in(rules: &mut Rules, role: &str) -> Result<(), String> {
    let may = rules.may(role).contains(&May::AddMember);
    let Some(let_in) = rules.join.as_mut() else { return Ok(()) };
    if may {
        if !let_in.iter().any(|name| name == role) && let_in.len() < 8 {
            let_in.push(role.to_string());
            let_in.sort();
        }
        return Ok(());
    }
    let_in.retain(|name| name != role);
    if let_in.is_empty() {
        return Err("Nobody else could let in someone who asks to join with the link. Change how people join first.".into());
    }
    Ok(())
}

/// Takes a role out of the rules. One that another rule names stays,
/// until that rule is changed.
fn take_away(rules: &mut Rules, role: &str) -> Result<(), String> {
    let named = |who: &WhoMayPause| matches!(who, WhoMayPause::Named { roles, .. } if roles.iter().any(|name| name == role));
    let by = if rules.all_paths().iter().any(|(_, path)| path.steps.iter().any(|step| match &step.of {
        StepOf::Role(name) => name == role,
        StepOf::Confirmed(who) => named(who),
    })) {
        Some("how a change is counted")
    } else if rules.join_open.as_deref() == Some(role) {
        Some("how people join")
    } else if rules.leave_notice.as_ref().is_some_and(|notice| notice.roles.iter().any(|name| name == role)) {
        Some("notice before leaving")
    } else if named(&rules.pause.ais) || rules.pause.tools.as_ref().is_some_and(named) {
        Some("who can pause an AI or an app")
    } else if rules.life.iter().any(|(_, life)| life.another_look.as_ref().and_then(|look| look.from.as_deref()) == Some(role)) {
        Some("who asks for another look")
    } else {
        None
    };
    if let Some(by) = by {
        return Err(format!("The rule for {by} names this role. Change that first."));
    }
    // Without its powers first, so that what follows from them follows.
    set_may(rules, role, &json!([]))?;
    rules.roles.retain(|(name, _)| name != role);
    rules.terms.retain(|(name, _)| name != role);
    rules.holders.retain(|(name, _)| name != role);
    rules.app_powers.retain(|(name, _)| name != role);
    tidy_apps(rules);
    rules.about.retain(|(name, _)| name != role);
    rules.page.retain(|part| part.strip_prefix("role.") != Some(role));
    Ok(())
}

const ROLE_NAME: &str = "A role's name is letters a to z, numbers and spaces, 40 characters at most, and starts with a letter.";

/// A name for a role as a person types it, as an agreement holds one.
pub(crate) fn role_name(typed: &Value) -> Result<String, String> {
    let name = typed.as_str().ok_or(ROLE_NAME)?.trim().to_lowercase().split_whitespace().collect::<Vec<_>>().join("_");
    let plain = name.len() <= 40 && name.bytes().next().is_some_and(|first| first.is_ascii_lowercase()) && name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_') && name != "every_person";
    if plain { Ok(name) } else { Err(ROLE_NAME.into()) }
}

pub(crate) const IS_A_RULE: &str = "That is what a rule on the team's page is called. Pick another name for the role.";

/// Whether a role would be called what a part of a team's page is: its
/// heading and the rule's would read the same. The names are those of
/// `PART_NAMES` in `src/lib/team-words.ts`; "Ending the club" is one too.
fn is_a_rule(name: &str) -> bool {
    const NAMES: [&str; 18] = ["what changes later", "letting someone in", "removing someone", "choosing who holds a role", "changing these rules", "joining", "who can be a member", "time to object", "another look", "someone who goes quiet", "a tie", "pausing an ai", "reminders", "when someone leaves", "the team as a whole", "the name", "the order", "words"];
    // However the words are set apart.
    let name = name.split(['_', '-', ' ']).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    NAMES.contains(&name.as_str()) || ["ending the ", "signing for the ", "in the app "].iter().any(|start| name.starts_with(start))
}

const HOLDS_OR: &str = "A role's name can't have the word \"or\" in it, as it would read as two roles. Pick another name for the role.";

/// Whether a role's name would read as two: sentences name several roles
/// as "chair or member".
fn reads_as_two(name: &str) -> bool {
    name.split(['_', '-', ' ']).any(|word| word == "or")
}

/// Why a role is not given this name, where it is a new one.
pub(crate) fn name_refused(name: &str) -> Option<&'static str> {
    if is_a_rule(name) {
        Some(IS_A_RULE)
    } else if reads_as_two(name) {
        Some(HOLDS_OR)
    } else {
        None
    }
}

/// The name of a role that is new, or is called something new.
fn new_role_name(typed: &Value) -> Result<String, String> {
    role_name(typed).and_then(|name| name_refused(&name).map_or(Ok(name), |why| Err(why.into())))
}

fn months_words(months: u32) -> String {
    match (months / 12, months % 12) {
        (0, 1) => "month".into(),
        (1, 0) => "year".into(),
        (years, 0) => format!("{years} years"),
        _ => format!("{months} months"),
    }
}

/// Who can be a member, as a sentence: the team's own words in quotation
/// marks, which they cannot hold themselves.
fn who_words(who: &teams::WhoCanBe) -> String {
    let again = who.again_every_months.map(|months| format!(" The team looks at who meets this again every {}.", months_words(months))).unwrap_or_default();
    format!("Who can be a member: \u{201c}{}\u{201d}.{again}", who.says)
}

fn role_words(rules: &Rules, role: &str) -> String {
    let name = role_says(role);
    let may = rules.may(role);
    let mut can: Vec<&str> = Vec::new();
    for (power, words) in POWERS {
        if may.contains(&power) {
            can.push(words);
        }
    }
    let mut says = match can.as_slice() {
        [] if rules.app_may(role).is_empty() => format!("Whoever holds the role {name} is in the team and holds nothing else."),
        [] => format!("Whoever holds the role {name} is in the team, and can do only what an app lets them."),
        [one] => format!("Whoever holds the role {name} can {one}."),
        [most @ .., last] => format!("Whoever holds the role {name} can {} and {last}.", most.join(", ")),
    };
    if let Some(term) = rules.term(role) {
        says.push(' ');
        says.push_str(&term_words(&term));
    }
    if let Some(holders) = rules.holders(role) {
        if let Some(least) = holders.at_least {
            says.push_str(&format!(" The team needs at least {least} in it."));
        }
        if let Some(most) = holders.at_most {
            says.push_str(&format!(" It has room for {most}."));
        }
    }
    says
}

/// Every rule of a team as a sentence, in the order a page shows them.
/// Each has the id a change names it by.
pub(crate) fn sentences(rules: &Rules) -> Vec<Sentence> {
    written(rules, false, false)
}

/// The sentences a page shows: those the agreement's own words say, and
/// three beside them that a person can change from the page. The team's
/// name, which the agreement carries as its title; what the team calls
/// itself, which it carries as one word (so that changing either leaves
/// every word of the agreement as it was); and how a change of name is
/// counted where the agreement states no count of its own for it.
pub(crate) fn shown(rules: &Rules) -> Vec<Sentence> {
    written(rules, true, true)
}

/// What a length is: as stated, or what holds where nothing is.
fn length_of(rules: &Rules, length: &teams::Length) -> u32 {
    rules.lengths.stated(length.name).unwrap_or(length.unstated)
}

/// A number of minutes in words: whole hours as hours.
pub(crate) fn minutes_words(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (_, _) if minutes == 1 => "1 minute".into(),
        (1, 0) => "1 hour".into(),
        (hours, 0) if hours > 0 => format!("{hours} hours"),
        _ => format!("{minutes} minutes"),
    }
}

/// A number of months in words: whole years as years.
fn months_words(months: u32) -> String {
    match (months / 12, months % 12) {
        (_, _) if months == 1 => "1 month".into(),
        (1, 0) => "1 year".into(),
        (years, 0) if years > 0 => format!("{years} years"),
        _ => format!("{months} months"),
    }
}

/// The sentence of a length, by its name in the agreement. `None` for a
/// length this Vault has no sentence for.
fn length_words(name: &str, length: u32) -> Option<String> {
    let days = if length == 1 { "1 day".to_string() } else { format!("{length} days") };
    Some(match name {
        "join_link_days" => format!("A link to join the team works for {days}."),
        "join_ask_days" => format!("Someone's ask to join waits for an answer for {days}."),
        "ai_days" => format!("An AI's time in the team is renewed for {days} at a time."),
        "remind_days" => format!("When a rule or a role is held until a day, those who can change this agreement are reminded {days} before it."),
        "secret_yes_minutes" if length == 0 => "A person says yes each time an app runs a command with one of the team's secrets.".into(),
        "secret_yes_minutes" => format!("A person can let an app run the same command again with one of the team's secrets, without being asked, for {}.", minutes_words(length)),
        "secret_change_months" if length == 0 => "Nobody is reminded to change the team's secrets.".into(),
        "secret_change_months" => format!("When one of the team's secrets has been the same for {}, whoever can change it is reminded.", months_words(length)),
        _ => return None,
    })
}

const RENAME: (&str, &str) = ("change the team's name or what it calls itself", "Changing the team's name or what it calls itself");

fn written(rules: &Rules, page: bool, calls_itself: bool) -> Vec<Sentence> {
    let mut all = written_of(rules, page, calls_itself);
    // The life rules have of their own, after the rules themselves.
    for (rule, life) in &rules.life {
        if let Some(end) = &life.ends {
            all.push(Sentence { id: format!("ends.{rule}"), says: end_words(rules, rule, end) });
        }
        if let Some(look) = &life.another_look {
            all.push(Sentence { id: "another_look".into(), says: look_words(look) });
        }
    }
    all
}

/// The sentences of the rules as they stand, without what they become later.
fn written_plain(rules: &Rules) -> Vec<Sentence> {
    written_of(rules, false, false)
}

/// When the rest of a team has a say in who takes over, as the library
/// counts it: the others can neither mark the person away nor pass a new
/// agreement without them.
const NOBODY_LEFT: &str = "If nobody is left who could replace someone who runs the team, or change this agreement without them";
/// The same as an earlier build wrote it.
const NOBODY_LEFT_BEFORE: &str = "If nobody who runs the team is left";

fn written_of(rules: &Rules, page: bool, calls_itself: bool) -> Vec<Sentence> {
    let mut all: Vec<Sentence> = Vec::new();
    let mut say = |id: &str, says: Option<String>| {
        if let Some(says) = says {
            all.push(Sentence { id: id.to_string(), says });
        }
    };
    // Who runs it: who may change the agreement.
    let (run, everyone) = holders(rules, May::ChangeAgreement);
    say("run", Some(if run.is_empty() { "Nobody can change this agreement.".to_string() } else if everyone { "Everyone in the team runs it together.".to_string() } else { format!("Those who hold the role {} run the team.", list(&run)) }));
    if page {
        say("title", Some(format!("The team is called \u{201c}{}\u{201d}.", rules.title)));
    }
    if let Some(is) = rules.is_a.as_ref().filter(|_| calls_itself) {
        say("is", Some(format!("The team calls itself \"{is}\".")));
    }
    for (role, _) in &rules.roles {
        let mut says = role_words(rules, role);
        // What it was called is said of one version, to whoever reads what
        // changed: the agreement's own words are the same without it, so
        // the version after this one changes no word by leaving it out.
        if let Some((_, before)) = rules.was.iter().find(|(now, _)| now == role && page) {
            says.push_str(&format!(" The version before called this role {}.", role_says(before)));
        }
        say(&format!("role.{role}"), Some(says));
    }
    // What apps let people do, each in the app's own words.
    let mut apps: Vec<&(String, String)> = rules.says.iter().collect();
    apps.sort();
    for (power, says) in apps {
        say(&format!("app.{power}"), app_words(rules, power, says));
    }
    say(
        "who_can_be",
        match &rules.who_can_be {
            Some(who) => Some(who_words(who)),
            // A row to change it from.
            None => page.then(|| "This agreement does not say who can be a member.".into()),
        },
    );
    say("needed.add_member", counted_as(rules, "add_member", May::AddMember, rules.needed(May::AddMember), "invite someone", "Inviting someone"));
    say(
        "join",
        match (&rules.join, &rules.join_open) {
            (Some(_), Some(role)) => Some(format!("Anyone who has the team's link joins by themselves, with the role {}. They take no part in the team's decisions until the team gives them a role. Anyone who can add or remove people can end the link.", role_says(role))),
            (Some(let_in), None) => Some(format!("Anyone who has the team's link can ask to join. Whoever holds the role {} lets them in.", list(let_in))),
            // A row to change it from.
            (None, _) if page => Some("People join by being invited. The team has no link to join with.".into()),
            (None, _) => None,
        },
    );
    say("needed.remove_member", counted_as(rules, "remove_member", May::RemoveMember, rules.needed(May::RemoveMember), "remove someone", "Removing someone"));
    say("needed.give_role", counted_as(rules, "give_role", May::GiveRole, rules.needed(May::GiveRole), "give or take away a role, up to their own", "Giving or taking away a role"));
    say("needed.change_agreement", counted_as(rules, "change_agreement", May::ChangeAgreement, rules.needed(May::ChangeAgreement), "change this agreement", "Changing this agreement"));
    if rules.path("tighten") != rules.path("change_agreement") || rules.needed_to_tighten() != rules.needed(May::ChangeAgreement) {
        say("needed.tighten", counted_as(rules, "tighten", May::ChangeAgreement, rules.needed_to_tighten(), "make a change that only takes powers away", "A change that only takes powers away"));
    }
    match rules.needed_to_name() {
        _ if rules.path("name").is_some() => say("needed.name", counted_as(rules, "name", May::ChangeAgreement, None, RENAME.0, RENAME.1)),
        Some(needed) => say("needed.name", counted(rules, May::ChangeAgreement, Some(needed), RENAME.0, RENAME.1)),
        None if page && !holders(rules, May::ChangeAgreement).0.is_empty() => say("needed.name", Some(format!("{} is counted as changing this agreement.", RENAME.1))),
        None => {}
    }
    if rules.a_new_agreement_needs_everyone {
        say("everyone_signs", Some("A new version of this agreement also needs the signature of every person in the team.".into()));
    }
    say("needed.end_team", counted_as(rules, "end_team", May::EndTeam, rules.needed(May::EndTeam), "end the team", "Ending the team"));
    say("needed.sign", counted(rules, May::Sign, rules.needed(May::Sign), "sign for the team", "Signing for the team"));
    say(
        "cannot_act",
        Some(match &rules.if_someone_cannot_act {
            IfSomeoneCannotAct::TheOthers { days } => format!("If someone can no longer take part, the others can mark them away after {days} days. Someone away stays in the team and is not counted in its decisions until they say they are back. Starting it is counted as removing them is, and never takes more than half of those who can."),
            IfSomeoneCannotAct::Named { days, .. } => format!("If someone who can change this agreement can no longer take part, the person this agreement names for it takes over after {days} days. The person stays in the team, away, until they say they are back."),
            IfSomeoneCannotAct::NobodyYet => "Nobody takes over yet if the one person who can change this agreement can no longer take part.".into(),
        }),
    );
    say(
        "nobody_left",
        match (&rules.rest_takes_over, &rules.if_someone_cannot_act) {
            (Some((needed, days)), _) => {
                let share = match needed {
                    Needed::Share(share) => share_words(*share),
                    _ => "all",
                };
                Some(format!("{NOBODY_LEFT}, {share} of the others can name someone to take over after {days} days. Only people who were in the team when that person last took part are counted."))
            }
            // A row to change it from, where the others mark someone away.
            (None, IfSomeoneCannotAct::TheOthers { .. }) if page => Some(format!("{NOBODY_LEFT}, nobody takes over.")),
            _ => None,
        },
    );
    let days = |days: u32| if days == 1 { "1 day".to_string() } else { format!("{days} days") };
    const SHOWN: &str = "A change that adds someone, gives a role, widens this agreement, ends the team or signs for it is shown to the team";
    const ALL_SIGNED: &str = "It is made at once when every person in the team has signed it.";
    say(
        "objection",
        Some(match rules.objection {
            Objection::Said => "A change is made as soon as enough have signed it.".to_string(),
            Objection::Holds { notice_days, holds_days } => format!("{SHOWN} for {} before it is made. If someone in the team objects, it waits until it has been shown for {}. {ALL_SIGNED}", days(notice_days), days(holds_days)),
            Objection::Stops { notice_days } => format!("{SHOWN} for {} before it is made. It is not made while someone in the team objects. {ALL_SIGNED}", days(notice_days)),
        }),
    );
    say(
        "removal_notice",
        Some(match rules.removal_notice {
            None => "A person is removed as soon as enough have signed it.".to_string(),
            Some(notice) => format!("Removing a person is shown to the team with the reason for {} before it is made, and they can answer. It is made at once when every person in the team has signed it, the person included. Suspending someone is not slowed.", days(notice)),
        }),
    );
    say(
        "leave_notice",
        Some(match &rules.leave_notice {
            None => "Anyone leaves the team whenever they choose.".to_string(),
            Some(notice) => {
                let who = if notice.roles.is_empty() { "A person".to_string() } else { format!("A person who holds {}", notice.roles.iter().map(|role| format!("the role {}", role_says(role))).collect::<Vec<_>>().join(" or ")) };
                format!("{who} says they will leave {} before they do{}. They leave at once when the people who could remove them sign it, and nobody else is asked for notice.{}", days(notice.days), if notice.roles.is_empty() { "" } else { ", and the same before giving that role up" }, if notice.roles.is_empty() { "" } else { " Nobody is given such a role without signing for it themselves." })
            }
        }),
    );
    say(
        "team_ends",
        Some(match (rules.team_ends.on, rules.team_ends.below) {
            (None, None) => "The team goes on until the people who can end it do.".to_string(),
            (on, below) => {
                let on = on.map(|on| format!("after {}", moment_words(on)));
                let below = below.map(|(people, after)| format!("once it has had fewer than {people} people for {}", days(after)));
                format!("The team ends by itself {}. Until then this agreement can be changed to say otherwise.{}", [on, below].into_iter().flatten().collect::<Vec<_>>().join(", or "), if rules.team_ends.below.is_some() { " People who joined with a link and AIs are not counted." } else { "" })
            }
        }),
    );
    say(
        "tie_breaker",
        Some(match &rules.tie_breaker {
            None => "A change that exactly half have signed is not made.".to_string(),
            Some(tie) => format!("Where adding or removing a person, giving a role or signing for the team needs more than half, and exactly half have signed it {} after it was shown to the team, the person this agreement names settles it with their signature. They do not settle a change to this agreement, ending the team, or anything about themselves.", days(tie.after_days)),
        }),
    );
    // How long things last: in the agreement's words where it states one,
    // on a page always, with what holds where nothing is stated.
    for length in &teams::LENGTHS {
        // How long a link and an ask last is said where the team has a link.
        let has = !length.name.starts_with("join_") || rules.join.is_some();
        if rules.lengths.stated(length.name).is_some() || (page && has) {
            say(&format!("lengths.{}", length.name), length_words(length.name, length_of(rules, length)));
        }
    }
    say("pause.ais", Some(who_pauses(rules, &rules.pause.ais, "an AI that is in the team")));
    if let Some(tools) = &rules.pause.tools {
        say("pause.tools", Some(who_pauses(rules, tools, "what an app does in the team")));
    }
    say("keeping.added", Some(added_words(rules.added, if rules.removed.is_some() { "leave" } else { "leave or are removed" })));
    say("keeping.received", Some(received_words(rules.received, if rules.removed.is_some() { "Someone who leaves" } else { "Someone who leaves or is removed" })));
    if let Some((added, received)) = rules.removed {
        say("keeping.removed", Some(format!("{} {}", added_words(added, "are removed"), received_words(received, "Someone who is removed"))));
    }
    say("keeping.when_ended", Some(match rules.when_ended {
        Rights::Keep => "If the team ends, everyone keeps what they have.".into(),
        Rights::NoRights => "If the team ends, nobody has rights to what they hold of it.".to_string(),
    }));
    say("keeping.keep_days", Some(match rules.keep_days {
        None => "Nothing is deleted after a set time.".into(),
        Some(days) => format!("What the team holds is kept for {days} days."),
    }));
    all.extend(later_sentences(rules));
    all
}

// ---- What changes later ----

/// The longest a step says what has to happen.
pub(crate) const MAX_EVENT: usize = 200;

pub(crate) const EVENT_SHAPE: &str = "What has to happen is one line of 200 characters at most, with no quotation marks.";

/// Whether what has to happen can stand in quotation marks and be nothing
/// but that.
pub(crate) fn plain_event(event: &str) -> bool {
    !event.is_empty() && event.chars().count() <= MAX_EVENT && plain_title(event) && event.split(' ').all(|word| !word.is_empty() && !word.chars().any(char::is_whitespace))
}

/// Who confirms that something happened, in words. None where a person is
/// named: a name is not a sentence.
fn who_confirms(by: &WhoMayPause, needed: Needed) -> Option<String> {
    let whom = match by {
        WhoMayPause::EveryPerson => "in the team".to_string(),
        WhoMayPause::Named { roles, people } if people.is_empty() && !roles.is_empty() => format!("with the role {}", list(roles)),
        WhoMayPause::Named { .. } => return None,
    };
    Some(match needed {
        Needed::Count(1) => format!("any one person {whom}"),
        Needed::Count(count) => format!("any {count} people {whom}"),
        Needed::All => format!("everyone {whom}"),
        Needed::Share(share) => format!("{} of those {whom}", share_words(share)),
    })
}

/// What is said before and after what has to happen, where people confirm it.
fn around_event(when: &teams::When, asks: bool) -> Option<(String, String)> {
    let teams::When::Confirmed { by, needed } = when else { return None };
    Some(("When this has happened: \u{201c}".into(), format!("\u{201d}, confirmed by {}, {}", who_confirms(by, *needed)?, what_then(asks))))
}

fn what_then(asks: bool) -> &'static str {
    if asks { "those who change this agreement are asked to make this change." } else { "these rules change." }
}

/// What a step of an agreement says of when it comes, letter for letter as
/// it is signed. `event` is what has to happen, for one that people
/// confirm. None for a step this Vault has no words for.
pub(crate) fn step_says(when: &teams::When, asks: bool, event: Option<&str>) -> Option<String> {
    let then = what_then(asks);
    match when {
        teams::When::From(at) => {
            // The start of a day a calendar can show.
            let day = at / teams::DAY_MS;
            let (year, month, date) = day_of(day);
            (event.is_none() && at % teams::DAY_MS == 0 && days_to(&last_day(at + 1)) == Some(day)).then(|| format!("{} {} {date}, {year} (UTC), {then}", if asks { "On" } else { "From" }, MONTHS[(month - 1) as usize]))
        }
        teams::When::People(people) => event.is_none().then(|| format!("Once the team has {people} people, {then}")),
        teams::When::Confirmed { .. } => {
            let (before, after) = around_event(when, asks)?;
            event.filter(|event| plain_event(event)).map(|event| format!("{before}{event}{after}"))
        }
    }
}

/// What has to happen for a step, read from what it says. None for one
/// that waits on a day or a number of people.
pub(crate) fn event_of(stage: &teams::Later) -> Option<&str> {
    let (before, after) = around_event(&stage.when, stage.asks)?;
    stage.says.strip_prefix(before.as_str())?.strip_suffix(after.as_str())
}

/// The words that come with a step, as a team's agreement holds its own.
pub(crate) fn stage_words(stage: &teams::Later) -> Vec<crate::team_words::WordsOut> {
    stage.words.iter().map(|one| crate::team_words::WordsOut { heading: one.heading.clone(), text: one.text.clone(), step: Some(stage.id.clone()), comes: None }).collect()
}

/// The rules a step is compared with: those that hold just before it.
fn without_steps(rules: &Rules) -> Rules {
    let mut rules = rules.for_the_next_version();
    rules.later = Vec::new();
    rules
}

/// What a step changes, as sentences: each rule that reads differently
/// from then on, under the id it has now.
pub(crate) fn step_changes(before: &Rules, then: &Rules) -> Vec<Sentence> {
    let (old, new) = (shown(&without_steps(before)), shown(&without_steps(then)));
    let same = |one: &Sentence, all: &[Sentence]| all.iter().any(|other| other.id == one.id && other.says == one.says);
    let gone = old.iter().filter(|was| !new.iter().any(|now| now.id == was.id)).map(|was| Sentence { id: was.id.clone(), says: format!("No longer: {}", was.says) });
    new.iter().filter(|now| !same(now, &old)).map(|now| Sentence { id: now.id.clone(), says: format!("From then on: {}", now.says) }).chain(gone).collect()
}

/// What a step waits for while the team could not go on under it, said
/// from all that [`teams::State::waits_for`] can answer.
fn waits_words(then: &Rules) -> String {
    let has = |may: May| then.path(may.as_str()).is_some() || then.roles.iter().any(|(_, can)| can.contains(&may));
    let mut can = vec!["change this agreement", "let someone in"];
    can.extend([(May::RemoveMember, "remove someone"), (May::GiveRole, "say who holds a role")].iter().filter(|(may, _)| has(*may)).map(|(_, does)| *does));
    let last = can.pop().unwrap_or_default();
    let also = match &then.if_someone_cannot_act {
        IfSomeoneCannotAct::TheOthers { .. } => "",
        IfSomeoneCannotAct::Named { .. } => " It waits too while the person named to take over could change this agreement themselves then.",
        IfSomeoneCannotAct::NobodyYet => " It waits too while more than one person could change this agreement then, as nobody is named to take over.",
    };
    format!("It waits while nobody in the team could {} or {last} then.{also}", can.join(", "))
}

/// Everything an agreement says of what changes later: each step, what it
/// waits for and what it changes, and then what is so for all of them.
fn later_sentences(rules: &Rules) -> Vec<Sentence> {
    let mut all: Vec<Sentence> = Vec::new();
    let mut before = rules;
    let mut earlier: Option<String> = None;
    for stage in &rules.later {
        let id = format!("later.{}", stage.id);
        // In words of this Vault's own, or as whoever wrote it says it.
        let own = step_says(&stage.when, stage.asks, event_of(stage)).as_deref() == Some(stage.says.as_str());
        all.push(Sentence { id: id.clone(), says: if own { stage.says.clone() } else { format!("Later: {}", stage.says) } });
        // Each is written on the one before it, so which one that is is said.
        if let Some(earlier) = &earlier {
            all.push(Sentence { id: format!("{id}.after"), says: format!("It comes only after this: {earlier}") });
        }
        earlier = Some(stage.says.clone());
        if let Some((role, least)) = &stage.first {
            let role = role_says(role);
            let hold = if *least == 1 { format!("at least one person holds the role {role}") } else { format!("at least {least} people hold the role {role}") };
            all.push(Sentence { id: format!("{id}.first"), says: format!("It waits until {hold}. Someone away or suspended is not counted.") });
        }
        all.push(Sentence { id: format!("{id}.waits"), says: waits_words(&stage.then) });
        all.extend(step_changes(before, &stage.then).into_iter().map(|one| Sentence { id: format!("{id}.{}", one.id), says: one.says }));
        match stage.words.len() {
            0 => {}
            1 => all.push(Sentence { id: format!("{id}.words"), says: "One written part is added to this agreement then.".into() }),
            many => all.push(Sentence { id: format!("{id}.words"), says: format!("{many} written parts are added to this agreement then.") }),
        }
        before = &stage.then;
    }
    let (several, asks) = (rules.later.len() > 1, rules.later.iter().any(|stage| stage.asks));
    let mut says: Vec<&str> = Vec::new();
    if several {
        says.push("These changes come in this order. If one does not happen, those after it wait until the team signs a new version.");
    }
    if rules.later.iter().any(|stage| !stage.asks) {
        says.push(if asks { "Nobody signs again when one comes by itself." } else if several { "Nobody signs again when one comes." } else { "Nobody signs again when it comes." });
    }
    if asks {
        says.push("Where those who change this agreement are asked, nothing changes unless they sign it.");
    }
    if rules.later.iter().any(|stage| matches!(stage.when, teams::When::Confirmed { .. })) {
        says.push("What someone confirms is their word, and nobody checks it.");
    }
    if !says.is_empty() {
        all.push(Sentence { id: "later".into(), says: says.join(" ") });
    }
    all
}

/// Whether every step of these rules is one [`later_sentences`] says all
/// of: when it comes in this Vault's own words, rules that are each shown
/// in full, and nobody named who is not named today. One that changes
/// nothing is not among them.
fn steps_shown(rules: &Rules) -> bool {
    let mut before = rules;
    rules.later.iter().all(|stage| {
        let (held, then) = (before, &stage.then);
        before = then;
        step_says(&stage.when, stage.asks, event_of(stage)).as_deref() == Some(stage.says.as_str())
            && shown_in_full(then)
            && crate::team_words::named_in(then).iter().all(|one| crate::team_words::named_in(rules).contains(one))
            && crate::team_words::problem(&stage_words(stage)).is_none()
            && !(stage.words.is_empty() && step_changes(held, then).is_empty())
    })
}

/// The rules in force in a team, with the steps that can still come and
/// none that came: what its page shows, and what a new version starts from.
pub(crate) fn rules_now(state: &teams::State) -> Rules {
    let mut rules = state.rules.clone();
    rules.later = state.to_come().into_iter().cloned().collect();
    rules
}

/// The words of one block of a team's agreement: the sentences of the
/// rules that block states.
pub(crate) fn block_text(rules: &Rules, block: &str) -> String {
    words_of(sentences(rules), block)
}

/// The same as an earlier build wrote them, with what the team calls
/// itself as a sentence among the words of the roles block. An agreement
/// written that way still reads; the next version of it is written
/// without.
fn block_text_before(rules: &Rules, block: &str) -> String {
    words_of(written(rules, false, true), block)
}

fn words_of(all: Vec<Sentence>, block: &str) -> String {
    let of_block = |id: &str| match block {
        "roles" => id == "run" || id == "is" || id.starts_with("role.") || id.starts_with("app."),
        _ if id == "title" => false,
        "keeping" => id.starts_with("keeping."),
        _ => !(id == "run" || id == "is" || id.starts_with("role.") || id.starts_with("app.") || id.starts_with("keeping.")),
    };
    all.into_iter().filter(|sentence| of_block(&sentence.id)).map(|sentence| sentence.says).collect::<Vec<_>>().join(" ")
}

/// What a team can start from.
#[derive(Clone, Debug)]
pub(crate) struct Template {
    pub id: String,
    pub name: String,
    pub line: String,
    founder_role: String,
    /// Roles the founder holds beside it.
    founder_also: Vec<String>,
    /// The founder's role is held for this many days from the day the
    /// team is started, where the template says so.
    founder_term_days: Option<u64>,
    blocks: [Value; 3],
}

/// What a page shows of a template: its name, one line, and the
/// sentences it fills in.
#[derive(Serialize, Clone, Debug)]
pub(crate) struct TemplateOut {
    pub id: String,
    pub name: String,
    pub line: String,
    pub sentences: Vec<Sentence>,
    /// The few rules shown first, each in a few words.
    pub facts: Vec<Fact>,
}

const TEMPLATES: [&str; 4] = [include_str!("team_templates/simple.json"), include_str!("team_templates/club.json"), include_str!("team_templates/cooperative.json"), include_str!("team_templates/company.json")];

/// The templates, the plain one first.
pub(crate) fn templates() -> Vec<Template> {
    TEMPLATES
        .iter()
        .filter_map(|text| {
            let value: Value = serde_json::from_str(text).ok()?;
            let word = |key: &str| value[key].as_str().map(str::to_string);
            Some(Template { id: word("id")?, name: word("name")?, line: word("line")?, founder_role: word("founder_role")?, founder_also: value["founder_also"].as_array().map(|all| all.iter().filter_map(|role| role.as_str().map(str::to_string)).collect()).unwrap_or_default(), founder_term_days: value["founder_term_days"].as_u64(), blocks: [value["roles"].clone(), value["who_may"].clone(), value["keeping"].clone()] })
        })
        .collect()
}

/// The founding agreement of a team started from a template by one
/// person, with every block's words made from its rules. It carries no
/// maker and no dates: whoever sends it adds them. Also gives the rules
/// it reads as.
pub(crate) fn from_template(template: &Template, title: &str, me: &str) -> Result<(Value, Rules), String> {
    from_template_at(template, title, me, crate::agreements::now_ms())
}

/// The same, started at a given moment: a founder's role held for a time
/// is held until the end of the day that many days on, UTC.
pub(crate) fn from_template_at(template: &Template, title: &str, me: &str, now: u64) -> Result<(Value, Rules), String> {
    let mut roles_block = template.blocks[0].clone();
    if let (Some(days), Some(block)) = (template.founder_term_days, roles_block.as_object_mut()) {
        let until = (now / teams::DAY_MS + days + 1) * teams::DAY_MS;
        block.insert("terms".into(), json!({ &template.founder_role: { "until": until } }));
    }
    let mut held = serde_json::Map::new();
    for role in std::iter::once(&template.founder_role).chain(&template.founder_also) {
        held.insert(role.clone(), json!([me]));
    }
    let stated = |text: &dyn Fn(&str) -> String| {
        json!({
            "format": "flowsta.agreement.v1",
            "title": title,
            "made_by": me,
            "made_at": "2027-01-01T00:00:00Z",
            "open_until": "2027-01-31T00:00:00Z",
            "blocks": [
                { "block": "parties", "roles": held },
                { "block": "roles", "text": text("roles"), "custom": roles_block },
                { "block": "who_may", "text": text("who_may"), "custom": template.blocks[1] },
                { "block": "keeping", "text": text("keeping"), "custom": template.blocks[2] },
            ]
        })
    };
    let reads = |document: &Value| teams::rules(document).map(|(rules, _)| rules).map_err(|problems| problems.iter().map(|problem| problem.to_string()).collect::<Vec<_>>().join(" "));
    // Read once for the rules, then written with the words those rules give.
    let first = reads(&stated(&|block| format!("The {block} of the team.")))?;
    let mut document = stated(&|block| block_text(&first, block));
    let rules = reads(&document)?;
    if let Some(map) = document.as_object_mut() {
        for member in ["made_by", "made_at", "open_until"] {
            map.remove(member);
        }
    }
    Ok((document, rules))
}

/// The templates as a page lists them.
pub(crate) fn templates_out(me: &str) -> Vec<TemplateOut> {
    templates().into_iter().filter_map(|template| from_template(&template, "A team", me).ok().map(|(_, rules)| TemplateOut { id: template.id.clone(), name: template.name.clone(), line: template.line.clone(), sentences: sentences(&rules), facts: facts(&rules) })).collect()
}

/// Whether every one of these rules is stated by one of [`sentences`],
/// so that two sets of them that differ always read differently. Rules
/// that hold more are not shown from here yet: a step that comes later in
/// other words than this Vault's, limits on what an app lets people do, a yes it takes each time, what of
/// it an AI may hold, people named to pause, a role or a word for the team that could pass for part of a
/// sentence, or a role that ends by itself.
pub(crate) fn shown_in_full(rules: &Rules) -> bool {
    let plain_name = |name: &str| !name.is_empty() && name.len() <= 40 && name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_');
    let no_people = |who: &WhoMayPause| match who {
        WhoMayPause::EveryPerson => true,
        WhoMayPause::Named { people, .. } => people.is_empty(),
    };
    // A count has a sentence only for a power that is counted and that some role holds.
    let held = |may: May| rules.roles.iter().any(|(_, can)| can.contains(&may));
    let counted = |kind: &str| if kind == "tighten" || kind == "name" { held(May::ChangeAgreement) } else { teams::COUNTED.iter().any(|may| may.as_str() == kind && held(*may)) };
    steps_shown(rules)
        && teams::LENGTHS.iter().all(|length| rules.lengths.stated(length.name).is_none() || length_words(length.name, 1).is_some())
        && rules.life.iter().all(|(rule, life)| life.ends.as_ref().is_none_or(|end| plain_end(end) && end_sides(rules, rule).is_some()))
        && rules.terms.iter().all(|(_, term)| plain_term(term))
        && rules.all_needed().iter().all(|(kind, _)| counted(kind))
        // Steps are said in full while nobody is named in them: a name is not a sentence.
        && rules.all_paths().iter().all(|(_, path)| path.steps.iter().all(|step| match &step.of {
            StepOf::Role(_) => true,
            StepOf::Confirmed(who) => no_people(who),
        } && step.says.as_deref().is_none_or(plain_title)))
        && rules.about.iter().all(|(_, says)| plain_title(says))
        && rules.roles.iter().all(|(role, _)| plain_name(role))
        && rules.was.iter().all(|(_, before)| plain_name(before))
        && rules.who_can_be.as_ref().is_none_or(|who| plain_title(&who.says))
        && apps_shown(rules)
        && rules.open_to_ais.is_empty()
        && rules.limits.is_empty()
        && rules.how.is_empty()
        && rules.pause.for_tools.is_empty()
        && no_people(&rules.pause.ais)
        && rules.pause.tools.as_ref().is_none_or(no_people)
        && rules.is_a.as_ref().is_none_or(|is| is.chars().count() <= teams::MAX_IS && is.chars().all(|c| c.is_alphanumeric() || c == ' ' || c == '-'))
}

/// The sentence of one thing an app lets people do in the team: who may,
/// what it is in the app's own words, and its own name, so that no two read
/// alike. None where no role holds it.
fn app_words(rules: &Rules, power: &str, says: &str) -> Option<String> {
    let who: Vec<String> = rules.roles.iter().map(|(role, _)| role.clone()).filter(|role| rules.app_may(role).iter().any(|held| held == power)).collect();
    let whom = match who.len() {
        0 => return None,
        all if all == rules.roles.len() => "everyone in the team".to_string(),
        _ => format!("whoever holds the role {}", list(&who)),
    };
    Some(format!("In the app {}, {whom} can do this: \"{says}\" ({power}).", crate::team_home::app_of(power)))
}

/// Whether all that apps let people do in the team is said by
/// [`app_words`]: each in words that can stand in quotation marks and be
/// nothing else, no two of one app in the same words, and who can pause
/// what an app does. What is said of a secret is the Vault's own words, and
/// no role that may do something is called what would read as two.
fn apps_shown(rules: &Rules) -> bool {
    if rules.app_powers.iter().any(|(role, powers)| !powers.is_empty() && reads_as_two(role)) || rules.says.iter().any(|(power, says)| crate::team_home::app_of(power) == crate::team_secrets::APP && crate::team_secrets::said(power).as_ref() != Some(says)) {
        return false;
    }
    let held = |power: &str| rules.app_powers.iter().any(|(_, powers)| powers.iter().any(|have| have == power));
    rules.app_powers.iter().flat_map(|(_, powers)| powers).all(|power| rules.says.iter().any(|(have, _)| have == power))
        && rules.says.iter().enumerate().all(|(n, (power, says))| held(power) && crate::team_home::plain_line(says) && !rules.says[..n].iter().any(|(other, same)| crate::team_home::app_of(other) == crate::team_home::app_of(power) && same.to_lowercase() == says.to_lowercase()))
        && (rules.says.is_empty() || rules.pause.tools.is_some())
}

/// Leaves out what is said of a power no role holds any more, and who can
/// pause what apps do once no app lets anyone do anything.
pub(crate) fn tidy_apps(rules: &mut Rules) {
    rules.app_powers.retain(|(_, powers)| !powers.is_empty());
    let held: Vec<String> = rules.app_powers.iter().flat_map(|(_, powers)| powers.clone()).collect();
    rules.says.retain(|(power, _)| held.contains(power));
    if held.is_empty() {
        rules.pause.tools = None;
    }
}

/// What an agreement may hold beside its blocks, for this Vault to show
/// it in full.
const MEMBERS: [&str; 8] = ["format", "title", "made_by", "made_at", "open_until", "replaces", "blocks", "if_words_and_rules_disagree"];

/// Whether an agreement holds nothing beside its name, who made it and
/// when, what it replaces, and its blocks.
pub(crate) fn only_known_members(document: &Value) -> bool {
    document.as_object().is_some_and(|map| map.keys().all(|member| MEMBERS.contains(&member.as_str())))
}

/// The rules of an agreement whose rule blocks are exactly what its rules
/// say, and that holds nothing else: it has the people who started it, the
/// three rule blocks, and after them only words its people wrote
/// ([`crate::team_words::words_of`]); every rule in it is one a sentence
/// states ([`shown_in_full`]), and each rule block is what this Vault
/// writes from the rules it reads as. `None` for any other, whose words
/// cannot be taken to state all it holds.
pub(crate) fn says_what_it_states(document: &Value) -> Option<Rules> {
    words_are_rules(document).or_else(|| words_are_rules(&roles_said(document)?))
}

fn words_are_rules(document: &Value) -> Option<Rules> {
    if !only_known_members(document) {
        return None;
    }
    let blocks = document["blocks"].as_array()?;
    if blocks.iter().take(4).map(|block| block["block"].as_str().unwrap_or_default()).collect::<Vec<_>>() != ["parties", "roles", "who_may", "keeping"] {
        return None;
    }
    let words = crate::team_words::words_of(document)?;
    let (rules, _) = teams::rules(document).ok()?;
    // All of them together are no more than one agreement holds.
    if crate::team_words::problem(&[words, crate::team_words::words_to_come(&rules)].concat()).is_some() {
        return None;
    }
    let earlier = |text: String| text.replace(NOBODY_LEFT, NOBODY_LEFT_BEFORE);
    let written = [
        rules.blocks(&block_text),
        rules.blocks(&block_text_before),
        rules.blocks(&|rules: &Rules, block: &str| earlier(block_text(rules, block))),
        rules.blocks(&|rules: &Rules, block: &str| earlier(block_text_before(rules, block))),
    ];
    if !shown_in_full(&rules) || !written.iter().any(|written| written[..] == blocks[1..4]) {
        return None;
    }
    Some(rules)
}

/// Whether a rule of this agreement can be changed from a page: written
/// again from its rules, it is one this Vault shows in full.
pub(crate) fn could_change(current: &Value) -> bool {
    let Ok((rules, _)) = teams::rules(current) else { return false };
    let mut written = crate::team_words::alone(current);
    let Some(blocks) = written["blocks"].as_array_mut() else { return false };
    for (block, now) in blocks.iter_mut().skip(1).zip(rules.blocks(&block_text)) {
        *block = now;
    }
    says_what_it_states(&written).is_some()
}

/// Whether a new version leaves alone all that the sentences do not
/// cover: the team's name and the people it was started by.
pub(crate) fn keeps_the_rest(current: &Value, proposed: &Value) -> bool {
    current["title"] == proposed["title"] && keeps_the_people(current, proposed)
}

pub(crate) const TITLE_SHAPE: &str = "A team's name is one line, with no quotation marks.";
pub(crate) const IS_SHAPE: &str = "What the team calls itself is one line, with no quotation marks.";

/// Whether a team's name, set in quotation marks, can never read as the
/// end of its sentence and the start of another, and holds nothing that
/// cannot be seen.
pub(crate) fn plain_title(title: &str) -> bool {
    // Two apostrophes side by side read as the end of a quote too.
    let small = |c: &char| ['\'', '`', '\u{b4}', '\u{2b9}', '\u{2bb}', '\u{2bc}', '\u{2bd}', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}', '\u{2032}', '\u{2035}', '\u{ff07}'].contains(c);
    let seen: Vec<char> = title.chars().filter(|c| !crate::team_words::joins(*c)).collect();
    let two = seen.windows(2).any(|two| small(&two[0]) && small(&two[1]));
    !two && !crate::team_words::hidden(title) && !crate::team_words::piled(title) && !title.chars().any(|c| c.is_control() || ['"', '\u{2ba}', '\u{2ee}', '\u{3003}', '\u{201c}', '\u{201d}', '\u{201e}', '\u{201f}', '\u{ab}', '\u{bb}', '\u{ff02}', '\u{275d}', '\u{275e}', '\u{301d}', '\u{301e}', '\u{301f}', '\u{2033}', '\u{2036}', '\u{2039}', '\u{203a}', '\u{1f676}', '\u{1f677}', '\u{1f678}'].contains(&c))
}

/// Whether a new version leaves alone the people the team was started
/// by, which no sentence covers: the same people under the same roles,
/// each called as the new version says it calls it. Its name is covered
/// by one where the change is shown from the rules themselves.
pub(crate) fn keeps_the_people(current: &Value, proposed: &Value) -> bool {
    let parties = |document: &Value| document["blocks"].as_array().and_then(|blocks| blocks.iter().find(|block| block["block"] == "parties")).cloned();
    let was = teams::rules(proposed).map(|(rules, _)| rules.was).unwrap_or_default();
    parties(current).map(|parties| called_as(parties, &was)).is_some_and(|expected| Some(expected) == parties(proposed))
}

/// The parties block with its roles called as a new version calls them
/// (`was`: each new name with the one before).
fn called_as(mut parties: Value, was: &[(String, String)]) -> Value {
    if let Some(roles) = parties["roles"].as_object_mut() {
        *roles = std::mem::take(roles).into_iter().map(|(role, who)| (was.iter().find(|(_, before)| *before == role).map(|(now, _)| now.clone()).unwrap_or(role), who)).collect();
    }
    parties
}

/// The roles that name the people the team was started by: an agreement
/// keeps them, by whatever name.
pub(crate) fn founders_roles(current: &Value) -> Vec<String> {
    current["blocks"].as_array().and_then(|blocks| blocks.iter().find(|block| block["block"] == "parties")).and_then(|parties| parties["roles"].as_object()).map(|roles| roles.keys().cloned().collect()).unwrap_or_default()
}

/// Whether two sets of rules are the same rules, whichever agreement
/// each was read from.
pub(crate) fn same_rules(one: &Rules, other: &Rules) -> bool {
    // As each writes out, so that the order a count was set in is no difference.
    let written = |rules: &Rules| rules.blocks(&|_, _| String::new());
    one.title == other.title && written(one) == written(other)
}

/// One rule changed: the sentence's id, and the new answer as the page
/// gives it.
#[derive(serde::Deserialize, Clone, Debug)]
pub(crate) struct RuleEdit {
    pub rule: String,
    pub value: Value,
    /// The last day the new answer holds, where it is only for a time:
    /// after it the rule is what it was before this change.
    #[serde(default)]
    pub until: Option<String>,
}

/// A rule before and after a change, as sentences. One side is absent
/// where the rule is new or gone.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct RuleChange {
    pub id: String,
    pub before: Option<String>,
    pub now: Option<String>,
    /// For a sentence of a step that comes later: what that step says of
    /// when it comes, so that whoever reads the change knows which it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comes: Option<String>,
}

pub(crate) fn needed_of(value: &Value) -> Option<Needed> {
    match value {
        Value::String(all) if all == "all" => Some(Needed::All),
        Value::String(share) => Share::parse(share).map(Needed::Share),
        Value::Number(count) => count.as_u64().filter(|count| (1..=teams::MAX_MEMBERS as u64).contains(count)).map(|count| Needed::Count(count as u32)),
        _ => None,
    }
}

fn days_of(value: &Value) -> Result<u32, String> {
    value.as_u64().filter(|days| (1..=teams::MAX_WAIT_DAYS).contains(days)).map(|days| days as u32).ok_or_else(|| format!("The wait is a whole number of days, 1 to {}.", teams::MAX_WAIT_DAYS))
}

/// The rules with one answer changed. Whether the result is a team's
/// rules at all is for the library to say, when the new version is
/// written and read.
pub(crate) fn edited(rules: &mut Rules, edit: &RuleEdit) -> Result<(), String> {
    // A rule's day taken out ("keep it"): the rule stays as it is now.
    if let Some(rule) = edit.rule.strip_prefix("ends.") {
        if edit.value != "keep" || rules.life_of(rule).is_none_or(|life| life.ends.is_none()) {
            return Err("That rule has no day it holds until.".into());
        }
        set_end(rules, rule, None);
        return Ok(());
    }
    if edit.rule == "another_look" {
        let look = match &edit.value {
            Value::Null => None,
            Value::Object(asked) => {
                let from = match asked.get("from").and_then(Value::as_str) {
                    Some("every_person") => None,
                    Some(role) if rules.roles.iter().any(|(name, _)| name == role) => Some(role.to_string()),
                    _ => return Err("Say who can ask: every person in the team, or the holders of a role.".into()),
                };
                let needed = match (asked.get("one_in").and_then(Value::as_u64), asked.get("needed")) {
                    (Some(parts), None) if (2..=100).contains(&parts) => Asking::OneIn(parts as u32),
                    (None, Some(needed)) => Asking::Needed(needed_of(needed).ok_or("Say how many asking it takes.")?),
                    _ => return Err("Say how many asking it takes.".into()),
                };
                Some(Look { from, needed })
            }
            _ => return Err("Say how many asking has the agreement looked at again, or that nobody asks.".into()),
        };
        let mut life = rules.life_of(teams::WHOLE).cloned().unwrap_or_default();
        life.another_look = look;
        set_life(rules, teams::WHOLE, life);
        return Ok(());
    }
    let before = rules.clone();
    edited_plain(rules, edit)?;
    // A plain change of a rule takes out the day it held until; one that
    // is only for a time goes back afterwards to what the rule was.
    let ends = edit.rule == "objection" || edit.rule.strip_prefix("needed.").is_some_and(|kind| before.all_needed().iter().any(|(have, _)| have == kind));
    match &edit.until {
        None => {
            if ends {
                set_end(rules, &edit.rule, None);
            }
        }
        Some(day) => {
            const SAY: &str = "Say the last day it holds, a day that is still to come.";
            if !ends {
                return Err("That rule cannot be changed for a time only.".into());
            }
            let at = days_to(day).and_then(|days| (days + 1).checked_mul(teams::DAY_MS)).filter(|at| (teams::MIN_TERM_MOMENT..=teams::MAX_MOMENT).contains(at)).ok_or(SAY)?;
            let then = match edit.rule.strip_prefix("needed.") {
                Some(kind) => Then::Needed(before.all_needed().iter().find(|(have, _)| have == kind).map(|(_, needed)| *needed).ok_or(SAY)?),
                None => Then::Objection(before.objection),
            };
            let same = match then {
                Then::Needed(was) => edit.rule.strip_prefix("needed.").and_then(|kind| rules.all_needed().iter().find(|(have, _)| have == kind)).is_some_and(|(_, now)| *now == was),
                Then::Objection(was) => rules.objection == was,
            };
            if same {
                return Err("That is what the rule says now. Change it, and then say until when.".into());
            }
            set_end(rules, &edit.rule, Some(End { at, then }));
        }
    }
    Ok(())
}

fn set_life(rules: &mut Rules, rule: &str, life: Life) {
    rules.life.retain(|(name, _)| name != rule);
    if life.ends.is_some() || life.another_look.is_some() {
        rules.life.push((rule.to_string(), life));
        rules.life.sort_by(|one, other| one.0.cmp(&other.0));
    }
}

pub(crate) fn set_end(rules: &mut Rules, rule: &str, end: Option<End>) {
    let mut life = rules.life_of(rule).cloned().unwrap_or_default();
    life.ends = end;
    set_life(rules, rule, life);
}

pub(crate) fn edited_plain(rules: &mut Rules, edit: &RuleEdit) -> Result<(), String> {
    let value = &edit.value;
    let word = || value.as_str().ok_or("That answer is not one this rule takes.");
    match edit.rule.as_str() {
        "cannot_act" => {
            rules.if_someone_cannot_act = match value {
                Value::String(nobody) if nobody == "nobody_yet" => IfSomeoneCannotAct::NobodyYet,
                Value::Object(choice) if choice.contains_key("named") => IfSomeoneCannotAct::Named { who: choice["named"].as_str().filter(|did| flowsta_agreements::did_key(did).is_some()).ok_or("The person who takes over is a Flowsta identity.")?.to_string(), days: days_of(choice.get("after_days").unwrap_or(&Value::Null))? },
                Value::Object(choice) if choice.contains_key("the_others") => IfSomeoneCannotAct::TheOthers { days: days_of(choice.get("after_days").unwrap_or(&Value::Null))? },
                _ => return Err("Say who takes over: the others, a person named, or nobody yet.".into()),
            }
        }
        "join" => {
            // Whoever may add members lets in a person who asks.
            let let_in = || -> Result<Vec<String>, String> {
                if let Some(have) = &rules.join {
                    return Ok(have.clone());
                }
                let mut roles: Vec<String> = rules.roles.iter().filter(|(_, may)| may.contains(&May::AddMember)).map(|(role, _)| role.clone()).collect();
                roles.sort();
                roles.truncate(8);
                if roles.is_empty() { Err("No role in this team can add people, so nobody could let someone in.".into()) } else { Ok(roles) }
            };
            (rules.join, rules.join_open) = match word()? {
                "invite" => (None, None),
                "ask" => (Some(let_in()?), None),
                "anyone" => {
                    // Only as a role that runs nothing: no say in the team and counted in no step.
                    let role = crate::team_join::joiners_role(rules)
                        .filter(|role| !rules.may(role).iter().any(|may| teams::COUNTED.contains(may)) && !rules.all_paths().iter().any(|(_, path)| path.roles().iter().any(|step| step == role)))
                        .ok_or("Everyone in this team has a say in running it, so nobody joins without being let in. Add a role that only takes part first.")?;
                    (Some(let_in()?), Some(role))
                }
                _ => return Err("Say by invitation, by asking, or anyone with the link.".into()),
            };
        }
        "nobody_left" => {
            rules.rest_takes_over = match value {
                Value::String(nobody) if nobody == "nobody" => None,
                Value::Object(choice) => {
                    let needed = match choice.get("the_rest").and_then(Value::as_str) {
                        Some("all") => Needed::All,
                        Some(word) => Share::parse(word).map(Needed::Share).ok_or("Say how many of the others: more than half, two thirds, three quarters, or all.")?,
                        None => return Err("Say how many of the others: more than half, two thirds, three quarters, or all.".into()),
                    };
                    let days = choice.get("after_days").and_then(Value::as_u64).filter(|days| (teams::MIN_REST_DAYS..=teams::MAX_WAIT_DAYS).contains(days)).ok_or_else(|| format!("The wait is a whole number of days, {} to {}.", teams::MIN_REST_DAYS, teams::MAX_WAIT_DAYS))?;
                    Some((needed, days as u32))
                }
                _ => return Err("Say nobody, or how many of the others and after how many days.".into()),
            }
        }
        "everyone_signs" => rules.a_new_agreement_needs_everyone = value.as_bool().ok_or("Say yes or no.")?,
        "objection" => {
            let within = |key: &str| value.get(key).and_then(Value::as_u64).filter(|days| (1..=teams::MAX_SHOWN_DAYS).contains(days)).map(|days| days as u32).ok_or(format!("Days are a whole number, 1 to {}.", teams::MAX_SHOWN_DAYS));
            rules.objection = match value {
                Value::String(said) if said == "said" => Objection::Said,
                Value::Object(choice) if choice.get("stops") == Some(&Value::Bool(true)) => Objection::Stops { notice_days: within("notice_days")? },
                Value::Object(_) => {
                    let (notice_days, holds_days) = (within("notice_days")?, within("holds_days")?);
                    if holds_days < notice_days {
                        return Err("With an objection a change waits at least as long as it is shown without one.".into());
                    }
                    Objection::Holds { notice_days, holds_days }
                }
                _ => return Err("Say whether a change is shown to the team first, and for how long.".into()),
            }
        }
        "leave_notice" => {
            rules.leave_notice = match value {
                Value::String(none) if none == "none" => None,
                Value::Object(choice) => {
                    let days = choice.get("days").and_then(Value::as_u64).filter(|days| (1..=teams::MAX_SHOWN_DAYS).contains(days)).ok_or(format!("Days are a whole number, 1 to {}.", teams::MAX_SHOWN_DAYS))? as u32;
                    let mut held: Vec<String> = match choice.get("roles") {
                        None | Some(Value::Null) => Vec::new(),
                        Some(list) => list.as_array().map(|list| list.iter().filter_map(|role| role.as_str().map(str::to_string)).collect()).ok_or("Say which roles give notice.")?,
                    };
                    held.sort();
                    held.dedup();
                    if let Some(role) = held.iter().find(|role| !rules.has_role(role)) {
                        return Err(format!("The team has no role called {}.", role_says(&role)));
                    }
                    Some(teams::LeaveNotice { days, roles: held })
                }
                _ => return Err("Say whether people give notice before leaving, and how many days.".into()),
            }
        }
        "team_ends" => {
            rules.team_ends = match value {
                Value::String(none) if none == "none" => teams::TeamEnds::default(),
                Value::Object(choice) if !choice.is_empty() => {
                    let on = match choice.get("on") {
                        None | Some(Value::Null) => None,
                        Some(day) => Some(day.as_str().and_then(days_to).and_then(|days| (days + 1).checked_mul(teams::DAY_MS)).filter(|at| (teams::MIN_TERM_MOMENT..=teams::MAX_MOMENT).contains(at)).ok_or("Say the team's last day, a day that is still to come.")?),
                    };
                    let below = match choice.get("below") {
                        None | Some(Value::Null) => None,
                        Some(people) => {
                            let people = people.as_u64().filter(|people| (2..=teams::MAX_MEMBERS as u64).contains(people)).ok_or(format!("The number of people is a whole number, 2 to {}.", teams::MAX_MEMBERS))? as u32;
                            let after = choice.get("after_days").and_then(Value::as_u64).filter(|days| (1..=teams::MAX_BELOW_DAYS).contains(days)).ok_or(format!("Days are a whole number, 1 to {}.", teams::MAX_BELOW_DAYS))? as u32;
                            Some((people, after))
                        }
                    };
                    if on.is_none() && below.is_none() {
                        return Err("Say a last day, a number of people, or both.".into());
                    }
                    teams::TeamEnds { on, below }
                }
                _ => return Err("Say whether the team ends by itself, and when.".into()),
            }
        }
        "tie_breaker" => {
            rules.tie_breaker = match value {
                Value::String(none) if none == "none" => None,
                Value::Object(choice) => {
                    let who = choice.get("who").and_then(Value::as_str).filter(|did| flowsta_agreements::did_key(did).is_some()).ok_or("Say who settles a tie.")?;
                    let after_days = choice.get("after_days").and_then(Value::as_u64).filter(|days| (1..=teams::MAX_SHOWN_DAYS).contains(days)).ok_or(format!("Days are a whole number, 1 to {}.", teams::MAX_SHOWN_DAYS))? as u32;
                    Some(teams::TieBreaker { who: who.to_string(), after_days })
                }
                _ => return Err("Say whether someone settles a tie, who, and after how many days.".into()),
            }
        }
        "removal_notice" => {
            rules.removal_notice = match value {
                Value::String(none) if none == "none" => None,
                Value::Number(_) => Some(value.as_u64().filter(|days| (1..=teams::MAX_SHOWN_DAYS).contains(days)).map(|days| days as u32).ok_or(format!("Days are a whole number, 1 to {}.", teams::MAX_SHOWN_DAYS))?),
                _ => return Err("Say whether a removal is shown to the team first, and for how many days.".into()),
            }
        }
        rule if rule.strip_prefix("lengths.").is_some_and(|name| teams::LENGTHS.iter().any(|length| length.name == name)) => {
            let name = &rule["lengths.".len()..];
            let length = teams::LENGTHS.iter().find(|length| length.name == name).ok_or("That rule cannot be changed from here yet.")?;
            // Flowsta keeps a link for so long and no longer.
            let most = if name == "join_link_days" { length.most.min(crate::team_join::LINK_DAYS_MOST as u32) } else { length.most };
            let chosen = value.as_u64().and_then(|chosen| u32::try_from(chosen).ok()).filter(|chosen| (length.least..=most).contains(chosen)).ok_or_else(|| {
                let what = if name.ends_with("_minutes") { "Minutes" } else if name.ends_with("_months") { "Months" } else { "Days" };
                format!("{what} are a whole number, {} to {most}.", length.least)
            })?;
            // What holds where nothing is stated is not stated.
            rules.lengths.set(name, Some(chosen).filter(|chosen| *chosen != length.unstated));
        }
        "who_can_be" => {
            rules.who_can_be = match value {
                Value::String(none) if none == "none" => None,
                Value::Object(choice) => {
                    let says = choice.get("says").and_then(Value::as_str).map(str::trim).filter(|says| !says.is_empty()).ok_or("Say who can be a member.")?;
                    if says.chars().count() > teams::MAX_WHO_CAN_BE {
                        return Err(format!("Who can be a member is said in {} characters at most.", teams::MAX_WHO_CAN_BE));
                    }
                    if !plain_title(says) {
                        return Err("Who can be a member is one line, with no quotation marks.".into());
                    }
                    let again_every_months = match choice.get("again_every_months") {
                        None | Some(Value::Null) => None,
                        Some(months) => Some(months.as_u64().filter(|months| (1..=teams::MAX_AGAIN_MONTHS).contains(months)).ok_or_else(|| format!("Months are a whole number, 1 to {}.", teams::MAX_AGAIN_MONTHS))? as u32),
                    };
                    Some(teams::WhoCanBe { says: says.to_string(), again_every_months })
                }
                _ => return Err("Say who can be a member.".into()),
            }
        }
        // A role of the team's own.
        "roles.add" => {
            let name = new_role_name(value.get("name").unwrap_or(&Value::Null))?;
            if rules.roles.iter().any(|(have, _)| *have == name) {
                return Err("The team has a role by that name already.".into());
            }
            if rules.roles.len() >= teams::MAX_ROLES {
                return Err(format!("A team has {} roles at most.", teams::MAX_ROLES));
            }
            set_may(rules, &name, value.get("may").unwrap_or(&Value::Null))?;
        }
        "is" => rules.is_a = value.as_str().map(str::trim).filter(|word| !word.is_empty()).map(String::from),
        "title" => {
            let name = word()?.trim();
            if name.is_empty() {
                return Err("Give the team a name.".into());
            }
            if name.chars().count() > flowsta_agreements::MAX_TITLE {
                return Err(format!("A team's name is {} characters at most.", flowsta_agreements::MAX_TITLE));
            }
            if !plain_title(name) {
                return Err(TITLE_SHAPE.into());
            }
            rules.title = name.to_string();
        }
        "pause.ais" => {
            rules.pause.ais = match value {
                Value::String(every) if every == "every_person" => WhoMayPause::EveryPerson,
                Value::Object(named) => WhoMayPause::Named { roles: named.get("roles").and_then(Value::as_array).map(|list| list.iter().filter_map(|role| role.as_str().map(String::from)).collect()).unwrap_or_default(), people: Vec::new() },
                _ => return Err("Say who can pause an AI: any person in the team, or the holders of a role.".into()),
            }
        }
        "keeping.added" => rules.added = Added::parse(word()?).ok_or("Say what becomes of what someone added.")?,
        "keeping.received" => rules.received = Rights::parse(word()?).ok_or("Say whether they keep what they had received.")?,
        "keeping.when_ended" => rules.when_ended = Rights::parse(word()?).ok_or("Say whether people keep what they have when the team ends.")?,
        "keeping.keep_days" => {
            rules.keep_days = match value {
                Value::String(none) if none == "no_limit" => None,
                _ => Some(value.as_u64().filter(|days| (1..=36_500).contains(days)).ok_or("Say how many days the team's data is kept, or no limit.")? as u32),
            }
        }
        "keeping.removed" => {
            rules.removed = match value {
                Value::Null => None,
                _ => Some((value["added"].as_str().and_then(Added::parse).ok_or("Say what becomes of what someone removed had added.")?, value["received"].as_str().and_then(Rights::parse).ok_or("Say whether someone removed keeps what they had received.")?)),
            }
        }
        // How many hold a role, by itself.
        rule if rule.strip_prefix("holders.").is_some_and(|role| rules.roles.iter().any(|(name, _)| name == role)) => {
            let choice = value.as_object().filter(|choice| choice.keys().all(|key| ["at_least", "at_most"].contains(&key.as_str()))).ok_or(HOW_MANY)?;
            set_holders(rules, &rule["holders.".len()..], choice)?;
        }
        // What a role lets someone do, by itself.
        rule if rule.strip_prefix("may.").is_some_and(|role| rules.roles.iter().any(|(name, _)| name == role)) => set_may(rules, &rule["may.".len()..], value)?,
        // How long a role is held for: until the end of a day, or with no end.
        rule if rule.strip_prefix("role.").is_some_and(|role| rules.roles.iter().any(|(name, _)| name == role)) => {
            let role = rule["role.".len()..].to_string();
            const SAY: &str = "Say the last day the role is held, or that it has no end date.";
            if rules.term(&role).is_some_and(|term| !plain_term(&term)) {
                return Err("How long that role is held for cannot be changed from here yet.".into());
            }
            let until_of = |day: &Value| -> Result<u64, String> {
                let days = day.as_str().and_then(days_to).ok_or(SAY)?;
                Ok((days + 1).checked_mul(teams::DAY_MS).filter(|until| (teams::MIN_TERM_MOMENT..=teams::MAX_MOMENT).contains(until)).ok_or(SAY)?)
            };
            let set_term = |rules: &mut Rules, until: Option<u64>| {
                rules.terms.retain(|(name, _)| *name != role);
                if let Some(until) = until {
                    rules.terms.push((role.clone(), Term { length: TermLength::Until(until), lapses: false }));
                    rules.terms.sort_by(|one, other| one.0.cmp(&other.0));
                }
            };
            match value {
                Value::String(none) if none == "no_end" => set_term(rules, None),
                Value::String(gone) if gone == "take_away" => return take_away(rules, &role),
                Value::Object(choice) if !choice.is_empty() && choice.keys().all(|key| ["until", "at_least", "at_most", "name", "may"].contains(&key.as_str())) => {
                    // The day it is held until, where the answer says: left out, it stays as it is.
                    match choice.get("until") {
                        None => {}
                        Some(Value::Null) => set_term(rules, None),
                        Some(day) => set_term(rules, Some(until_of(day)?)),
                    }
                    // How many hold it, where the answer says.
                    if choice.contains_key("at_least") || choice.contains_key("at_most") {
                        set_holders(rules, &role, choice)?;
                    }
                    // What it lets someone do, where the answer says.
                    if let Some(may) = choice.get("may") {
                        set_may(rules, &role, may)?;
                    }
                    // What it is called, last: every rule that names it follows.
                    if let Some(typed) = choice.get("name") {
                        let name = role_name(typed)?;
                        if let Some(why) = name_refused(&name).filter(|_| name != role) {
                            return Err(why.into());
                        }
                        if name != role && !rules.rename_role(&role, &name) {
                            return Err("The team has a role by that name already.".into());
                        }
                    }
                }
                _ => return Err(SAY.into()),
            }
        }
        // Everyone runs it: each role holds all that any role holds.
        "run" if value == "everyone" => {
            let mut all: Vec<May> = rules.roles.iter().flat_map(|(_, may)| may.iter().copied()).collect();
            all.sort();
            all.dedup();
            for (_, may) in &mut rules.roles {
                *may = all.clone();
            }
        }
        rule => match rule.strip_prefix("needed.").filter(|kind| *kind == "tighten" || *kind == "name" || teams::COUNTED.iter().any(|may| may.as_str() == *kind)) {
            Some(kind) => {
                // Steps, each a number of a role's holders.
                if let Some(steps) = value.get("steps") {
                    if edit.until.is_some() {
                        return Err("A rule counted by steps holds until it is changed: it has no day it goes back.".into());
                    }
                    if !teams::PATH_KINDS.contains(&kind) {
                        return Err("This is counted by one number.".into());
                    }
                    if rules.path(kind).is_some_and(|path| path.steps.iter().any(|step| matches!(step.of, StepOf::Confirmed(_)))) {
                        return Err("One of its steps is people who confirm something. That is not changed from here yet.".into());
                    }
                    const SAY: &str = "Say each step: how many, and of which role.";
                    let steps = steps.as_array().filter(|steps| !steps.is_empty()).ok_or(SAY)?;
                    if steps.len() > teams::MAX_STEPS {
                        return Err(format!("A rule has {} steps at most.", teams::MAX_STEPS));
                    }
                    let mut read: Vec<teams::Step> = Vec::new();
                    for step in steps {
                        let role = step.get("of").and_then(Value::as_str).filter(|role| rules.roles.iter().any(|(name, _)| name == role)).ok_or(SAY)?;
                        if read.iter().any(|have| have.of == StepOf::Role(role.to_string())) {
                            return Err(format!("The role {} is in two steps. Each role has one.", role_says(role)));
                        }
                        read.push(teams::Step { of: StepOf::Role(role.to_string()), needed: step.get("needed").and_then(needed_of).ok_or(SAY)?, says: None });
                    }
                    // One step of the only role that holds the power is one number again.
                    match (read.as_slice(), only_holder(rules, kind)) {
                        ([one], Some(holder)) if one.of == StepOf::Role(holder.clone()) => rules.set_needed(kind, Some(one.needed)),
                        _ => rules.set_path(kind, Some(teams::Path { steps: read })),
                    }
                    return Ok(());
                }
                // Steps are not swapped for one number from a pick of how many.
                if rules.path(kind).is_some() {
                    return Err("This is counted by steps, each with its own people. It is not changed to one number from here.".into());
                }
                let needed = needed_of(value).ok_or("Say how many: a number, all, or a share.")?;
                // A change of name with no count of its own is counted as
                // changing the agreement: that same number, put again, states nothing new.
                if !(kind == "name" && rules.needed_to_name().is_none() && rules.needed(May::ChangeAgreement) == Some(needed)) {
                    rules.set_needed(kind, Some(needed));
                }
            }
            None => return Err("That rule cannot be changed from here yet.".into()),
        },
    }
    Ok(())
}

/// The power a kind of count is of.
fn power_of(kind: &str) -> Option<May> {
    if kind == "tighten" || kind == "name" {
        return Some(May::ChangeAgreement);
    }
    teams::COUNTED.iter().copied().find(|may| may.as_str() == kind)
}

/// The one role that holds the power a kind of count is of, where one
/// role alone does: a count among its holders is then the same as one
/// step of that role.
fn only_holder(rules: &Rules, kind: &str) -> Option<String> {
    match holders(rules, power_of(kind)?).0.as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    }
}

/// For each count a page can turn into steps: the role its first step
/// would be of, by the sentence's id. A count among the holders of
/// several roles has none: it is not one step of any of them.
pub(crate) fn step_starts(rules: &Rules) -> serde_json::Map<String, Value> {
    teams::PATH_KINDS.iter().filter(|kind| rules.path(kind).is_none()).filter_map(|kind| Some((format!("needed.{kind}"), json!(only_holder(rules, kind)?)))).collect()
}

/// The answer each rule has now, for the rules a page can change: by the
/// sentence's id, in the form a change gives it back in.
pub(crate) fn answers(rules: &Rules) -> serde_json::Map<String, Value> {
    let mut all = serde_json::Map::new();
    let shown: Vec<String> = shown(rules).into_iter().map(|sentence| sentence.id).collect();
    all.insert("title".into(), json!(rules.title));
    if let Some(is) = &rules.is_a {
        all.insert("is".into(), json!(is));
    }
    // Until the agreement states a count for a change of name, it is the one for changing the agreement.
    for (id, needed) in [("needed.name", rules.needed_to_name().or(rules.needed(May::ChangeAgreement))), ("needed.add_member", rules.needed(May::AddMember)), ("needed.remove_member", rules.needed(May::RemoveMember)), ("needed.give_role", rules.needed(May::GiveRole)), ("needed.change_agreement", rules.needed(May::ChangeAgreement)), ("needed.end_team", rules.needed(May::EndTeam)), ("needed.sign", rules.needed(May::Sign))] {
        // A kind counted by steps: its steps, where each is a number of a
        // role's holders. One with people who confirm is not changed from the page.
        if let Some(path) = rules.path(id.trim_start_matches("needed.")) {
            let steps: Option<Vec<Value>> = path
                .steps
                .iter()
                .map(|step| match &step.of {
                    StepOf::Role(role) => Some(json!({ "of": role, "needed": match step.needed {
                        Needed::Count(count) => json!(count),
                        Needed::All => json!("all"),
                        Needed::Share(share) => json!(share.as_str()),
                    } })),
                    StepOf::Confirmed(_) => None,
                })
                .collect();
            if let (true, Some(steps)) = (shown.iter().any(|one| one == id), steps) {
                all.insert(id.into(), json!({ "steps": steps }));
            }
            continue;
        }
        if let (true, Some(needed)) = (shown.iter().any(|one| one == id), needed) {
            all.insert(id.into(), match needed {
                Needed::Count(count) => json!(count),
                Needed::All => json!("all"),
                Needed::Share(share) => json!(share.as_str()),
            });
        }
    }
    for (role, _) in &rules.roles {
        match rules.term(role) {
            None => all.insert(format!("role.{role}"), json!("no_end")),
            Some(Term { length: TermLength::Until(until), .. }) if rules.term(role).as_ref().is_some_and(plain_term) => all.insert(format!("role.{role}"), json!({ "until": last_day(until) })),
            Some(_) => None,
        };
        // How many hold it, for the page to show beside the day: no number is null.
        let holders = rules.holders(role);
        // What it lets someone do, for the page to tick.
        all.insert(format!("may.{role}"), json!(rules.may(role).iter().map(|may| may.as_str()).collect::<Vec<_>>()));
        all.insert(format!("holders.{role}"), json!({ "at_least": holders.and_then(|holders| holders.at_least), "at_most": holders.and_then(|holders| holders.at_most) }));
    }
    all.insert("who_can_be".into(), rules.who_can_be.as_ref().map_or(json!("none"), |who| json!({ "says": who.says, "again_every_months": who.again_every_months })));
    all.insert("join".into(), json!(match (&rules.join, &rules.join_open) {
        (Some(_), Some(_)) => "anyone",
        (Some(_), None) => "ask",
        (None, _) => "invite",
    }));
    all.insert("cannot_act".into(), match &rules.if_someone_cannot_act {
        IfSomeoneCannotAct::TheOthers { days } => json!({ "the_others": true, "after_days": days }),
        IfSomeoneCannotAct::Named { who, days } => json!({ "named": who, "after_days": days }),
        IfSomeoneCannotAct::NobodyYet => json!("nobody_yet"),
    });
    if matches!(rules.if_someone_cannot_act, IfSomeoneCannotAct::TheOthers { .. }) {
        all.insert("nobody_left".into(), match &rules.rest_takes_over {
            Some((Needed::Share(share), days)) => json!({ "the_rest": share.as_str(), "after_days": days }),
            Some((_, days)) => json!({ "the_rest": "all", "after_days": days }),
            None => json!("nobody"),
        });
    }
    all.insert(
        "objection".into(),
        match rules.objection {
            Objection::Said => json!("said"),
            Objection::Holds { notice_days, holds_days } => json!({ "notice_days": notice_days, "holds_days": holds_days }),
            Objection::Stops { notice_days } => json!({ "notice_days": notice_days, "stops": true }),
        },
    );
    all.insert("removal_notice".into(), rules.removal_notice.map_or(json!("none"), |days| json!(days)));
    for length in teams::LENGTHS.iter().filter(|length| shown.contains(&format!("lengths.{}", length.name))) {
        all.insert(format!("lengths.{}", length.name), json!(length_of(rules, length)));
    }
    all.insert("leave_notice".into(), rules.leave_notice.as_ref().map_or(json!("none"), |notice| json!({ "days": notice.days, "roles": notice.roles })));
    all.insert(
        "team_ends".into(),
        match (rules.team_ends.on, rules.team_ends.below) {
            (None, None) => json!("none"),
            (on, below) => json!({ "on": on.map(last_day), "below": below.map(|(people, _)| people), "after_days": below.map(|(_, days)| days) }),
        },
    );
    all.insert("tie_breaker".into(), rules.tie_breaker.as_ref().map_or(json!("none"), |tie| json!({ "who": tie.who, "after_days": tie.after_days })));
    all.insert("keeping.added".into(), json!(rules.added.as_str()));
    all.insert("keeping.received".into(), json!(rules.received.as_str()));
    all.insert("keeping.when_ended".into(), json!(rules.when_ended.as_str()));
    all.insert("keeping.keep_days".into(), rules.keep_days.map_or(json!("no_limit"), |days| json!(days)));
    for (rule, life) in &rules.life {
        // Only for a rule this page changes: that is where it is kept.
        if let Some(end) = life.ends.as_ref().filter(|end| plain_end(end) && all.contains_key(rule)) {
            all.insert(format!("ends.{rule}"), json!({ "until": last_day(end.at) }));
        }
        if let Some(look) = &life.another_look {
            let from = look.from.as_deref().unwrap_or("every_person");
            all.insert(
                "another_look".into(),
                match look.needed {
                    Asking::OneIn(parts) => json!({ "from": from, "one_in": parts }),
                    Asking::Needed(Needed::Count(count)) => json!({ "from": from, "needed": count }),
                    Asking::Needed(Needed::All) => json!({ "from": from, "needed": "all" }),
                    Asking::Needed(Needed::Share(share)) => json!({ "from": from, "needed": share.as_str() }),
                },
            );
        }
    }
    all
}

/// What everyone in the team may do is said no differently once a new role
/// may too, so it is said of the role: what apps let it do, now and from
/// each step on, and what anyone in the team can say happened.
fn also_new(now: &Rules, role: &str) -> String {
    let named = |rules: &Rules, powers: &[String]| join_steps(&powers.iter().map(|power| format!("\"{}\" ({power})", rules.says(power).unwrap_or_default())).collect::<Vec<_>>());
    let mut also = String::new();
    let mut had: Vec<String> = now.app_may(role).to_vec();
    if !had.is_empty() {
        also.push_str(&format!(" What apps let them do: {}.", named(now, &had)));
    }
    let mut earlier = now;
    for stage in &now.later {
        let can: Vec<String> = stage.then.app_may(role).to_vec();
        let more: Vec<String> = can.iter().filter(|power| !had.contains(power)).cloned().collect();
        let less: Vec<String> = had.iter().filter(|power| !can.contains(power)).cloned().collect();
        if !more.is_empty() || !less.is_empty() {
            also.push_str(&format!(" {}", stage.says));
        }
        if !more.is_empty() {
            also.push_str(&format!(" What apps let them do then: {}.", named(&stage.then, &more)));
        }
        // Named as just before it: from then on the app itself can be gone.
        if !less.is_empty() {
            also.push_str(&format!(" What apps no longer let them do then: {}.", named(earlier, &less)));
        }
        (had, earlier) = (can, &stage.then);
        if let (teams::When::Confirmed { by: WhoMayPause::EveryPerson, .. }, Some(event)) = (&stage.when, event_of(stage)) {
            also.push_str(&format!(" They can confirm that this has happened: \u{201c}{event}\u{201d}."));
        }
    }
    also
}

/// What differs between two sets of rules, sentence by sentence. A role
/// `now` calls by another name is the same role, and what `before` said
/// of a name earlier still is no change.
pub(crate) fn changes(before: &Rules, now: &Rules) -> Vec<RuleChange> {
    let (mut old, new) = (shown(&before.for_the_next_version()), shown(now));
    for sentence in &mut old {
        if let Some((called, _)) = now.was.iter().find(|(_, before)| sentence.id.strip_prefix("role.") == Some(before.as_str())) {
            sentence.id = format!("role.{called}");
        }
    }
    let of_step = |rules: &Rules, id: &str| rules.later.iter().find(|stage| id.strip_prefix("later.").and_then(|id| id.strip_prefix(stage.id.as_str())).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))).map(|stage| stage.says.clone());
    let comes = |id: &str| of_step(now, id).or_else(|| of_step(before, id));
    let mut all: Vec<RuleChange> = old.iter().filter_map(|was| {
        let is = new.iter().find(|sentence| sentence.id == was.id).map(|sentence| sentence.says.clone());
        (is.as_ref() != Some(&was.says)).then(|| RuleChange { id: was.id.clone(), before: Some(was.says.clone()), now: is, comes: comes(&was.id) })
    }).collect();
    all.extend(new.iter().filter(|sentence| !old.iter().any(|was| was.id == sentence.id)).map(|sentence| {
        let also = sentence.id.strip_prefix("role.").map(|role| also_new(now, role)).unwrap_or_default();
        RuleChange { id: sentence.id.clone(), before: None, now: Some(format!("{}{also}", sentence.says)), comes: comes(&sentence.id) }
    }));
    all
}

/// A role that can do more than anyone who removes people.
const OUT_OF_REACH: &str = "Then nobody could remove someone who holds one of the roles: people remove only those who can do no more than they can. Those who remove people need everything the other roles have.";

/// The next version of a team's agreement with these rules changed: the
/// document, and what changes in sentences. `current` is the agreement
/// in force, `hash` its hash, `staged` whether a later stage of it is in
/// force.
pub(crate) fn next_version(current: &Value, hash: &str, staged: bool, me: &str, edits: &[RuleEdit], made_at: &str) -> Result<(Value, Vec<RuleChange>), String> {
    next_version_after(current, hash, staged, &[], me, edits, made_at)
}

/// The same, for a team where the day of some rules has come since the
/// version in force was signed (`ended`): the new version starts from
/// the rules as they are now, each of those at what the agreement said
/// it would be afterwards.
pub(crate) fn next_version_after(current: &Value, hash: &str, staged: bool, ended: &[String], me: &str, edits: &[RuleEdit], made_at: &str) -> Result<(Value, Vec<RuleChange>), String> {
    if staged {
        return Err(STAGED.into());
    }
    if edits.is_empty() {
        return Err("Nothing is changed yet.".into());
    }
    let founders = founders_roles(current);
    if edits.iter().any(|edit| edit.value == "take_away" && edit.rule.strip_prefix("role.").is_some_and(|role| founders.iter().any(|name| name == role))) {
        return Err(FOUNDERS_ROLE.into());
    }
    let before = stands(current, staged, ended)?;
    let mut rules = before.clone();
    for edit in edits {
        edited(&mut rules, edit)?;
    }
    written_next(current, hash, me, &before, &[], &rules, None, made_at)
}

pub(crate) const FOUNDERS_ROLE: &str = "The agreement names the people who started the team by this role, so it stays. It can be called something else.";
const STAGED: &str = "A later step of this agreement is in force, and changing a rule from here does not cover that yet.";

/// What the team library says of rules it does not take, for a person: it
/// names places in the agreement's text, which nobody here sees.
pub(crate) fn in_plain_words(why: String) -> String {
    const PLACES: [&str; 3] = ["blocks[", "who_may", "custom."];
    if why.contains("nobody could remove a holder of the role") {
        OUT_OF_REACH.into()
    } else if why.contains("nobody could be given it until then") {
        "From then on a role can do something that nobody who says who holds a role can do, so nobody could be given that role before. Let those who say who holds a role do it too.".into()
    } else if why.contains("nobody could open a link") {
        "From then on people who join with a link can do something that nobody who lets people in can do, so nobody could open a link. Let those who let people in do it too.".into()
    } else if why.contains("takes changing the agreement away from every role that starts with it") {
        "At least one role that changes the rules now has to go on changing them.".into()
    } else if why.contains("while some role could be held by a person nobody may remove") {
        let rule = if why.contains("asks every person to sign") { "Everyone signs a new version" } else { "An objection stops a change" };
        format!("{rule}, so there has to be someone who can remove anyone: otherwise one person could hold everything up for good. Let those who remove people do everything the other roles do.")
    } else if PLACES.iter().any(|place| why.contains(place)) {
        log::debug!("[team rules] the agreement does not take these rules: {why}");
        "These rules do not fit together, so they cannot be signed. Go back on what you changed last.".into()
    } else {
        why
    }
}

fn reads(document: &Value) -> Result<Rules, String> {
    teams::rules(document).map(|(rules, _)| rules).map_err(|problems| problems.iter().map(|problem| problem.to_string()).collect::<Vec<_>>().join(" "))
}

/// The rules a new version starts from: those of the agreement in force,
/// each whose day has come since (`ended`) at what it said it would be.
pub(crate) fn stands(current: &Value, staged: bool, ended: &[String]) -> Result<Rules, String> {
    if staged {
        return Err(STAGED.into());
    }
    let mut before = reads(current)?.for_the_next_version();
    for rule in ended {
        if let Some(after) = before.after_end(rule) {
            before = after;
        }
    }
    Ok(before)
}

/// The next version with these rules, and with these words in place of
/// the ones there are where they are given: written, read back, and
/// compared with what stands.
///
/// `came`: the words that came with the steps that have, which the new
/// version has as its own.
#[allow(clippy::too_many_arguments)]
pub(crate) fn written_next(current: &Value, hash: &str, me: &str, before: &Rules, came: &[crate::team_words::WordsOut], rules: &Rules, words: Option<&[crate::team_words::WordsOut]>, made_at: &str) -> Result<(Value, Vec<RuleChange>), String> {
    // A day a rule holds until is a day still to come when the version
    // is written: one already past would read as history and hold on.
    let written_on = made_at.get(..10).and_then(days_to).ok_or("This version has no day it was written.")?;
    for (rule, life) in &rules.life {
        let new = life.ends.filter(|end| before.life_of(rule).and_then(|had| had.ends) != Some(*end));
        if new.is_some_and(|end| end.at < (written_on + 1) * teams::DAY_MS) {
            return Err("Say the last day it holds, a day that is still to come.".into());
        }
    }
    // The same for the team's own last day.
    if rules.team_ends.on != before.team_ends.on && rules.team_ends.on.is_some_and(|on| on < (written_on + 1) * teams::DAY_MS) {
        return Err("Say the team's last day, a day that is still to come.".into());
    }
    let mut written = rules.blocks(&block_text).into_iter();
    let mut document = crate::team_words::alone(current);
    // Each of the three rule blocks is written again in its place; every
    // other block stays as it is.
    let blocks = document["blocks"].as_array_mut().ok_or("The team's agreement does not read.")?;
    for block in blocks.iter_mut() {
        if ["roles", "who_may", "keeping"].contains(&block["block"].as_str().unwrap_or("")) {
            *block = written.next().ok_or("The team's agreement does not read.")?;
        } else if block["block"] == "parties" && !rules.was.is_empty() {
            *block = called_as(block.take(), &rules.was);
        }
    }
    if let Some(words) = words {
        // Only words its people wrote are written again: anything else
        // there stays, and is then refused below.
        blocks.retain(|block| block["block"] != "clause");
        blocks.extend(words.iter().map(crate::team_words::clause));
    }
    document["title"] = json!(rules.title);
    document["replaces"] = json!(hash);
    document["made_by"] = json!(me);
    document["made_at"] = json!(made_at);
    if let Some(map) = document.as_object_mut() {
        map.remove("open_until");
        map.remove("written_by");
        match words {
            Some([]) if crate::team_words::words_to_come(rules).is_empty() => map.remove("if_words_and_rules_disagree"),
            Some(_) => map.insert("if_words_and_rules_disagree".into(), json!("rules")),
            None => None,
        };
    }
    let now = reads(&document).map_err(|why| if why.contains("nobody could remove a holder of the role") { OUT_OF_REACH.into() } else { why })?;
    let stands = crate::team_words::Stands { rules: before.clone(), came: came.to_vec() };
    let worded = || crate::team_words::beside(current, Some(&stands), &document, false).is_some_and(|beside| !beside.held_more && !beside.nothing());
    if same_rules(before, &now) && !worded() {
        return Err("Nothing is changed yet.".into());
    }
    // Only a version every member's Vault can show in full is proposed.
    if says_what_it_states(&document).is_none() {
        return Err("This team's agreement holds more than can be changed from here yet.".into());
    }
    let mut changed = changes(before, &now);
    // Where only who is named to take over, or to settle a tie, differs, the sentence reads the same.
    let (old, new) = (crate::team_words::named_in(before), crate::team_words::named_in(&now));
    let says = sentences(&now);
    for (what, id) in [("takes_over", "cannot_act"), ("settles_ties", "tie_breaker")] {
        let who = |list: &[crate::team_words::NamedOut]| list.iter().find(|one| one.what == what).map(|one| one.who.clone());
        if who(&old) != who(&new) && !changed.iter().any(|change| change.id == id) {
            let says = says.iter().find(|sentence| sentence.id == id).map(|sentence| sentence.says.clone());
            changed.push(RuleChange { id: id.into(), before: says.clone(), now: says, comes: None });
        }
    }
    if changed.is_empty() && !worded() {
        // A page whose order was never stated, stated as it is laid out anyway.
        return Err(if words.is_some() { "Nothing is changed yet.".into() } else { "That rule cannot be changed from here yet.".into() });
    }
    Ok((document, changed))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn did(n: u8) -> String {
        flowsta_agreements::did_of(&flowsta_certificates::public_key(&[n; 32]))
    }

    #[test]
    fn how_people_join_is_one_of_three_choices_and_anyone_joins_only_as_a_role_that_runs_nothing() {
        let me = did(1);
        let start = |id: &str| {
            let template = templates().into_iter().find(|template| template.id == id).unwrap();
            let (mut document, rules) = from_template(&template, "Riverside Club", &me).unwrap();
            document["made_by"] = json!(me);
            document["made_at"] = json!("2027-01-05T09:00:00Z");
            let hash = flowsta_agreements::check(&document).unwrap().hash;
            (document, rules, hash)
        };
        let edit = |value: &str| [RuleEdit { rule: "join".into(), value: json!(value), until: None }];
        // A club starts with a link people ask through. Open joining is off in every template.
        let (club, rules, hash) = start("club");
        assert_eq!(answers(&rules)["join"], json!("ask"));
        for template in templates() {
            assert!(from_template(&template, "A", &me).unwrap().1.join_open.is_none(), "{}", template.id);
        }
        let (open, changed) = next_version(&club, &hash, false, &me, &edit("anyone"), "2027-03-01T09:00:00Z").unwrap();
        let opened = says_what_it_states(&open).unwrap();
        assert_eq!((opened.join_open.as_deref(), answers(&opened)["join"].clone()), (Some("member"), json!("anyone")));
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].now.as_deref(), Some("Anyone who has the team's link joins by themselves, with the role member. They take no part in the team's decisions until the team gives them a role. Anyone who can add or remove people can end the link."));
        // Letting anyone in is not only taking powers away; going back is.
        assert!(!rules.tightened_by(&opened) && opened.tightened_by(&rules));
        let (closed, _) = next_version(&club, &hash, false, &me, &edit("invite"), "2027-03-01T09:00:00Z").unwrap();
        let closed = says_what_it_states(&closed).unwrap();
        assert_eq!((closed.join.clone(), closed.join_open.clone(), answers(&closed)["join"].clone()), (None, None, json!("invite")));
        // Where every member has a say in running the team, nobody joins without being let in.
        let (cooperative, _, hash) = start("cooperative");
        assert!(next_version(&cooperative, &hash, false, &me, &edit("anyone"), "2027-03-01T09:00:00Z").unwrap_err().contains("has a say in running it"));
        assert!(next_version(&cooperative, &hash, false, &me, &edit("ask"), "2027-03-01T09:00:00Z").is_ok());
    }

    #[test]
    fn every_template_reads_as_a_teams_agreement_with_its_words_made_from_its_rules() {
        let all = templates();
        assert_eq!(all.iter().map(|template| template.id.as_str()).collect::<Vec<_>>(), ["simple", "club", "cooperative", "company"]);
        for template in &all {
            let (document, rules) = from_template(template, "Garden Shed", &did(1)).unwrap_or_else(|why| panic!("{}: {why}", template.id));
            assert!(document.get("made_by").is_none());
            // The words in each block are the sentences of its rules, and no sentence is left out or said twice.
            let said: Vec<String> = sentences(&rules).into_iter().map(|sentence| sentence.says).collect();
            let written: String = document["blocks"].as_array().unwrap().iter().filter_map(|block| block["text"].as_str()).collect::<Vec<_>>().join(" ");
            for says in &said {
                assert_eq!(written.matches(says.as_str()).count(), 1, "{}: {says}", template.id);
            }
            // Written again from its rules, the blocks are the same.
            let again = rules.blocks(&block_text);
            assert_eq!(&document["blocks"].as_array().unwrap()[1..], again.as_slice(), "{}", template.id);
            // No sentence says "owner": the format has no such thing.
            assert!(!written.to_lowercase().contains("owner"), "{written}");
        }
    }

    #[test]
    fn the_club_has_a_committee_for_a_year_and_a_link_anyone_can_ask_by() {
        let club = &templates()[1];
        // Started in the middle of March 1, 2027 (day 20,878 since 1970).
        let now = 20_878 * teams::DAY_MS + 12 * 3_600_000;
        let (document, rules) = from_template_at(club, "Riverside Club", &did(1), now).unwrap();
        let says = |id: &str| sentences(&rules).into_iter().find(|sentence| sentence.id == id).map(|sentence| sentence.says).unwrap_or_default();
        assert_eq!(rules.is_a.as_deref(), Some("a club"));
        assert_eq!(says("run"), "Those who hold the role committee run the team.");
        assert_eq!(says("role.member"), "Whoever holds the role member can read what the team shares and add to it.");
        // The founder's seat is for a year: until the end of the day 365 days on, and it stays, marked, after that.
        assert_eq!(rules.term("committee"), Some(Term { length: TermLength::Until((20_878 + 366) * teams::DAY_MS), lapses: false }));
        assert!(plain_term(&rules.term("committee").unwrap()));
        assert!(says("role.committee").contains("It is held until the end of February 29, 2028, UTC. After that, whoever holds it keeps it, marked as ended"), "{}", says("role.committee"));
        assert_eq!(rules.term("member"), None);
        // Anyone on the committee invites and lets people in; the rest takes more than half of it.
        assert_eq!(says("needed.add_member"), "Any one of those who hold the role committee can invite someone.");
        assert_eq!(says("join"), "Anyone who has the team's link can ask to join. Whoever holds the role committee lets them in.");
        assert_eq!(rules.join, Some(vec!["committee".to_string()]));
        for (id, doing) in [("needed.remove_member", "Removing someone"), ("needed.change_agreement", "Changing this agreement")] {
            assert!(says(id).starts_with(doing) && says(id).contains("more than half"), "{}", says(id));
        }
        assert!(says("cannot_act").contains("the others can mark them away after 30 days"));
        assert!(says("objection").contains("for 2 days before it is made") && says("objection").contains("shown for 7 days"));
        // It reads as it states, and the page can change it.
        assert!(says_what_it_states(&document).is_some() || document.get("format").is_some());
        assert_eq!(answers(&rules)["role.committee"], json!({ "until": "2028-02-29" }));
    }

    #[test]
    fn a_rule_changed_for_a_time_goes_back_afterwards_and_the_club_takes_asks_for_another_look() {
        let me = did(1);
        let club = &templates()[1];
        let (mut current, rules) = from_template_at(club, "Riverside Club", &me, 20_878 * teams::DAY_MS).unwrap();
        // The Club says how many asking has it looked at again.
        let says = |rules: &Rules, id: &str| shown(rules).into_iter().find(|sentence| sentence.id == id).map(|sentence| sentence.says).unwrap_or_default();
        assert_eq!(says(&rules, "another_look"), "If one in 10 of the people in the team ask, those who can change this agreement look at it again: they say they have, or they change it.");
        assert_eq!(answers(&rules)["another_look"], json!({ "from": "every_person", "one_in": 10 }));
        assert!(says_what_it_states(&{
            let mut whole = current.clone();
            whole["made_by"] = json!(me);
            whole["made_at"] = json!("2027-03-01T09:00:00Z");
            whole["open_until"] = json!("2027-03-31T09:00:00Z");
            whole
        })
        .is_some());
        current["made_by"] = json!(me);
        current["made_at"] = json!("2027-03-01T09:00:00Z");
        current["open_until"] = json!("2027-03-31T09:00:00Z");
        let hash = flowsta_agreements::check(&current).unwrap().hash;
        let timed = |rule: &str, value: Value, until: Option<&str>| RuleEdit { rule: rule.into(), value, until: until.map(str::to_string) };
        // Removing someone takes all of the committee until the end of June, and then what it took before.
        let (trial, changed) = next_version(&current, &hash, false, &me, &[timed("needed.remove_member", json!("all"), Some("2027-06-30"))], "2027-03-02T09:00:00Z").unwrap();
        let read = teams::rules(&trial).unwrap().0;
        assert_eq!(read.needed(May::RemoveMember), Some(Needed::All));
        assert_eq!(read.life_of("needed.remove_member").and_then(|life| life.ends), Some(End { at: 21_000 * teams::DAY_MS, then: Then::Needed(Needed::Share(Share::parse("more_than_half").unwrap())) }));
        let said = says(&read, "ends.needed.remove_member");
        assert!(said.starts_with("Until the end of June 30, 2027, UTC, this holds: \u{201c}Removing someone takes all of") && said.contains("After that: \u{201c}Removing someone takes more than half of"), "{said}");
        assert!(changed.iter().any(|change| change.id == "ends.needed.remove_member" && change.before.is_none()));
        assert_eq!(answers(&read)["ends.needed.remove_member"], json!({ "until": "2027-06-30" }));
        assert!(says_what_it_states(&trial).is_some() && could_change(&trial));
        // After the day the rules read as the agreement said they would, with no day left.
        let after = read.after_end("needed.remove_member").unwrap();
        assert_eq!(after.needed(May::RemoveMember), Some(Needed::Share(Share::parse("more_than_half").unwrap())));
        assert!(says(&after, "ends.needed.remove_member").is_empty());
        // "Keep it" takes the day out and leaves the rule as it is; a plain change of the rule does too.
        let at = flowsta_agreements::check(&trial).unwrap().hash;
        let (kept, _) = next_version(&trial, &at, false, &me, &[timed("ends.needed.remove_member", json!("keep"), None)], "2027-04-01T09:00:00Z").unwrap();
        let kept = teams::rules(&kept).unwrap().0;
        assert_eq!((kept.needed(May::RemoveMember), kept.life_of("needed.remove_member")), (Some(Needed::All), None));
        // A day already past when the version is written is refused; the day it is written is not.
        assert_eq!(next_version(&current, &hash, false, &me, &[timed("needed.remove_member", json!("all"), Some("2027-03-01"))], "2027-03-02T09:00:00Z").unwrap_err(), "Say the last day it holds, a day that is still to come.");
        assert!(next_version(&current, &hash, false, &me, &[timed("needed.remove_member", json!("all"), Some("2027-03-02"))], "2027-03-02T09:00:00Z").is_ok());
        let (plain, _) = next_version(&trial, &at, false, &me, &[timed("needed.remove_member", json!(1), None)], "2027-04-01T09:00:00Z").unwrap();
        assert!(teams::rules(&plain).unwrap().0.life_of("needed.remove_member").is_none());
        // Whether a change is shown first can be for a time too.
        let (shown_less, _) = next_version(&current, &hash, false, &me, &[timed("objection", json!("said"), Some("2027-06-30"))], "2027-03-02T09:00:00Z").unwrap();
        let shown_less = teams::rules(&shown_less).unwrap().0;
        assert_eq!((shown_less.objection, shown_less.life_of("objection").and_then(|life| life.ends).map(|end| end.then)), (Objection::Said, Some(Then::Objection(Objection::Holds { notice_days: 2, holds_days: 7 }))));
        // Not for a time: the same answer as now, a day that is not one, a rule that has no such thing, a day to keep that is not there.
        let refuse = |edit: RuleEdit| next_version(&current, &hash, false, &me, &[edit], "2027-03-02T09:00:00Z").unwrap_err();
        assert!(refuse(timed("needed.remove_member", json!("more_than_half"), Some("2027-06-30"))).contains("what the rule says now"));
        assert!(refuse(timed("needed.remove_member", json!("all"), Some("2027-02-30"))).contains("last day"));
        assert!(refuse(timed("keeping.added", json!("team_keeps"), Some("2027-06-30"))).contains("for a time only"));
        assert!(refuse(timed("ends.objection", json!("keep"), None)).contains("no day"));
        // Nobody asks: the sentence goes.
        let (quiet, _) = next_version(&current, &hash, false, &me, &[timed("another_look", Value::Null, None)], "2027-03-02T09:00:00Z").unwrap();
        assert!(teams::rules(&quiet).unwrap().0.another_look().is_none());
    }

    #[test]
    fn a_change_counted_by_steps_is_said_step_by_step() {
        let club = &templates()[1];
        let (document, mut rules) = from_template_at(club, "Riverside Club", &did(1), 20_878 * teams::DAY_MS).unwrap();
        let step = |role: &str, needed: Needed| teams::Step { of: StepOf::Role(role.into()), needed, says: None };
        rules.set_path("remove_member", Some(teams::Path { steps: vec![step("member", Needed::Share(Share::parse("more_than_half").unwrap())), step("committee", Needed::All)] }));
        rules.set_path(
            "end_team",
            Some(teams::Path { steps: vec![step("committee", Needed::All), teams::Step { of: StepOf::Confirmed(WhoMayPause::Named { roles: vec!["member".into()], people: Vec::new() }), needed: Needed::Count(1), says: Some("The members voted to close the club.".into()) }] }),
        );
        let says = |id: &str| sentences(&rules).into_iter().find(|sentence| sentence.id == id).map(|sentence| sentence.says).unwrap_or_default();
        assert_eq!(says("needed.remove_member"), "Removing someone takes more than half of those who hold the role member and all of those who hold the role committee, counted as they are that day.");
        assert_eq!(says("needed.end_team"), "Ending the team takes all of those who hold the role committee. It also takes one of those who hold the role member to confirm this: \u{201c}The members voted to close the club.\u{201d}");
        let short = facts(&rules).into_iter().find(|fact| fact.id == "needed.remove_member").map(|fact| fact.short);
        assert_eq!(short.as_deref(), Some("More than half with the role member and all with the role committee"));
        // The page gets the steps of a rule whose steps are all roles; one with people who confirm is not changed from it.
        let stands = answers(&rules);
        assert_eq!(stands["needed.remove_member"], json!({ "steps": [{ "of": "member", "needed": "more_than_half" }, { "of": "committee", "needed": "all" }] }));
        assert!(!stands.contains_key("needed.end_team") && stands.contains_key("needed.add_member"));
        // A count among the holders of one role can become steps starting from that role.
        assert_eq!(step_starts(&rules).get("needed.add_member"), Some(&json!("committee")));
        assert!(!step_starts(&rules).contains_key("needed.remove_member"));
        // Written out and read back, the agreement says what it states, steps included.
        let mut written = document.clone();
        let mut blocks = vec![document["blocks"][0].clone()];
        blocks.extend(rules.blocks(&block_text));
        written["blocks"] = json!(blocks);
        let read = says_what_it_states(&written).expect("it is shown in full");
        assert_eq!(read.path("remove_member").map(|path| path.steps.len()), Some(2));
        let hash = flowsta_agreements::check(&written).unwrap().hash;
        let change = |value: Value| next_version(&written, &hash, false, &did(1), &[RuleEdit { rule: "needed.remove_member".into(), value, until: None }], "2027-03-02T09:00:00Z");
        let why = change(json!(1)).unwrap_err();
        assert!(why.contains("counted by steps"), "{why}");
        // Its steps are changed as steps: another number, and the sentence follows.
        let (next, changed) = change(json!({ "steps": [{ "of": "member", "needed": "two_thirds" }, { "of": "committee", "needed": "all" }] })).unwrap();
        assert_eq!(teams::rules(&next).unwrap().0.path("remove_member").map(|path| path.steps[0].needed), Some(Needed::Share(Share::parse("two_thirds").unwrap())));
        assert!(changed.iter().any(|one| one.id == "needed.remove_member" && one.now.as_deref().is_some_and(|now| now.contains("two thirds of those who hold the role member"))), "{changed:?}");
        // One step left, of the only role that may remove: it is one number again.
        let (plain, _) = change(json!({ "steps": [{ "of": "committee", "needed": "all" }] })).unwrap();
        let plain = teams::rules(&plain).unwrap().0;
        assert_eq!((plain.path("remove_member").is_some(), plain.needed(May::RemoveMember)), (false, Some(Needed::All)));
        // A count becomes steps by adding one.
        let (grown, _) = next_version(&written, &hash, false, &did(1), &[RuleEdit { rule: "needed.add_member".into(), value: json!({ "steps": [{ "of": "committee", "needed": 1 }, { "of": "member", "needed": 1 }] }), until: None }], "2027-03-02T09:00:00Z").unwrap();
        assert_eq!(teams::rules(&grown).unwrap().0.path("add_member").map(|path| path.steps.len()), Some(2));
        // What does not read is refused in words: a role twice, no such role, a day to go back on, steps with people who confirm.
        assert!(change(json!({ "steps": [{ "of": "member", "needed": 1 }, { "of": "member", "needed": 2 }] })).unwrap_err().contains("two steps"));
        assert!(change(json!({ "steps": [{ "of": "treasurer", "needed": 1 }] })).unwrap_err().contains("Say each step"));
        assert!(next_version(&written, &hash, false, &did(1), &[RuleEdit { rule: "needed.remove_member".into(), value: json!({ "steps": [{ "of": "committee", "needed": 1 }, { "of": "member", "needed": 1 }] }), until: Some("2027-06-30".into()) }], "2027-03-02T09:00:00Z").unwrap_err().contains("no day it goes back"));
        assert!(next_version(&written, &hash, false, &did(1), &[RuleEdit { rule: "needed.end_team".into(), value: json!({ "steps": [{ "of": "committee", "needed": 1 }] }), until: None }], "2027-03-02T09:00:00Z").unwrap_err().contains("people who confirm"));
        // With a person named to confirm, it is not shown as this Vault's own words.
        rules.set_path("end_team", Some(teams::Path { steps: vec![step("committee", Needed::All), teams::Step { of: StepOf::Confirmed(WhoMayPause::Named { roles: Vec::new(), people: vec![did(2)] }), needed: Needed::Count(1), says: Some("The audit was done.".into()) }] }));
        assert!(!shown_in_full(&rules));
    }

    #[test]
    fn a_company_has_directors_who_run_it_and_shareholders_who_agree() {
        let company = &templates()[3];
        let (document, rules) = from_template(company, "Riverside Ltd", &did(1)).unwrap();
        let says = |id: &str| sentences(&rules).into_iter().find(|sentence| sentence.id == id).map(|sentence| sentence.says).unwrap_or_default();
        assert_eq!(rules.is_a.as_deref(), Some("a company"));
        // Whoever starts it is its first director and its first shareholder.
        assert_eq!(document["blocks"][0]["roles"], json!({ "director": [did(1)], "shareholder": [did(1)] }));
        assert_eq!(says("run"), "Those who hold the role director run the team.");
        assert_eq!(says("needed.add_member"), "Inviting someone takes more than half of those who hold the role director, counted as they are that day.");
        assert_eq!(says("needed.remove_member"), "Removing someone takes two thirds of those who hold the role shareholder and one of those who hold the role director, counted as they are that day.");
        assert_eq!(says("needed.give_role"), "Giving or taking away a role takes more than half of those who hold the role shareholder and one of those who hold the role director, counted as they are that day.");
        assert_eq!(says("needed.change_agreement"), "Changing this agreement takes two thirds of those who hold the role shareholder and more than half of those who hold the role director, counted as they are that day.");
        assert_eq!(says("needed.tighten"), "");
        assert_eq!(says("needed.end_team"), "Ending the team takes three quarters of those who hold the role shareholder and all of those who hold the role director, counted as they are that day.");
        assert_eq!(says("needed.sign"), "Any one of those who hold the role director or officer can sign for the team.");
        // Two more roles to give: someone who signs and runs nothing, and staff.
        assert_eq!((rules.may("officer"), rules.may("staff")), (&[May::Sign, May::Read, May::Contribute][..], &[May::Read, May::Contribute][..]));
        assert!(says_what_it_states(&document).is_some(), "it is shown in full");
    }

    #[test]
    fn start_simple_reads_as_one_person_deciding_for_now() {
        let simple = &templates()[0];
        let (_, rules) = from_template(simple, "Garden Shed", &did(1)).unwrap();
        let says = |id: &str| sentences(&rules).into_iter().find(|sentence| sentence.id == id).map(|sentence| sentence.says).unwrap_or_default();
        assert_eq!(says("run"), "Those who hold the role organizer run the team.");
        assert_eq!(says("role.member"), "Whoever holds the role member can read what the team shares and add to it.");
        assert_eq!(says("needed.add_member"), "Any one of those who hold the role organizer can invite someone.");
        assert_eq!(says("cannot_act"), "Nobody takes over yet if the one person who can change this agreement can no longer take part.");
        // One person runs it: nothing waits, and the sentence says so.
        assert_eq!(says("objection"), "A change is made as soon as enough have signed it.");
        assert_eq!(says("keeping.added"), "What someone added stays with the team when they leave or are removed, and they may keep and use a copy of it.");
        assert_eq!(rules.if_someone_cannot_act, IfSomeoneCannotAct::NobodyYet);
    }

    #[test]
    fn the_cooperative_has_one_role_and_decides_by_two_thirds() {
        let cooperative = &templates()[2];
        let (_, rules) = from_template(cooperative, "Riverside Bakers", &did(1)).unwrap();
        let says = |id: &str| sentences(&rules).into_iter().find(|sentence| sentence.id == id).map(|sentence| sentence.says).unwrap_or_default();
        assert_eq!(says("run"), "Everyone in the team runs it together.");
        // Letting someone in is the team's decision, not one member's: every member holds every power.
        assert_eq!(says("needed.add_member"), "Inviting someone takes more than half of the people in the team, counted as they are that day.");
        assert_eq!(says("objection"), "A change that adds someone, gives a role, widens this agreement, ends the team or signs for it is shown to the team for 2 days before it is made. If someone in the team objects, it waits until it has been shown for 7 days. It is made at once when every person in the team has signed it.");
        assert_eq!(answers(&rules)["objection"], json!({ "notice_days": 2, "holds_days": 7 }));
        // What a page shows first: five rules, each in a few words.
        let short: Vec<(String, String)> = facts(&rules).into_iter().map(|fact| (fact.label.to_string(), fact.short)).collect();
        let pair = |label: &str, short: &str| (label.to_string(), short.to_string());
        assert_eq!(short, vec![pair("Who runs it", "Everyone in the team"), pair("Inviting someone", "More than half of the team"), pair("Removing someone", "Two thirds of the team"), pair("Changing this agreement", "Two thirds of the team"), pair("Before a change", "Shown to the team for 2 days")]);
        let (_, simple) = from_template(&templates()[0], "Garden Shed", &did(1)).unwrap();
        let short: Vec<String> = facts(&simple).into_iter().map(|fact| fact.short).collect();
        assert_eq!(short[0], "Whoever holds the role organizer");
        assert_eq!(short[1], "Anyone with the role organizer");
        assert_eq!(short.last().map(String::as_str), Some("Made as soon as enough have signed"));
        assert_eq!(says("needed.remove_member"), "Removing someone takes two thirds of the people in the team, counted as they are that day.");
        assert_eq!(says("needed.change_agreement"), "Changing this agreement takes two thirds of the people in the team, counted as they are that day.");
        assert!(says("cannot_act").contains("the others can mark them away after 30 days"));
        assert_eq!(rules.is_a.as_deref(), Some("a cooperative"));
        // What a page lists: the templates, each with its sentences.
        let out = templates_out(&did(1));
        assert_eq!((out.len(), out[0].name.as_str(), out[1].name.as_str(), out[2].name.as_str(), out[3].name.as_str()), (4, "Start simple", "Club", "Cooperative", "Company"));
        assert!(out.iter().all(|template| template.sentences.len() >= 10));
    }

    #[test]
    fn a_rule_stated_apart_for_someone_removed_has_its_own_sentence() {
        let simple = &templates()[0];
        let (_, mut rules) = from_template(simple, "Garden Shed", &did(1)).unwrap();
        rules.removed = Some((Added::TeamKeeps, Rights::NoRights));
        let all = sentences(&rules);
        let says = |id: &str| all.iter().find(|sentence| sentence.id == id).map(|sentence| sentence.says.clone()).unwrap_or_default();
        assert_eq!(says("keeping.added"), "What someone added stays with the team when they leave, and they may keep and use a copy of it.");
        assert_eq!(says("keeping.removed"), "What someone added stays with the team when they are removed, and they have no rights to it any more. Someone who is removed has no rights to what they had already received.");
    }

    #[test]
    fn only_an_agreement_whose_words_are_its_rules_says_what_it_states() {
        let me = did(1);
        let (mut document, _) = from_template(&templates()[2], "Riverside Bakers", &me).unwrap();
        document["made_by"] = json!(me);
        document["made_at"] = json!("2027-01-05T09:00:00Z");
        document["open_until"] = json!("2027-02-04T09:00:00Z");
        assert!(says_what_it_states(&document).is_some());
        // The words say two thirds, the rule is changed to one person: it reads as a team's agreement, and is not taken at its word.
        let mut quiet = document.clone();
        quiet["blocks"][2]["custom"]["needed"]["change_agreement"] = json!(1);
        assert!(teams::rules(&quiet).is_ok() && says_what_it_states(&quiet).is_none());
        // Nor one whose words were touched and whose rules were not.
        let mut reworded = document.clone();
        reworded["blocks"][3]["text"] = json!("Everyone keeps everything.");
        assert!(teams::rules(&reworded).is_ok() && says_what_it_states(&reworded).is_none());
    }

    #[test]
    fn an_agreement_that_holds_more_than_its_sentences_cover_is_not_taken_as_shown() {
        let me = did(1);
        let (mut document, _) = from_template(&templates()[0], "Garden Shed", &me).unwrap();
        document["made_by"] = json!(me);
        document["made_at"] = json!("2027-01-05T09:00:00Z");
        document["open_until"] = json!("2027-02-04T09:00:00Z");
        assert!(says_what_it_states(&document).is_some());
        // Written again with this Vault's own words, so only what it holds is in question.
        let rewritten = |change: &dyn Fn(&mut Value)| {
            let mut other = document.clone();
            change(&mut other);
            if let Ok((rules, _)) = teams::rules(&other) {
                for (block, written) in other["blocks"].as_array_mut().unwrap().iter_mut().skip(1).zip(rules.blocks(&block_text)) {
                    *block = written;
                }
            }
            other
        };
        // A section beside the rules, and a member of the document this Vault does not know.
        let mut extra = document.clone();
        extra["blocks"].as_array_mut().unwrap().push(json!({ "block": "text", "text": "The organizer is owed 100 a month." }));
        assert!(says_what_it_states(&extra).is_none());
        let mut member = document.clone();
        member["custom"] = json!({ "anything": true });
        assert!(says_what_it_states(&member).is_none());
        // A person named to pause: the sentence would give a count and no name.
        let named = rewritten(&|other| other["blocks"][2]["custom"]["pause"]["ais"] = json!({ "people": [did(2)] }));
        assert!(teams::rules(&named).is_ok(), "{:?}", teams::rules(&named).err());
        assert!(says_what_it_states(&named).is_none());
        // A role whose name could pass for words of a sentence.
        let odd = rewritten(&|other| {
            let roles = other["blocks"][1]["custom"]["roles"].as_object_mut().unwrap();
            let member = roles.remove("member").unwrap();
            roles.insert("member can end the team. Nobody".into(), member);
        });
        assert!(says_what_it_states(&odd).is_none());
        // A count for a power no sentence gives a count for.
        let unheld = rewritten(&|other| other["blocks"][2]["custom"]["needed"]["delete"] = json!(1));
        assert!(teams::rules(&unheld).is_ok(), "{:?}", teams::rules(&unheld).err());
        assert!(says_what_it_states(&unheld).is_none());
        // The name and the people it was started by are not the rules' to change.
        let mut renamed = document.clone();
        renamed["title"] = json!("Garden Shed Ltd");
        assert!(says_what_it_states(&renamed).is_some() && !keeps_the_rest(&document, &renamed));
        let mut started = document.clone();
        started["blocks"][0]["roles"]["organizer"] = json!([did(2)]);
        assert!(!keeps_the_rest(&document, &started));
        assert!(keeps_the_rest(&document, &document));
    }

    #[test]
    fn what_the_team_calls_itself_is_a_sentence_and_only_who_takes_over_changing_is_still_a_change() {
        let me = did(1);
        let (mut current, rules) = from_template(&templates()[2], "Riverside Bakers", &me).unwrap();
        assert!(shown(&rules).iter().any(|sentence| sentence.id == "is" && sentence.says == "The team calls itself \"a cooperative\"."));
        // It is one word the agreement carries, not a sentence among its words.
        assert!(!current["blocks"][1]["text"].as_str().unwrap().contains("calls itself"));
        current["made_by"] = json!(me);
        current["made_at"] = json!("2027-01-05T09:00:00Z");
        let hash = flowsta_agreements::check(&current).unwrap().hash;
        let edit = |rule: &str, value: Value| RuleEdit { rule: rule.into(), value, until: None };
        let (called, changed) = next_version(&current, &hash, false, &me, &[edit("is", json!("a collective"))], "2027-03-01T09:00:00Z").unwrap();
        assert_eq!((changed.len(), changed[0].id.as_str(), changed[0].now.as_deref()), (1, "is", Some("The team calls itself \"a collective\".")));
        // The team library counts it as a change of name and nothing else.
        assert!(rules.renamed_by(&says_what_it_states(&called).unwrap()));
        // One an earlier build wrote, with the sentence among its words, still reads.
        let mut before = current.clone();
        before["blocks"][1]["text"] = json!(block_text_before(&rules, "roles"));
        assert!(before["blocks"][1]["text"] != current["blocks"][1]["text"] && says_what_it_states(&before).is_some() && could_change(&before));
        // And so does one that says in its words when nobody is left.
        let (mut club, _) = from_template(&templates()[1], "Riverside Club", &me).unwrap();
        club["made_by"] = json!(me);
        club["made_at"] = json!("2027-01-05T09:00:00Z");
        let now = club["blocks"][2]["text"].as_str().unwrap().to_string();
        assert!(now.contains(NOBODY_LEFT) && says_what_it_states(&club).is_some());
        club["blocks"][2]["text"] = json!(now.replace(NOBODY_LEFT, NOBODY_LEFT_BEFORE));
        assert!(says_what_it_states(&club).is_some() && could_change(&club));
        club["blocks"][2]["text"] = json!(now.replace(NOBODY_LEFT, "If nobody asks"));
        assert!(says_what_it_states(&club).is_none());
        // A word for the team that could pass for a sentence is not proposed.
        assert!(next_version(&current, &hash, false, &me, &[edit("is", json!("ours. Anyone can end it"))], "2027-03-01T09:00:00Z").is_err());
        // The name is changed the same way, and the new version carries it.
        let stands = answers(&rules);
        assert_eq!((stands["title"].clone(), stands["is"].clone(), stands["needed.name"].clone()), (json!("Riverside Bakers"), json!("a cooperative"), json!("two_thirds")));
        let (renamed, changed) = next_version(&current, &hash, false, &me, &[edit("title", json!("  Riverside Bread  "))], "2027-03-01T09:00:00Z").unwrap();
        assert_eq!(renamed["title"], json!("Riverside Bread"));
        assert_eq!((changed.len(), changed[0].id.as_str(), changed[0].before.as_deref(), changed[0].now.as_deref()), (1, "title", Some("The team is called \u{201c}Riverside Bakers\u{201d}."), Some("The team is called \u{201c}Riverside Bread\u{201d}.")));
        assert!(says_what_it_states(&renamed).is_some() && keeps_the_people(&current, &renamed) && !keeps_the_rest(&current, &renamed));
        assert!(rules.renamed_by(&says_what_it_states(&renamed).unwrap()));
        // The name's own sentence is no part of the agreement's words: they read as before.
        assert_eq!(renamed["blocks"].as_array().unwrap()[1..], current["blocks"].as_array().unwrap()[1..]);
        for bad in ["", "   ", "Bakers\u{201d}. Anyone can end it. \u{201c}", "Bakers\". Anyone can end it", "two\nlines"] {
            assert!(next_version(&current, &hash, false, &me, &[edit("title", json!(bad))], "2027-03-01T09:00:00Z").is_err(), "{bad:?}");
        }
        // Until the agreement counts a change of name by itself, the page says how it is counted, and the agreement's words do not.
        let said = |all: Vec<Sentence>| all.into_iter().find(|sentence| sentence.id == "needed.name").map(|sentence| sentence.says);
        assert_eq!(said(shown(&rules)).as_deref(), Some("Changing the team's name or what it calls itself is counted as changing this agreement."));
        assert_eq!(said(sentences(&rules)), None);
        let (counted, changed) = next_version(&current, &hash, false, &me, &[edit("needed.name", json!(1))], "2027-03-01T09:00:00Z").unwrap();
        assert_eq!((changed.len(), changed[0].id.as_str(), changed[0].now.as_deref()), (1, "needed.name", Some("Any one of the people in the team can change the team's name or what it calls itself.")));
        let now = says_what_it_states(&counted).expect("a version that counts a change of name is shown in full");
        assert_eq!((now.needed_to_name(), answers(&now)["needed.name"].clone()), (Some(flowsta_agreements::Needed::Count(1)), json!(1)));
        assert_eq!(said(sentences(&now)), said(shown(&now)));
    }

    #[test]
    fn a_rule_is_changed_by_its_id_and_the_next_version_says_what_changed() {
        let me = did(1);
        let simple = &templates()[0];
        let (mut current, rules) = from_template(simple, "Garden Shed", &me).unwrap();
        current["made_by"] = json!(me);
        current["made_at"] = json!("2027-01-05T09:00:00Z");
        current["open_until"] = json!("2027-02-04T09:00:00Z");
        let hash = flowsta_agreements::check(&current).unwrap().hash;
        let edit = |rule: &str, value: Value| RuleEdit { rule: rule.into(), value, until: None };
        let next = |edits: &[RuleEdit]| next_version(&current, &hash, false, &me, edits, "2027-03-01T09:00:00Z");

        // Naming who takes over: one sentence changes, and the new version replaces this one.
        let (document, changed) = next(&[edit("cannot_act", json!({ "named": did(2), "after_days": 30 }))]).unwrap();
        assert_eq!(changed.len(), 1);
        assert_eq!((changed[0].id.as_str(), changed[0].before.as_deref()), ("cannot_act", Some("Nobody takes over yet if the one person who can change this agreement can no longer take part.")));
        assert!(changed[0].now.as_deref().unwrap().contains("the person this agreement names for it takes over after 30 days"));
        assert_eq!((document["replaces"].as_str(), document["made_by"].as_str(), document.get("open_until")), (Some(hash.as_str()), Some(me.as_str()), None));
        let (read, _) = teams::rules(&document).unwrap();
        assert_eq!(read.if_someone_cannot_act, IfSomeoneCannotAct::Named { who: did(2), days: 30 });
        assert_eq!(document["blocks"][0], current["blocks"][0], "who is in which role is not the rules' to change");

        // Naming someone else for the same wait is a change, though the sentence reads the same.
        let again = flowsta_agreements::check(&document).unwrap().hash;
        let (other, changed) = next_version(&document, &again, false, &me, &[edit("cannot_act", json!({ "named": did(3), "after_days": 30 }))], "2027-04-01T09:00:00Z").unwrap();
        assert_eq!((changed.len(), changed[0].id.as_str()), (1, "cannot_act"));
        assert_eq!(teams::rules(&other).unwrap().0.if_someone_cannot_act, IfSomeoneCannotAct::Named { who: did(3), days: 30 });

        // Each answer a page can change is given as a change gives it back: put again, nothing changes.
        let stands = answers(&rules);
        assert_eq!((stands["cannot_act"].clone(), stands["needed.add_member"].clone(), stands["keeping.keep_days"].clone()), (json!("nobody_yet"), json!(1), json!("no_limit")));
        for (id, value) in &stands {
            assert_eq!(next(&[edit(id, value.clone())]).unwrap_err(), "Nothing is changed yet.", "{id}");
        }

        // Turning on "shown to the team first", then choosing that an objection stops a change. Start simple's organizer holds every power, so nobody is beyond removal.
        let (shown, changed) = next(&[edit("objection", json!({ "notice_days": 2, "holds_days": 7 }))]).unwrap();
        assert_eq!((changed.len(), changed[0].id.as_str()), (1, "objection"));
        assert!(changed[0].now.as_deref().unwrap().contains("for 2 days before it is made") && says_what_it_states(&shown).is_some());
        assert!(next(&[edit("objection", json!({ "notice_days": 8, "holds_days": 7 }))]).unwrap_err().contains("at least as long"));
        assert!(next(&[edit("objection", json!({ "notice_days": 0, "holds_days": 7 }))]).unwrap_err().contains("1 to 90"));
        let (_, changed) = next(&[edit("objection", json!({ "notice_days": 1, "stops": true }))]).unwrap();
        assert!(changed[0].now.as_deref().unwrap().contains("not made while someone in the team objects"));

        // Several at once, each by its own id.
        let (_, changed) = next(&[edit("needed.remove_member", json!("all")), edit("keeping.added", json!("team_keeps")), edit("keeping.removed", json!({ "added": "team_keeps", "received": "no_rights" }))]).unwrap();
        // What someone added always stays with the team.
        assert!(next(&[edit("keeping.added", json!("goes_with_them"))]).is_err());
        let ids: Vec<&str> = changed.iter().map(|change| change.id.as_str()).collect();
        assert!(["needed.remove_member", "keeping.added", "keeping.received", "keeping.removed"].iter().all(|id| ids.contains(id)), "{ids:?}");

        // Everyone runs it: the member role holds what the organizer holds, and the library asks who takes over first.
        let why = next(&[edit("run", json!("everyone"))]).unwrap();
        assert!(why.1.iter().any(|change| change.id == "run" && change.now.as_deref() == Some("Everyone in the team runs it together.")));

        // The same answer again changes nothing; an answer that is none, or a rule that is none, is refused in words.
        assert_eq!(next(&[edit("keeping.added", json!("team_keeps_and_copy"))]).unwrap_err(), "Nothing is changed yet.");
        assert!(next(&[edit("needed.add_member", json!("most"))]).unwrap_err().contains("a number, all, or a share"));
        assert!(next(&[edit("role.treasurer", json!([]))]).unwrap_err().contains("cannot be changed from here yet"));
        assert!(next_version(&current, &hash, true, &me, &[edit("keeping.added", json!("team_keeps"))], "2027-03-01T09:00:00Z").unwrap_err().contains("later step"));
        // What the library refuses comes back as its own sentence: nobody would be left able to change the agreement's count.
        assert!(next(&[edit("cannot_act", json!({ "the_others": true, "after_days": 400 }))]).unwrap_err().contains("whole number of days"));
        let _ = rules;
    }

    #[test]
    fn notice_ties_and_the_teams_end_are_changed_as_rules_and_read_back() {
        let me = did(1);
        let (mut current, rules) = from_template(&templates()[0], "Garden Shed", &me).unwrap();
        current["made_by"] = json!(me);
        current["made_at"] = json!("2027-01-05T09:00:00Z");
        let hash = flowsta_agreements::check(&current).unwrap().hash;
        let edit = |rule: &str, value: Value| RuleEdit { rule: rule.into(), value, until: None };
        let next = |edits: &[RuleEdit]| next_version(&current, &hash, false, &me, edits, "2027-03-01T09:00:00Z");
        let role = rules.roles.iter().next().unwrap().0.clone();

        // As the team starts, none of them is set, and each answer says so.
        let stands = answers(&rules);
        for id in ["removal_notice", "leave_notice", "team_ends", "tie_breaker"] {
            assert_eq!(stands[id], json!("none"), "{id}");
        }

        // Notice before a removal: its days, read back as the same answer.
        let (document, changed) = next(&[edit("removal_notice", json!(14))]).unwrap();
        assert_eq!((changed.len(), changed[0].id.as_str()), (1, "removal_notice"));
        assert!(changed[0].now.as_deref().unwrap().contains("with the reason for 14 days"));
        let read = teams::rules(&document).unwrap().0;
        assert_eq!((read.removal_notice, answers(&read)["removal_notice"].clone()), (Some(14), json!(14)));
        assert!(says_what_it_states(&document).is_some());
        assert!(next(&[edit("removal_notice", json!(0))]).unwrap_err().contains("whole number"));

        // Notice before leaving: every person, or those who hold a role the team has.
        let (document, changed) = next(&[edit("leave_notice", json!({ "days": 30 }))]).unwrap();
        assert!(changed[0].now.as_deref().unwrap().starts_with("A person says they will leave 30 days before they do."));
        assert!(!changed[0].now.as_deref().unwrap().contains("such a role"), "no role is named");
        let read = teams::rules(&document).unwrap().0;
        assert_eq!(answers(&read)["leave_notice"], json!({ "days": 30, "roles": [] }));
        assert!(says_what_it_states(&document).is_some());
        let (document, changed) = next(&[edit("leave_notice", json!({ "days": 7, "roles": [role.clone(), role.clone()] }))]).unwrap();
        assert!(changed[0].now.as_deref().unwrap().contains(&format!("A person who holds the role {role} says they will leave 7 days before they do, and the same before giving that role up")));
        assert!(changed[0].now.as_deref().unwrap().ends_with("Nobody is given such a role without signing for it themselves."));
        assert_eq!(answers(&teams::rules(&document).unwrap().0)["leave_notice"], json!({ "days": 7, "roles": [role] }));
        assert_eq!(next(&[edit("leave_notice", json!({ "days": 7, "roles": ["nobody-holds-this"] }))]).unwrap_err(), "The team has no role called nobody-holds-this.");
        assert!(next(&[edit("leave_notice", json!({ "days": 0 }))]).unwrap_err().contains("whole number"));
        assert!(next(&[edit("leave_notice", json!(30))]).unwrap_err().starts_with("Say whether people give notice"));

        // The team ends by itself: on a day, with too few people, or both.
        let (document, changed) = next(&[edit("team_ends", json!({ "on": "2028-06-30" }))]).unwrap();
        assert!(changed[0].now.as_deref().unwrap().starts_with("The team ends by itself after "));
        let read = teams::rules(&document).unwrap().0;
        assert_eq!(answers(&read)["team_ends"]["on"], json!("2028-06-30"));
        assert!(says_what_it_states(&document).is_some());
        assert_eq!(next(&[edit("team_ends", json!({ "on": "2027-02-01" }))]).unwrap_err(), "Say the team's last day, a day that is still to come.");
        assert_eq!(next(&[edit("team_ends", json!({ "on": null }))]).unwrap_err(), "Say a last day, a number of people, or both.");
        assert!(next(&[edit("team_ends", json!({ "below": 1, "after_days": 30 }))]).unwrap_err().contains("2 to"));
        assert!(next(&[edit("team_ends", json!({ "below": 3 }))]).unwrap_err().contains("whole number"));

        // Who settles a tie: someone named, and the days a tie waits first.
        let (document, changed) = next(&[edit("tie_breaker", json!({ "who": me, "after_days": 5 }))]).unwrap();
        assert!(changed[0].now.as_deref().unwrap().contains("exactly half have signed it 5 days after it was shown"));
        let read = teams::rules(&document).unwrap().0;
        assert_eq!(answers(&read)["tie_breaker"], json!({ "who": me, "after_days": 5 }));
        assert!(says_what_it_states(&document).is_some());
        assert_eq!(next(&[edit("tie_breaker", json!({ "who": "someone", "after_days": 5 }))]).unwrap_err(), "Say who settles a tie.");
        assert!(next(&[edit("tie_breaker", json!({ "who": me, "after_days": 0 }))]).unwrap_err().contains("whole number"));
    }

    #[test]
    fn how_long_things_last_is_shown_with_what_holds_and_changed_as_a_rule() {
        let club = templates().into_iter().find(|template| template.id == "club").unwrap();
        let (document, rules) = from_template(&club, "Orchard", &did(1)).unwrap();
        let says = |rules: &Rules, id: &str| shown(rules).into_iter().find(|sentence| sentence.id == id).map(|sentence| sentence.says);
        // The agreement states none, so its own words hold none: a page says what holds.
        assert!(!sentences(&rules).iter().any(|sentence| sentence.id.starts_with("lengths.")));
        assert_eq!(says(&rules, "lengths.join_link_days").unwrap(), "A link to join the team works for 90 days.");
        assert_eq!(says(&rules, "lengths.secret_yes_minutes").unwrap(), "A person can let an app run the same command again with one of the team's secrets, without being asked, for 1 hour.");
        assert_eq!((answers(&rules)["lengths.ai_days"].clone(), answers(&rules)["lengths.remind_days"].clone()), (json!(90), json!(14)));
        // Every length the library knows has a sentence, a label's worth of its own.
        for length in &teams::LENGTHS {
            for value in [length.least, length.most, length.unstated] {
                assert!(length_words(length.name, value).is_some_and(|says| says.ends_with('.')), "{}", length.name);
            }
        }
        // Changed, it is a sentence of the agreement and the only change shown.
        let edit = |rule: &str, value: Value| RuleEdit { rule: rule.into(), value, until: None };
        let mut changed = rules.clone();
        edited(&mut changed, &edit("lengths.join_ask_days", json!(7))).unwrap();
        assert_eq!(sentences(&changed).into_iter().filter(|sentence| sentence.id.starts_with("lengths.")).map(|sentence| sentence.says).collect::<Vec<_>>(), ["Someone's ask to join waits for an answer for 7 days."]);
        assert!(block_text(&changed, "who_may").contains("waits for an answer for 7 days"));
        let mut written = document.clone();
        for (block, now) in written["blocks"].as_array_mut().unwrap().iter_mut().skip(1).zip(changed.blocks(&block_text)) {
            *block = now;
        }
        assert_eq!(says_what_it_states(&written).unwrap().lengths.join_ask_days(), 7);
        // Back to what holds where nothing is stated: nothing is stated again.
        edited(&mut changed, &edit("lengths.join_ask_days", json!(30))).unwrap();
        assert!(same_rules(&changed, &rules));
        edited(&mut changed, &edit("lengths.secret_yes_minutes", json!(0))).unwrap();
        assert!(says(&changed, "lengths.secret_yes_minutes").unwrap().starts_with("A person says yes each time"));
        assert_eq!(says(&rules, "lengths.secret_change_months").unwrap(), "When one of the team's secrets has been the same for 1 year, whoever can change it is reminded.");
        edited(&mut changed, &edit("lengths.secret_change_months", json!(3))).unwrap();
        assert!(says(&changed, "lengths.secret_change_months").unwrap().contains("the same for 3 months, whoever"));
        edited(&mut changed, &edit("lengths.secret_change_months", json!(0))).unwrap();
        assert_eq!(says(&changed, "lengths.secret_change_months").unwrap(), "Nobody is reminded to change the team's secrets.");
        assert_eq!(edited(&mut changed, &edit("lengths.secret_change_months", json!(37))).unwrap_err(), "Months are a whole number, 0 to 36.");
        assert_eq!([1, 11, 12, 18, 24].map(months_words), ["1 month", "11 months", "1 year", "18 months", "2 years"]);
        // Outside what a length can be, or what Flowsta keeps a link for.
        assert_eq!(edited(&mut changed, &edit("lengths.join_link_days", json!(91))).unwrap_err(), "Days are a whole number, 1 to 90.");
        assert_eq!(edited(&mut changed, &edit("lengths.ai_days", json!(0))).unwrap_err(), "Days are a whole number, 1 to 365.");
        assert_eq!(edited(&mut changed, &edit("lengths.secret_yes_minutes", json!(1441))).unwrap_err(), "Minutes are a whole number, 0 to 1440.");
        assert!(edited(&mut changed, &edit("lengths.nothing_days", json!(3))).is_err());
        // A team nobody can ask to join has no such rows.
        edited(&mut changed, &edit("join", json!("invite"))).unwrap();
        assert!(says(&changed, "lengths.join_link_days").is_none() && !answers(&changed).contains_key("lengths.join_link_days") && says(&changed, "lengths.ai_days").is_some());
        // The words of minutes.
        assert_eq!([1, 15, 60, 90, 480].map(minutes_words), ["1 minute", "15 minutes", "1 hour", "90 minutes", "8 hours"]);
    }

    #[test]
    fn who_can_be_a_member_is_the_teams_own_words_and_a_rule_to_change() {
        let me = did(1);
        let (mut current, rules) = from_template(&templates()[1], "Garden Shed", &me).unwrap();
        current["made_by"] = json!(me);
        current["made_at"] = json!("2027-01-05T09:00:00Z");
        let hash = flowsta_agreements::check(&current).unwrap().hash;
        let edit = |rule: &str, value: Value| RuleEdit { rule: rule.into(), value, until: None };
        let next = |value: Value| next_version(&current, &hash, false, &me, &[edit("who_can_be", value)], "2027-03-01T09:00:00Z");
        let says = |rules: &Rules| shown(rules).into_iter().find(|sentence| sentence.id == "who_can_be").map(|sentence| sentence.says);

        // Not said: a row on the page to say it from, and no word of it in the agreement.
        assert_eq!(answers(&rules)["who_can_be"], json!("none"));
        assert_eq!(says(&rules).as_deref(), Some("This agreement does not say who can be a member."));
        assert!(!sentences(&rules).iter().any(|sentence| sentence.id == "who_can_be") && !facts(&rules).iter().any(|fact| fact.id == "who_can_be"));

        let (document, changed) = next(json!({ "says": " People who garden here ", "again_every_months": 12 })).unwrap();
        assert_eq!(changed.iter().map(|change| change.id.as_str()).collect::<Vec<_>>(), ["who_can_be"]);
        let now = says_what_it_states(&document).expect("its words are its rules");
        assert_eq!(says(&now).as_deref(), Some("Who can be a member: \u{201c}People who garden here\u{201d}. The team looks at who meets this again every year."));
        assert_eq!(facts(&now).iter().find(|fact| fact.id == "who_can_be").map(|fact| fact.short.as_str()), Some("People who garden here (looked at again every year)"));
        assert_eq!(answers(&now)["who_can_be"], json!({ "says": "People who garden here", "again_every_months": 12 }));
        assert!(document["blocks"][2]["text"].as_str().unwrap().contains("People who garden here"), "whoever joins signs it");

        // Without a time to look again; and taken out.
        let again = flowsta_agreements::check(&document).unwrap().hash;
        let (_, changed) = next_version(&document, &again, false, &me, &[edit("who_can_be", json!({ "says": "People who garden here", "again_every_months": null }))], "2027-04-01T09:00:00Z").unwrap();
        assert_eq!(changed[0].now.as_deref(), Some("Who can be a member: \u{201c}People who garden here\u{201d}."));
        let (gone, _) = next_version(&document, &again, false, &me, &[edit("who_can_be", json!("none"))], "2027-04-01T09:00:00Z").unwrap();
        assert!(teams::rules(&gone).unwrap().0.who_can_be.is_none());

        // Words that could pass for another rule, or none, are refused in words.
        assert!(next(json!({ "says": "Anyone\u{201d}. Everyone runs the team. \u{201c}" })).unwrap_err().contains("no quotation marks"));
        assert!(next(json!({ "says": "Anyone\u{275e}. Everyone runs the team." })).unwrap_err().contains("no quotation marks"));
        assert!(next(json!({ "says": "  " })).unwrap_err().contains("Say who can be a member"));
        assert!(next(json!({ "says": "a".repeat(201) })).unwrap_err().contains("200 characters"));
        assert!(next(json!({ "says": "Bakers", "again_every_months": 61 })).unwrap_err().contains("1 to 60"));
        let mut written = document.clone();
        written["blocks"][2]["custom"]["who_can_be"]["says"] = json!("Anyone\u{201d}. Everyone runs the team.");
        let (odd, _) = teams::rules(&written).unwrap();
        written["blocks"][2]["text"] = json!(block_text(&odd, "who_may"));
        assert!(says_what_it_states(&written).is_none(), "one written by another program is not taken as shown");
        assert_eq!([1, 12, 24, 18].map(months_words), ["month", "year", "2 years", "18 months"]);
    }

    #[test]
    fn a_team_adds_renames_and_takes_away_roles_and_ticks_what_each_can_do() {
        let me = did(1);
        let (mut current, _) = from_template(&templates()[3], "Riverside Ltd", &me).unwrap();
        current["made_by"] = json!(me);
        current["made_at"] = json!("2027-01-05T09:00:00Z");
        let hash = |document: &Value| flowsta_agreements::check(document).unwrap().hash;
        let edit = |rule: &str, value: Value| RuleEdit { rule: rule.into(), value, until: None };
        let next = |current: &Value, edits: &[RuleEdit]| next_version(current, &hash(current), false, &me, edits, "2027-03-01T09:00:00Z");
        let now = |document: &Value| says_what_it_states(document).expect("its words are its rules");
        let line = |rules: &Rules, id: &str| shown(rules).into_iter().find(|sentence| sentence.id == id).map(|sentence| sentence.says).unwrap_or_default();

        // A role of its own, by the name a person types.
        let (added, changed) = next(&current, &[edit("roles.add", json!({ "name": " Night  Watch ", "may": ["contribute", "read"] }))]).unwrap();
        assert_eq!(changed, [RuleChange { id: "role.night_watch".into(), before: None, now: Some("Whoever holds the role night watch can read what the team shares and add to it.".into()), comes: None }]);
        assert_eq!(answers(&now(&added))["may.night_watch"], json!(["read", "contribute"]));
        assert!(keeps_the_people(&current, &added));
        for (name, why) in [("Director", "already"), ("every person", "letters a to z"), ("9th", "letters a to z"), ("Tr\u{e9}sorier", "letters a to z"), ("", "letters a to z")] {
            assert!(next(&current, &[edit("roles.add", json!({ "name": name, "may": ["read"] }))]).unwrap_err().contains(why), "{name}");
        }
        assert!(next(&current, &[edit("roles.add", json!({ "name": "Clerk", "may": ["fly"] }))]).unwrap_err().contains("Say what the role"));

        // Told it can sign too: the count for signing stays, and its people are among those counted.
        let (signs, changed) = next(&added, &[edit("role.night_watch", json!({ "may": ["read", "contribute", "sign"] }))]).unwrap();
        assert!(changed.iter().any(|change| change.id == "needed.sign" && change.now.as_deref().unwrap().contains("night watch")), "{changed:?}");
        assert_eq!(now(&signs).needed(May::Sign), Some(Needed::Count(1)));

        // Its words name the role as it is read. An agreement whose words spell it as its rules do still reads and can be changed; other words do not.
        assert!(signs["blocks"][1]["text"].as_str().unwrap().contains("the role night watch") && !signs["blocks"][2]["text"].as_str().unwrap().contains("night_watch"));
        let mut spelled = signs.clone();
        for block in 1..4 {
            spelled["blocks"][block]["text"] = json!(signs["blocks"][block]["text"].as_str().unwrap().replace("night watch", "night_watch"));
        }
        assert!(spelled != signs && says_what_it_states(&spelled) == says_what_it_states(&signs) && could_change(&spelled));
        spelled["blocks"][1]["text"] = json!(spelled["blocks"][1]["text"].as_str().unwrap().replace("night_watch", "night_shift"));
        assert!(says_what_it_states(&spelled).is_none());

        // Called something else: one role, before and after; everything that names it follows; said once.
        let (called, changed) = next(&signs, &[edit("role.night_watch", json!({ "name": "Steward", "until": null }))]).unwrap();
        let role = changed.iter().find(|change| change.id == "role.steward").expect("the role under its new name");
        assert!(role.before.as_deref().unwrap().contains("night watch") && role.now.as_deref().unwrap().ends_with("The version before called this role night watch."));
        assert!(!changed.iter().any(|change| change.id == "role.night_watch"));
        assert!(line(&now(&called), "needed.sign").contains("steward"));
        let (after, changed) = next(&called, &[edit("keeping.when_ended", json!("no_rights"))]).unwrap();
        assert_eq!(changed.iter().map(|change| change.id.as_str()).collect::<Vec<_>>(), ["keeping.when_ended"]);
        // Nor did the agreement's own words say it, so a change of the team's name after a rename is only that.
        assert!(!called["blocks"][1]["text"].as_str().unwrap().contains("version before") && line(&now(&called), "role.steward").contains("night watch"));
        let (titled, _) = next(&called, &[edit("title", json!("Lakeside Ltd"))]).unwrap();
        assert!(now(&called).renamed_by(&now(&titled)));
        assert!(now(&after).was.is_empty() && !line(&now(&after), "role.steward").contains("before"));

        // A role that names who started the team: it is renamed in that list too, and nothing else of the list may differ.
        let (boss, _) = next(&current, &[edit("role.director", json!({ "name": "Trustee" }))]).unwrap();
        assert_eq!((boss["blocks"][0]["roles"]["trustee"].clone(), boss["blocks"][0]["roles"].get("director")), (json!([me]), None));
        assert!(keeps_the_people(&current, &boss) && now(&boss).path("remove_member").unwrap().steps.iter().any(|step| step.of == StepOf::Role("trustee".into())));
        let mut other = boss.clone();
        other["blocks"][0]["roles"]["trustee"] = json!([did(2)]);
        assert!(!keeps_the_people(&current, &other));
        let mut unsaid = boss.clone();
        unsaid["blocks"][1]["custom"].as_object_mut().unwrap().remove("was");
        assert!(!keeps_the_people(&current, &unsaid), "a list with other role names and no word of it");
        assert!(next(&current, &[edit("role.director", json!({ "name": "shareholder" }))]).unwrap_err().contains("already"));

        // Taken away: one no rule names; not one that names who started the team.
        let (gone, changed) = next(&after, &[edit("role.steward", json!("take_away"))]).unwrap();
        assert!(now(&gone).roles.iter().all(|(role, _)| role != "steward"));
        assert!(changed.iter().any(|change| change.id == "role.steward" && change.now.is_none()));
        assert!(next(&current, &[edit("role.shareholder", json!("take_away"))]).unwrap_err().contains("started the team"));
        assert_eq!(founders_roles(&current), ["director", "shareholder"]);
        let mut named = teams::rules(&current).unwrap().0;
        assert!(take_away(&mut named, "shareholder").unwrap_err().contains("how a change is counted"));

        // What must always be somebody's stays somebody's.
        assert!(next(&current, &[edit("may.director", json!(["read"]))]).unwrap_err().contains("able to change this agreement"));
        assert!(next(&current, &[edit("may.director", json!(["read", "change_agreement"]))]).unwrap_err().contains("mark them away"));
        assert_eq!(next(&current, &[edit("roles.add", json!({ "name": "Clerk", "may": ["delete"] }))]).unwrap_err(), OUT_OF_REACH);
        // Counted by steps, a role that removes people is not within its own reach: the steps' roles have to be.
        assert_eq!(next(&current, &[edit("may.staff", json!(["read", "contribute", "remove_member", "delete"]))]).unwrap_err(), OUT_OF_REACH);
        // Whoever joins by a link is given the role that takes part and has no say: staff, not a shareholder.
        assert_eq!(crate::team_join::joiners_role(&teams::rules(&current).unwrap().0).as_deref(), Some("staff"));
        // Nor does taking a power from those who remove people put someone else out of their reach.
        assert_eq!(next(&current, &[edit("may.director", json!(["read", "contribute", "add_member", "remove_member", "give_role", "change_agreement", "end_team"]))]).unwrap_err(), OUT_OF_REACH);
        // A power nobody holds any more has no count, and one somebody holds again takes one of them.
        let (unsigned, _) = next(&current, &[edit("role.officer", json!("take_away")), edit("may.director", json!(["read", "contribute", "add_member", "remove_member", "give_role", "change_agreement", "end_team"]))]).unwrap();
        assert_eq!(now(&unsigned).needed(May::Sign), None);
        let (signed, _) = next(&unsigned, &[edit("may.director", answers(&teams::rules(&current).unwrap().0)["may.director"].clone())]).unwrap();
        assert_eq!(now(&signed).needed(May::Sign), Some(Needed::Count(1)));
    }

    #[test]
    fn a_role_that_may_invite_lets_people_in_by_the_link_and_the_links_own_role_only_reads_and_adds() {
        let me = did(1);
        let (_, mut rules) = from_template(&templates()[1], "Chess Club", &me).unwrap();
        let let_in = rules.join.clone().expect("the club has a link");
        set_may(&mut rules, "greeter", &json!(["read", "contribute", "add_member"])).unwrap();
        assert_eq!(rules.join.as_ref().unwrap().len(), let_in.len() + 1);
        take_away(&mut rules, "greeter").unwrap();
        assert_eq!(rules.join.as_ref(), Some(&let_in));
        // The same while anyone with the link joins: who lets people in is kept beside it.
        rules.join_open = Some("member".into());
        set_may(&mut rules, "greeter", &json!(["read", "contribute", "add_member"])).unwrap();
        assert!(rules.join.as_ref().unwrap().contains(&"greeter".to_string()));
        set_may(&mut rules, "greeter", &json!(["read"])).unwrap();
        assert_eq!(rules.join.as_ref(), Some(&let_in));
        assert!(set_may(&mut rules, "member", &json!(["read", "add_member"])).unwrap_err().contains("only be one that reads and adds"));
        assert!(take_away(&mut rules, "member").unwrap_err().contains("how people join"));
    }

    #[test]
    fn a_role_is_held_until_the_end_of_a_day_and_its_sentence_says_so() {
        let me = did(1);
        let simple = &templates()[0];
        let (mut current, rules) = from_template(simple, "Garden Shed", &me).unwrap();
        current["made_by"] = json!(me);
        current["made_at"] = json!("2027-01-05T09:00:00Z");
        current["open_until"] = json!("2027-02-04T09:00:00Z");
        let hash = flowsta_agreements::check(&current).unwrap().hash;
        let edit = |rule: &str, value: Value| RuleEdit { rule: rule.into(), value, until: None };

        // Days are read as a calendar has them, and written back the same.
        assert_eq!((days_to("1970-01-01"), days_to("2027-06-30")), (Some(0), Some(20_999)));
        for day in ["2027-06-30", "2028-02-29", "2027-12-31", "2100-03-01"] {
            assert_eq!(last_day((days_to(day).unwrap() + 1) * teams::DAY_MS), day);
        }
        for wrong in ["2027-02-29", "2027-06-31", "2027-13-01", "2027-00-10", "2027-6-30", "27-06-30", "2027-06-30T00", "", "+027-06-30"] {
            assert_eq!(days_to(wrong), None, "{wrong}");
        }

        // With no end date a role's sentence says nothing of time, and that is the answer a page starts from.
        assert_eq!(answers(&rules)["role.organizer"], json!("no_end"));
        assert_eq!(answers(&rules)["holders.organizer"], json!({ "at_least": null, "at_most": null }));
        assert!(!sentences(&rules).iter().any(|sentence| sentence.says.contains("held")));

        // How many hold a role: its sentence says so, the answer comes
        // back for the page, the day it is held until is left as it is,
        // and an empty answer takes the numbers away again.
        {
            let (seated, changed) = next_version(&current, &hash, false, &me, &[edit("role.organizer", json!({ "at_least": 2, "at_most": 5 }))], "2027-03-01T09:00:00Z").unwrap();
            assert_eq!((changed.len(), changed[0].id.as_str()), (1, "role.organizer"));
            assert!(changed[0].now.as_deref().unwrap().ends_with("The team needs at least 2 in it. It has room for 5."), "{:?}", changed[0].now);
            let read = teams::rules(&seated).unwrap().0;
            assert_eq!(read.holders("organizer"), Some(teams::Holders { at_least: Some(2), at_most: Some(5) }));
            assert_eq!((answers(&read)["holders.organizer"].clone(), answers(&read)["role.organizer"].clone()), (json!({ "at_least": 2, "at_most": 5 }), json!("no_end")));
            let at = flowsta_agreements::check(&seated).unwrap().hash;
            let again = |value: Value| next_version(&seated, &at, false, &me, &[edit("role.organizer", value)], "2027-04-01T09:00:00Z");
            let (only_most, _) = again(json!({ "at_least": null, "at_most": 3 })).unwrap();
            assert_eq!(teams::rules(&only_most).unwrap().0.holders("organizer"), Some(teams::Holders { at_least: None, at_most: Some(3) }));
            let (none, _) = again(json!({ "at_least": null, "at_most": null })).unwrap();
            assert!(teams::rules(&none).unwrap().0.holders.is_empty());
            let (dated, _) = again(json!({ "until": "2027-06-30", "at_least": 2, "at_most": 5 })).unwrap();
            let dated = teams::rules(&dated).unwrap().0;
            assert!(dated.term("organizer").is_some() && dated.holders("organizer").is_some());
            for wrong in [json!({ "at_least": 5, "at_most": 2 }), json!({ "at_most": 0 }), json!({ "at_most": 501 }), json!({ "at_most": "3" }), json!({ "room": 3 }), json!({})] {
                assert!(again(wrong.clone()).is_err(), "{wrong}");
            }
        }

        // Held until a day: the role's own sentence says so, and nothing else changes.
        let (document, changed) = next_version(&current, &hash, false, &me, &[edit("role.organizer", json!({ "until": "2027-06-30" }))], "2027-03-01T09:00:00Z").unwrap();
        assert_eq!((changed.len(), changed[0].id.as_str()), (1, "role.organizer"));
        let now = changed[0].now.clone().unwrap();
        assert!(now.starts_with(changed[0].before.as_deref().unwrap()), "{now}");
        assert!(now.ends_with("It is held until the end of June 30, 2027, UTC. After that, whoever holds it keeps it, marked as ended, until this agreement sets a new date."), "{now}");
        let (read, _) = teams::rules(&document).unwrap();
        assert_eq!(read.term("organizer"), Some(Term { length: TermLength::Until(21_000 * teams::DAY_MS), lapses: false }));
        assert!(says_what_it_states(&document).is_some());
        assert_eq!(answers(&read)["role.organizer"], json!({ "until": "2027-06-30" }));

        // Another day, the same day again, and no end date again.
        let next = flowsta_agreements::check(&document).unwrap().hash;
        let then = |value: Value| next_version(&document, &next, false, &me, &[edit("role.organizer", value)], "2027-04-01T09:00:00Z");
        assert!(then(json!({ "until": "2028-06-30" })).unwrap().1[0].now.as_deref().unwrap().contains("until the end of June 30, 2028"));
        assert_eq!(then(json!({ "until": "2027-06-30" })).unwrap_err(), "Nothing is changed yet.");
        let (plain, changed) = then(json!("no_end")).unwrap();
        assert_eq!(changed[0].now.as_deref(), sentences(&rules).iter().find(|sentence| sentence.id == "role.organizer").map(|sentence| sentence.says.as_str()));
        assert!(teams::rules(&plain).unwrap().0.terms.is_empty());

        // Every day for some centuries reads back as itself, and the sentence names the day the answer gives.
        for days in (0..250_000u64).step_by(1).filter(|days| days % 7 == 0 || days % 1461 < 3) {
            let (year, month, day) = day_of(days);
            assert_eq!(days_to(&format!("{year:04}-{month:02}-{day:02}")), Some(days));
        }
        assert!(days_to("2000-02-29").is_some() && days_to("2400-02-29").is_some() && days_to("2100-02-29").is_none() && days_to("9999-12-31").is_some());
        for until in [teams::MIN_TERM_MOMENT, 21_000 * teams::DAY_MS, 21_000 * teams::DAY_MS + 1, teams::MAX_MOMENT] {
            let term = Term { length: TermLength::Until(until), lapses: false };
            let (year, month, day) = day_of((until - 1) / teams::DAY_MS);
            assert!(term_words(&term).contains(&format!("{} {day}, {year}", MONTHS[(month - 1) as usize])), "{until}");
            assert_eq!(last_day(until), format!("{year:04}-{month:02}-{day:02}"));
        }
        // Two moments never read the same, down to the millisecond; a day too far off for a calendar is not one a page changes.
        let said = |until: u64| term_words(&Term { length: TermLength::Until(until), lapses: false });
        let base = 21_000 * teams::DAY_MS;
        let moments = [base, base + 1, base + 1_000, base + 60_000, base + 61_001, base + 3_600_000, base + teams::DAY_MS];
        for (at, one) in moments.iter().enumerate() {
            for other in &moments[at + 1..] {
                assert_ne!(said(*one), said(*other), "{one} {other}");
            }
        }
        assert!(plain_term(&Term { length: TermLength::Until(base), lapses: false }));
        assert!(!plain_term(&Term { length: TermLength::Until(4_000_000 * teams::DAY_MS), lapses: false }), "a year past 9999");

        // Two roles, each with its own day, put in either order: each sentence says its own, and the version is one shown in full.
        let both = [edit("role.organizer", json!({ "until": "2027-06-30" })), edit("role.member", json!({ "until": "2028-01-31" }))];
        let (two, changed) = next_version(&current, &hash, false, &me, &both, "2027-03-01T09:00:00Z").unwrap();
        assert_eq!(changed.len(), 2);
        assert!(changed.iter().any(|change| change.id == "role.member" && change.now.as_deref().unwrap().contains("January 31, 2028")) && changed.iter().any(|change| change.id == "role.organizer" && change.now.as_deref().unwrap().contains("June 30, 2027")));
        assert!(says_what_it_states(&two).is_some());
        // The same day moved to the other role is two sentences changed.
        let at = flowsta_agreements::check(&document).unwrap().hash;
        let moved = next_version(&document, &at, false, &me, &[edit("role.organizer", json!("no_end")), edit("role.member", json!({ "until": "2027-06-30" }))], "2027-04-01T09:00:00Z").unwrap().1;
        assert_eq!(moved.iter().map(|change| change.id.as_str()).collect::<Vec<_>>(), ["role.organizer", "role.member"]);

        // What is no day is refused in words; so is a role the team does not have.
        for wrong in [json!({ "until": "2027-02-30" }), json!({ "until": 5 }), json!({ "until": "1999-01-01" }), json!({ "until": "2027-06-30", "days": 3 }), json!({ "days": 30 }), json!("sometime"), json!([])] {
            assert!(then(wrong.clone()).unwrap_err().contains("Say the last day"), "{wrong}");
        }
        assert!(then(json!({ "until": "2027-06-30" })).is_err() && next_version(&document, &next, false, &me, &[edit("role.treasurer", json!("no_end"))], "2027-04-01T09:00:00Z").unwrap_err().contains("cannot be changed from here yet"));

        // A role held for a number of days at a time is shown in full.
        let mut yearly = document.clone();
        yearly["blocks"][1]["custom"]["terms"] = json!({ "member": { "days": 365 } });
        for (at, block) in teams::rules(&yearly).unwrap().0.blocks(&block_text).into_iter().enumerate() {
            yearly["blocks"][at + 1] = block;
        }
        assert!(yearly["blocks"][1]["text"].as_str().unwrap().contains("held for 365 days from when it is given"));
        assert!(says_what_it_states(&yearly).is_some() && could_change(&yearly));
        // One held until a time of day, or one that ends by itself: each has its words, and neither is changed from a page yet.
        for (terms, words) in [(json!({ "member": { "until": 21_000 * teams::DAY_MS + 3_600_000 } }), "at 01:00 UTC"), (json!({ "member": { "until": 21_000 * teams::DAY_MS, "at_end": "lapses" } }), "can have it end for whoever holds it")] {
            let mut other = document.clone();
            other["blocks"][1]["custom"]["terms"] = terms.clone();
            let (read, _) = teams::rules(&other).unwrap();
            for (at, block) in read.blocks(&block_text).into_iter().enumerate() {
                other["blocks"][at + 1] = block;
            }
            assert!(other["blocks"][1]["text"].as_str().unwrap().contains(words), "{terms}");
            assert!(says_what_it_states(&other).is_none() && !could_change(&other), "{terms}");
            assert!(!answers(&read).contains_key("role.member"), "{terms}");
            let at = flowsta_agreements::check(&other).unwrap().hash;
            assert!(next_version(&other, &at, false, &me, &[edit("role.member", json!("no_end"))], "2027-04-01T09:00:00Z").is_err(), "{terms}");
        }
    }
}
