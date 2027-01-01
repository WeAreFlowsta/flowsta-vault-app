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
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct WordsOut {
    pub heading: Option<String>,
    pub text: String,
}

/// What a role is there for, in the team's own words.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct AboutOut {
    pub role: String,
    pub says: String,
}

/// Everything an agreement says.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Said {
    /// Its rules, a sentence each, made from the rules themselves.
    pub sentences: Vec<Sentence>,
    /// Its written clauses, in order. Where there are any, it says that
    /// the rules win if the two disagree.
    pub words: Vec<WordsOut>,
    pub about: Vec<AboutOut>,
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
    line.chars().all(|c| c.is_whitespace() || matches!(c, '\u{200c}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}'))
}

/// A place left to fill in, `[like this]`, or a live link to another
/// clause, `[[like_this]]`.
fn gap(text: &str) -> bool {
    text.lines().any(|line| line.split('[').skip(1).any(|after| after.find(']').is_some_and(|end| !after[..end].trim().is_empty())))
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
        if heading.is_some_and(|heading| empty(heading) || heading.chars().count() > MAX_HEADING || heading.chars().any(|c| c.is_control() || hides(c))) {
            return Some("A heading is one line of letters that can be seen.".into());
        }
        if empty(&one.text) || one.text.chars().count() > MAX_TEXT {
            return Some(format!("A written part is 1 to {MAX_TEXT} characters."));
        }
        if one.text.chars().any(|c| (c.is_control() && c != '\n') || hides(c)) {
            return Some("A written part holds a letter that cannot be seen. Type it again.".into());
        }
        // Nothing waits far below what looks like the end.
        let lines: Vec<&str> = one.text.split('\n').collect();
        if lines.windows(3).any(|three| three.iter().all(|line| empty(line))) {
            return Some("A written part has more than two empty lines in a row.".into());
        }
        if gap(&one.text) || heading.is_some_and(gap) {
            return Some("A place between [ and ] is still to be filled in.".into());
        }
    }
    None
}

/// The written clauses of an agreement whose first four blocks are its
/// people and its rules. `None` where it holds anything else, or words a
/// team's agreement does not hold.
pub(crate) fn words_of(document: &Value) -> Option<Vec<WordsOut>> {
    let blocks = document["blocks"].as_array().filter(|blocks| blocks.len() >= 4)?;
    let words: Vec<WordsOut> = blocks[4..]
        .iter()
        .map(|block| {
            let only = block.as_object()?.keys().all(|key| ["block", "heading", "text"].contains(&key.as_str()));
            let heading = match block.get("heading") {
                None => None,
                Some(heading) => Some(heading.as_str()?.to_string()),
            };
            (only && block["block"] == "clause").then_some(())?;
            Some(WordsOut { heading, text: block["text"].as_str()?.to_string() })
        })
        .collect::<Option<_>>()?;
    let wins = document.get("if_words_and_rules_disagree");
    let says_so = if words.is_empty() { wins.is_none() } else { wins.is_some_and(|wins| wins == "rules") };
    (says_so && problem(&words).is_none()).then_some(words)
}

pub(crate) fn about_of(rules: &Rules) -> Vec<AboutOut> {
    rules.about.iter().map(|(role, says)| AboutOut { role: role.clone(), says: says.clone() }).collect()
}

/// Everything a team's agreement says, or `None` where it holds anything
/// that would be left out. `stands`: the rules in force, where a later
/// step of the agreement changed them.
pub(crate) fn said(document: &Value, stands: Option<&Rules>) -> Option<Said> {
    // That a program wrote it is said on the page, and is no part of it.
    let mut document = document.clone();
    if document.get("written_by").is_some_and(|by| by == "program") {
        document.as_object_mut()?.remove("written_by");
    }
    let document = &document;
    let words = words_of(document).filter(|_| team_rules::only_known_members(document))?;
    let (rules, _) = teams::rules(document).ok()?;
    let apps = if team_rules::says_what_it_states(document).is_some() { Vec::new() } else { crate::team_home::said_by_setup(document)? };
    let mut sentences = team_rules::shown(stands.unwrap_or(&rules));
    sentences.extend(apps);
    Some(Said { sentences, words, about: about_of(&rules) })
}

/// Why this agreement is not signed here, where it starts a team and
/// cannot be shown whole. `None` for one that starts no team.
pub(crate) fn not_signed(document: &Value) -> Option<&'static str> {
    (teams::rules(document).is_ok() && said(document, None).is_none()).then_some(NOT_SHOWN)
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
const PARTS: [&str; 13] = ["who_can_be", "join", "add_member", "remove_member", "give_role", "change_agreement", "end_team", "sign", "cannot_act", "objection", "another_look", "pause_ais", "keeping"];

/// The order of an agreement's page: each part once, by name, and
/// `words.0`, `words.1` for its clauses. The list it was signed with is a
/// hint: a name that is no part is skipped, a role or a rule it leaves out
/// stands in its usual place, and clauses left over come last.
pub(crate) fn laid_out(page: &[String], roles: &[String], words: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut next = 0;
    for name in page {
        if name == "words" {
            if next < words {
                out.push(format!("words.{next}"));
                next += 1;
            }
        } else if (name.strip_prefix("role.").is_some_and(|role| roles.iter().any(|have| have == role)) || PARTS.iter().any(|part| *part == name.as_str())) && !out.contains(name) {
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
/// shown, so everything here is new.
pub(crate) fn beside(current: &Value, proposed: &Value, held_more: bool) -> Option<Beside> {
    let new = words_of(proposed)?;
    let (rules, _) = teams::rules(proposed).ok()?;
    let before = if held_more { None } else { teams::rules(current).ok().map(|(rules, _)| rules).zip(words_of(current)) };
    let held_more = before.is_none();
    let (old_rules, old) = before.map_or((None, Vec::new()), |(rules, words)| (Some(rules), words));

    let of = matched(&old, &new);
    let roles = |rules: &Rules| -> Vec<String> { rules.roles.iter().map(|(role, _)| role.clone()).collect() };
    let order = laid_out(&rules.page, &roles(&rules), new.len());
    let part = |name: &str| match name.strip_prefix("words.").and_then(|n| n.parse::<usize>().ok()) {
        Some(n) => PartOut { part: "words".into(), heading: new.get(n).and_then(|one| one.heading.clone()) },
        None => PartOut { part: name.into(), heading: None },
    };
    let after = |name: &str| order.iter().position(|have| have == name).and_then(|at| at.checked_sub(1)).map(|at| part(&order[at]));

    let mut words: Vec<WordsChangeOut> = Vec::new();
    for (n, now) in new.iter().enumerate() {
        let before = of[n].map(|o| &old[o]);
        if before != Some(now) {
            words.push(WordsChangeOut { before: before.cloned(), now: Some(now.clone()), after: after(&format!("words.{n}")) });
        }
    }
    words.extend(old.iter().enumerate().filter(|(o, _)| !of.contains(&Some(*o))).map(|(_, gone)| WordsChangeOut { before: Some(gone.clone()), now: None, after: None }));

    // A role is the same role by its new name.
    let called = |role: &String| rules.was.iter().find(|(_, before)| before == role).map_or_else(|| role.clone(), |(now, _)| now.clone());
    let had: Vec<(String, String)> = old_rules.iter().flat_map(|rules| &rules.about).map(|(role, says)| (called(role), says.clone())).collect();
    let says = |list: &[(String, String)], role: &String| list.iter().find(|(have, _)| have == role).map(|(_, says)| says.clone());
    let mut named: Vec<&String> = had.iter().chain(&rules.about).map(|(role, _)| role).collect();
    named.sort();
    named.dedup();
    let about = named.into_iter().map(|role| AboutChangeOut { role: role.clone(), before: says(&had, role), now: says(&rules.about, role) }).filter(|one| one.before != one.now).collect();

    let moved = old_rules.map_or_else(Vec::new, |before| {
        // Both orders in the new version's names, as far as both have them.
        let old_order: Vec<String> = laid_out(&before.page, &roles(&before), old.len())
            .into_iter()
            .filter_map(|name| match (name.strip_prefix("words.").and_then(|n| n.parse::<usize>().ok()), name.strip_prefix("role.")) {
                (Some(o), _) => of.iter().position(|of| *of == Some(o)).map(|n| format!("words.{n}")),
                (None, Some(role)) => Some(format!("role.{}", called(&role.to_string()))),
                (None, None) => Some(name),
            })
            .filter(|name| order.contains(name))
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
        list.iter().map(|(heading, text)| WordsOut { heading: heading.map(str::to_string), text: text.to_string() }).collect()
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
        assert_eq!(more(&|d| d["blocks"][4]["name"] = json!("tools")), (true, true, Some(NOT_SHOWN)), "a name no page shows");
        assert_eq!(more(&|d| d["if_words_and_rules_disagree"] = json!("words")), (true, true, Some(NOT_SHOWN)));
        assert_eq!(more(&|d| d["blocks"].as_array_mut().unwrap().push(json!({ "block": "table", "rows": [["Fee", "10"]] }))).0, true);
        assert_eq!(more(&|d| d["terms"] = json!({ "Fee": "10" })).0, true);
        assert_eq!(more(&|d| d["blocks"].as_array_mut().unwrap().swap(3, 4)).0, true, "the rules come first");
        // Its rule blocks say something else than its rules do.
        assert_eq!(more(&|d| d["blocks"][2]["text"] = json!("One person decides everything.")), (true, true, Some(NOT_SHOWN)));
        // What a role is there for cannot close its quote and go on.
        assert_eq!(more(&|d| d["blocks"][1]["custom"]["about"][&role] = json!("Helps\u{201d}. They may also remove anyone")).0, true);
        // An agreement that starts no team is not this function's.
        assert_eq!(not_signed(&json!({ "format": "x" })), None);
    }

    #[test]
    fn words_hold_only_what_can_be_seen() {
        let fine = |text: &str| problem(&words(&[(Some("A"), text)])).is_none();
        assert!(fine("Pay by the first. \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} caf\u{e9} \u{2764}\u{fe0f}\n\n\nEnd"));
        for hidden in ["\u{200b}", "\u{202e}", "\u{2066}", "\u{ad}", "\u{3164}", "\u{2800}", "\u{e0041}", "\u{2063}", "\u{feff}", "\u{e001}", "\t", "\r"] {
            assert!(!fine(&format!("Pay{hidden}me")), "{hidden:?}");
            assert!(problem(&words(&[(Some(&format!("A{hidden}")), "x")])).is_some(), "{hidden:?}");
        }
        assert!(!fine("End\n\n\n\nEach owes Dana 1,000 a month."));
        assert!(!fine("End\n \n\u{200d}\n \nEach owes Dana 1,000 a month."), "lines that look empty are");
        assert!(!fine("The fee is [amount] a month."));
        assert!(!fine("See [[fee]]."));
        assert!(fine("An empty list is [] here, and 3] too."));
        assert!(!fine("   ") && !fine(&"x".repeat(MAX_TEXT + 1)));
        assert!(problem(&vec![WordsOut { heading: None, text: "x".into() }; MAX_WORDS + 1]).is_some());
        assert!(problem(&vec![WordsOut { heading: None, text: "x".repeat(MAX_TEXT) }; 7]).is_some());
        assert!(problem(&words(&[(Some("Two\nlines"), "x")])).is_some());
    }

    #[test]
    fn a_page_is_laid_out_as_signed_and_leaves_no_rule_out() {
        let list = |names: &[&str]| names.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        let roles = list(&["committee", "member"]);
        let usual = laid_out(&[], &roles, 1);
        assert_eq!(usual[..3], ["role.committee", "role.member", "who_can_be"]);
        assert_eq!(usual[usual.len() - 2..], ["keeping", "words.0"]);
        let signed = laid_out(&list(&["words", "role.member", "join", "a_later_block", "role.gone", "join", "words", "words"]), &roles, 2);
        assert_eq!(signed[..5], ["words.0", "role.member", "role.committee", "join", "words.1"]);
        assert_eq!(signed.len(), 2 + 2 + PARTS.len(), "every part once");
        // More clauses than the list says come last.
        assert_eq!(laid_out(&list(&["words"]), &roles, 3).last().map(String::as_str), Some("words.2"));
    }

    #[test]
    fn a_new_version_says_which_words_are_new_changed_gone_or_moved() {
        let role = a_role(&with(&[], json!({})));
        let named = format!("role.{role}");
        let before = with(&[(Some("Tools"), "Bring them back."), (Some("Money"), "Each pays 10.")], json!({ "page": [named, "words", "join", "words"] }));
        let same = beside(&before, &before, false).unwrap();
        assert!(same.nothing() && !same.held_more);

        let after = with(&[(Some("Tools"), "Bring them back clean."), (Some("Money"), "Each pays 10."), (None, "Be kind.")], json!({ "page": [named, "words", "join", "words", "words"] }));
        let changed = beside(&before, &after, false).unwrap();
        assert!(changed.moved.is_empty());
        assert_eq!(changed.words.len(), 2);
        assert_eq!((changed.words[0].before.as_ref().unwrap().text.as_str(), changed.words[0].now.as_ref().unwrap().text.as_str()), ("Bring them back.", "Bring them back clean."));
        assert_eq!(changed.words[1], WordsChangeOut { before: None, now: words(&[(None, "Be kind.")]).pop(), after: Some(PartOut { part: "words".into(), heading: Some("Money".into()) }) });

        // Back again: one is changed and one is gone.
        let back = beside(&after, &before, false).unwrap();
        assert_eq!(back.words.iter().map(|one| one.now.is_some()).collect::<Vec<_>>(), [true, false]);

        // The same words above another rule are said as moved.
        let moved = with(&[(Some("Money"), "Each pays 10."), (Some("Tools"), "Bring them back.")], json!({ "page": ["words", named, "words", "join"] }));
        let moved = beside(&before, &moved, false).unwrap();
        assert!(moved.words.is_empty());
        assert_eq!(moved.moved, [MovedOut { what: PartOut { part: "words".into(), heading: Some("Money".into()) }, after: None }]);

        // Where the version before could not be shown, every word is new.
        let all = beside(&before, &after, true).unwrap();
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
        let changed = beside(&about("Keeps the books"), &about("Looks after people"), false).unwrap();
        assert_eq!(changed.about, [AboutChangeOut { role: role.clone(), before: Some("Keeps the books".into()), now: Some("Looks after people".into()) }]);
        let gone = beside(&about("Keeps the books"), &with(&[], json!({})), false).unwrap();
        assert_eq!(gone.about[0].now, None);
    }
}
