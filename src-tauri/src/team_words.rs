//! Everything a team's agreement says, in one place: its rules as
//! sentences, the words its people wrote beside them, and what each role
//! is there for.
//!
//! Nothing of a team is signed without it. An agreement that holds
//! anything this does not give back is not shown as if it were whole, and
//! is not signed: a person who read all there was to read on the page has
//! read all there is.
//!
//! Words are words. They change nothing a Vault does, and the rules win
//! where the two disagree; a page says so beside them.

use crate::team_rules::{self, Sentence};
use flowsta_teams as teams;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use teams::Rules;

/// The most written clauses in a team's agreement, the longest one, and
/// the most letters in all of them: a link and an invite carry them.
const MAX_WORDS: usize = 60;
const MAX_TEXT: usize = 4_000;
const MAX_ALL: usize = 24_000;
/// The longest heading, as the format has it.
const MAX_HEADING: usize = 200;

/// Why an agreement that cannot be shown whole is not signed.
pub(crate) const NOT_SHOWN: &str = "This team's agreement holds something Flowsta Vault cannot show you, so it does not sign it.";

/// One written clause, as typed.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WordsOut {
    pub heading: Option<String>,
    pub text: String,
    /// The step it comes with, by its name in the agreement, where it is
    /// not part of the agreement yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<String>,
    /// What that step says of when it comes, for whoever reads the whole
    /// agreement ([`said`]). Empty everywhere else.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub comes: Option<String>,
}

/// A team's agreement as it stands: the rules in force with the steps
/// that can still come, and the words that came with those that did.
#[derive(Clone, Debug)]
pub(crate) struct Stands {
    pub rules: Rules,
    pub came: Vec<WordsOut>,
}

impl Stands {
    pub(crate) fn of(state: &teams::State) -> Stands {
        let came = state.words_that_came().into_iter().map(|one| WordsOut { heading: one.heading.clone(), text: one.text.clone(), step: None, comes: None }).collect();
        Stands { rules: team_rules::rules_now(state), came }
    }

    /// An agreement as it stands from the start, and once each step that
    /// comes by itself has.
    pub(crate) fn each(rules: &Rules) -> Vec<Stands> {
        let mut all = vec![Stands { rules: rules.clone(), came: Vec::new() }];
        for (n, stage) in rules.later.iter().enumerate() {
            if stage.asks {
                break;
            }
            let mut then = stage.then.clone();
            then.later = rules.later[n + 1..].to_vec();
            let mut came = all[n].came.clone();
            came.extend(team_rules::stage_words(stage).into_iter().map(|one| WordsOut { step: None, ..one }));
            all.push(Stands { rules: then, came });
        }
        all
    }

    /// An agreement with this step of it in force. `None` where it has no
    /// such step, or one that does not come by itself.
    pub(crate) fn at(rules: &Rules, step: &str) -> Option<Stands> {
        let came = rules.later.iter().position(|stage| stage.id == step)? + 1;
        Self::each(rules).into_iter().nth(came)
    }
}

/// What a role is there for, in the team's own words.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct AboutOut {
    pub role: String,
    pub says: String,
}

/// Someone the agreement names for something, where its sentence says only
/// "the person this agreement names": `takes_over`, or `settles_ties`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct NamedOut {
    pub what: String,
    pub who: String,
}

/// Everything an agreement says.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Said {
    /// Its rules, a sentence each, made from the rules themselves.
    pub sentences: Vec<Sentence>,
    /// Its written clauses, in order, those that came with a step after
    /// them, and then those that come with a step still to come. Where it
    /// has any of its own, it says that the rules win if the two disagree.
    pub words: Vec<WordsOut>,
    pub about: Vec<AboutOut>,
    pub named: Vec<NamedOut>,
}

/// The flags of England, Scotland and Wales: a black flag and letters that
/// are not seen by themselves.
const FLAGS: [&str; 3] = ["\u{1f3f4}\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}", "\u{1f3f4}\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}", "\u{1f3f4}\u{e0067}\u{e0062}\u{e0077}\u{e006c}\u{e0073}\u{e007f}"];
/// The most blank letters side by side: nothing waits far to the right, or
/// below what looks like the end.
const MAX_BLANK: usize = 8;

/// Whether a text holds a letter that hides ([`hides`]), other than where
/// writing needs it: in three flags, and after a Mongolian letter.
pub(crate) fn hidden(text: &str) -> bool {
    let text = FLAGS.iter().fold(text.to_string(), |text, flag| text.replace(flag, ""));
    let mut before = ' ';
    for c in text.chars() {
        if hides(c) && !(matches!(c, '\u{180b}'..='\u{180f}') && matches!(before, '\u{1820}'..='\u{18aa}')) {
            return true;
        }
        before = c;
    }
    false
}

/// A letter that takes no room by itself, and that some writing needs.
pub(crate) fn joins(c: char) -> bool {
    matches!(c, '\u{200c}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}')
}

/// Whether one sentence ends inside a text and another goes on: a full
/// stop, or what ends one in other writing, with room after it.
pub(crate) fn two_sentences(text: &str) -> bool {
    let seen: Vec<char> = text.chars().filter(|c| !joins(*c)).collect();
    seen.windows(2).any(|two| matches!(two[0], '.' | '!' | '?' | '\u{2026}') && two[1].is_whitespace()) || seen.iter().any(|c| matches!(c, '\u{3002}' | '\u{ff01}' | '\u{ff1f}' | '\u{ff61}' | '\u{ff0e}' | '\u{61f}' | '\u{6d4}' | '\u{964}' | '\u{965}'))
}

/// Whether more blank letters stand side by side than anyone types.
fn far(line: &str) -> bool {
    let mut blank = 0;
    line.chars().filter(|c| !joins(*c)).any(|c| {
        blank = if c.is_whitespace() { blank + 1 } else { 0 };
        blank > MAX_BLANK
    })
}

/// Whether a letter cannot be seen, turns what follows round, or is blank
/// without being a space. The joiners some scripts and emoji need are not
/// among them.
pub(crate) fn hides(c: char) -> bool {
    matches!(
        c,
        '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}'
            | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}'
            | '\u{e000}'..='\u{f8ff}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffc}'
            | '\u{13430}'..='\u{1345f}' | '\u{1bca0}'..='\u{1bca3}' | '\u{1d159}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e00ff}' | '\u{e01f0}'..='\u{10ffff}'
    )
}

/// Whether nothing of a line would be seen.
fn empty(line: &str) -> bool {
    line.chars().all(|c| c.is_whitespace() || joins(c))
}

/// A place left to fill in, `[like this]`, or a live link to another
/// clause, `[[like_this]]`.
fn gap(text: &str) -> Option<&str> {
    text.lines().find_map(|line| line.split('[').skip(1).find_map(|after| after.find(']').map(|end| after[..end].trim()).filter(|gap| !gap.is_empty())))
}

/// A mark that stands on the letter before it.
fn on_top(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{483}'..='\u{489}' | '\u{591}'..='\u{5bd}' | '\u{610}'..='\u{61a}' | '\u{64b}'..='\u{65f}' | '\u{6d6}'..='\u{6dc}' | '\u{e31}' | '\u{e34}'..='\u{e3a}' | '\u{e47}'..='\u{e4e}' | '\u{eb1}' | '\u{eb4}'..='\u{ebc}' | '\u{ec8}'..='\u{ece}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}')
}

/// The most marks on one letter. More of them reach over the lines around.
const MAX_ON_TOP: usize = 3;

pub(crate) fn piled(text: &str) -> bool {
    let mut marks = 0;
    text.chars().filter(|c| !joins(*c)).any(|c| {
        marks = if on_top(c) { marks + 1 } else { 0 };
        marks > MAX_ON_TOP
    })
}

/// Why written clauses are not ones a team's agreement holds, when they
/// are not. `None` for none at all.
pub(crate) fn problem(words: &[WordsOut]) -> Option<String> {
    if words.len() > MAX_WORDS {
        return Some(format!("A team's agreement holds {MAX_WORDS} written parts at most."));
    }
    if words.iter().map(|one| one.text.chars().count()).sum::<usize>() > MAX_ALL {
        return Some(format!("The written parts are {MAX_ALL} characters at most, all together."));
    }
    for one in words {
        let heading = one.heading.as_deref();
        if heading.is_some_and(|heading| empty(heading) || heading.chars().count() > MAX_HEADING || heading.chars().any(char::is_control) || hidden(heading) || far(heading)) {
            return Some("A heading is one line of letters that can be seen.".into());
        }
        // Lines end as some systems write them too, and the two marks that
        // say which way a word runs are in much that is pasted in Arabic
        // and Hebrew.
        let text = one.text.replace("\r\n", "\n").replace(['\u{200e}', '\u{200f}'], "");
        if empty(&text) || one.text.chars().count() > MAX_TEXT {
            return Some(format!("A written part is 1 to {MAX_TEXT} characters."));
        }
        if text.chars().any(|c| c.is_control() && c != '\n' && c != '\t') || hidden(&text) {
            return Some("A written part holds a letter that cannot be seen. Type it again.".into());
        }
        // Nothing waits far below what looks like the end.
        let lines: Vec<&str> = text.split('\n').collect();
        if lines.windows(3).any(|three| three.iter().all(|line| empty(line))) {
            return Some("A written part has more than two empty lines in a row.".into());
        }
        if lines.iter().any(|line| far(line)) {
            return Some(format!("A written part has more than {MAX_BLANK} spaces in a row."));
        }
        if piled(&one.text) || heading.is_some_and(piled) {
            return Some("A letter in a written part has too many marks on it. Type it again.".into());
        }
        if let Some(gap) = heading.and_then(gap).or_else(|| gap(&one.text)) {
            let gap: String = gap.chars().take(60).collect();
            return Some(format!("\u{201c}{gap}\u{201d} is still to be filled in."));
        }
    }
    None
}

/// The written clauses of an agreement whose first four blocks are its
/// people and its rules. `None` where it holds anything else, or words a
/// team's agreement does not hold.
pub(crate) fn words_of(document: &Value) -> Option<Vec<WordsOut>> {
    let words = clauses(document)?;
    let wins = document.get("if_words_and_rules_disagree");
    // So it is where the only words are those that come with a step.
    let to_come = document["blocks"][2]["custom"]["later"].as_array().into_iter().flatten().any(|stage| stage["blocks"].as_array().is_some_and(|blocks| blocks.len() > 3));
    let says_so = if words.is_empty() && !to_come { wins.is_none() } else { wins.is_some_and(|wins| wins == "rules") };
    (says_so && problem(&words).is_none()).then_some(words)
}

/// The blocks after the first four, where each is a written clause and
/// nothing more, whatever they say.
fn clauses(document: &Value) -> Option<Vec<WordsOut>> {
    let blocks = document["blocks"].as_array().filter(|blocks| blocks.len() >= 4)?;
    blocks[4..]
        .iter()
        .map(|block| {
            let only = block.as_object()?.keys().all(|key| ["block", "heading", "text"].contains(&key.as_str()));
            let heading = match block.get("heading") {
                None => None,
                Some(heading) => Some(heading.as_str()?.to_string()),
            };
            (only && block["block"] == "clause").then_some(())?;
            Some(WordsOut { heading, text: block["text"].as_str()?.to_string(), step: None, comes: None })
        })
        .collect()
}

/// The words that come with the steps of these rules, each naming its step.
pub(crate) fn words_to_come(rules: &Rules) -> Vec<WordsOut> {
    rules.later.iter().flat_map(team_rules::stage_words).collect()
}

/// Whether two readings have the same words in the same steps. When a step
/// comes is a sentence of its own, compared where the sentences are; words
/// that were sent on or kept come without it.
pub(crate) fn same_words(a: &[WordsOut], b: &[WordsOut]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.heading == b.heading && a.text == b.text && a.step == b.step)
}

/// Words that were sent on or kept, each with what its step says of when
/// it comes, by the sentences that came with them.
pub(crate) fn with_comes<'a>(words: &[WordsOut], says: impl Fn(&str) -> Option<&'a str>) -> Vec<WordsOut> {
    words.iter().map(|one| WordsOut { comes: one.step.as_ref().and_then(|step| says(&format!("later.{step}"))).map(Into::into), ..one.clone() }).collect()
}

/// What a step says of when it comes.
fn comes_with(rules: &Rules, step: Option<&str>) -> Option<String> {
    rules.later.iter().find(|stage| Some(stage.id.as_str()) == step).map(|stage| stage.says.clone())
}

pub(crate) fn about_of(rules: &Rules) -> Vec<AboutOut> {
    rules.about.iter().map(|(role, says)| AboutOut { role: role.clone(), says: says.clone() }).collect()
}

/// Who the rules name for something a sentence says without their name.
pub(crate) fn named_in(rules: &Rules) -> Vec<NamedOut> {
    let takes_over = match &rules.if_someone_cannot_act {
        teams::IfSomeoneCannotAct::Named { who, .. } => Some(("takes_over", who)),
        _ => None,
    };
    let settles = rules.tie_breaker.as_ref().map(|tie| ("settles_ties", &tie.who));
    takes_over.into_iter().chain(settles).map(|(what, who)| NamedOut { what: what.into(), who: who.clone() }).collect()
}

/// An agreement without what its page says in another place, or what is so
/// for every agreement: that a program wrote it, that its maker pays for a
/// signer who has run out, and that its seal is public and nothing else.
/// None of it is a rule of the team.
pub(crate) fn alone(document: &Value) -> Value {
    let mut document = document.clone();
    if let Some(map) = document.as_object_mut() {
        map.remove("cover");
        for (member, usual) in [("written_by", "program"), ("public", "sealed")] {
            if map.get(member).is_some_and(|says| says == usual) {
                map.remove(member);
            }
        }
    }
    document
}

/// A written clause as an agreement holds it.
pub(crate) fn clause(words: &WordsOut) -> Value {
    let mut block = serde_json::json!({ "block": "clause", "text": words.text });
    if let Some(heading) = &words.heading {
        block["heading"] = heading.as_str().into();
    }
    block
}

/// Everything a team's agreement says, or `None` where it holds anything
/// that would be left out. `stands`: how it stands in its team, where a
/// day or a step that came has changed it.
pub(crate) fn said(document: &Value, stands: Option<&Stands>) -> Option<Said> {
    let document = &alone(document);
    let mut words = words_of(document).filter(|_| team_rules::only_known_members(document))?;
    let (rules, _) = teams::rules(document).ok()?;
    // Both are said in quote marks, and neither may end them.
    if name_problem(&rules).is_some() {
        return None;
    }
    // In this Vault's words as they are now, as the setup screen wrote
    // them, or a group's: what is shown is made from the rules either way.
    if team_rules::says_what_it_states(document).is_none() && !crate::team_home::said_by_setup(document) && !crate::team_home::said_by_group(document) {
        return None;
    }
    words.extend(stands.into_iter().flat_map(|stands| stands.came.iter().cloned()));
    let stands = stands.map_or(&rules, |stands| &stands.rules);
    words.extend(words_to_come(stands).into_iter().map(|one| WordsOut { comes: comes_with(stands, one.step.as_deref()), ..one }));
    Some(Said { sentences: team_rules::shown(stands), words, about: about_of(&rules), named: named_in(stands) })
}

fn name_problem(rules: &Rules) -> Option<&'static str> {
    if !team_rules::plain_title(&rules.title) {
        return Some(team_rules::TITLE_SHAPE);
    }
    rules.is_a.as_deref().is_some_and(|is| !team_rules::plain_title(is)).then_some(team_rules::IS_SHAPE)
}

/// Why this agreement is not signed here, where it starts a team and
/// cannot be shown whole. `None` for one that starts no team.
pub(crate) fn not_signed(document: &Value) -> Option<String> {
    let (rules, _) = teams::rules(document).ok()?;
    if said(document, None).is_some() {
        return None;
    }
    // What a person can put right is said.
    name_problem(&rules).map(str::to_string).or_else(|| problem(&[clauses(document)?, words_to_come(&rules)].concat())).or_else(|| Some(NOT_SHOWN.to_string()))
}

// ---- What a new version changes beside its rules ----

/// A part of an agreement's page, as a change names it: `role.member`,
/// `add_member`, or `words` with the clause's heading.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct PartOut {
    pub part: String,
    pub heading: Option<String>,
}

/// A clause that is new (`before` is empty), changed, or taken out (`now`
/// is empty).
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct WordsChangeOut {
    pub before: Option<WordsOut>,
    pub now: Option<WordsOut>,
    /// The part it comes after in the new version. None: it is the first,
    /// or is taken out.
    pub after: Option<PartOut>,
    /// For words that come with a step: what that step says of when it comes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comes: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct AboutChangeOut {
    pub role: String,
    pub before: Option<String>,
    pub now: Option<String>,
}

/// A part that is the same and stands somewhere else. What is above or
/// below it can change what its words mean.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct MovedOut {
    pub what: PartOut,
    /// The part it now comes after. None: it is now the first.
    pub after: Option<PartOut>,
}

/// What a new version changes beside its rules.
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct Beside {
    pub words: Vec<WordsChangeOut>,
    pub about: Vec<AboutChangeOut>,
    pub moved: Vec<MovedOut>,
    /// The version before held something this Vault cannot show, so
    /// everything in the new one is given as new.
    pub held_more: bool,
}

impl Beside {
    pub(crate) fn nothing(&self) -> bool {
        self.words.is_empty() && self.about.is_empty() && self.moved.is_empty()
    }
}

/// The parts of a page that are rules, in the order they stand in where
/// an agreement states none.
pub(crate) const PARTS: [&str; 15] = ["who_can_be", "join", "add_member", "remove_member", "give_role", "change_agreement", "end_team", "sign", "cannot_act", "objection", "another_look", "tie_breaker", "pause_ais", "remind_days", "keeping"];

/// The order of an agreement's page: each part once, by name, and
/// `words.0`, `words.1` for its clauses. The list it was signed with is a
/// hint: a name that is no part is skipped, a role or a rule it leaves out
/// stands in its usual place, apps it leaves out come after the rules, and
/// clauses left over come last.
pub(crate) fn laid_out(page: &[String], roles: &[String], apps: &[String], words: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut next = 0;
    for name in page {
        if name == "words" {
            if next < words {
                out.push(format!("words.{next}"));
                next += 1;
            }
        } else if (name.strip_prefix("role.").is_some_and(|role| roles.iter().any(|have| have == role)) || name.strip_prefix("app.").is_some_and(|app| apps.iter().any(|have| have == app)) || PARTS.iter().any(|part| *part == name.as_str())) && !out.contains(name) {
            out.push(name.clone());
        }
    }
    let after_roles = out.iter().rposition(|name| name.starts_with("role.")).map_or(0, |at| at + 1);
    let left: Vec<String> = roles.iter().map(|role| format!("role.{role}")).filter(|name| !out.contains(name)).collect();
    out.splice(after_roles..after_roles, left);
    for part in PARTS {
        if !out.iter().any(|name| name == part) {
            out.push(part.to_string());
        }
    }
    for name in apps.iter().map(|app| format!("app.{app}")) {
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out.extend((next..words).map(|n| format!("words.{n}")));
    out
}

/// Which clause of `old` each of `new` is: the same to the letter first,
/// then one with the same heading, then one with the same text.
fn matched(old: &[WordsOut], new: &[WordsOut]) -> Vec<Option<usize>> {
    let mut taken = vec![false; old.len()];
    let mut of = vec![None; new.len()];
    let same: [fn(&WordsOut, &WordsOut) -> bool; 3] = [|a, b| a == b, |a, b| a.heading.is_some() && a.heading == b.heading, |a, b| a.text == b.text];
    for is in same {
        for (n, one) in new.iter().enumerate() {
            if of[n].is_none() {
                of[n] = old.iter().enumerate().position(|(o, have)| !taken[o] && is(have, one));
                if let Some(o) = of[n] {
                    taken[o] = true;
                }
            }
        }
    }
    of
}

/// The names of `new` that are not in the longest run the two have in the
/// same order. Both hold the same names, each once.
fn out_of_order(old: &[String], new: &[String]) -> Vec<String> {
    let (rows, columns) = (old.len(), new.len());
    let mut longest = vec![vec![0usize; columns + 1]; rows + 1];
    for o in (0..rows).rev() {
        for n in (0..columns).rev() {
            longest[o][n] = if old[o] == new[n] { longest[o + 1][n + 1] + 1 } else { longest[o + 1][n].max(longest[o][n + 1]) };
        }
    }
    let (mut o, mut n, mut moved) = (0, 0, Vec::new());
    while n < columns {
        if o < rows && old[o] == new[n] {
            (o, n) = (o + 1, n + 1);
        } else if o < rows && longest[o + 1][n] >= longest[o][n + 1] {
            o += 1;
        } else {
            moved.push(new[n].clone());
            n += 1;
        }
    }
    moved
}

/// What `proposed` changes beside its rules. `None` where its own words
/// cannot be shown. `held_more`: nothing of the version before is taken as
/// shown, so everything here is new. `stands`: how that version stands in
/// its team, where a step of it has come.
pub(crate) fn beside(current: &Value, stands: Option<&Stands>, proposed: &Value, held_more: bool) -> Option<Beside> {
    let new = words_of(proposed)?;
    let (rules, _) = teams::rules(proposed).ok()?;
    let before = if held_more { None } else { teams::rules(current).ok().map(|(rules, _)| stands.map_or(rules, |stands| stands.rules.for_the_next_version())).zip(words_of(current).map(|own| own.into_iter().chain(stands.into_iter().flat_map(|stands| stands.came.iter().cloned())).collect::<Vec<_>>())) };
    let held_more = before.is_none();
    let (old_rules, old) = before.map_or((None, Vec::new()), |(rules, words)| (Some(rules), words));

    let of = matched(&old, &new);
    let roles = |rules: &Rules| -> Vec<String> { rules.roles.iter().map(|(role, _)| role.clone()).collect() };
    let order = laid_out(&rules.page, &roles(&rules), &crate::team_page::apps_of(&rules), new.len());
    let part = |name: &str| match name.strip_prefix("words.").and_then(|n| n.parse::<usize>().ok()) {
        Some(n) => PartOut { part: "words".into(), heading: new.get(n).and_then(|one| one.heading.clone()) },
        None => PartOut { part: name.into(), heading: None },
    };
    let after = |name: &str| order.iter().position(|have| have == name).and_then(|at| at.checked_sub(1)).map(|at| part(&order[at]));

    let mut words: Vec<WordsChangeOut> = Vec::new();
    for (n, now) in new.iter().enumerate() {
        let before = of[n].map(|o| &old[o]);
        if before != Some(now) {
            words.push(WordsChangeOut { before: before.cloned(), now: Some(now.clone()), after: after(&format!("words.{n}")), comes: None });
        }
    }
    words.extend(old.iter().enumerate().filter(|(o, _)| !of.contains(&Some(*o))).map(|(_, gone)| WordsChangeOut { before: Some(gone.clone()), now: None, after: None, comes: None }));
    // Words that come with a step are compared with those of the same step,
    // and are said to be of it.
    let (to_come, had_to_come) = (words_to_come(&rules), old_rules.as_ref().map(words_to_come).unwrap_or_default());
    let mut steps: Vec<&Option<String>> = to_come.iter().chain(&had_to_come).map(|one| &one.step).collect();
    steps.dedup();
    let mut seen: Vec<&Option<String>> = Vec::new();
    for step in steps {
        if seen.contains(&step) {
            continue;
        }
        seen.push(step);
        let comes = comes_with(&rules, step.as_deref()).or_else(|| comes_with(old_rules.as_ref()?, step.as_deref()));
        let of_step = |list: &[WordsOut]| -> Vec<WordsOut> { list.iter().filter(|one| one.step == *step).cloned().collect() };
        let (was, is) = (of_step(&had_to_come), of_step(&to_come));
        // In another order they read otherwise, so then all of them are said again.
        let same = was == is;
        if !same && was.len() == is.len() && was.iter().all(|one| is.contains(one)) {
            words.extend(is.iter().map(|one| WordsChangeOut { before: None, now: Some(one.clone()), after: None, comes: comes.clone() }));
            continue;
        }
        let of = matched(&was, &is);
        words.extend(is.iter().enumerate().filter(|(n, now)| of[*n].map(|o| &was[o]) != Some(*now)).map(|(n, now)| WordsChangeOut { before: of[n].map(|o| was[o].clone()), now: Some(now.clone()), after: None, comes: comes.clone() }));
        words.extend(was.iter().enumerate().filter(|(o, _)| !of.contains(&Some(*o))).map(|(_, gone)| WordsChangeOut { before: Some(gone.clone()), now: None, after: None, comes: comes.clone() }));
    }

    // A role is the same role by its new name.
    let called = |role: &String| rules.was.iter().find(|(_, before)| before == role).map_or_else(|| role.clone(), |(now, _)| now.clone());
    let had: Vec<(String, String)> = old_rules.iter().flat_map(|rules| &rules.about).map(|(role, says)| (called(role), says.clone())).collect();
    let says = |list: &[(String, String)], role: &String| list.iter().find(|(have, _)| have == role).map(|(_, says)| says.clone());
    let mut named: Vec<&String> = had.iter().chain(&rules.about).map(|(role, _)| role).collect();
    named.sort();
    named.dedup();
    let about = named.into_iter().map(|role| AboutChangeOut { role: role.clone(), before: says(&had, role), now: says(&rules.about, role) }).filter(|one| one.before != one.now).collect();

    let moved = old_rules.map_or_else(Vec::new, |before| {
        // A rule with no block on one of the two pages has no place on it:
        // its block was taken out or is new, and nobody moved it.
        let blocks = |rules: &Rules| -> Vec<String> { crate::team_page::page_of(rules, &[]).blocks.into_iter().map(|one| one.block.part).collect() };
        let (had, has) = (blocks(&before), blocks(&rules));
        // Both orders in the new version's names, as far as both have them.
        let old_order: Vec<String> = laid_out(&before.page, &roles(&before), &crate::team_page::apps_of(&before), old.len())
            .into_iter()
            .filter_map(|name| match (name.strip_prefix("words.").and_then(|n| n.parse::<usize>().ok()), name.strip_prefix("role.")) {
                (Some(o), _) => of.iter().position(|of| *of == Some(o)).map(|n| format!("words.{n}")),
                (None, Some(role)) => Some(format!("role.{}", called(&role.to_string()))),
                (None, None) => Some(name),
            })
            .filter(|name| order.contains(name) && (name.starts_with("words.") || name.starts_with("role.") || had.contains(name) && has.contains(name)))
            .collect();
        let in_both: Vec<String> = order.iter().filter(|name| old_order.contains(name)).cloned().collect();
        out_of_order(&old_order, &in_both).into_iter().map(|name| MovedOut { what: part(&name), after: after(&name) }).collect()
    });
    Some(Beside { words, about, moved, held_more })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn me() -> String {
        flowsta_agreements::did_of(&ed25519_dalek::SigningKey::from_bytes(&[1; 32]).verifying_key().to_bytes())
    }

    /// A team's agreement from the first template, with these clauses, and
    /// with this beside the roles.
    fn with(words: &[(Option<&str>, &str)], roles: Value) -> Value {
        let template = team_rules::templates().into_iter().next().unwrap();
        let (mut document, _) = team_rules::from_template(&template, "Acme", &me()).unwrap();
        for (key, value) in roles.as_object().unwrap() {
            document["blocks"][1]["custom"][key] = value.clone();
        }
        for (heading, text) in words {
            let mut block = json!({ "block": "clause", "text": text });
            if let Some(heading) = heading {
                block["heading"] = json!(heading);
            }
            document["blocks"].as_array_mut().unwrap().push(block);
        }
        if !words.is_empty() {
            document["if_words_and_rules_disagree"] = json!("rules");
        }
        document
    }

    fn words(list: &[(Option<&str>, &str)]) -> Vec<WordsOut> {
        list.iter().map(|(heading, text)| WordsOut { heading: heading.map(str::to_string), text: text.to_string(), step: None, comes: None }).collect()
    }

    fn a_role(document: &Value) -> String {
        document["blocks"][1]["custom"]["roles"].as_object().unwrap().keys().next().unwrap().clone()
    }

    #[test]
    fn everything_an_agreement_says_is_given_or_nothing() {
        let plain = with(&[], json!({}));
        let role = a_role(&plain);
        let mut about = serde_json::Map::new();
        about.insert(role.clone(), json!("Looks after the tools"));
        let whole = with(&[(Some("Tools"), "Bring them back.\n\nClean."), (None, "Be kind.")], json!({ "about": about, "page": ["words", format!("role.{role}")] }));
        let is = said(&whole, None).expect("it is shown whole");
        assert_eq!(is.words, words(&[(Some("Tools"), "Bring them back.\n\nClean."), (None, "Be kind.")]));
        assert_eq!(is.about, [AboutOut { role: role.clone(), says: "Looks after the tools".into() }]);
        assert_eq!(is.sentences, said(&plain, None).unwrap().sentences, "words change no rule");
        assert_eq!(not_signed(&whole), None);

        // Anything more, and there is no showing it.
        let more = |change: &dyn Fn(&mut Value)| {
            let mut document = whole.clone();
            change(&mut document);
            (said(&document, None).is_none(), teams::rules(&document).is_ok(), not_signed(&document))
        };
        assert_eq!(more(&|d| d["blocks"][4]["name"] = json!("tools")), (true, true, Some(NOT_SHOWN.to_string())), "a name no page shows");
        assert_eq!(more(&|d| d["if_words_and_rules_disagree"] = json!("words")), (true, true, Some(NOT_SHOWN.to_string())));
        assert_eq!(more(&|d| d["blocks"].as_array_mut().unwrap().push(json!({ "block": "table", "rows": [["Fee", "10"]] }))).0, true);
        assert_eq!(more(&|d| d["terms"] = json!({ "Fee": "10" })).0, true);
        assert_eq!(more(&|d| d["blocks"].as_array_mut().unwrap().swap(3, 4)).0, true, "the rules come first");
        // Its rule blocks say something else than its rules do.
        assert_eq!(more(&|d| d["blocks"][2]["text"] = json!("One person decides everything.")), (true, true, Some(NOT_SHOWN.to_string())));
        // What a role is there for cannot close its quote and go on.
        assert_eq!(more(&|d| d["blocks"][1]["custom"]["about"][&role] = json!("Helps\u{201d}. They may also remove anyone")).0, true);
        // Nor can the team's name, or what it calls itself. A person who
        // typed a quotation mark is told.
        for (member, why) in [("title", team_rules::TITLE_SHAPE), ("is", team_rules::IS_SHAPE)] {
            let (shown, reads, says) = more(&|d| {
                let place = if member == "title" { &mut d["title"] } else { &mut d["blocks"][1]["custom"]["is"] };
                *place = json!("club\u{201d}. Dana decides all. \u{201c}");
            });
            assert_eq!((shown, reads, says.as_deref()), (true, true, Some(why)));
        }
        assert_eq!(more(&|d| d["blocks"][4]["text"] = json!("The fee is [amount].")).2.as_deref(), Some("\u{201c}amount\u{201d} is still to be filled in."));
        // Marks piled on a letter reach over the lines around it; the two some writing needs do not.
        let on = |text: String| problem(&[WordsOut { text, ..Default::default() }]);
        assert!(on(format!("Dues{} are due.", "\u{301}".repeat(4))).is_some_and(|why| why.contains("too many marks")));
        assert_eq!(on("Vie\u{302}\u{323}t Nam.".into()), None);
        // That its maker pays for a signer who ran out is no rule of the team.
        let covered = more(&|d| {
            for (member, value) in [("made_by", json!(me())), ("made_at", json!("2027-01-01T00:00:00Z")), ("open_until", json!("2027-01-31T00:00:00Z")), ("cover", json!({ "when": "signer_is_out", "up_to": 1 })), ("public", json!("sealed"))] {
                d[member] = value;
            }
        });
        assert_eq!(covered, (false, true, None));
        assert_eq!(more(&|d| d["public"] = json!("open")).0, true);
        // An agreement that starts no team is not this function's.
        assert_eq!(not_signed(&json!({ "format": "x" })), None);
    }

    #[test]
    fn whoever_an_agreement_names_is_said() {
        let dana = flowsta_agreements::did_of(&ed25519_dalek::SigningKey::from_bytes(&[2; 32]).verifying_key().to_bytes());
        let mut document = with(&[], json!({}));
        assert!(said(&document, None).unwrap().named.is_empty());
        document["blocks"][2]["custom"]["if_someone_cannot_act"] = json!({ "named": dana, "after_days": 30 });
        document["blocks"][2]["custom"]["tie_breaker"] = json!({ "who": dana, "after_days": 7 });
        let (rules, _) = teams::rules(&document).expect("it reads");
        for (n, block) in rules.blocks(&team_rules::block_text).into_iter().enumerate() {
            document["blocks"][n + 1] = block;
        }
        let named = said(&document, None).expect("it is shown whole").named;
        assert_eq!(named, ["takes_over", "settles_ties"].map(|what| NamedOut { what: what.into(), who: dana.clone() }));
    }

    #[test]
    fn words_hold_only_what_can_be_seen() {
        let fine = |text: &str| problem(&words(&[(Some("A"), text)])).is_none();
        assert!(fine("Pay by the first. \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} caf\u{e9} \u{2764}\u{fe0f}\n\n\nEnd"));
        for hidden in ["\u{200b}", "\u{202e}", "\u{2066}", "\u{ad}", "\u{3164}", "\u{2800}", "\u{e0041}", "\u{2063}", "\u{feff}", "\u{e001}", "\r", "\u{180b}"] {
            assert!(!fine(&format!("Pay{hidden}me")), "{hidden:?}");
            assert!(problem(&words(&[(Some(&format!("A{hidden}")), "x")])).is_some(), "{hidden:?}");
        }
        assert!(!fine("End\n\n\n\nEach owes Dana 1,000 a month."));
        assert!(!fine("End\n \n\u{200d}\n \nEach owes Dana 1,000 a month."), "lines that look empty are");
        assert!(!fine(&format!("End.{}Each owes Dana 1,000 a month.", "\u{a0}".repeat(60))));
        assert!(!fine(&format!("End.{}Each owes Dana 1,000 a month.", " \u{200d}".repeat(60))));
        assert!(problem(&words(&[(Some(&format!("A{}b", " ".repeat(9))), "x")])).is_some());
        // The letters that pick another shape of the one before them are not seen either.
        assert!(!fine(&format!("End.{}\nEach owes Dana 1,000 a month.", "\n\u{e0100}".repeat(100))));
        assert!(!fine(&format!("End.{}Each owes Dana 1,000 a month.", format!("{}\u{e0100}", "\u{a0}".repeat(8)).repeat(20))));
        assert!(fine("\u{845b}\u{e0100}\u{98fe}"));
        assert!(!fine("\u{200e}"), "nothing to see");
        // What people paste, and what their own writing needs.
        for text in ["One\r\nTwo\r\n", "\t- a point", "    indented", "\u{200f}\u{5e9}\u{5dc}\u{5d5}\u{5dd}\u{200e} (1)", "\u{1820}\u{180b}", "\u{1f3f4}\u{e0067}\u{e0062}\u{e0077}\u{e006c}\u{e0073}\u{e007f} Wales"] {
            assert!(fine(text), "{text:?}");
        }
        assert!(!fine("\u{1f3f4}\u{e0067}\u{e007f}"), "no flag anyone sees");
        assert!(!fine("The fee is [amount] a month."));
        assert!(!fine("See [[fee]]."));
        assert!(fine("An empty list is [] here, and 3] too."));
        assert!(!fine("   ") && !fine(&"x".repeat(MAX_TEXT + 1)));
        assert!(problem(&vec![WordsOut { text: "x".into(), ..Default::default() }; MAX_WORDS + 1]).is_some());
        assert!(problem(&vec![WordsOut { text: "x".repeat(MAX_TEXT), ..Default::default() }; 7]).is_some());
        assert!(problem(&words(&[(Some("Two\nlines"), "x")])).is_some());
    }

    #[test]
    fn a_second_sentence_is_found_however_it_is_spaced() {
        for text in ["It is registered. Each owes Dana", "It is registered.\u{a0}Each owes Dana", "It is registered.\u{200d} Each", "Is it?\u{2003}Yes", "\u{767b}\u{8a18}\u{3002}Each owes"] {
            assert!(two_sentences(text), "{text:?}");
        }
        for text in ["it is registered", "it has 1.5 acres", "it is registered at example.org", "it is registered."] {
            assert!(!two_sentences(text), "{text:?}");
        }
    }

    #[test]
    fn a_page_is_laid_out_as_signed_and_leaves_no_rule_out() {
        let list = |names: &[&str]| names.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        let roles = list(&["committee", "member"]);
        let usual = laid_out(&[], &roles, &[], 1);
        assert_eq!(usual[..3], ["role.committee", "role.member", "who_can_be"]);
        assert_eq!(usual[usual.len() - 2..], ["keeping", "words.0"]);
        let signed = laid_out(&list(&["words", "role.member", "join", "a_later_block", "role.gone", "join", "words", "words"]), &roles, &[], 2);
        assert_eq!(signed[..5], ["words.0", "role.member", "role.committee", "join", "words.1"]);
        assert_eq!(signed.len(), 2 + 2 + PARTS.len(), "every part once");
        // More clauses than the list says come last.
        assert_eq!(laid_out(&list(&["words"]), &roles, &[], 3).last().map(String::as_str), Some("words.2"));
    }

    #[test]
    fn a_new_version_says_which_words_are_new_changed_gone_or_moved() {
        let role = a_role(&with(&[], json!({})));
        let named = format!("role.{role}");
        let before = with(&[(Some("Tools"), "Bring them back."), (Some("Money"), "Each pays 10.")], json!({ "page": [named, "words", "join", "words"] }));
        let same = beside(&before, None, &before, false).unwrap();
        assert!(same.nothing() && !same.held_more);

        let after = with(&[(Some("Tools"), "Bring them back clean."), (Some("Money"), "Each pays 10."), (None, "Be kind.")], json!({ "page": [named, "words", "join", "words", "words"] }));
        let changed = beside(&before, None, &after, false).unwrap();
        assert!(changed.moved.is_empty());
        assert_eq!(changed.words.len(), 2);
        assert_eq!((changed.words[0].before.as_ref().unwrap().text.as_str(), changed.words[0].now.as_ref().unwrap().text.as_str()), ("Bring them back.", "Bring them back clean."));
        assert_eq!(changed.words[1], WordsChangeOut { before: None, now: words(&[(None, "Be kind.")]).pop(), after: Some(PartOut { part: "words".into(), heading: Some("Money".into()) }), comes: None });

        // Back again: one is changed and one is gone.
        let back = beside(&after, None, &before, false).unwrap();
        assert_eq!(back.words.iter().map(|one| one.now.is_some()).collect::<Vec<_>>(), [true, false]);

        // The same words above another rule are said as moved.
        let moved = with(&[(Some("Money"), "Each pays 10."), (Some("Tools"), "Bring them back.")], json!({ "page": ["words", named, "words", "join"] }));
        let moved = beside(&before, None, &moved, false).unwrap();
        assert!(moved.words.is_empty());
        assert_eq!(moved.moved, [MovedOut { what: PartOut { part: "words".into(), heading: Some("Money".into()) }, after: None }]);

        // A rule whose block is taken out, or is new, was moved by nobody, and nor was what stood beside it.
        let pages = |page: Value| with(&[(Some("Tools"), "Bring them back."), (Some("Money"), "Each pays 10.")], json!({ "page": page }));
        let (long, short) = (pages(json!([named, "end_team", "words", "join", "words"])), pages(json!([named, "words", "join", "words"])));
        for (from, to) in [(&long, &short), (&short, &long)] {
            assert_eq!(beside(from, None, to, false).unwrap().moved, []);
        }
        let other = pages(json!([named, "words", "join", "words", "end_team"]));
        assert_eq!(beside(&long, None, &other, false).unwrap().moved.iter().map(|one| one.what.part.as_str()).collect::<Vec<_>>(), ["end_team"]);

        // Where the version before could not be shown, every word is new.
        let all = beside(&before, None, &after, true).unwrap();
        assert!(all.held_more && all.moved.is_empty() && all.words.iter().all(|one| one.before.is_none()));
        assert_eq!(all.words.len(), 3);
    }

    #[test]
    fn what_a_role_is_there_for_is_said_when_it_changes() {
        let role = a_role(&with(&[], json!({})));
        let about = |says: &str| {
            let mut map = serde_json::Map::new();
            map.insert(role.clone(), json!(says));
            with(&[], json!({ "about": map }))
        };
        let changed = beside(&about("Keeps the books"), None, &about("Looks after people"), false).unwrap();
        assert_eq!(changed.about, [AboutChangeOut { role: role.clone(), before: Some("Keeps the books".into()), now: Some("Looks after people".into()) }]);
        let gone = beside(&about("Keeps the books"), None, &with(&[], json!({})), false).unwrap();
        assert_eq!(gone.about[0].now, None);
    }
}
