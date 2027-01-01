//! A team's agreement as a page of blocks: roles, decisions, rules and
//! words, in the order its people put them in.
//!
//! A page is a way to read and to write the rules, and holds none of its
//! own. What a page sends is the whole list of its blocks. It is turned
//! into rules here, the agreement is written from those rules, and what a
//! person reads before they sign is made from the rules that agreement
//! reads back as, never from a block.
//!
//! A block that is taken out has the usual answer again, which the page
//! says under "And the rest". A rule with any other answer is always a
//! block of its own, whatever order the agreement states.

use crate::team_home::{app_of, plain_line, MAX_APP_POWERS, MAX_APP_WORDS};
use crate::team_rules::{self, edited, edited_plain, needed_of, plain_title, role_name, role_says, RuleChange, RuleEdit, Sentence};
use crate::team_words::{self, WordsOut, PARTS};
use flowsta_agreements::Needed;
use flowsta_teams as teams;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use teams::{May, Path, Rules, Step, StepOf, Term, TermLength, WhoMayPause};

/// How long a role is held: for so many days from when it is given, or
/// until the end of a day.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Held {
    Days(u32),
    Until(String),
}

/// How many, of whom. Several roles in one step are counted together.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Taken {
    /// A number, a share, or "all".
    pub needed: Value,
    pub of: Vec<String>,
}

/// One thing an app lets people do in the team, and the roles that may.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct InApp {
    /// `app:<the app's id>:<word>`.
    pub power: String,
    /// What it is, in the app's own words.
    pub says: String,
    pub of: Vec<String>,
}

/// So many people who have to hold a role first.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct First {
    pub role: String,
    pub at_least: u32,
}

/// A step that comes later: what it waits for, how it comes, and what the
/// page is from then on. It waits for one thing: a day, a number of
/// people, or something people confirm.
///
/// Of the page from then on it holds only the blocks that are another
/// than just before it. Every other follows the page, whatever is changed
/// there.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Later {
    /// The day it comes on: "2028-07-01".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub people: Option<u32>,
    /// What has to happen, in the team's own words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event: Option<String>,
    /// The roles whose holders confirm it. All of them: any person in the team.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub by: Vec<String>,
    /// How many of them: a number, a share, or "all".
    #[serde(skip_serializing_if = "Value::is_null")]
    pub needed: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<First>,
    /// Those who change the agreement are asked, and it does not come by itself.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub asks: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<Block>,
    /// The parts of the page before it that are gone: an app.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gone: Vec<String>,
    /// Words that come with it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<WordsOut>,
}

/// One block. Which of its members count follows from its part: `words`
/// has a heading and a text, `role.<role>` a name and all about the role,
/// `app.<id>` what that app lets people do, a decision its steps,
/// `later.<id>` a step that comes later, and every rule beside those its
/// answer, by the rule's id.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Block {
    pub part: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// What the role is called, where that is not what its part says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_least: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_most: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub term: Option<Held>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Taken>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub powers: Vec<InApp>,
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub answers: Map<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<Later>,
}

/// A block as a page gets it: what it holds, and what the rules it stands
/// for say.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct BlockOut {
    #[serde(flatten)]
    pub block: Block,
    pub says: Vec<Sentence>,
    /// What it says in a few words, where its sentences say more: what a
    /// decision takes ([`short_of`]), and what happens when someone goes
    /// quiet. For a role it is all of its sentence, where that says
    /// something the fields of the block do not.
    pub short: Option<String>,
    /// For a step: the whole page from then on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub then: Option<Page>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct Page {
    pub blocks: Vec<BlockOut>,
    /// The usual answers, each as the block it becomes when it is changed.
    pub rest: Vec<BlockOut>,
}

/// What a page still has to have said before anyone can sign it, and at
/// which block. None: the page as a whole.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct Missing {
    pub at: Option<usize>,
    /// For a step: the part of its own page it is about.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
    pub says: String,
}

pub(crate) fn missing(at: Option<usize>, says: impl Into<String>) -> Missing {
    Missing { at, within: None, says: says.into() }
}

/// The parts that are decisions, each counted in steps, and the power
/// each gives whoever is counted in it.
const DECIDED: [(&str, May); 6] = [("add_member", May::AddMember), ("remove_member", May::RemoveMember), ("give_role", May::GiveRole), ("change_agreement", May::ChangeAgreement), ("end_team", May::EndTeam), ("sign", May::Sign)];

/// The two a team cannot be without.
const MUST: [(&str, &str); 2] = [("add_member", "Say who can let someone in."), ("change_agreement", "Say how these rules are changed.")];

/// The rules a part answers, beside its steps.
fn rules_of(part: &str) -> &'static [&'static str] {
    match part {
        "who_can_be" => &["who_can_be"],
        "join" => &["join", "lengths.join_link_days", "lengths.join_ask_days"],
        "remove_member" => &["removal_notice"],
        "change_agreement" => &["needed.tighten", "needed.name", "everyone_signs"],
        "end_team" => &["team_ends"],
        "cannot_act" => &["cannot_act", "nobody_left"],
        "objection" => &["objection"],
        "another_look" => &["another_look"],
        "tie_breaker" => &["tie_breaker"],
        "pause_ais" => &["pause.ais", "pause.tools", "lengths.ai_days", "lengths.secret_yes_minutes", "lengths.secret_change_months"],
        "remind_days" => &["lengths.remind_days"],
        "keeping" => &["keeping.added", "keeping.received", "keeping.removed", "keeping.when_ended", "keeping.keep_days", "leave_notice"],
        _ => &[],
    }
}

/// The part a sentence belongs to. None for what the page says by itself:
/// the team's name, what it calls itself, and who runs it.
fn part_of(id: &str) -> Option<String> {
    let id = id.strip_prefix("ends.").unwrap_or(id);
    if id.starts_with("role.") {
        return Some(id.into());
    }
    if let Some(part) = PARTS.iter().find(|part| rules_of(part).contains(&id)) {
        return Some((*part).into());
    }
    if let Some(power) = id.strip_prefix("app.") {
        return Some(format!("app.{}", app_of(power)));
    }
    // What a step says and every rule it changes; and what is so for all of them.
    if let Some(step) = id.strip_prefix("later.") {
        return Some(format!("later.{}", step.split('.').next().unwrap_or(step)));
    }
    if id == "later" {
        return Some(id.into());
    }
    id.strip_prefix("needed.").filter(|kind| DECIDED.iter().any(|(part, _)| part == kind)).map(Into::into)
}

/// The apps the rules let people do something in, by id.
pub(crate) fn apps_of(rules: &Rules) -> Vec<String> {
    let mut apps: Vec<String> = rules.says.iter().map(|(power, _)| app_of(power).to_string()).collect();
    apps.sort();
    apps.dedup();
    apps
}

/// Whoever changes the agreement, as those who can pause what an app does.
fn those_who_change(rules: &Rules) -> WhoMayPause {
    let roles = holders(rules, May::ChangeAgreement);
    if roles.len() == rules.roles.len() { WhoMayPause::EveryPerson } else { WhoMayPause::Named { roles, people: Vec::new() } }
}

/// The roles that hold everything an app lets those who run the team do:
/// whoever changes the agreement, removes people or says who holds a role.
/// People do the last two only for someone who can do no more than they.
pub(crate) fn who_run_it(rules: &Rules) -> Vec<String> {
    rules.roles.iter().filter(|(_, may)| [May::ChangeAgreement, May::RemoveMember, May::GiveRole].iter().any(|power| may.contains(power))).map(|(role, _)| role.clone()).collect()
}

/// Whether a block of this part takes this answer: one of its rules, or
/// the day one of them holds until.
fn answers_to(part: &str, rule: &str) -> bool {
    match rule.strip_prefix("ends.") {
        Some(rule) => !part.starts_with("role.") && part_of(rule).as_deref() == Some(part),
        None => rules_of(part).contains(&rule),
    }
}

/// The answer that goes without a block.
fn usual(rule: &str) -> Value {
    match rule {
        "join" => json!("invite"),
        "cannot_act" => json!({ "the_others": true, "after_days": 30 }),
        "nobody_left" => json!({ "the_rest": "three_quarters", "after_days": 30 }),
        "objection" => json!("said"),
        "pause.ais" => json!("every_person"),
        "everyone_signs" => json!(false),
        "keeping.added" => json!("team_keeps_and_copy"),
        "keeping.received" | "keeping.when_ended" => json!("keep"),
        "keeping.keep_days" => json!("no_limit"),
        "who_can_be" | "removal_notice" | "team_ends" | "tie_breaker" | "leave_notice" => json!("none"),
        _ => match rule.strip_prefix("lengths.").and_then(|name| teams::LENGTHS.iter().find(|length| length.name == name)) {
            Some(length) => json!(length.unstated),
            // The same count as changing the agreement; whoever does that pauses apps; nobody asks for another look; the same for someone removed.
            None => Value::Null,
        },
    }
}

fn needed_value(needed: Needed) -> Value {
    match needed {
        Needed::Count(count) => json!(count),
        Needed::All => json!("all"),
        Needed::Share(share) => json!(share.as_str()),
    }
}

/// A count of its own, in the form a change gives it in.
fn count_value(rules: &Rules, kind: &str) -> Value {
    match (rules.path(kind), rules.all_needed().iter().find(|(have, _)| have == kind)) {
        (Some(path), _) => json!({ "steps": path.steps.iter().map(|step| json!({ "of": match &step.of { StepOf::Role(role) => json!(role), StepOf::Confirmed(_) => Value::Null }, "needed": needed_value(step.needed) })).collect::<Vec<_>>() }),
        (None, Some((_, needed))) => needed_value(*needed),
        (None, None) => Value::Null,
    }
}

/// The roles that hold a power, in order.
fn holders(rules: &Rules, power: May) -> Vec<String> {
    rules.roles.iter().filter(|(_, may)| may.contains(&power)).map(|(role, _)| role.clone()).collect()
}

/// How a decision is counted: its steps, or its one count among all who
/// hold the power.
fn steps_of(rules: &Rules, kind: &str, power: May) -> Vec<Taken> {
    match (rules.path(kind), rules.needed(power)) {
        (Some(path), _) => path.steps.iter().filter_map(|step| if let StepOf::Role(role) = &step.of { Some(Taken { needed: needed_value(step.needed), of: vec![role.clone()] }) } else { None }).collect(),
        (None, Some(needed)) => vec![Taken { needed: needed_value(needed), of: holders(rules, power) }],
        (None, None) => Vec::new(),
    }
}

/// What a decision takes, in a few words: how many, and of whom. The page
/// writes the same words while a decision is being filled in (`shortWords`
/// in `src/lib/team-page.ts`). None where someone is still to be picked.
fn short_of(rules: &Rules, kind: &str, steps: &[Taken]) -> Option<String> {
    if steps.is_empty() || steps.iter().any(|step| step.of.is_empty()) {
        return None;
    }
    let parts: Vec<String> = steps
        .iter()
        .map(|step| {
            let everyone = steps.len() == 1 && rules.roles.iter().all(|(role, _)| step.of.contains(role));
            let whom = if everyone { "in the team".to_string() } else { format!("with the role {}", team_rules::list(&step.of)) };
            Some(match needed_of(&step.needed)? {
                Needed::Count(1) => format!("any one person {whom}"),
                Needed::Count(count) => format!("any {count} people {whom}"),
                Needed::All => format!("everyone {whom}"),
                Needed::Share(share) => format!("{} of those {whom}", team_rules::share_words(share)),
            })
        })
        .collect::<Option<_>>()?;
    let most = if kind == "give_role" { " Nobody gives a role that can do more than theirs." } else { "" };
    Some(format!("Takes {}.{most}", team_rules::join_steps(&parts)))
}

fn who_value(who: &WhoMayPause) -> Value {
    match who {
        WhoMayPause::EveryPerson => json!("every_person"),
        WhoMayPause::Named { roles, .. } => json!({ "roles": roles }),
    }
}

/// The answer every rule beside the steps has now.
fn answers_now(rules: &Rules) -> Map<String, Value> {
    let all = team_rules::answers(rules);
    let mut now = Map::new();
    for rule in PARTS.iter().flat_map(|part| rules_of(part)) {
        let value = match *rule {
            "everyone_signs" => json!(rules.a_new_agreement_needs_everyone),
            "needed.tighten" if count_value(rules, "tighten") == count_value(rules, "change_agreement") => Value::Null,
            "needed.tighten" => count_value(rules, "tighten"),
            "needed.name" => count_value(rules, "name"),
            "nobody_left" => all.get(*rule).cloned().unwrap_or_else(|| json!("nobody")),
            "pause.ais" => who_value(&rules.pause.ais),
            "pause.tools" => rules.pause.tools.as_ref().filter(|who| **who != those_who_change(rules)).map_or(Value::Null, who_value),
            "keeping.removed" => rules.removed.map_or(Value::Null, |(added, received)| json!({ "added": added.as_str(), "received": received.as_str() })),
            _ => all.get(*rule).cloned().unwrap_or_else(|| match rule.strip_prefix("lengths.") {
                Some(name) => rules.lengths.stated(name).map_or_else(|| usual(rule), |stated| json!(stated)),
                None => usual(rule),
            }),
        };
        now.insert((*rule).into(), value);
    }
    now
}

/// The day a rule holds until, where it has one, as an answer of its part.
fn ends_now(rules: &Rules) -> Map<String, Value> {
    team_rules::answers(rules).into_iter().filter(|(rule, _)| rule.starts_with("ends.")).collect()
}

/// Whether every rule of a team is one a page of blocks holds. One with
/// limits or a yes each time on what an app lets people do, with people
/// who confirm a decision, or with a step that changes what a page of one
/// does not, keeps the page it has.
pub(crate) fn holds(rules: &Rules) -> bool {
    let plain = |rules: &Rules| rules.all_paths().iter().all(|(_, path)| path.steps.iter().all(|step| matches!(step.of, StepOf::Role(_)) && step.says.is_none()));
    team_rules::shown_in_full(rules) && plain(rules) && rules.later.iter().all(|stage| plain(&stage.then)) && (rules.later.is_empty() || steps_hold(rules))
}

/// Whether the steps of these rules, read as blocks and written again,
/// are the same steps.
fn steps_hold(rules: &Rules) -> bool {
    let rules = rules.for_the_next_version();
    let blocks: Vec<Block> = page_of(&rules, &[]).blocks.into_iter().map(|one| one.block).collect();
    compile(&rules, &blocks).is_ok_and(|mut again| {
        again.page = rules.page.clone();
        team_rules::same_rules(&rules, &again)
    })
}

/// The rules without the steps that come later, and with nothing said of
/// what a role was called.
fn today(rules: &Rules) -> Rules {
    let mut today = rules.for_the_next_version();
    today.later.clear();
    today
}

/// A step as a page has it: `before` are the rules just before it.
fn step_of(before: &Rules, stage: &teams::Later) -> Later {
    let mut step = Later { asks: stage.asks, first: stage.first.clone().map(|(role, at_least)| First { role, at_least }), ..Default::default() };
    match &stage.when {
        teams::When::From(at) => step.day = Some(team_rules::last_day(at + 1)),
        teams::When::People(people) => step.people = Some(*people),
        teams::When::Confirmed { by, needed } => {
            step.event = team_rules::event_of(stage).map(String::from);
            step.by = match by {
                WhoMayPause::EveryPerson => before.roles.iter().map(|(role, _)| role.clone()).collect(),
                WhoMayPause::Named { roles, .. } => roles.clone(),
            };
            step.needed = needed_value(*needed);
        }
    }
    let of = |rules: &Rules| -> (Vec<Block>, Vec<Block>) {
        let page = page_of(&today(rules), &[]);
        let plain = |all: Vec<BlockOut>| all.into_iter().map(|one| one.block).collect();
        (plain(page.blocks), plain(page.rest))
    };
    let ((was, _), (mut is, rest)) = (of(before), of(&stage.then));
    // A block that is back at the usual answer is a block of this step all
    // the same: only an app is gone by not being there.
    for block in &was {
        if !is.iter().any(|one| one.part == block.part) {
            match rest.iter().find(|one| one.part == block.part) {
                Some(usual) => is.push(usual.clone()),
                None => step.gone.push(block.part.clone()),
            }
        }
    }
    step.blocks = is.into_iter().filter(|block| !was.contains(block)).collect();
    step.words = team_rules::stage_words(stage).into_iter().map(|one| WordsOut { step: None, ..one }).collect();
    step
}

/// The page of these rules and these words.
pub(crate) fn page_of(rules: &Rules, words: &[WordsOut]) -> Page {
    let (now, ends, sentences) = (answers_now(rules), ends_now(rules), team_rules::shown(rules));
    let roles: Vec<String> = rules.roles.iter().map(|(role, _)| role.clone()).collect();
    let changing = steps_of(rules, "change_agreement", May::ChangeAgreement);
    let mut page = Page::default();
    for name in team_words::laid_out(&rules.page, &roles, &apps_of(rules), words.len()) {
        if let Some(one) = name.strip_prefix("words.").and_then(|n| n.parse::<usize>().ok()).and_then(|n| words.get(n)) {
            page.blocks.push(BlockOut { block: Block { part: "words".into(), heading: one.heading.clone(), text: Some(one.text.clone()), ..Default::default() }, says: Vec::new(), short: None, then: None });
            continue;
        }
        let says: Vec<Sentence> = sentences.iter().filter(|sentence| part_of(&sentence.id).as_deref() == Some(name.as_str())).cloned().collect();
        let mut block = Block { part: name.clone(), ..Default::default() };
        let mut is_usual = false;
        let mut short = None;
        if let Some(role) = name.strip_prefix("role.") {
            let held = rules.holders(role);
            block.about = rules.about.iter().find(|(have, _)| have == role).map(|(_, says)| says.clone());
            (block.at_least, block.at_most) = (held.and_then(|held| held.at_least), held.and_then(|held| held.at_most));
            // Powers that are in no decision, and a role that is lost after
            // its last day, are in no field here.
            let may = rules.may(role);
            let plain = [May::Read, May::Contribute].iter().all(|power| may.contains(power)) && may.iter().all(|power| [May::Read, May::Contribute].contains(power) || teams::COUNTED.contains(power));
            if !plain || rules.term(role).is_some_and(|term| term.lapses) {
                short = Some(says.iter().map(|one| one.says.as_str()).collect::<Vec<_>>().join(" "));
            }
            block.term = rules.term(role).map(|term| match term.length {
                TermLength::Days(days) => Held::Days(days),
                TermLength::Until(until) => Held::Until(team_rules::last_day(until)),
            });
        } else if let Some(app) = name.strip_prefix("app.") {
            let mut powers: Vec<&(String, String)> = rules.says.iter().filter(|(power, _)| app_of(power) == app).collect();
            powers.sort();
            block.powers = powers.into_iter().map(|(power, says)| InApp { power: power.clone(), says: says.clone(), of: rules.roles.iter().map(|(role, _)| role).filter(|role| rules.app_may(role).contains(power)).cloned().collect() }).collect();
        } else {
            for rule in rules_of(&name) {
                block.answers.insert((*rule).into(), now[*rule].clone());
            }
            is_usual = rules_of(&name).iter().all(|rule| now[*rule] == usual(rule));
            if let Some((kind, power)) = DECIDED.iter().find(|(kind, _)| *kind == name) {
                block.steps = steps_of(rules, kind, *power);
                // A count that holds until a day is said in full, with its day.
                short = short_of(rules, kind, &block.steps).filter(|_| !ends.contains_key(&format!("ends.needed.{kind}")));
                is_usual &= same_steps(&block.steps, &changing) && !MUST.iter().any(|(must, _)| must == kind);
            }
            if let ("cannot_act", teams::IfSomeoneCannotAct::TheOthers { days }) = (name.as_str(), &rules.if_someone_cannot_act) {
                short = Some(format!("After {days} {} the others can mark them away, until they say they are back.", if *days == 1 { "day" } else { "days" }));
            }
            for (rule, until) in &ends {
                if part_of(rule).as_deref() == Some(name.as_str()) {
                    block.answers.insert(rule.clone(), until.clone());
                    is_usual = false;
                }
            }
        }
        let out = BlockOut { block, says, short, then: None };
        if is_usual && !rules.page.contains(&name) { page.rest.push(out) } else { page.blocks.push(out) }
    }
    // What changes later stands after all that holds now, in the order it comes.
    let mut before = rules;
    for (at, stage) in rules.later.iter().enumerate() {
        let part = format!("later.{}", stage.id);
        // What is so for every one of them is said once, at the last.
        let last = at + 1 == rules.later.len();
        let says = sentences.iter().filter(|sentence| part_of(&sentence.id).as_deref() == Some(part.as_str()) || (last && sentence.id == "later")).cloned().collect();
        page.blocks.push(BlockOut { block: Block { part, step: Some(step_of(before, stage)), ..Default::default() }, says, short: None, then: Some(page_of(&today(&stage.then), &[])) });
        before = &stage.then;
    }
    page
}

/// Whether two decisions take the same of the same people.
fn same_steps(one: &[Taken], other: &[Taken]) -> bool {
    let sorted = |steps: &[Taken]| -> Vec<Taken> {
        steps
            .iter()
            .map(|step| {
                let mut step = step.clone();
                step.of.sort();
                step
            })
            .collect()
    };
    sorted(one) == sorted(other)
}

/// What a page is called by until it is signed: each role by the name the
/// rules have for it while they are changed, and by the one it ends with.
struct Called(Vec<(String, String, String)>);

impl Called {
    fn now(&self, key: &str) -> Option<&String> {
        self.0.iter().find(|(have, _, _)| have == key).map(|(_, now, _)| now)
    }

    /// An answer with its roles called as the rules call them. None where
    /// it names one that is not on the page.
    fn answer(&self, value: &Value) -> Option<Value> {
        Some(match value {
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(key, value)| {
                        let named = match (key.as_str(), value) {
                            ("roles", Value::Array(list)) => Value::Array(list.iter().map(|role| self.now(role.as_str()?).map(|role| json!(role))).collect::<Option<_>>()?),
                            ("of" | "from", Value::String(role)) if role != "every_person" => json!(self.now(role)?),
                            _ => self.answer(value)?,
                        };
                        Some((key.clone(), named))
                    })
                    .collect::<Option<_>>()?,
            ),
            Value::Array(list) => Value::Array(list.iter().map(|one| self.answer(one)).collect::<Option<_>>()?),
            other => other.clone(),
        })
    }
}

const WAS_ANOTHER: &str = "That was the name of another role until now. Pick another.";
const WHOM: &str = "Say who decides this.";
const WHICH_ROLE: &str = "This names a role that is not on the page. Say whom.";

/// Each role of a page, by its key there. A role the rules do not have
/// takes the name it is given from the start; one they have takes its new
/// name when all else is changed.
fn called(base: &Rules, blocks: &[Block]) -> Result<Called, Vec<Missing>> {
    let (mut all, mut wrong): (Vec<(String, String, String)>, Vec<Missing>) = (Vec::new(), Vec::new());
    for (at, block) in blocks.iter().enumerate() {
        let Some(key) = block.part.strip_prefix("role.") else { continue };
        let typed = block.name.as_deref().map(str::trim).filter(|name| !name.is_empty());
        let name = match typed {
            Some(name) => role_name(&json!(name)),
            None if base.has_role(key) => Ok(key.to_string()),
            None => Err("Say what this role is called.".into()),
        };
        match name {
            Err(why) => wrong.push(missing(Some(at), why)),
            Ok(name) => {
                let now = if base.has_role(key) { key.to_string() } else { name.clone() };
                if all.iter().any(|(_, have, will)| *will == name || *have == now) {
                    wrong.push(missing(Some(at), "Another role has that name. Pick another."));
                } else if name != key && base.has_role(&name) {
                    // Whoever holds the other one would be taken for this one.
                    wrong.push(missing(Some(at), WAS_ANOTHER));
                }
                if let Some(why) = team_rules::name_refused(&name).filter(|_| name != key) {
                    wrong.push(missing(Some(at), why));
                }
                all.push((key.to_string(), now, name));
            }
        }
    }
    if all.len() > teams::MAX_ROLES {
        wrong.push(missing(None, format!("A team has {} roles at most.", teams::MAX_ROLES)));
    }
    if wrong.is_empty() { Ok(Called(all)) } else { Err(wrong) }
}

/// A decision's steps as a page gives them, with the roles called as the
/// rules call them.
fn steps_read(kind: &str, steps: &[Taken], called: &Called) -> Result<Vec<Taken>, String> {
    if steps.is_empty() {
        return Err(WHOM.into());
    }
    if steps.len() > 1 && !teams::PATH_KINDS.contains(&kind) {
        return Err("This is counted among one set of people, not one after another.".into());
    }
    if steps.len() > teams::MAX_STEPS {
        return Err(format!("A decision takes {} yeses at most, each of its own people.", teams::MAX_STEPS));
    }
    let mut read: Vec<Taken> = Vec::new();
    for step in steps {
        let needed = needed_value(needed_of(&step.needed).ok_or("Say how many: a number, a share, or all.")?);
        let mut of: Vec<String> = step.of.iter().map(|role| called.now(role).cloned()).collect::<Option<_>>().filter(|of: &Vec<String>| !of.is_empty()).ok_or(WHOM)?;
        of.sort();
        of.dedup();
        if steps.len() > 1 && of.len() > 1 {
            return Err("Where a decision takes more than one yes, each is of the people in one role.".into());
        }
        if steps.len() > 1 && read.iter().any(|have| have.of == of) {
            return Err(format!("The role {} is asked twice. Ask it once.", role_says(&of[0])));
        }
        read.push(Taken { needed, of });
    }
    Ok(read)
}

fn path(steps: &[Taken]) -> Option<Path> {
    Some(Path { steps: steps.iter().map(|step| Some(Step { of: StepOf::Role(step.of.first()?.clone()), needed: needed_of(&step.needed)?, says: None })).collect::<Option<_>>()? })
}

/// Counts a kind of change like this. One step is one count among those
/// who hold the power.
fn count_as(rules: &mut Rules, kind: &str, steps: &[Taken]) {
    match steps {
        [one] => rules.set_needed(kind, needed_of(&one.needed)),
        _ => rules.set_path(kind, path(steps)),
    }
}

fn give(rules: &mut Rules, role: &str, power: May) {
    if let Some((_, may)) = rules.roles.iter_mut().find(|(have, _)| have == role) {
        if !may.contains(&power) {
            may.push(power);
            may.sort_by_key(|power| May::ALL.iter().position(|one| one == power));
        }
    }
}

/// The roles some change reaches nobody in: those who remove people, or
/// say who holds a role, do so for people who can do no more than they.
fn beyond(rules: &Rules, kind: &str, power: May) -> Vec<String> {
    let counted = rules.path(kind).map(Path::counted_roles);
    let who = counted.clone().unwrap_or_else(|| holders(rules, power));
    rules.roles.iter().map(|(role, _)| role.clone()).filter(|role| if counted.is_some() { !rules.covered(&[role], &who) } else { !who.iter().any(|one| rules.within(role, one)) }).collect()
}

/// People are removed, and given a role, only by those who can do at least
/// as much as they. What that still asks for, each at its kind: the role
/// to add there. Powers that decide something are never given by
/// themselves: whoever holds one is counted in it, and is said so.
/// `placed`: whether the page has a block for that kind.
fn reach_everyone(base: &Rules, rules: &mut Rules, placed: impl Fn(&str) -> bool) -> Vec<(&'static str, String)> {
    let mut asks = Vec::new();
    // What is looked at next stands as it would with what was asked for.
    let mut then = rules.clone();
    for (kind, power, whoever, doing) in [("remove_member", May::RemoveMember, "Whoever removes someone", "Removing someone"), ("give_role", May::GiveRole, "Whoever says who holds a role", "Saying who holds a role")] {
        let before = beyond(base, kind, power);
        let out = |rules: &Rules| -> Vec<String> { beyond(rules, kind, power).into_iter().filter(|role| !before.contains(role)).collect() };
        if out(&then).is_empty() {
            continue;
        }
        // What nobody is counted in goes to the one of them who can do most.
        let who = then.path(kind).map_or_else(|| holders(&then, power), Path::counted_roles);
        if let Some(top) = who.iter().max_by_key(|role| then.may(role).len()) {
            for need in then.may_of(&out(&then)).into_iter().filter(|need| !teams::COUNTED.contains(need)) {
                give(rules, top, need);
                give(&mut then, top, need);
            }
        }
        if out(&then).is_empty() {
            continue;
        }
        // Each role added there is reached itself, so this comes to an end.
        let mut add: Vec<String> = Vec::new();
        while !out(&then).is_empty() {
            let with = |role: &str| {
                let mut with = then.clone();
                give(&mut with, role, power);
                if let Some(mut steps) = with.path(kind).cloned() {
                    steps.steps.push(Step { of: StepOf::Role(role.into()), needed: Needed::Count(1), says: None });
                    with.set_path(kind, Some(steps));
                }
                with
            };
            let Some((left, role)) = out(&then).into_iter().map(|role| (with(&role), role)).min_by_key(|(left, _)| out(left).len()) else { break };
            then = left;
            add.push(role);
        }
        let named: Vec<String> = add.iter().map(|role| role_says(role)).collect();
        let (roles, decide) = match named.as_slice() {
            [one] => (format!("the role {one}"), format!("{one} decides")),
            [first @ .., last] => (format!("the roles {} and {last}", first.join(", ")), format!("{} and {last} decide", first.join(", "))),
            [] => continue,
        };
        // First what works whoever holds which role: those who do this can
        // then do all that the others can.
        let top = who.iter().max_by_key(|role| rules.may(role).len()).map(|top| format!("Add the role {} where {decide}", role_says(top)));
        let how = match (top, placed(kind)) {
            (Some(top), true) => format!("{top}, or add {roles} there too."),
            (None, true) => format!("Add {roles} there too."),
            (top, false) => format!("{doing} has no block here, so the people who change the rules do it. {}", top.map_or_else(|| "Give it a block of its own.".into(), |top| format!("{top}, or give it a block of its own."))),
        };
        asks.push((kind, format!("{whoever} can do at least as much as the person it is about. {how}")));
    }
    asks
}

fn too_many() -> Missing {
    missing(None, format!("A page holds {} blocks at most.", teams::MAX_PAGE))
}

/// The rules a page says, from the rules there are. The words on it are
/// read by [`words_in`].
fn compile(base: &Rules, blocks: &[Block]) -> Result<Rules, Vec<Missing>> {
    if blocks.len() > teams::MAX_PAGE {
        return Err(vec![too_many()]);
    }
    let mut wrong: Vec<Missing> = Vec::new();
    for (at, block) in blocks.iter().enumerate() {
        if block.step.is_some() || block.part.starts_with("later.") {
            if block.step.is_none() || *block != (Block { part: block.part.clone(), step: block.step.clone(), ..Default::default() }) || !block.part.starts_with("later.") {
                wrong.push(missing(Some(at), "Flowsta Vault does not know this block."));
            } else if blocks[..at].iter().any(|have| have.part == block.part) {
                wrong.push(missing(Some(at), "This is on the page twice. Take one out."));
            } else if blocks[at..].iter().any(|after| after.step.is_none()) {
                wrong.push(missing(Some(at), "What changes later comes after everything else on the page."));
            }
            continue;
        }
        let (decides, app) = (DECIDED.iter().any(|(kind, _)| *kind == block.part), block.part.starts_with("app."));
        if !app && !block.powers.is_empty() {
            wrong.push(missing(Some(at), "Only an app's own block says what people can do in it."));
            continue;
        }
        if block.part == "words" {
            if !block.steps.is_empty() || !block.answers.is_empty() {
                wrong.push(missing(Some(at), "Words decide nothing. Use a decision for that."));
            }
        } else if !decides && !block.steps.is_empty() {
            wrong.push(missing(Some(at), "This block takes no yeses. Use a decision for that."));
        } else if !app && !block.part.starts_with("role.") && !PARTS.contains(&block.part.as_str()) {
            wrong.push(missing(Some(at), "Flowsta Vault does not know this block."));
        } else if blocks[..at].iter().any(|have| have.part == block.part) {
            wrong.push(missing(Some(at), "This is on the page twice. Take one out."));
        } else if let Some(other) = block.answers.keys().find(|rule| !answers_to(&block.part, rule)) {
            wrong.push(missing(Some(at), format!("This block does not answer {other}.")));
        }
    }
    wrong.extend(MUST.iter().filter(|(part, _)| !blocks.iter().any(|block| block.part == *part)).map(|(_, says)| missing(None, *says)));
    let called = match called(base, blocks) {
        Ok(called) => called,
        Err(more) => {
            wrong.extend(more);
            return Err(wrong);
        }
    };
    let place = |part: &str| blocks.iter().position(|block| block.part == part);
    // A day on a rule is the one it has, or a new one this reads. Any
    // other is said: dropped, the rule would hold for good.
    let ends = ends_now(base);
    for (at, block) in blocks.iter().enumerate() {
        for (rule, day) in block.answers.iter().filter(|(rule, day)| rule.starts_with("ends.") && !day.is_null() && ends.get(*rule) != Some(*day)) {
            let reads = day.as_object().is_some_and(|said| said.len() == 1 && said.get("until").and_then(Value::as_str).is_some_and(|day| team_rules::until_end_of(day).is_some()));
            let why = match (rule.as_str(), ends.contains_key(rule)) {
                ("ends.objection", _) if reads => continue,
                ("ends.objection", _) => "Say the last day it holds, a day that is still to come.",
                (_, true) => "This holds until a day already, and that day is not moved from here. Keep it, or take it out.",
                (count, false) if count.starts_with("ends.needed.") => "A day this count holds until is not set from here. Take the day out.",
                _ => "That rule cannot be changed for a time only.",
            };
            wrong.push(missing(Some(at), why));
        }
    }

    let mut rules = base.clone();
    rules.later.clear();
    rules.roles.extend(called.0.iter().filter(|(_, now, _)| !base.has_role(now)).map(|(_, now, _)| (now.clone(), vec![May::Read, May::Contribute])));
    rules.roles.retain(|(role, _)| called.0.iter().any(|(_, now, _)| now == role));
    rules.roles.sort_by(|one, other| one.0.cmp(&other.0));
    let stays = |role: &String| called.0.iter().any(|(_, now, _)| now == role);
    rules.terms.retain(|(role, _)| stays(role));
    rules.holders.retain(|(role, _)| stays(role));
    // What apps let people do is all on the page, in their blocks.
    rules.app_powers.clear();
    rules.says.clear();
    rules.about.clear();

    // What each decision takes. One that is not on the page takes what
    // changing the agreement does.
    let mut steps: Vec<(&str, May, Vec<Taken>)> = Vec::new();
    for (kind, power) in DECIDED {
        if let Some(at) = place(kind) {
            match steps_read(kind, &blocks[at].steps, &called) {
                Ok(read) => steps.push((kind, power, read)),
                Err(why) => wrong.push(missing(Some(at), why)),
            }
        }
    }
    let changing = steps.iter().find(|(kind, _, _)| *kind == "change_agreement").map(|(_, _, steps)| steps.clone());
    if let Some(changing) = &changing {
        for (kind, power) in DECIDED {
            if place(kind).is_none() && !MUST.iter().any(|(must, _)| *must == kind) {
                if changing.len() > 1 && !teams::PATH_KINDS.contains(&kind) {
                    wrong.push(missing(None, "Changing the rules takes more than one yes, and signing for the team takes one. Say who signs for the team."));
                } else {
                    steps.push((kind, power, changing.clone()));
                }
            }
        }
    }
    if !wrong.is_empty() {
        return Err(wrong);
    }
    let same = |kind: &str, power: May, steps: &[Taken]| same_steps(&steps_of(base, kind, power), steps);
    for (kind, power, steps) in steps.iter().filter(|(kind, power, steps)| !same(kind, *power, steps)) {
        for (role, may) in &mut rules.roles {
            if !steps.iter().any(|step| step.of.contains(role)) {
                may.retain(|have| have != power);
            }
        }
        for role in steps.iter().flat_map(|step| &step.of) {
            give(&mut rules, role, *power);
        }
        count_as(&mut rules, kind, steps);
        team_rules::set_end(&mut rules, &format!("needed.{kind}"), None);
    }
    // What is counted among those who change the agreement, unless it has
    // a count of its own.
    if let Some(at) = place("change_agreement") {
        for kind in ["tighten", "name"] {
            let rule = format!("needed.{kind}");
            let stated = blocks[at].answers.get(&rule).cloned().unwrap_or_else(|| answers_now(base)[&rule].clone());
            let Some(stated) = called.answer(&stated) else {
                wrong.push(missing(Some(at), WHICH_ROLE));
                continue;
            };
            let follows = count_value(&rules, "change_agreement");
            let want = if stated.is_null() && kind == "tighten" { follows } else { stated };
            if want == count_value(&rules, kind) {
                continue;
            }
            team_rules::set_end(&mut rules, &rule, None);
            rules.set_needed(kind, None);
            if !want.is_null() {
                if let Err(why) = edited_plain(&mut rules, &RuleEdit { rule, value: want, until: None }) {
                    wrong.push(missing(Some(at), why));
                }
            }
        }
    }
    for (kind, why) in reach_everyone(&without_apps(base), &mut rules, |kind| place(kind).is_some()) {
        // One with no block of its own takes what changing the rules does.
        wrong.push(missing(place(kind).or_else(|| place("change_agreement")), why));
    }

    match apps_read(blocks, &called) {
        Ok(apps) => {
            for (one, of) in apps {
                for role in of {
                    match rules.app_powers.iter_mut().find(|(have, _)| *have == role) {
                        Some((_, powers)) => powers.push(one.power.clone()),
                        None => rules.app_powers.push((role, vec![one.power.clone()])),
                    }
                }
                rules.says.push((one.power.clone(), one.says.trim().to_string()));
            }
            rules.app_powers.sort();
            rules.app_powers.iter_mut().for_each(|(_, powers)| powers.sort());
            rules.says.sort();
            wrong.extend(apps_reached(base, &rules, blocks));
        }
        Err(more) => wrong.extend(more),
    }
    let tools = place("pause_ais").map_or(Value::Null, |at| blocks[at].answers.get("pause.tools").cloned().unwrap_or_else(|| answers_now(base)["pause.tools"].clone()));
    rules.pause.tools = if rules.says.is_empty() {
        None
    } else {
        let named = |list: &Value| list.as_array().and_then(|list| list.iter().map(|role| role.as_str().map(String::from)).collect::<Option<Vec<_>>>()).filter(|list| !list.is_empty());
        match called.answer(&tools) {
            Some(Value::Null) => Some(those_who_change(&rules)),
            Some(Value::String(every)) if every == "every_person" => Some(WhoMayPause::EveryPerson),
            Some(said) if named(&said["roles"]).is_some() => named(&said["roles"]).map(|roles| WhoMayPause::Named { roles, people: Vec::new() }),
            _ => {
                wrong.push(missing(place("pause_ais"), "Say who can pause an app: any person in the team, or the holders of a role that is on the page."));
                None
            }
        }
    };

    // Whoever lets people in lets in those who ask.
    let adding: Vec<String> = steps.iter().filter(|(kind, _, _)| *kind == "add_member").flat_map(|(_, _, steps)| steps.iter().flat_map(|step| step.of.clone())).collect();
    let let_in = match &base.join {
        Some(have) if steps.iter().any(|(kind, power, steps)| *kind == "add_member" && same(kind, *power, steps)) && have.iter().all(|role| rules.may(role).contains(&May::AddMember)) => have.clone(),
        _ => {
            let mut roles = adding;
            roles.sort();
            roles.dedup();
            roles.truncate(8);
            roles
        }
    };
    let join = place("join").map_or_else(|| usual("join"), |at| blocks[at].answers.get("join").cloned().unwrap_or_else(|| answers_now(base)["join"].clone()));
    rules.join = (join != "invite").then_some(let_in);
    let runs_nothing = |rules: &Rules, role: &String| rules.has_role(role) && !rules.may(role).iter().any(|power| teams::COUNTED.contains(power)) && !rules.all_paths().iter().any(|(_, path)| path.roles().contains(role));
    if join != "anyone" || !rules.join_open.as_ref().is_some_and(|role| runs_nothing(&rules, role)) {
        if let Err(why) = edited_plain(&mut rules, &RuleEdit { rule: "join".into(), value: join, until: None }) {
            wrong.push(missing(place("join"), why));
        }
    }

    // What is said of each role.
    for (at, block) in blocks.iter().enumerate() {
        let Some(role) = block.part.strip_prefix("role.").and_then(|key| called.now(key)) else { continue };
        if let Err(why) = about_role(&mut rules, role, block) {
            wrong.push(missing(Some(at), why));
        }
    }

    // Every other rule: as its block says, or as it was where the block
    // does not say; and the usual answer where there is no block.
    let now = answers_now(base);
    for part in PARTS {
        let at = place(part);
        let said = at.map(|at| &blocks[at].answers);
        for rule in rules_of(part).iter().filter(|rule| !["join", "needed.tighten", "needed.name", "pause.tools"].contains(rule)) {
            let value = match said {
                Some(said) => said.get(*rule).unwrap_or(&now[*rule]).clone(),
                // Only the others mark someone away, and then the rest of the team comes after them.
                None => usual(rule),
            };
            let value = if *rule == "nobody_left" && !matches!(rules.if_someone_cannot_act, teams::IfSomeoneCannotAct::TheOthers { .. }) { json!("nobody") } else { value };
            let Some(value) = called.answer(&value) else {
                wrong.push(missing(at, WHICH_ROLE));
                continue;
            };
            let ends_rule = format!("ends.{rule}");
            let until = said.and_then(|said| said.get(&ends_rule)).filter(|until| !until.is_null());
            let changed = if value != now[*rule] && until.is_some() && ends.contains_key(&ends_rule) {
                // It would go back to what holds only for now.
                Err("This holds until a day already. Take the day out, or leave the rule as it is.".into())
            } else if value != now[*rule] {
                edited(&mut rules, &RuleEdit { rule: (*rule).into(), value, until: until.and_then(|until| until["until"].as_str()).map(str::to_string) })
            } else if until == ends.get(&ends_rule) {
                Ok(())
            } else if until.is_none() {
                edited(&mut rules, &RuleEdit { rule: ends_rule, value: json!("keep"), until: None })
            } else {
                Err("Change the rule, and then say until when.".into())
            };
            if let Err(why) = changed {
                wrong.push(missing(at, why));
            }
        }
        // A day a count goes back on is not set here, and not dropped in silence.
        for (rule, _) in said.into_iter().flatten().filter(|(rule, until)| rule.starts_with("ends.needed.") && !until.is_null() && !rules.life_of(&rule["ends.".len()..]).is_some_and(|life| life.ends.is_some())) {
            if !wrong.iter().any(|one| one.at == at) {
                wrong.push(missing(at, if ends.contains_key(rule) { "This count was to hold until a day, and it is another one now. Take the day out." } else { "A day this count holds until is not set from here. Take the day out." }));
            }
        }
        // A day a count goes back on is kept as it is, or taken out.
        for (rule, until) in ends.iter().filter(|(rule, _)| rule.starts_with("ends.needed.") && part_of(rule).as_deref() == Some(part)) {
            if said.and_then(|said| said.get(rule)) != Some(until) && rules.life_of(&rule["ends.".len()..]).is_some_and(|life| life.ends.is_some()) {
                if let Err(why) = edited(&mut rules, &RuleEdit { rule: rule.clone(), value: json!("keep"), until: None }) {
                    wrong.push(missing(at, why));
                }
            }
        }
    }

    // Last, the names: every rule that says one follows.
    for (at, block) in blocks.iter().enumerate() {
        let Some((_, now, name)) = block.part.strip_prefix("role.").and_then(|key| called.0.iter().find(|(have, _, _)| have == key)) else { continue };
        if now != name && !rules.rename_role(now, name) {
            wrong.push(missing(Some(at), WAS_ANOTHER));
        }
    }
    rules.page = blocks.iter().filter(|block| block.step.is_none()).map(|block| match block.part.strip_prefix("role.").and_then(|key| called.0.iter().find(|(have, _, _)| have == key)) {
        Some((_, _, name)) => format!("role.{name}"),
        None => block.part.clone(),
    }).collect();
    if !wrong.is_empty() {
        return Err(wrong);
    }
    // Every step is written on the rules before it, with the roles called
    // as the whole page ends up calling them.
    let last = Called(called.0.iter().map(|(key, _, name)| (key.clone(), name.clone(), name.clone())).collect());
    let steps: Vec<(usize, &Block)> = blocks.iter().enumerate().filter(|(_, block)| block.step.is_some()).collect();
    if steps.len() > teams::MAX_LATER {
        return Err(vec![missing(steps.get(teams::MAX_LATER).map(|(at, _)| *at), format!("An agreement holds {} changes that come later at most.", teams::MAX_LATER))]);
    }
    for (at, block) in steps {
        let (Some(id), Some(step)) = (block.part.strip_prefix("later."), &block.step) else { continue };
        match step_read(&rules, id, step, &last) {
            Ok(stage) => rules.later.push(stage),
            Err(more) => {
                wrong.extend(more.into_iter().map(|one| Missing { at: Some(at), within: one.within, says: one.says }));
                // The ones after it are written on this one.
                break;
            }
        }
    }
    if wrong.is_empty() { Ok(rules) } else { Err(wrong) }
}

/// Calls the roles a step names by the names `called` has for them. False
/// where it names one that is not on the page.
fn call_step(step: &mut Later, called: &Called) -> bool {
    let mut known = true;
    let mut call = |role: &mut String| match called.now(role) {
        Some(now) => *role = now.clone(),
        None => {
            known = false;
            role.clear();
        }
    };
    step.by.iter_mut().for_each(&mut call);
    step.first.iter_mut().for_each(|first| call(&mut first.role));
    for block in &mut step.blocks {
        block.steps.iter_mut().flat_map(|one| &mut one.of).for_each(&mut call);
        block.powers.iter_mut().flat_map(|one| &mut one.of).for_each(&mut call);
    }
    for value in step.blocks.iter_mut().flat_map(|block| block.answers.values_mut()) {
        match called.answer(value) {
            Some(now) => *value = now,
            None => known = false,
        }
    }
    known
}

/// What a step of a page says, as the agreement holds it. `rules` are
/// those of the page with the steps before it.
fn step_read(rules: &Rules, id: &str, step: &Later, called: &Called) -> Result<teams::Later, Vec<Missing>> {
    let here = |says: &str| vec![missing(None, says)];
    let within = |part: &str, says: &str| vec![Missing { at: None, within: Some(part.into()), says: says.into() }];
    if !(1..=40).contains(&id.len()) || !id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_') {
        return Err(here("Flowsta Vault does not know this block."));
    }
    if rules.life.iter().any(|(_, life)| life.ends.is_some()) {
        return Err(here("A rule on this page holds until a day, and an agreement can't have that and a change that comes later. Take one of the two out."));
    }
    let mut step = step.clone();
    if !call_step(&mut step, called) {
        return Err(here(WHICH_ROLE));
    }
    let before = rules.later.last().map_or_else(|| today(rules), |stage| today(&stage.then));

    // What it waits for.
    let earlier = || rules.later.iter().map(|stage| &stage.when);
    let (when, event) = match (&step.day, step.people, &step.event) {
        (Some(day), None, None) => {
            let from = Some(day).filter(|day| day.len() == 10).and_then(|day| team_rules::day_start(day)).ok_or_else(|| here("Say the day it comes."))?;
            if earlier().any(|when| matches!(when, teams::When::From(have) if *have >= from)) {
                return Err(here("This comes after the change above it, so it needs a later day."));
            }
            (teams::When::From(from), None)
        }
        (None, Some(people), None) => {
            if !(2..=teams::MAX_MEMBERS as u32).contains(&people) {
                return Err(here(&format!("Say how many people: 2 to {}.", teams::MAX_MEMBERS)));
            }
            if earlier().any(|when| matches!(when, teams::When::People(have) if *have >= people)) {
                return Err(here("This comes after the change above it, so it needs more people."));
            }
            (teams::When::People(people), None)
        }
        (None, None, Some(event)) => {
            let event = event.trim();
            if event.is_empty() {
                return Err(here("Say what has to happen."));
            }
            if !team_rules::plain_event(event) {
                return Err(here(team_rules::EVENT_SHAPE));
            }
            let mut by = step.by.clone();
            by.sort();
            by.dedup();
            if by.is_empty() {
                return Err(here("Say who confirms that it happened."));
            }
            let needed = needed_of(&step.needed).ok_or_else(|| here("Say how many of them confirm it: a number, a share, or all."))?;
            let by = if rules.roles.iter().all(|(role, _)| by.contains(role)) {
                WhoMayPause::EveryPerson
            } else {
                // Their word brings new rules, so they are people who change the rules.
                let changes = |role: &String| std::iter::once(rules).chain(rules.later.iter().map(|stage| &stage.then)).all(|held| held.may(role).contains(&May::ChangeAgreement));
                if let Some(role) = by.iter().find(|role| !changes(role)) {
                    return Err(here(&format!("The role {} does not change the rules before this comes, so it can't be the one that confirms it. Pick a role that does, or every role.", role_says(role))));
                }
                WhoMayPause::Named { roles: by, people: Vec::new() }
            };
            (teams::When::Confirmed { by, needed }, Some(event.to_string()))
        }
        _ => return Err(here("Say what it waits for: a day, a number of people, or something that happens.")),
    };
    let first = match &step.first {
        None => None,
        Some(first) if !(1..=teams::MAX_MEMBERS as u32).contains(&first.at_least) => return Err(here("Say how many people hold that role first.")),
        Some(first) => Some((first.role.clone(), first.at_least)),
    };

    // The page from then on.
    let mut blocks: Vec<Block> = page_of(&before, &[]).blocks.into_iter().map(|one| one.block).collect();
    for part in &step.gone {
        // Only an app is gone by not being there. A rule that is out of a page has another answer.
        if part.starts_with("app.") {
            blocks.retain(|block| block.part != *part);
        } else {
            return Err(within(part, "A change that comes later can't take this out. Say what it is from then on."));
        }
    }
    for block in &step.blocks {
        if block.part == "words" || block.part == "another_look" || block.part.starts_with("role.") || block.step.is_some() {
            return Err(within(&block.part, "This is for the whole agreement. Change it on the page as it is now."));
        }
        match blocks.iter_mut().find(|have| have.part == block.part) {
            Some(have) => *have = block.clone(),
            None => blocks.push(block.clone()),
        }
    }
    let mut then = compile(&before, &blocks).map_err(|wrong| wrong.into_iter().map(|one| Missing { at: None, within: one.at.and_then(|at| blocks.get(at)).map(|block| block.part.clone()), says: one.says }).collect::<Vec<_>>())?;
    then.page = before.page.clone();
    if then.life != before.life {
        return Err(here("In a change that comes later, no rule holds until a day."));
    }
    let named = team_words::named_in(rules);
    if team_words::named_in(&then).iter().any(|one| !named.contains(one)) {
        return Err(here("Someone is named there who isn't named for that now. Name them on the page as it is now first."));
    }
    if let Some((role, least)) = &first {
        if let Some(most) = [rules.holders(role), then.holders(role)].into_iter().flatten().filter_map(|held| held.at_most).min().filter(|most| most < least) {
            return Err(here(&format!("The role {} has room for {most}, so it can't wait for {least}.", role_says(role))));
        }
    }
    if let Some(why) = team_words::problem(&step.words) {
        return Err(within("words", &why));
    }
    if step.words.is_empty() && team_rules::step_changes(&before, &then).is_empty() {
        return Err(here("Say what changes then."));
    }
    let says = team_rules::step_says(&when, step.asks, event.as_deref()).ok_or_else(|| here("Say the day it comes."))?;
    let words = step.words.iter().map(|one| teams::StageWords { heading: one.heading.clone().filter(|heading| !heading.trim().is_empty()), text: one.text.clone() }).collect();
    Ok(teams::Later { id: id.into(), when, first, asks: step.asks, words, says, then })
}

/// The steps that are new or wait for another day than before, and whose
/// day is not after `today`, the start of a day: none of them could be
/// signed as still to come.
fn past_steps(rules: &Rules, before: Option<&Rules>, blocks: &[Block], today: u64) -> Vec<Missing> {
    let had = |stage: &teams::Later| before.is_some_and(|before| before.later.iter().any(|one| one.id == stage.id && one.when == stage.when));
    rules.later.iter().filter(|stage| matches!(stage.when, teams::When::From(at) if at <= today) && !had(stage)).map(|stage| missing(blocks.iter().position(|block| block.part == format!("later.{}", stage.id)), "Say a day that is still to come.")).collect()
}

/// What keeps an agreement from being read, at the step it is about where
/// it is about one.
fn unread(why: String, rules: &Rules, blocks: &[Block]) -> Vec<Missing> {
    let step = why.split("later[").nth(1).and_then(|rest| rest.split(']').next()).and_then(|n| n.parse::<usize>().ok()).and_then(|n| rules.later.get(n));
    let at = step.and_then(|stage| blocks.iter().position(|block| block.part == format!("later.{}", stage.id)));
    vec![missing(at, team_rules::in_plain_words(why))]
}

/// What the apps on a page let people do, and the roles that may, called
/// as the rules call them. A line with no role is nobody's, and is left out.
#[allow(clippy::type_complexity)]
fn apps_read<'a>(blocks: &'a [Block], called: &Called) -> Result<Vec<(&'a InApp, Vec<String>)>, Vec<Missing>> {
    let (mut all, mut wrong): (Vec<(&InApp, Vec<String>)>, Vec<Missing>) = (Vec::new(), Vec::new());
    for (at, block) in blocks.iter().enumerate() {
        let Some(app) = block.part.strip_prefix("app.") else { continue };
        let before = all.len();
        for one in &block.powers {
            let says = one.says.trim();
            if app_of(&one.power) != app || !teams::is_app_power(&one.power) || says.chars().count() > teams::MAX_SAYS || !plain_line(says) {
                wrong.push(missing(Some(at), "This app says something here that an agreement can't hold. Whoever makes the app has to change it."));
                continue;
            }
            if block.powers.iter().filter(|other| other.power == one.power || other.says.trim().to_lowercase() == says.to_lowercase()).count() > 1 {
                wrong.push(missing(Some(at), format!("\"{says}\" is here twice. Take one out.")));
                continue;
            }
            match one.of.iter().map(|role| called.now(role).cloned()).collect::<Option<Vec<String>>>() {
                None => wrong.push(missing(Some(at), WHICH_ROLE)),
                Some(of) if of.is_empty() => {}
                Some(mut of) => {
                    of.sort();
                    of.dedup();
                    all.push((one, of));
                }
            }
        }
        if all.len() == before && !wrong.iter().any(|one| one.at == Some(at)) {
            let secrets = app == crate::team_secrets::APP;
            wrong.push(missing(Some(at), if secrets { "Say who can use or set a secret, or take the secrets off the page." } else { "Say who can do something in this app, or take it off the page." }));
        }
    }
    if all.len() > MAX_APP_POWERS || all.iter().map(|(one, _)| one.says.len() + one.power.len()).sum::<usize>() > MAX_APP_WORDS {
        wrong.push(missing(None, "The apps on this page let people do more than one agreement can hold. Take one out."));
    }
    if wrong.is_empty() { Ok(all) } else { Err(wrong) }
}

/// The rules with nothing any app lets anyone do.
fn without_apps(rules: &Rules) -> Rules {
    let mut without = rules.clone();
    without.app_powers.clear();
    without
}

/// What apps let people do is held by those who remove people and say who
/// holds a role too ([`reach_everyone`]). What that still asks for, at the
/// block of each app: for each role out of reach, of the one that reaches
/// it but for the apps.
fn apps_reached(base: &Rules, rules: &Rules, blocks: &[Block]) -> Vec<Missing> {
    let without = without_apps(rules);
    let mut asks: Vec<Missing> = Vec::new();
    for (kind, power, does) in [("remove_member", May::RemoveMember, "removes people"), ("give_role", May::GiveRole, "says who holds a role")] {
        let (before, other) = (beyond(base, kind, power), beyond(&without, kind, power));
        let out: Vec<String> = beyond(rules, kind, power).into_iter().filter(|role| !before.contains(role) && !other.contains(role)).collect();
        let steps = rules.path(kind).is_some();
        let who = rules.path(kind).map_or_else(|| holders(rules, power), Path::counted_roles);
        let most = |role: &&String| (rules.may(role).len(), rules.app_may(role).len());
        let mut needs: Vec<(&String, Vec<&String>)> = Vec::new();
        for role in &out {
            let Some(top) = who.iter().filter(|one| without.within(role, one)).max_by_key(most).or_else(|| who.iter().max_by_key(most)) else { continue };
            // Counted by steps, the roles of all the steps reach them together.
            let has = if steps { rules.app_may_of(&who) } else { rules.app_may(top).to_vec() };
            let lacks = rules.app_may(role).iter().filter(|power| !has.contains(power));
            match needs.iter_mut().find(|(have, _)| *have == top) {
                Some((_, powers)) => powers.extend(lacks),
                None => needs.push((top, lacks.collect())),
            }
        }
        for (top, lacks) in needs {
            for (at, block) in blocks.iter().enumerate().filter(|(_, block)| block.powers.iter().any(|one| lacks.contains(&&one.power))) {
                let lines: Vec<String> = block.powers.iter().filter(|one| lacks.contains(&&one.power)).map(|one| format!("\"{}\"", one.says.trim())).collect();
                let says = format!("The role {} {does}, so it needs {} too.", role_says(top), team_rules::join_steps(&lines));
                if !asks.iter().any(|one| one.at == Some(at)) {
                    asks.push(missing(Some(at), says));
                }
            }
        }
    }
    asks
}

/// What a role's block says beside its name.
fn about_role(rules: &mut Rules, role: &str, block: &Block) -> Result<(), String> {
    if let Some(says) = block.about.as_deref().map(str::trim).filter(|says| !says.is_empty()) {
        if says.chars().count() > teams::MAX_ABOUT || !plain_title(says) {
            return Err(format!("What a role is there for is one line of {} characters at most, with no quotation marks.", teams::MAX_ABOUT));
        }
        rules.about.push((role.to_string(), says.to_string()));
        rules.about.sort();
    }
    let number = |many: Option<u32>| many.map_or(Value::Null, |many| json!(many));
    let held = Map::from_iter([("at_least".to_string(), number(block.at_least)), ("at_most".to_string(), number(block.at_most))]);
    team_rules::set_holders(rules, role, &held)?;
    let length = match &block.term {
        None => None,
        Some(Held::Days(days)) if (1..=teams::MAX_TERM_DAYS).contains(days) => Some(TermLength::Days(*days)),
        Some(Held::Days(_)) => return Err(format!("A role is held for 1 to {} days at a time.", teams::MAX_TERM_DAYS)),
        Some(Held::Until(day)) => Some(TermLength::Until(team_rules::until_end_of(day).ok_or("Say the last day the role is held, or that it has no end date.")?)),
    };
    rules.terms.retain(|(have, _)| have != role);
    if let Some(length) = length {
        rules.terms.push((role.to_string(), Term { length, lapses: false }));
        rules.terms.sort_by(|one, other| one.0.cmp(&other.0));
    }
    Ok(())
}

/// The words on a page, in order.
fn words_in(blocks: &[Block]) -> Result<Vec<WordsOut>, Vec<Missing>> {
    let (mut words, mut wrong) = (Vec::new(), Vec::new());
    for (at, block) in blocks.iter().enumerate().filter(|(_, block)| block.part == "words") {
        let one = WordsOut { heading: block.heading.clone().filter(|heading| !heading.trim().is_empty()), text: block.text.clone().unwrap_or_default(), step: None, comes: None };
        if one.text.trim().is_empty() {
            wrong.push(missing(Some(at), "Nothing is written here yet."));
        } else if let Some(why) = team_words::problem(std::slice::from_ref(&one)) {
            wrong.push(missing(Some(at), why));
        }
        words.push(one);
    }
    if wrong.is_empty() {
        wrong.extend(team_words::problem(&words).map(|why| missing(None, why)));
    }
    if wrong.is_empty() { Ok(words) } else { Err(wrong) }
}

/// The rules and the words a page says, or all that is still missing.
fn read(base: &Rules, blocks: &[Block]) -> Result<(Rules, Vec<WordsOut>), Vec<Missing>> {
    match (compile(base, blocks), words_in(blocks)) {
        (Ok(rules), Ok(words)) => Ok((rules, words)),
        (rules, words) => Err(rules.err().into_iter().chain(words.err()).flatten().collect()),
    }
}

// ---- Starting a team from a page ----

/// The rules a new team's page is read against: every role there may do
/// everything, each thing takes one of them, and all else is as usual.
fn blank(roles: &[String], me: &str) -> Result<Rules, String> {
    let all: Vec<&str> = [May::Read, May::Contribute].iter().chain(&teams::COUNTED).map(|power| power.as_str()).collect();
    let each: Map<String, Value> = roles.iter().map(|role| (role.clone(), json!(all))).collect();
    let needed: Map<String, Value> = DECIDED.iter().map(|(kind, _)| *kind).chain(["tighten"]).map(|kind| (kind.to_string(), json!(1))).collect();
    let document = json!({
        "format": "flowsta.agreement.v1", "title": "A team", "made_by": me, "made_at": "2027-01-01T00:00:00Z", "open_until": "2027-01-31T00:00:00Z",
        "blocks": [
            { "block": "parties", "roles": { (roles.first().ok_or("Add a role first.")?): [me] } },
            { "block": "roles", "text": "The roles.", "custom": { "roles": each } },
            { "block": "who_may", "text": "Who may.", "custom": { "needed": needed, "if_someone_cannot_act": { "the_others": "remove_count", "after_days": 30 }, "if_nobody_is_left": { "the_rest": "three_quarters", "after_days": 30 }, "pause": { "ais": "every_person" } } },
            { "block": "keeping", "text": "What is kept.", "custom": { "added": "team_keeps_and_copy", "received": "keep", "when_ended": "keep", "keep_days": "no_limit" } },
        ]
    });
    reads(&document)
}

fn reads(document: &Value) -> Result<Rules, String> {
    teams::rules(document).map(|(rules, _)| rules).map_err(|problems| problems.iter().map(|problem| problem.to_string()).collect::<Vec<_>>().join(" "))
}

/// The rules of a new team with this name and this page.
fn new_rules(title: &str, is_a: Option<&str>, me: &str, blocks: &[Block]) -> Result<Rules, Vec<Missing>> {
    if blocks.len() > teams::MAX_PAGE {
        return Err(vec![too_many()]);
    }
    // Roles by the names they start with: there is no version before this one.
    let mut named = blocks.to_vec();
    let mut nothing = blank(&["member".to_string()], me).map_err(|why| vec![missing(None, why)])?;
    nothing.roles.clear();
    let called = called(&nothing, blocks)?;
    let roles: Vec<String> = called.0.iter().map(|(_, _, name)| name.clone()).collect();
    let mut gone: Vec<Missing> = Vec::new();
    for (at, block) in named.iter_mut().enumerate() {
        block.name = None;
        if let Some(name) = block.part.strip_prefix("role.").and_then(|key| called.now(key)) {
            block.part = format!("role.{name}");
        }
        for step in &mut block.steps {
            // One that is not on the page is nobody, whatever another is called now.
            step.of = step.of.iter().map(|role| called.now(role).cloned().unwrap_or_default()).collect();
        }
        for one in &mut block.powers {
            one.of = one.of.iter().map(|role| called.now(role).cloned().unwrap_or_default()).collect();
        }
        for value in block.answers.values_mut() {
            match called.answer(value) {
                Some(named) => *value = named,
                None => gone.push(missing(Some(at), WHICH_ROLE)),
            }
        }
        if block.step.as_mut().is_some_and(|step| !call_step(step, &called)) {
            gone.push(missing(Some(at), WHICH_ROLE));
        }
    }
    if !gone.is_empty() {
        return Err(gone);
    }
    let base = blank(&roles, me).map_err(|why| vec![missing(None, why)])?;
    let mut rules = compile(&base, &named)?;
    call_team(&mut rules, title, is_a).map_err(|why| vec![missing(None, why)])?;
    Ok(rules)
}

/// The team's name, and what it calls itself.
fn call_team(rules: &mut Rules, title: &str, is_a: Option<&str>) -> Result<(), String> {
    let is_a = is_a.map(str::trim).filter(|is| !is.is_empty());
    if is_a.is_some_and(|is| is.chars().count() > teams::MAX_IS || !is.chars().all(|c| c.is_alphanumeric() || c == ' ' || c == '-')) {
        return Err(format!("What the team calls itself is a few words, {} letters at most: a club.", teams::MAX_IS));
    }
    edited_plain(rules, &RuleEdit { rule: "title".into(), value: json!(title), until: None })?;
    edited_plain(rules, &RuleEdit { rule: "is".into(), value: json!(is_a), until: None })?;
    // It is called the same from every step on.
    for stage in &mut rules.later {
        (stage.then.title, stage.then.is_a) = (rules.title.clone(), rules.is_a.clone());
    }
    Ok(())
}

/// The roles whoever starts a team takes: those who change its agreement,
/// let people in and say who holds a role, and any other it takes until
/// together they can do all that every role can. People give a role only
/// where they can do at least as much, so each can be given from there.
fn founders(rules: &Rules) -> Vec<String> {
    let mut roles: Vec<String> = DECIDED.iter().filter(|(kind, _)| ["add_member", "give_role", "change_agreement"].contains(kind)).flat_map(|(kind, power)| {
        let steps = steps_of(rules, kind, *power);
        // Where any of several roles will do, the one that can do most is enough.
        steps.into_iter().filter_map(|step| step.of.into_iter().rev().max_by_key(|role| rules.may(role).len())).collect::<Vec<_>>()
    }).collect();
    while let Some(role) = rules.roles.iter().map(|(role, _)| role).filter(|role| !rules.covered(&[role.as_str()], &roles)).max_by_key(|role| rules.may(role).len()) {
        roles.push(role.clone());
    }
    roles.sort();
    roles.dedup();
    roles
}

const ALONE: &str = "You start this team alone, so nobody else can say yes to this yet. Ask for one person in each role, and change it once others are in the team.";

/// The founding agreement of a team with this page, by its maker alone.
/// It carries no maker and no dates: whoever sends it adds them.
pub(crate) fn founding(title: &str, is_a: Option<&str>, me: &str, blocks: &[Block], now: u64) -> Result<Value, Vec<Missing>> {
    let alone = |why: String| vec![missing(None, why)];
    let (rules, words) = match (new_rules(title, is_a, me, blocks), words_in(blocks)) {
        (Ok(rules), Ok(words)) => (rules, words),
        (rules, words) => return Err(rules.err().into_iter().chain(words.err()).flatten().collect()),
    };
    let today = now / teams::DAY_MS * teams::DAY_MS;
    if rules.terms.iter().any(|(_, term)| matches!(term.length, TermLength::Until(until) if until <= today)) || rules.team_ends.on.is_some_and(|on| on <= today) || rules.life.iter().any(|(_, life)| life.ends.is_some_and(|end| end.at <= today)) {
        return Err(alone("A day on this page is past. Say one that is still to come.".into()));
    }
    let past = past_steps(&rules, None, blocks, today);
    if !past.is_empty() {
        return Err(past);
    }
    // Nobody else is in it yet.
    if team_words::named_in(&rules).iter().any(|one| one.who != me) {
        return Err(alone("Whoever is named here is a person in the team. Start the team first, and name them once they are in it.".into()));
    }
    // The team exists once they have signed, so all of it has to work for one person.
    let at = |part: &str| blocks.iter().position(|block| block.part == part);
    for kind in ["add_member", "change_agreement"] {
        if rules.path(kind).is_some_and(|path| path.steps.iter().any(|step| matches!(step.needed, Needed::Count(count) if count > 1))) {
            return Err(vec![missing(at(kind), ALONE)]);
        }
    }
    if rules.team_ends.below.is_some() {
        return Err(vec![missing(at("end_team"), "You start this team alone, so it would have too few people already. Start it first, and say this once others are in it.")]);
    }
    let held: Map<String, Value> = founders(&rules).into_iter().map(|role| (role, json!([me]))).collect();
    let mut list = vec![json!({ "block": "parties", "roles": held })];
    list.extend(rules.blocks(&team_rules::block_text));
    list.extend(words.iter().map(team_words::clause));
    let mut document = json!({ "format": "flowsta.agreement.v1", "title": rules.title, "made_by": me, "made_at": "2027-01-01T00:00:00Z", "open_until": "2027-01-31T00:00:00Z", "blocks": list });
    if !words.is_empty() || !team_words::words_to_come(&rules).is_empty() {
        document["if_words_and_rules_disagree"] = json!("rules");
    }
    reads(&document).map_err(|why| unread(why, &rules, blocks))?;
    if team_rules::says_what_it_states(&document).is_none() {
        return Err(alone(team_words::NOT_SHOWN.into()));
    }
    opens_again(&document).map_err(alone)?;
    if let Some(map) = document.as_object_mut() {
        for member in ["made_by", "made_at", "open_until"] {
            map.remove(member);
        }
    }
    Ok(document)
}

// ---- Changing one ----

/// The next version of a team's agreement with this page, and what
/// changes. `stands`: the agreement as it stands in its team, with the
/// days that have come since it was signed and the steps that have.
#[allow(clippy::too_many_arguments)]
pub(crate) fn next(current: &Value, stands: &team_words::Stands, me: &str, title: &str, is_a: Option<&str>, blocks: &[Block], made_at: &str) -> Result<(Value, Vec<RuleChange>), Vec<Missing>> {
    let alone = |why: String| vec![missing(None, why)];
    let before = stands.rules.for_the_next_version();
    let (mut rules, words) = read(&before, blocks)?;
    let past = past_steps(&rules, Some(&before), blocks, team_rules::day_start(made_at).unwrap_or(u64::MAX));
    if !past.is_empty() {
        return Err(past);
    }
    call_team(&mut rules, title, is_a).map_err(alone)?;
    let founders = team_rules::founders_roles(current);
    let kept = |role: &String| rules.has_role(role) || rules.was.iter().any(|(_, was)| was == role);
    if !founders.iter().all(kept) {
        return Err(alone(team_rules::FOUNDERS_ROLE.into()));
    }
    let (document, changes) = team_rules::written_next(current, &before.hash, me, &before, &stands.came, &rules, Some(&words), made_at).map_err(|why| unread(why, &rules, blocks))?;
    opens_again(&document).map_err(alone)?;
    Ok((document, changes))
}

/// Nothing is signed that this page could not be opened for again: nobody
/// could change that agreement from here.
fn opens_again(document: &Value) -> Result<(), String> {
    match teams::rules(document) {
        Ok((rules, _)) if holds(&rules) => Ok(()),
        _ => Err("This page could not be changed again once it is signed, so Flowsta Vault does not sign it. Go back to the block you changed last and pick another answer.".into()),
    }
}

pub(crate) const NOTHING_CHANGED: &str = "Nothing is changed yet.";

/// The mark of a version of an agreement: the same while all it says is,
/// whenever it is written.
pub(crate) fn mark_of(document: &Value) -> String {
    use sha2::{Digest, Sha256};
    let mut said = document.clone();
    if let Some(map) = said.as_object_mut() {
        for when in ["made_at", "open_until"] {
            map.remove(when);
        }
    }
    hex::encode(Sha256::digest(said.to_string().as_bytes()))
}

/// The roles a page no longer has, by the name the rules have for them.
pub(crate) fn taken_out(before: &Rules, now: &Rules) -> Vec<String> {
    before.roles.iter().map(|(role, _)| role.clone()).filter(|role| !now.has_role(role) && !now.was.iter().any(|(_, was)| was == role)).collect()
}

/// The parts of a page that these changes are in, each once.
pub(crate) fn parts_of(changes: &[RuleChange]) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    for part in changes.iter().filter_map(|change| part_of(&change.id)) {
        if !parts.contains(&part) {
            parts.push(part);
        }
    }
    parts
}

/// One sentence that differs in a new version, and the part of the page it
/// is in. None: of the team as a whole.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct PartChange {
    pub part: Option<String>,
    pub before: Option<String>,
    pub now: Option<String>,
    /// For something in a step that comes later: what that step says of
    /// when it comes, whether that differs or not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comes: Option<String>,
}

/// What differs, part by part. `now` and `before` are all that the whole
/// agreement says anew and no longer says: whatever of it is in no part is
/// said by itself, so that a page shows no less than that.
pub(crate) fn by_part(changes: &[RuleChange], now: &[String], before: &[String]) -> Vec<PartChange> {
    let mut all: Vec<PartChange> = changes.iter().map(|change| PartChange { part: part_of(&change.id), before: change.before.clone(), now: change.now.clone(), comes: change.comes.clone() }).collect();
    let left = |said: &[String], of: fn(&RuleChange) -> Option<&String>| -> Vec<String> { said.iter().filter(|says| !changes.iter().filter_map(of).any(|have| have.starts_with(says.as_str()))).cloned().collect() };
    let (new, gone) = (left(now, |change| change.now.as_ref()), left(before, |change| change.before.as_ref()));
    all.extend(new.into_iter().map(|says| PartChange { part: None, before: None, now: Some(says), comes: None }));
    all.extend(gone.into_iter().map(|says| PartChange { part: None, before: Some(says), now: None, comes: None }));
    all
}

/// The people a page names for something, by the rule that names them.
pub(crate) fn named_on(blocks: &[Block]) -> Vec<RuleEdit> {
    ["cannot_act", "tie_breaker"].iter().filter_map(|rule| Some(RuleEdit { rule: (*rule).into(), value: blocks.iter().find_map(|block| block.answers.get(*rule))?.clone(), until: None })).collect()
}

// ---- What a page shows while it is edited ----

/// What a page says as it is now: the rules of each block in the order it
/// was sent in, all that goes without one, and what is still missing.
#[derive(Serialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct Looked {
    /// The sentences of each block. Empty while something keeps the page
    /// from being read.
    pub says: Vec<Vec<Sentence>>,
    /// The few words of each ([`BlockOut::short`]).
    pub short: Vec<Option<String>>,
    /// The page from then on, for each that is a step.
    pub then: Vec<Option<Page>>,
    pub rest: Vec<BlockOut>,
    pub missing: Vec<Missing>,
    /// The blocks of the roles whoever starts the team is in.
    pub mine: Vec<usize>,
}

/// `again`: reads the same page with other blocks.
fn looked(rules: Result<Rules, Vec<Missing>>, blocks: &[Block], again: &dyn Fn(&[Block]) -> Result<Rules, Vec<Missing>>) -> Looked {
    let words = words_in(blocks).err().unwrap_or_default();
    match rules {
        // What holds now is said while a step is still being written.
        Err(wrong) if wrong.iter().all(|one| one.at.and_then(|at| blocks.get(at)).is_some_and(|block| block.step.is_some())) => {
            let now: Vec<Block> = blocks.iter().filter(|block| block.step.is_none()).cloned().collect();
            let mut looked = looked(again(&now), &now, &|_| Err(Vec::new()));
            looked.missing.extend(wrong);
            if !looked.says.is_empty() {
                looked.says.resize(blocks.len(), Vec::new());
                looked.short.resize(blocks.len(), None);
                looked.then.resize(blocks.len(), None);
            }
            looked
        }
        Err(mut missing) => {
            missing.extend(words);
            Looked { missing, ..Default::default() }
        }
        Ok(rules) => {
            // The words themselves are not needed to say what the rules do.
            let held: Vec<WordsOut> = blocks.iter().filter(|block| block.part == "words").map(|_| WordsOut::default()).collect();
            let page = page_of(&rules, &held);
            let mut says: Vec<Vec<Sentence>> = page.blocks.iter().map(|block| block.says.clone()).collect();
            let mut wrong = words;
            // A rule with no block here is not left unsaid.
            wrong.extend(page.blocks.iter().skip(blocks.len()).flat_map(|block| &block.says).map(|left| missing(None, format!("This page does not hold what the rules say: {}", left.says))));
            says.truncate(blocks.len());
            let short = page.blocks.iter().take(blocks.len()).map(|block| block.short.clone()).collect();
            let then = page.blocks.iter().take(blocks.len()).map(|block| block.then.clone()).collect();
            Looked { says, short, then, rest: page.rest, missing: wrong, mine: Vec::new() }
        }
    }
}

/// A new team's page, read.
pub(crate) fn look_new(title: &str, is_a: Option<&str>, me: &str, blocks: &[Block], now: u64) -> Looked {
    // The name is typed last by some: the page reads without one.
    let title = if title.trim().is_empty() { "A team" } else { title };
    let rules = new_rules(title, is_a, me, blocks);
    // A page names its blocks in the order they were sent in.
    let mine = rules.as_ref().map(|rules| {
        let held = founders(rules);
        rules.page.iter().enumerate().filter(|(_, name)| name.strip_prefix("role.").is_some_and(|role| held.iter().any(|have| have == role))).map(|(at, _)| at).collect()
    }).unwrap_or_default();
    let mut looked = Looked { mine, ..looked(rules, blocks, &|blocks| new_rules(title, is_a, me, blocks)) };
    // What starting it would refuse is said while it can be changed.
    if looked.missing.is_empty() {
        looked.missing = founding(title, is_a, me, blocks, now).err().unwrap_or_default();
    }
    looked
}

/// A team's page with changes in it, read.
pub(crate) fn look_change(before: &Rules, blocks: &[Block]) -> Looked {
    looked(compile(before, blocks), blocks, &|blocks| compile(before, blocks))
}

// ---- What a team can start from ----

/// A page to start from: its blocks with their values, and words that are
/// ready to be added.
#[derive(Deserialize, Clone, Debug)]
pub(crate) struct Template {
    pub id: String,
    pub name: String,
    pub line: String,
    #[serde(default)]
    pub is: Option<String>,
    pub blocks: Vec<Block>,
    #[serde(default)]
    pub ready: Vec<WordsOut>,
}

#[derive(Serialize, Clone, Debug)]
pub(crate) struct TemplateOut {
    pub id: String,
    pub name: String,
    pub line: String,
    pub is_a: Option<String>,
    pub blocks: Vec<BlockOut>,
    pub rest: Vec<BlockOut>,
    pub ready: Vec<WordsOut>,
    /// The blocks of the roles whoever starts the team is in.
    pub mine: Vec<usize>,
}

const TEMPLATES: [&str; 6] = [include_str!("team_pages/simple.json"), include_str!("team_pages/club.json"), include_str!("team_pages/cooperative.json"), include_str!("team_pages/nonprofit.json"), include_str!("team_pages/company.json"), include_str!("team_pages/empty.json")];

pub(crate) fn templates() -> Vec<Template> {
    TEMPLATES.iter().filter_map(|text| serde_json::from_str(text).ok()).collect()
}

pub(crate) fn templates_out(me: &str, now: u64) -> Vec<TemplateOut> {
    templates()
        .into_iter()
        .map(|template| {
            let looked = look_new("", template.is.as_deref(), me, &template.blocks, now);
            let (mut says, mut short) = (looked.says.into_iter(), looked.short.into_iter());
            TemplateOut { blocks: template.blocks.into_iter().map(|block| BlockOut { block, says: says.next().unwrap_or_default(), short: short.next().flatten(), then: None }).collect(), rest: looked.rest, mine: looked.mine, id: template.id, name: template.name, line: template.line, is_a: template.is, ready: template.ready }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn did(n: u8) -> String {
        flowsta_agreements::did_of(&flowsta_certificates::public_key(&[n; 32]))
    }

    const NOW: u64 = 1_798_761_600_000;

    /// A template's blocks with its places filled in.
    fn blocks_of(id: &str) -> (Template, Vec<Block>) {
        let template = templates().into_iter().find(|one| one.id == id).unwrap();
        let blocks = template.blocks.iter().cloned().map(|mut block| {
            block.text = block.text.map(|text| text.replace('[', "").replace(']', ""));
            block
        }).collect();
        (template, blocks)
    }

    /// The agreement of a team started from these blocks, as it is signed.
    fn started(blocks: &[Block], is_a: Option<&str>) -> (Value, Rules) {
        let mut document = founding("Acme", is_a, &did(1), blocks, NOW).unwrap_or_else(|missing| panic!("{missing:?}"));
        document["made_by"] = json!(did(1));
        document["made_at"] = json!("2027-01-01T00:00:00Z");
        let rules = reads(&document).unwrap();
        (document, rules)
    }

    fn page(document: &Value, rules: &Rules) -> Page {
        page_of(rules, &team_words::words_of(document).unwrap())
    }

    fn changed(document: &Value, rules: &Rules, blocks: &[Block]) -> Result<(Value, Vec<RuleChange>), Vec<Missing>> {
        next(document, &team_words::Stands { rules: rules.clone(), came: Vec::new() }, &did(1), &rules.title, rules.is_a.as_deref(), blocks, "2027-02-01T00:00:00Z")
    }

    fn sent(page: &Page) -> Vec<Block> {
        page.blocks.iter().map(|one| one.block.clone()).collect()
    }

    fn parts(blocks: &[BlockOut]) -> Vec<String> {
        blocks.iter().map(|one| one.block.part.clone()).collect()
    }

    fn block<'a>(blocks: &'a mut [Block], part: &str) -> &'a mut Block {
        blocks.iter_mut().find(|block| block.part == part).unwrap()
    }

    fn decision(part: &str, steps: &[(Value, &[&str])]) -> Block {
        Block { part: part.into(), steps: steps.iter().map(|(needed, of)| Taken { needed: needed.clone(), of: of.iter().map(|role| role.to_string()).collect() }).collect(), ..Default::default() }
    }

    fn a_role(key: &str, name: &str) -> Block {
        Block { part: format!("role.{key}"), name: Some(name.into()), ..Default::default() }
    }

    #[test]
    fn every_template_starts_a_team_that_reads_back_as_its_page() {
        assert_eq!(templates().len(), TEMPLATES.len());
        for id in ["simple", "club", "cooperative", "nonprofit", "company", "empty"] {
            let (template, blocks) = blocks_of(id);
            let (document, rules) = started(&blocks, template.is.as_deref());
            assert!(team_words::said(&document, None).is_some() && holds(&rules), "{id}");
            let read = page(&document, &rules);
            assert_eq!(parts(&read.blocks), template.blocks.iter().map(|block| block.part.clone()).collect::<Vec<_>>(), "{id}");
            for (sent, have) in blocks.iter().zip(&read.blocks) {
                assert_eq!((&sent.about, sent.at_least, sent.at_most, &sent.term, &sent.text), (&have.block.about, have.block.at_least, have.block.at_most, &have.block.term, &have.block.text), "{id} {}", sent.part);
                assert!(same_steps(&sent.steps, &have.block.steps), "{id} {}: {:?}", sent.part, have.block.steps);
                assert!(sent.answers.iter().all(|(rule, value)| have.block.answers.get(rule) == Some(value)), "{id} {}: {:?}", sent.part, have.block.answers);
                assert!(sent.part == "words" || !have.says.is_empty(), "{id} {}", sent.part);
            }
            // Every rule is on the page or under it.
            let said = read.blocks.iter().chain(&read.rest).map(|one| one.says.len()).sum::<usize>();
            let all = team_rules::shown(&rules).iter().filter(|sentence| part_of(&sentence.id).is_some()).count();
            assert_eq!(said, all, "{id}");
            // Sent back as it came, it changes nothing.
            assert_eq!(changed(&document, &rules, &sent(&read)).unwrap_err()[0].says, "Nothing is changed yet.", "{id}");
        }
        // As a page lists them, places and all: each block has what its rules say.
        for one in templates_out(&did(1), NOW) {
            assert!(one.blocks.iter().all(|block| block.block.part == "words" || !block.says.is_empty()), "{}", one.id);
            assert!(!one.rest.is_empty());
            // Whoever starts it is in a role, and it is one that decides.
            assert!(!one.mine.is_empty() && one.mine.iter().all(|at| one.blocks[*at].block.part.starts_with("role.")), "{}", one.id);
        }
    }

    #[test]
    fn what_no_block_says_is_as_usual_and_follows_how_the_rules_are_changed() {
        let (_, blocks) = blocks_of("club");
        let (document, rules) = started(&blocks, None);
        let read = page(&document, &rules);
        assert_eq!(parts(&read.rest), ["who_can_be", "remove_member", "end_team", "sign", "cannot_act", "tie_breaker", "pause_ais", "remind_days"]);
        let half = Some(Needed::Share(flowsta_agreements::Share::MoreThanHalf));
        assert_eq!((rules.needed(May::RemoveMember), rules.needed(May::EndTeam), rules.needed(May::Sign)), (half, half, half));
        // Two thirds to change the rules: what has no block of its own follows, and what has one does not.
        let mut blocks = sent(&read);
        block(&mut blocks, "change_agreement").steps[0].needed = json!("two_thirds");
        let (next, changes) = changed(&document, &rules, &blocks).unwrap();
        let now = reads(&next).unwrap();
        let most = Some(Needed::Share(flowsta_agreements::Share::TwoThirds));
        assert_eq!((now.needed(May::RemoveMember), now.needed(May::ChangeAgreement), now.needed_to_tighten(), now.needed(May::GiveRole)), (most, most, most, half));
        assert_eq!(parts_of(&changes), ["remove_member", "change_agreement", "end_team", "sign"]);
        // Each difference is at its part, and one that is in none is said by itself.
        let now_says: Vec<String> = changes.iter().filter_map(|change| change.now.clone()).chain(["Something else.".to_string()]).collect();
        let shown = by_part(&changes, &now_says, &[]);
        assert_eq!(shown.len(), changes.len() + 1);
        assert_eq!(shown.last().unwrap(), &PartChange { part: None, before: None, now: Some("Something else.".into()), comes: None });
        // A block taken out goes back to the usual answer.
        blocks.retain(|block| !["objection", "another_look", "join"].contains(&block.part.as_str()));
        let now = reads(&changed(&document, &rules, &blocks).unwrap().0).unwrap();
        assert!(now.objection == teams::Objection::Said && now.another_look().is_none() && now.join.is_none());
        // An answer that is not the usual one is a block, whatever the order says.
        let mut hidden = rules;
        hidden.page = vec!["role.committee".into(), "add_member".into()];
        let read = page_of(&hidden, &[]);
        assert!(["objection", "another_look", "join", "change_agreement", "role.member"].iter().all(|part| parts(&read.blocks).contains(&part.to_string())));
    }

    #[test]
    fn a_decision_is_said_in_a_few_words_too() {
        let (_, blocks) = blocks_of("company");
        let short = |blocks: &[Block], part: &str| {
            let looked = look_new("Acme", None, &did(1), blocks, NOW);
            assert_eq!(looked.missing, [], "{part}");
            let at = blocks.iter().position(|block| block.part == part).unwrap();
            assert!(!looked.says[at].is_empty());
            looked.short[at].clone().unwrap()
        };
        assert_eq!(short(&blocks, "add_member"), "Takes any one person with the role manager.");
        assert_eq!(short(&blocks, "change_agreement"), "Takes everyone with the role manager.");
        let with = |part: &str, steps: &[(Value, &[&str])]| {
            let mut all = blocks.clone();
            block(&mut all, part).steps = decision(part, steps).steps;
            short(&all, part)
        };
        assert_eq!(with("change_agreement", &[(json!("more_than_half"), &["manager", "staff"])]), "Takes more than half of those in the team.");
        assert_eq!(with("add_member", &[(json!(1), &["manager"]), (json!("two_thirds"), &["staff"])]), "Takes any one person with the role manager and two thirds of those with the role staff.");
        // What is no decision has none, and what goes without a block has it too.
        let looked = look_new("Acme", None, &did(1), &blocks, NOW);
        assert!(blocks.iter().zip(&looked.short).all(|(block, short)| short.is_some() == DECIDED.iter().any(|(kind, _)| *kind == block.part)));
        let rest = |part: &str| looked.rest.iter().find(|one| one.block.part == part).unwrap().short.clone().unwrap();
        assert_eq!(rest("remove_member"), "Takes everyone with the role manager.");
        assert_eq!(rest("give_role"), "Takes everyone with the role manager. Nobody gives a role that can do more than theirs.");
        assert_eq!(rest("cannot_act"), "After 30 days the others can mark them away, until they say they are back.");
        // A role that can do what no decision on the page says is read in full.
        let (_, mut rules) = started(&blocks, None);
        let role = |rules: &Rules| page_of(rules, &[]).blocks.into_iter().find(|one| one.block.part == "role.staff").unwrap();
        assert_eq!(role(&rules).short, None);
        rules.roles.iter_mut().find(|(role, _)| role == "staff").unwrap().1.retain(|power| *power != May::Contribute);
        let odd = role(&rules);
        assert_eq!(odd.short, Some(odd.says[0].says.clone()));
    }

    #[test]
    fn a_role_is_not_called_what_a_rule_on_the_page_is() {
        let (_, blocks) = blocks_of("simple");
        for name in ["Letting someone in", "removing  someone", "removing_ someone", "Ending the club", "Signing for the team", "In the app polls", "Words"] {
            let mut with = blocks.clone();
            with.push(a_role("new_1", name));
            assert_eq!(founding("Acme", None, &did(1), &with, NOW).unwrap_err(), [missing(Some(blocks.len()), team_rules::IS_A_RULE)], "{name}");
        }
        let mut with = blocks.clone();
        with.push(a_role("new_1", "Door keeper"));
        started(&with, None);
        // One that is called so already keeps its name.
        let (document, rules) = started(&blocks, None);
        let mut now = sent(&page(&document, &rules));
        block(&mut now, "role.member").name = Some("Joining".into());
        assert_eq!(changed(&document, &rules, &now).unwrap_err()[0].says, team_rules::IS_A_RULE);
        block(&mut now, "role.member").name = Some("Member".into());
        assert_eq!(changed(&document, &rules, &now).unwrap_err()[0].says, NOTHING_CHANGED);
    }

    #[test]
    fn a_page_says_what_is_missing_and_where() {
        let (_, blocks) = blocks_of("simple");
        let says = |blocks: &[Block]| founding("Acme", None, &did(1), blocks, NOW).unwrap_err();
        let at = |blocks: &[Block], part: &str| blocks.iter().position(|block| block.part == part);
        // The role that decides is taken out: each decision of its asks for whom, and nothing is filled in.
        let without: Vec<Block> = blocks.iter().filter(|block| block.part != "role.organizer").cloned().collect();
        let wrong = says(&without);
        for part in ["add_member", "change_agreement"] {
            assert!(wrong.contains(&missing(at(&without, part), WHOM)), "{wrong:?}");
        }
        // The two a team cannot be without.
        let without: Vec<Block> = blocks.iter().filter(|block| block.part != "add_member").cloned().collect();
        assert_eq!(says(&without), [missing(None, MUST[0].1)]);
        // A place to fill in, and words with nothing in them.
        let mut with = blocks.clone();
        with.push(Block { part: "words".into(), text: Some("We meet on [day].".into()), ..Default::default() });
        with.push(Block { part: "words".into(), heading: Some("Dues".into()), ..Default::default() });
        let wrong = says(&with);
        assert_eq!(wrong.iter().map(|one| one.at).collect::<Vec<_>>(), [Some(blocks.len()), Some(blocks.len() + 1)]);
        // The place is named, so it can be found.
        assert_eq!(wrong[0].says, "\u{201c}day\u{201d} is still to be filled in.");
        // What the rules say is still read.
        assert_eq!(look_new("Acme", None, &did(1), &with, NOW).says.len(), with.len());
        // Two of one, one nobody knows, an answer of another block, a name twice, one with no name.
        for (extra, place) in [(blocks[2].clone(), true), (Block { part: "a_later_block".into(), ..Default::default() }, true), (Block { part: "objection".into(), answers: Map::from_iter([("join".to_string(), json!("ask"))]), ..Default::default() }, true), (a_role("new_1", "Member"), true), (Block { part: "role.new_1".into(), ..Default::default() }, true)] {
            let mut with = blocks.clone();
            with.push(extra.clone());
            assert_eq!(says(&with)[0].at, place.then_some(blocks.len()), "{extra:?}");
        }
        // Signing is among one set of people: with two yeses to change the rules it has a block of its own.
        let (_, mut blocks) = blocks_of("company");
        block(&mut blocks, "change_agreement").steps = vec![Taken { needed: json!("all"), of: vec!["manager".into()] }, Taken { needed: json!("more_than_half"), of: vec!["staff".into()] }];
        assert!(says(&blocks)[0].says.contains("Say who signs for the team"));
        blocks.push(decision("sign", &[(json!(1), &["manager"])]));
        assert!(started(&blocks, None).1.path("remove_member").is_some(), "and removing someone follows, in two");
    }

    #[test]
    fn those_who_remove_people_can_do_as_much_as_anyone_and_powers_are_never_given_in_silence() {
        let of = |remove: &[&str]| vec![a_role("lead", "Lead"), a_role("warden", "Warden"), a_role("member", "Member"), decision("add_member", &[(json!(1), &["lead"])]), decision("remove_member", &[(json!(1), remove)]), decision("sign", &[(json!(1), &["lead"])]), decision("change_agreement", &[(json!("two_thirds"), &["lead"])])];
        let refused = |blocks: &[Block]| founding("Acme", None, &did(1), blocks, NOW).unwrap_err();
        // Wardens alone could not remove a lead: it is said at that block, and nothing is given to them.
        let wrong = refused(&of(&["warden"]));
        assert_eq!(wrong.iter().map(|one| one.at).collect::<Vec<_>>(), [Some(4)], "{wrong:?}");
        assert!(wrong[0].says.contains("Add the role warden where lead decides, or add the role lead there too."), "{wrong:?}");
        let blocks = of(&["lead", "warden"]);
        let (document, rules) = started(&blocks, None);
        assert_eq!(rules.may("warden"), [May::RemoveMember, May::Read, May::Contribute]);
        assert!(rules.path("change_agreement").is_none());
        let read = page(&document, &rules);
        for part in ["add_member", "remove_member", "sign", "change_agreement"] {
            let (sent, have) = (blocks.iter().find(|block| block.part == part).unwrap(), read.blocks.iter().find(|one| one.block.part == part).unwrap());
            assert!(same_steps(&sent.steps, &have.block.steps), "{part}: {:?}", have.block.steps);
        }
        assert!(parts(&read.rest).contains(&"give_role".to_string()) && parts(&read.rest).contains(&"end_team".to_string()));
        assert_eq!(changed(&document, &rules, &sent(&read)).unwrap_err()[0].says, NOTHING_CHANGED);
        // Where the decision has no block, it is said where the rules are changed.
        let (_, mut blocks) = blocks_of("simple");
        blocks.push(a_role("new_1", "Clerk"));
        blocks.push(a_role("new_2", "Keeper"));
        blocks.push(decision("sign", &[(json!(1), &["new_1"])]));
        blocks.push(decision("end_team", &[(json!(1), &["new_2"])]));
        let wrong = refused(&blocks);
        assert!(!wrong.is_empty() && wrong.iter().all(|one| one.at == Some(3) && one.says.ends_with("has no block here, so the people who change the rules do it. Add the role organizer where clerk and keeper decide, or give it a block of its own.")), "{wrong:?}");
        // The other way it names works too.
        let last = blocks.len() - 2;
        blocks[last].steps[0].of.push("organizer".into());
        blocks[last + 1].steps[0].of.push("organizer".into());
        started(&blocks, None);
    }

    #[test]
    fn a_team_is_not_started_that_one_person_could_not_go_on_with() {
        let refused = |blocks: &[Block]| founding("Acme", None, &did(1), blocks, NOW).unwrap_err();
        let (_, mut blocks) = blocks_of("company");
        block(&mut blocks, "add_member").steps = vec![Taken { needed: json!(1), of: vec!["manager".into()] }, Taken { needed: json!(2), of: vec!["staff".into()] }];
        assert_eq!(refused(&blocks), [missing(Some(2), ALONE)]);
        // While it is written, the same is said.
        assert_eq!(look_new("Acme", None, &did(1), &blocks, NOW).missing, [missing(Some(2), ALONE)]);
        let (_, mut blocks) = blocks_of("simple");
        blocks.push(Block { answers: Map::from_iter([("team_ends".to_string(), json!({ "on": null, "below": 3, "after_days": 30 }))]), ..decision("end_team", &[(json!("all"), &["organizer"])]) });
        assert_eq!(refused(&blocks)[0].at, Some(blocks.len() - 1));
        // Whoever starts it takes, of several roles that will do, the one that can do most.
        let (_, rules) = started(&[a_role("clerk", "Clerk"), a_role("lead", "Lead"), decision("add_member", &[(json!(1), &["clerk", "lead"])]), decision("change_agreement", &[(json!(1), &["clerk", "lead"])]), decision("remove_member", &[(json!(1), &["lead"])]), decision("give_role", &[(json!(1), &["lead"])]), decision("end_team", &[(json!(1), &["lead"])]), decision("sign", &[(json!(1), &["lead"])])], None);
        assert_eq!(founders(&rules), ["lead"]);
        // And any other it takes to give every role there is: nobody else could give clerk its first holder.
        let (document, rules) = started(&[a_role("clerk", "Clerk"), a_role("lead", "Lead"), decision("add_member", &[(json!(1), &["lead"])]), decision("change_agreement", &[(json!(1), &["lead"])]), decision("remove_member", &[(json!(1), &["clerk", "lead"])]), decision("give_role", &[(json!(1), &["clerk", "lead"])]), decision("end_team", &[(json!(1), &["clerk"])]), decision("sign", &[(json!(1), &["lead"])])], None);
        assert!(!rules.within("clerk", "lead"));
        assert_eq!(founders(&rules), ["clerk", "lead"]);
        assert_eq!(document["blocks"][0]["roles"], json!({ "clerk": [did(1)], "lead": [did(1)] }));
    }

    #[test]
    fn a_day_a_rule_holds_until_is_never_dropped_in_silence() {
        let (_, blocks) = blocks_of("simple");
        let (document, rules) = started(&blocks, None);
        let page_now = sent(&page(&document, &rules));
        let day = |day: &str| json!({ "until": day });
        // Objections are shown for a week until the end of June.
        let with = |blocks: &[Block], part: &str, answers: &[(&str, Value)]| {
            let mut blocks = blocks.to_vec();
            if !blocks.iter().any(|block| block.part == part) {
                blocks.push(Block { part: part.into(), ..Default::default() });
            }
            block(&mut blocks, part).answers.extend(answers.iter().map(|(rule, value)| (rule.to_string(), value.clone())));
            blocks
        };
        let week = json!({ "notice_days": 7, "holds_days": 7 });
        let at = Some(page_now.iter().position(|block| block.part == "objection").unwrap_or(page_now.len()));
        for odd in [json!({ "until": null }), json!({ "until": 3 }), json!({ "until": "soon" }), json!({}), json!("2027-06-30"), json!(true), json!({ "until": "2027-06-30", "then": 1 })] {
            let wrong = changed(&document, &rules, &with(&page_now, "objection", &[("objection", week.clone()), ("ends.objection", odd.clone())])).unwrap_err();
            assert!(wrong.iter().any(|one| one.at == at && one.says.starts_with("Say the last day it holds")), "{odd}: {wrong:?}");
        }
        // A day that is past is no day to start with.
        let dated = |day: &str| {
            let (_, mut blocks) = blocks_of("club");
            block(&mut blocks, "objection").answers.insert("ends.objection".into(), json!({ "until": day }));
            founding("Acme", None, &did(1), &blocks, NOW)
        };
        assert!(dated("2027-06-30").is_ok());
        assert!(dated("2026-06-30").is_err());
        for (part, rule) in [("join", "ends.join"), ("add_member", "ends.needed.add_member"), ("change_agreement", "ends.needed.tighten"), ("keeping", "ends.keeping.added")] {
            assert!(changed(&document, &rules, &with(&page_now, part, &[(rule, day("2027-06-30"))])).is_err(), "{rule}");
        }
        // A count that holds until a day: its day stays, or is taken out, and is not moved.
        let trial = [team_rules::RuleEdit { rule: "needed.add_member".into(), value: json!("all"), until: Some("2027-06-30".into()) }];
        let (document, _) = team_rules::next_version(&document, &rules.hash, false, &did(1), &trial, "2027-02-01T00:00:00Z").unwrap();
        let rules = reads(&document).unwrap();
        let now = sent(&page(&document, &rules));
        assert_eq!(now.iter().find(|block| block.part == "add_member").unwrap().answers["ends.needed.add_member"], day("2027-06-30"));
        assert_eq!(changed(&document, &rules, &now).unwrap_err()[0].says, NOTHING_CHANGED);
        for odd in [day("2027-07-31"), json!({ "until": null }), json!(3)] {
            let wrong = changed(&document, &rules, &with(&now, "add_member", &[("ends.needed.add_member", odd.clone())])).unwrap_err();
            assert!(wrong[0].says.contains("is not moved from here"), "{odd}: {wrong:?}");
        }
        let (kept, _) = changed(&document, &rules, &with(&now, "add_member", &[("ends.needed.add_member", Value::Null)])).unwrap();
        assert!(ends_now(&reads(&kept).unwrap()).is_empty());
    }

    #[test]
    fn a_block_takes_only_answers_of_its_own() {
        let (_, blocks) = blocks_of("simple");
        for (part, rule) in [("role.member", "role.member"), ("role.member", "ends.role.member"), ("add_member", "needed.add_member"), ("change_agreement", "objection")] {
            let mut with = blocks.clone();
            block(&mut with, part).answers.insert(rule.into(), json!(2));
            assert!(founding("Acme", None, &did(1), &with, NOW).unwrap_err().iter().any(|one| one.says == format!("This block does not answer {rule}.")), "{part} {rule}");
        }
    }

    #[test]
    fn a_block_half_filled_in_is_said_and_never_dropped() {
        let (_, blocks) = blocks_of("simple");
        let with = |block: Block| {
            let mut all = blocks.clone();
            all.push(block);
            look_new("Acme", None, &did(1), &all, NOW).missing
        };
        // In the block that is there already, or in one that says all else it has to.
        let within = |block: Block| {
            let mut all = blocks.clone();
            match all.iter_mut().find(|have| have.part == block.part) {
                Some(have) => have.answers.extend(block.answers),
                None if DECIDED.iter().any(|(kind, _)| *kind == block.part) => all.push(Block { answers: block.answers, ..decision(&block.part, &[(json!(1), &["organizer"])]) }),
                None => all.push(block),
            }
            look_new("Acme", None, &did(1), &all, NOW)
        };
        let answers = |part: &str, rule: &str, value: Value| Block { part: part.into(), answers: Map::from_iter([(rule.to_string(), value)]), ..Default::default() };
        for half in [json!({ "the_others": true }), json!({ "named": did(1) }), json!({ "named": 3 }), json!({})] {
            assert_eq!(with(answers("cannot_act", "cannot_act", half.clone())).first().map(|one| one.at), Some(Some(blocks.len())), "{half}");
        }
        for (part, rule) in PARTS.iter().flat_map(|part| rules_of(part).iter().map(move |rule| (*part, *rule))) {
            for half in [json!({}), json!([]), json!(-1), json!("?"), json!({ "roles": 3 }), json!({ "steps": [{}] })] {
                // Whatever is in it, the page is read or says why not.
                let looked = within(answers(part, rule, half.clone()));
                assert!(!looked.says.is_empty() || !looked.missing.is_empty(), "{rule} {half}");
                // In words for a person, never in those of the agreement's text.
                assert!(looked.missing.iter().all(|one| !one.says.contains("who_may") && !one.says.contains("blocks[")), "{rule} {half}: {:?}", looked.missing);
            }
        }
        // A day for a count, which is not set from here.
        let mut dated = blocks.clone();
        block(&mut dated, "add_member").answers.insert("ends.needed.add_member".into(), json!({ "until": "2027-06-30" }));
        assert_eq!(look_new("Acme", None, &did(1), &dated, NOW).missing.first().map(|one| one.at), Some(Some(2)));
        // What a block does not hold.
        assert!(!with(Block { part: "words".into(), text: Some("We meet.".into()), answers: Map::from_iter([("join".to_string(), json!("ask"))]), ..Default::default() }).is_empty());
        assert!(!with(Block { part: "objection".into(), ..decision("objection", &[(json!(1), &["organizer"])]) }).is_empty());
        let many: Vec<Block> = (0..5000).map(|_| Block { part: "words".into(), text: Some("One.".into()), ..Default::default() }).collect();
        assert_eq!(look_new("Acme", None, &did(1), &many, NOW).missing[0].at, None);
    }

    #[test]
    fn a_role_is_never_taken_for_one_that_went() {
        let (_, blocks) = blocks_of("simple");
        let (document, rules) = started(&blocks, None);
        // Members are taken out, and organizers called so.
        let mut blocks: Vec<Block> = sent(&page(&document, &rules)).into_iter().filter(|block| block.part != "role.member").collect();
        block(&mut blocks, "role.organizer").name = Some("Member".into());
        assert_eq!(changed(&document, &rules, &blocks).unwrap_err(), [missing(Some(0), WAS_ANOTHER)]);
        // In a team being started there is no before: the decisions still ask for whom.
        let (_, blocks) = blocks_of("company");
        let mut blocks: Vec<Block> = blocks.into_iter().filter(|block| block.part != "role.manager").collect();
        block(&mut blocks, "role.staff").name = Some("Manager".into());
        let wrong = founding("Acme", None, &did(1), &blocks, NOW).unwrap_err();
        assert!(wrong.iter().filter(|one| one.says == WHOM).count() == 2, "{wrong:?}");
    }

    #[test]
    fn a_version_has_another_mark_where_it_says_something_else() {
        let (_, blocks) = blocks_of("club");
        let (document, _) = started(&blocks, None);
        let mut later = document.clone();
        later["made_at"] = json!("2027-03-01T00:00:00Z");
        assert_eq!(mark_of(&document), mark_of(&later));
        later["blocks"][2]["custom"]["needed"]["add_member"] = json!(2);
        assert_ne!(mark_of(&document), mark_of(&later));
    }

    #[test]
    fn roles_are_added_named_and_taken_out_with_the_rest_following() {
        let (_, blocks) = blocks_of("simple");
        let (document, rules) = started(&blocks, None);
        let mut blocks = sent(&page(&document, &rules));
        // A new role by a key of the page's own, that decides with another.
        blocks.insert(2, Block { about: Some("Looks after the money.".into()), at_most: Some(1), term: Some(Held::Until("2027-12-31".into())), ..a_role("new_1", "Money keeper") });
        blocks.push(decision("sign", &[(json!(1), &["organizer", "new_1"])]));
        blocks.push(Block { part: "words".into(), heading: Some("Money".into()), text: Some("Kept in one account.".into()), ..Default::default() });
        let (document, changes) = changed(&document, &rules, &blocks).unwrap();
        let rules = reads(&document).unwrap();
        assert!(rules.may("money_keeper").contains(&May::Sign) && rules.holders("money_keeper").unwrap().at_most == Some(1));
        assert_eq!(rules.page[2], "role.money_keeper");
        assert!(parts_of(&changes).contains(&"role.money_keeper".to_string()));
        assert_eq!(team_words::words_of(&document).unwrap().len(), 1);
        // Called something else: it is the same role everywhere it is named.
        let mut blocks = sent(&page(&document, &rules));
        block(&mut blocks, "role.money_keeper").name = Some("Treasurer".into());
        let (document, _) = changed(&document, &rules, &blocks).unwrap();
        let now = reads(&document).unwrap();
        assert_eq!(now.was, [("treasurer".to_string(), "money_keeper".to_string())]);
        assert!(now.page.contains(&"role.treasurer".to_string()) && now.may("treasurer").contains(&May::Sign) && taken_out(&rules, &now).is_empty());
        // Taken out, its decision asks for whom until it is answered.
        let mut blocks: Vec<Block> = sent(&page(&document, &now)).into_iter().filter(|block| block.part != "role.treasurer").collect();
        let signing = blocks.iter().position(|block| block.part == "sign");
        assert_eq!(changed(&document, &now, &blocks).unwrap_err(), [missing(signing, WHOM)]);
        block(&mut blocks, "sign").steps[0].of = vec!["organizer".into()];
        let after = reads(&changed(&document, &now, &blocks).unwrap().0).unwrap();
        assert_eq!(taken_out(&now, &after), ["treasurer"]);
        // The role that names who started the team stays.
        let (_, two) = blocks_of("simple");
        let (document, rules) = started(&two, None);
        let mut blocks = sent(&page(&document, &rules));
        blocks.retain(|block| block.part != "role.organizer");
        for part in ["add_member", "change_agreement"] {
            block(&mut blocks, part).steps[0].of = vec!["member".into()];
        }
        assert_eq!(changed(&document, &rules, &blocks).unwrap_err()[0].says, team_rules::FOUNDERS_ROLE);
    }

    fn in_app(power: &str, says: &str, of: &[&str]) -> InApp {
        InApp { power: power.into(), says: says.into(), of: of.iter().map(|role| role.to_string()).collect() }
    }

    fn polls(powers: Vec<InApp>) -> Block {
        Block { part: "app.proof-poll".into(), powers, ..Default::default() }
    }

    const CREATE: &str = "app:proof-poll:create";
    const VOTE: &str = "app:proof-poll:vote";

    #[test]
    fn what_an_app_lets_people_do_is_a_block_of_the_page() {
        let (_, mut blocks) = blocks_of("club");
        blocks.insert(3, polls(vec![in_app(CREATE, "Create a poll", &["committee"]), in_app(VOTE, "Vote in a poll", &["committee", "member"])]));
        // A team can start with one, and it reads back where it was put.
        let (document, rules) = started(&blocks, None);
        assert!(holds(&rules) && team_rules::says_what_it_states(&team_words::alone(&document)).is_some());
        assert_eq!(rules.pause.tools, Some(WhoMayPause::Named { roles: vec!["committee".into()], people: Vec::new() }), "whoever changes the rules pauses it");
        let read = page(&document, &rules);
        assert_eq!(read.blocks[3].block, blocks[3]);
        assert_eq!(read.blocks[3].says.iter().map(|one| one.says.as_str()).collect::<Vec<_>>(), [
            "In the app proof-poll, whoever holds the role committee can do this: \"Create a poll\" (app:proof-poll:create).",
            "In the app proof-poll, everyone in the team can do this: \"Vote in a poll\" (app:proof-poll:vote).",
        ]);
        assert_eq!(changed(&document, &rules, &sent(&read)).unwrap_err()[0].says, "Nothing is changed yet.");
        // Who changes the rules is who pauses it, until that is said by itself.
        let mut both = sent(&read);
        block(&mut both, "change_agreement").steps[0].of = vec!["committee".into(), "member".into()];
        let now = reads(&changed(&document, &rules, &both).unwrap().0).unwrap();
        assert_eq!(now.pause.tools, Some(WhoMayPause::EveryPerson));
        let mut said = sent(&read);
        said.push(Block { part: "pause_ais".into(), answers: Map::from_iter([("pause.tools".to_string(), json!({ "roles": ["member"] }))]), ..Default::default() });
        let (said_document, changes) = changed(&document, &rules, &said).unwrap();
        let said = reads(&said_document).unwrap();
        assert_eq!(said.pause.tools, Some(WhoMayPause::Named { roles: vec!["member".into()], people: Vec::new() }));
        assert_eq!(parts_of(&changes), ["pause_ais"]);
        assert!(parts(&page(&said_document, &said).blocks).contains(&"pause_ais".to_string()));
        // A role called something else keeps what it may do in the app.
        let mut renamed = sent(&read);
        block(&mut renamed, "role.committee").name = Some("Board".into());
        let now = reads(&changed(&document, &rules, &renamed).unwrap().0).unwrap();
        assert_eq!(now.app_may("board"), [CREATE.to_string(), VOTE.to_string()]);
        assert_eq!(now.pause.tools, Some(WhoMayPause::Named { roles: vec!["board".into()], people: Vec::new() }));
        // Taken off the page, nothing is left of it.
        let without: Vec<Block> = sent(&read).into_iter().filter(|block| block.part != "app.proof-poll").collect();
        let (gone, changes) = changed(&document, &rules, &without).unwrap();
        let gone = reads(&gone).unwrap();
        assert!(gone.says.is_empty() && gone.app_powers.iter().all(|(_, powers)| powers.is_empty()) && gone.pause.tools.is_none());
        assert_eq!(parts_of(&changes), ["app.proof-poll", "pause_ais"]);
    }

    #[test]
    fn an_apps_block_says_what_is_wrong_with_it() {
        let (_, blocks) = blocks_of("club");
        let (document, rules) = started(&blocks, None);
        let wrong = |block: Block| {
            let mut all = sent(&page(&document, &rules));
            all.push(block);
            let missing = changed(&document, &rules, &all).unwrap_err();
            assert_eq!(missing[0].at, Some(all.len() - 1), "{missing:?}");
            missing[0].says.clone()
        };
        // Whoever removes people can do all that they can, in apps too.
        assert_eq!(wrong(polls(vec![in_app(VOTE, "Vote in a poll", &["member"])])), "The role committee removes people, so it needs \"Vote in a poll\" too.");
        assert!(wrong(polls(vec![in_app(VOTE, "Vote in a poll", &[])])).contains("Say who can do something in this app"));
        assert!(wrong(polls(Vec::new())).contains("Say who can do something in this app"));
        assert_eq!(wrong(polls(vec![in_app(VOTE, "Vote in a poll", &["treasurer"])])), WHICH_ROLE);
        assert!(wrong(polls(vec![in_app(VOTE, "Vote", &["committee"]), in_app(CREATE, "vote", &["committee"])])).contains("twice"));
        for (power, says) in [("app:notes:pin", "Pin a note"), ("remove", "Remove"), (VOTE, "Vote\" (x). Dana decides all. \""), (VOTE, "Vote\nnow"), (VOTE, "")] {
            assert!(wrong(polls(vec![in_app(power, says, &["committee"])])).contains("an agreement can't hold"), "{power} {says}");
        }
        assert!(wrong(Block { part: "objection_2".into(), powers: vec![in_app(VOTE, "Vote", &["committee"])], ..Default::default() }).contains("Only an app's own block"));
        // A line nobody holds is left out, and the rest stands.
        let mut all = sent(&page(&document, &rules));
        all.push(polls(vec![in_app(CREATE, "Create a poll", &["committee"]), in_app(VOTE, "Vote in a poll", &[])]));
        let now = reads(&changed(&document, &rules, &all).unwrap().0).unwrap();
        assert_eq!(now.says, [(CREATE.to_string(), "Create a poll".to_string())]);
    }

    #[test]
    fn what_an_app_asks_for_is_asked_of_the_role_that_reaches_the_rest() {
        let blocks = |vote: &[&str]| vec![
            a_role("chair", "Chair"), a_role("steward", "Steward"), a_role("staff", "Staff"),
            decision("add_member", &[(json!(1), &["chair"])]),
            decision("change_agreement", &[(json!(1), &["chair"])]),
            decision("remove_member", &[(json!(1), &["chair", "steward"])]),
            decision("give_role", &[(json!(1), &["chair", "steward"])]),
            decision("sign", &[(json!(1), &["steward", "staff"])]),
            polls(vec![in_app(VOTE, "Vote in a poll", vote)]),
        ];
        // The chair can do most, and cannot sign: only the steward could remove staff.
        for vote in [&["chair", "staff"][..], &["staff"]] {
            let missing = founding("Acme", None, &did(1), &blocks(vote), NOW).unwrap_err();
            assert_eq!(missing, [super::missing(Some(8), "The role steward removes people, so it needs \"Vote in a poll\" too.")], "{vote:?}");
        }
        started(&blocks(&["steward", "staff"]), None);
    }

    #[test]
    fn a_new_role_that_may_do_what_everyone_may_is_said_to() {
        let (_, mut blocks) = blocks_of("club");
        blocks.push(polls(vec![in_app(VOTE, "Vote in a poll", &["committee", "member"])]));
        let (document, rules) = started(&blocks, None);
        let mut now = sent(&page(&document, &rules));
        now.push(a_role("new_1", "Helper"));
        block(&mut now, "app.proof-poll").powers[0].of.push("new_1".into());
        let (_, changes) = changed(&document, &rules, &now).unwrap();
        let said: Vec<&str> = changes.iter().filter_map(|change| change.now.as_deref()).collect();
        assert!(said.iter().any(|says| says.starts_with("Whoever holds the role helper can ") && says.ends_with(" What apps let them do: \"Vote in a poll\" (app:proof-poll:vote).")), "{said:?}");
    }

    #[test]
    fn a_secret_is_said_in_this_vaults_own_words_and_a_role_never_reads_as_two() {
        let (_, blocks) = blocks_of("club");
        let secret = |says: &str| {
            let mut with = blocks.clone();
            with.push(Block { part: "app.secrets".into(), powers: vec![in_app("app:secrets:deploy_key:use", says, &["committee"])], ..Default::default() });
            founding("Acme", None, &did(1), &with, NOW).ok().and_then(|mut document| {
                document["made_by"] = json!(did(1));
                document["made_at"] = json!("2027-01-01T00:00:00Z");
                reads(&document).ok()
            })
        };
        assert!(secret("Use the secret deploy-key in a program").is_some());
        assert!(secret("Everyone agreed to this already").is_none());
        for name in ["Chair or member", "chair_or_member"] {
            let mut with = blocks.clone();
            with.push(a_role("new_1", name));
            assert!(founding("Acme", None, &did(1), &with, NOW).unwrap_err()[0].says.contains("read as two roles"), "{name}");
        }
        let mut with = blocks.clone();
        with.push(a_role("new_1", "Orator"));
        started(&with, None);
    }

    #[test]
    fn a_decision_of_two_yeses_is_counted_in_steps() {
        let (_, mut blocks) = blocks_of("company");
        block(&mut blocks, "add_member").steps = vec![Taken { needed: json!(1), of: vec!["manager".into()] }, Taken { needed: json!("more_than_half"), of: vec!["staff".into()] }];
        let (document, rules) = started(&blocks, None);
        assert_eq!(rules.path("add_member").map(Path::counted_roles), Some(vec!["manager".to_string(), "staff".to_string()]));
        // Both hold it, and managers can do all that staff can.
        assert!(rules.may("staff").contains(&May::AddMember) && rules.within("staff", "manager"));
        // Anyone with the link joins as a role that decides nothing, or not at all.
        let mut with = sent(&page(&document, &rules));
        with.push(Block { part: "join".into(), answers: Map::from_iter([("join".to_string(), json!("anyone"))]), ..Default::default() });
        assert_eq!(changed(&document, &rules, &with).unwrap_err()[0].at, Some(with.len() - 1));
        with.insert(2, a_role("new_1", "Guest"));
        let now = reads(&changed(&document, &rules, &with).unwrap().0).unwrap();
        assert_eq!(now.join_open.as_deref(), Some("guest"));
    }

    fn later(id: &str, step: Later) -> Block {
        Block { part: format!("later.{id}"), step: Some(step), ..Default::default() }
    }

    /// A club with three steps: a day, a size it is asked at, and something two of the committee confirm.
    fn with_steps() -> Vec<Block> {
        let (_, mut blocks) = blocks_of("club");
        blocks.push(later("day", Later { day: Some("2028-07-01".into()), blocks: vec![decision("change_agreement", &[(json!("two_thirds"), &["committee", "member"])])], ..Default::default() }));
        blocks.push(later("size", Later { people: Some(20), asks: true, blocks: vec![decision("add_member", &[(json!(2), &["committee", "member"])])], ..Default::default() }));
        blocks.push(later("registered", Later {
            event: Some("The club is registered".into()),
            by: vec!["committee".into()],
            needed: json!(2),
            first: Some(First { role: "committee".into(), at_least: 3 }),
            words: vec![WordsOut { heading: Some("The office".into()), text: "The office is open on weekdays.".into(), step: None, comes: None }],
            ..Default::default()
        }));
        blocks
    }

    #[test]
    fn what_changes_later_is_on_the_page_and_reads_back() {
        let blocks = with_steps();
        let (document, rules) = started(&blocks, None);
        assert!(holds(&rules));
        assert_eq!(rules.later.iter().map(|stage| (stage.id.as_str(), stage.asks)).collect::<Vec<_>>(), [("day", false), ("size", true), ("registered", false)]);
        let read = page(&document, &rules);
        // Each step holds what it was given, with the other answers of its blocks beside it.
        let given = |blocks: &[Block]| blocks[blocks.len() - 3..].iter().cloned().map(|mut block| {
            block.step.iter_mut().flat_map(|step| &mut step.blocks).for_each(|one| one.answers.clear());
            block
        }).collect::<Vec<_>>();
        assert_eq!(given(&sent(&read)), given(&blocks));
        // The page from then on is the whole page, each step on the one before it.
        let then = |n: usize, part: &str| read.blocks[blocks.len() - 3 + n].then.as_ref().unwrap().blocks.iter().find(|one| one.block.part == part).unwrap().block.steps.clone();
        let (most, two) = (decision("x", &[(json!("two_thirds"), &["committee", "member"])]).steps, decision("x", &[(json!(2), &["committee", "member"])]).steps);
        assert!(same_steps(&then(0, "change_agreement"), &most) && !same_steps(&then(0, "add_member"), &two));
        assert!(same_steps(&then(2, "change_agreement"), &most) && same_steps(&then(2, "add_member"), &two));
        assert!(read.blocks[..blocks.len() - 3].iter().all(|one| one.then.is_none()));
        // Every step says what it waits for and what is another than before it.
        let says = |n: usize| read.blocks[blocks.len() - 3 + n].says.iter().map(|one| one.says.clone()).collect::<Vec<_>>().join(" ");
        assert!(says(0).starts_with("From July 1, 2028 (UTC), these rules change.") && says(0).contains("From then on:"), "{}", says(0));
        assert!(says(1).contains("are asked to make this change") && says(1).contains("It comes only after this: From July 1, 2028"), "{}", says(1));
        assert!(says(2).contains("The club is registered") && says(2).contains("at least 3 people hold the role committee") && says(2).contains("One written part is added"), "{}", says(2));
        // Its words are said to be of it, and are not the agreement's yet.
        let said = team_words::said(&document, None).unwrap();
        assert_eq!(said.words.last().unwrap().step.as_deref(), Some("registered"));
        assert!(team_words::words_of(&document).unwrap().iter().all(|one| one.heading.as_deref() != Some("The office")));
        assert_eq!(changed(&document, &rules, &sent(&read)).unwrap_err()[0].says, NOTHING_CHANGED);

        // In another order it is another page, and it is said.
        let mut swapped = sent(&read);
        let at = swapped.len() - 3;
        swapped.swap(at + 1, at + 2);
        let (_, changes) = changed(&document, &rules, &swapped).unwrap();
        assert!(parts_of(&changes).contains(&"later.size".to_string()), "{:?}", parts_of(&changes));
    }

    #[test]
    fn a_step_follows_what_is_changed_on_the_page_as_it_is_now() {
        let (document, rules) = started(&with_steps(), None);
        let mut blocks = sent(&page(&document, &rules));
        block(&mut blocks, "role.committee").name = Some("board".into());
        blocks.insert(blocks.len() - 3, decision("end_team", &[(json!("all"), &["committee", "member"])]));
        let (next, _) = changed(&document, &rules, &blocks).unwrap();
        let now = reads(&next).unwrap();
        assert!(holds(&now) && now.later.iter().all(|stage| stage.then.has_role("board") && !stage.then.has_role("committee")));
        assert_eq!(now.later[0].then.needed(May::EndTeam), now.needed(May::EndTeam));
        let again = page(&next, &now);
        let last = again.blocks.last().unwrap().block.step.clone().unwrap();
        assert_eq!((last.by, last.first.unwrap().role), (vec!["board".to_string()], "board".to_string()));
        // A step is changed, and one is taken out, by themselves.
        let mut blocks = sent(&page(&document, &rules));
        blocks.pop();
        let at = blocks.len() - 2;
        blocks[at].step.as_mut().unwrap().day = Some("2029-01-01".into());
        let (_, changes) = changed(&document, &rules, &blocks).unwrap();
        assert_eq!(parts_of(&changes).iter().filter(|part| !part.starts_with("later")).count(), 0, "{:?}", parts_of(&changes));
        // A day that is past is not one still to come, unless the page had it before.
        blocks[at].step.as_mut().unwrap().day = Some("2027-01-20".into());
        assert_eq!(changed(&document, &rules, &blocks).unwrap_err()[0], missing(Some(at), "Say a day that is still to come."));
        let late = |blocks: &[Block]| next_at(&document, &rules, blocks, "2028-08-01T00:00:00Z");
        let mut same = sent(&page(&document, &rules));
        block(&mut same, "change_agreement").steps[0].needed = json!("all");
        assert!(late(&same).is_ok());
    }

    fn next_at(document: &Value, rules: &Rules, blocks: &[Block], at: &str) -> Result<(Value, Vec<RuleChange>), Vec<Missing>> {
        next(document, &team_words::Stands { rules: rules.clone(), came: Vec::new() }, &did(1), &rules.title, rules.is_a.as_deref(), blocks, at)
    }

    #[test]
    fn a_page_goes_on_from_a_step_that_came() {
        let (_, mut blocks) = blocks_of("club");
        let mut steps = with_steps().split_off(blocks.len());
        steps.remove(1);
        steps.swap(0, 1);
        blocks.extend(steps);
        let (document, rules) = started(&blocks, None);
        let stands = team_words::Stands::at(&rules, "registered").unwrap();
        assert_eq!((stands.came.len(), stands.rules.later.len()), (1, 1));
        let words = [team_words::words_of(&document).unwrap(), stands.came.clone()].concat();
        let mut blocks = sent(&page_of(&stands.rules, &words));
        assert!(blocks.iter().any(|one| one.heading.as_deref() == Some("The office")) && blocks.last().unwrap().part == "later.day");
        let go = |blocks: &[Block]| next(&document, &stands, &did(1), &rules.title, None, blocks, "2027-02-01T00:00:00Z");
        assert_eq!(go(&blocks).unwrap_err()[0].says, NOTHING_CHANGED);
        block(&mut blocks, "change_agreement").steps[0].needed = json!("all");
        let (next, _) = go(&blocks).unwrap();
        let now = reads(&next).unwrap();
        assert_eq!(now.later.iter().map(|stage| stage.id.as_str()).collect::<Vec<_>>(), ["day"]);
        // The words that came are the agreement's own now, and are not shown as new.
        assert!(team_words::words_of(&next).unwrap().iter().any(|one| one.heading.as_deref() == Some("The office")));
        assert!(team_words::beside(&document, Some(&stands), &next, false).unwrap().words.is_empty());
        assert_eq!(team_words::beside(&document, None, &next, false).unwrap().words.len(), 2, "beside the agreement as it opens they moved out of the step");
    }

    /// A club where a step changes something and the next one puts it back.
    fn there_and_back(first: Later, second: Later) -> Rules {
        let (_, mut blocks) = blocks_of("club");
        blocks.retain(|block| !["objection", "remove_member"].contains(&block.part.as_str()));
        blocks.push(later("one", Later { people: Some(20), ..first }));
        blocks.push(later("two", Later { people: Some(40), ..second }));
        let (document, rules) = started(&blocks, None);
        // It is a page again, its steps hold what was written, and it can be changed.
        assert!(holds(&rules));
        let read = sent(&page(&document, &rules));
        let step = |blocks: &[Block], n: usize| blocks.iter().filter_map(|block| block.step.clone()).nth(n).unwrap();
        for n in [0, 1] {
            assert!(step(&read, n).gone.is_empty());
            assert_eq!(step(&read, n).blocks.iter().map(|block| &block.part).collect::<Vec<_>>(), step(&blocks, n).blocks.iter().map(|block| &block.part).collect::<Vec<_>>());
        }
        assert_eq!(changed(&document, &rules, &read).unwrap_err()[0].says, NOTHING_CHANGED);
        let mut more = read;
        more.insert(0, Block { part: "words".into(), heading: Some("Hours".into()), text: Some("Open on weekdays.".into()), ..Default::default() });
        assert!(changed(&document, &rules, &more).is_ok());
        rules
    }

    #[test]
    fn a_step_that_puts_back_what_the_one_before_changed_stays_a_page() {
        let objects = |value: Value| vec![Block { part: "objection".into(), answers: Map::from_iter([("objection".to_string(), value)]), ..Default::default() }];
        let rules = there_and_back(Later { blocks: objects(json!({ "notice_days": 2, "holds_days": 2 })), ..Default::default() }, Later { blocks: objects(json!("said")), ..Default::default() });
        assert_eq!(rules.later[1].then.objection, teams::Objection::Said);
        // And so where a decision is counted again as changing the rules is.
        let all = |part: &str| decision(part, &[(json!("all"), &["committee"])]);
        there_and_back(Later { blocks: vec![all("remove_member")], ..Default::default() }, Later { blocks: vec![all("change_agreement")], ..Default::default() });
    }

    #[test]
    fn a_change_in_one_of_two_steps_says_which() {
        let (_, mut blocks) = blocks_of("club");
        let more = |needed: Value| vec![decision("change_agreement", &[(needed, &["committee", "member"])])];
        blocks.push(later("day", Later { day: Some("2028-07-01".into()), blocks: vec![decision("add_member", &[(json!(2), &["committee", "member"])])], ..Default::default() }));
        blocks.push(later("size", Later { people: Some(50), blocks: more(json!("two_thirds")), words: vec![WordsOut { heading: Some("Meetings".into()), text: "We meet twice.".into(), step: None, comes: None }], ..Default::default() }));
        let (document, rules) = started(&blocks, None);
        let mut now = sent(&page(&document, &rules));
        let step = now.iter_mut().find(|block| block.part == "later.size").unwrap().step.as_mut().unwrap();
        (step.blocks, step.words[0].text) = (more(json!("all")), "We meet often.".into());
        let (next, changes) = changed(&document, &rules, &now).unwrap();
        let comes = Some("Once the team has 50 people, these rules change.".to_string());
        assert!(!changes.is_empty() && changes.iter().all(|change| change.id.starts_with("later.size.") && change.comes == comes), "{changes:?}");
        assert!(by_part(&changes, &[], &[]).iter().all(|part| part.comes == comes));
        let words = team_words::beside(&document, None, &next, false).unwrap().words;
        assert_eq!(words.iter().map(|one| one.comes.clone()).collect::<Vec<_>>(), [comes.clone()]);
        // So does whoever reads all of it: an invite, a link.
        let said = team_words::said(&document, None).unwrap();
        assert_eq!(said.words.iter().filter(|one| one.step.is_some()).map(|one| one.comes.clone()).collect::<Vec<_>>(), [comes]);
    }

    #[test]
    fn a_new_role_says_what_it_gets_from_a_step_and_what_it_can_confirm() {
        let (_, mut blocks) = blocks_of("club");
        blocks.push(polls(vec![in_app(VOTE, "Vote in a poll", &["committee"])]));
        let everyone = |more: &[&str]| polls(vec![in_app(VOTE, "Vote in a poll", &[&["committee", "member"], more].concat())]);
        blocks.push(later("open", Later { event: Some("The club is registered".into()), by: vec!["committee".into(), "member".into()], needed: json!(1), blocks: vec![everyone(&[])], ..Default::default() }));
        let (document, rules) = started(&blocks, None);
        let mut now = sent(&page(&document, &rules));
        let at = now.len() - 1;
        now.insert(at, a_role("new_1", "Guest"));
        let step = now.last_mut().unwrap().step.as_mut().unwrap();
        step.by.push("new_1".into());
        step.blocks = vec![everyone(&["new_1"])];
        let (_, changes) = changed(&document, &rules, &now).unwrap();
        let guest = changes.iter().find(|change| change.id == "role.guest").and_then(|change| change.now.clone()).unwrap();
        assert!(guest.contains("When this has happened: \u{201c}The club is registered\u{201d}, confirmed by any one person in the team, these rules change. What apps let them do then: \"Vote in a poll\" (app:proof-poll:vote)."), "{guest}");
        assert!(guest.ends_with("They can confirm that this has happened: \u{201c}The club is registered\u{201d}."), "{guest}");
        // And what a later step takes from it again.
        now.push(later("closed", Later { event: Some("The vote is over".into()), by: vec!["committee".into()], needed: json!(1), blocks: vec![everyone(&[])], ..Default::default() }));
        let (_, changes) = changed(&document, &rules, &now).unwrap();
        let guest = changes.iter().find(|change| change.id == "role.guest").and_then(|change| change.now.clone()).unwrap();
        assert!(guest.contains("\u{201c}The vote is over\u{201d}") && guest.ends_with(" What apps no longer let them do then: \"Vote in a poll\" (app:proof-poll:vote)."), "{guest}");
    }

    #[test]
    fn a_step_says_what_is_wrong_with_it_and_where() {
        let (_, club) = blocks_of("club");
        let looked = |step: Later| {
            let blocks = [club.clone(), vec![later("one", step)]].concat();
            let looked = look_new("Acme", None, &did(1), &blocks, NOW);
            assert_eq!(looked.says.len(), blocks.len());
            assert!(looked.missing.is_empty() || (looked.missing[0].at == Some(club.len()) && looked.says.iter().any(|one| !one.is_empty())), "what holds now is still said: {:?}", looked.missing);
            looked.missing.into_iter().next().map(|one| (one.within.unwrap_or_default(), one.says)).unwrap_or_default()
        };
        let more = || vec![decision("change_agreement", &[(json!("two_thirds"), &["committee", "member"])])];
        let day = || Later { day: Some("2028-07-01".into()), blocks: more(), ..Default::default() };
        let event = || Later { event: Some("The club is registered".into()), by: vec!["committee".into()], needed: json!(1), blocks: more(), ..Default::default() };
        assert_eq!((looked(day()), looked(event())), Default::default());
        for (step, within, says) in [
            (Later::default(), "", "Say what it waits for"),
            (Later { people: Some(9), ..day() }, "", "Say what it waits for"),
            (Later { day: Some("July".into()), ..day() }, "", "Say the day it comes."),
            (Later { day: Some("2026-07-01".into()), ..day() }, "", "Say a day that is still to come."),
            (Later { day: None, people: Some(1), ..day() }, "", "Say how many people"),
            (Later { event: Some(" ".into()), ..event() }, "", "Say what has to happen."),
            (Later { event: Some("Two\nlines".into()), ..event() }, "", team_rules::EVENT_SHAPE),
            (Later { by: Vec::new(), ..event() }, "", "Say who confirms"),
            (Later { by: vec!["member".into()], ..event() }, "", "does not change the rules before this comes"),
            (Later { needed: Value::Null, ..event() }, "", "Say how many of them confirm it"),
            (Later { first: Some(First { role: "committee".into(), at_least: 0 }), ..day() }, "", "Say how many people hold that role first."),
            (Later { first: Some(First { role: "board".into(), at_least: 1 }), ..day() }, "", WHICH_ROLE),
            (Later { blocks: Vec::new(), ..day() }, "", "Say what changes then."),
            (Later { blocks: vec![decision("change_agreement", &[(json!("two_thirds"), &["board"])])], ..day() }, "", WHICH_ROLE),
            (Later { blocks: vec![a_role("new_one", "board")], ..day() }, "role.new_one", "This is for the whole agreement."),
            (Later { gone: vec!["objection".into()], ..day() }, "objection", "can't take this out"),
            (Later { words: vec![WordsOut { heading: None, text: "The fee is [amount].".into(), step: None, comes: None }], ..day() }, "words", "amount"),
        ] {
            let (at, why) = looked(step.clone());
            assert!(at == within && why.contains(says), "{step:?}: {at} {why}");
        }
        // Steps are last, each once, and in the order they come.
        let wrong = |blocks: Vec<Block>| look_new("Acme", None, &did(1), &blocks, NOW).missing.into_iter().next().map(|one| one.says).unwrap_or_default();
        let mut first = club.clone();
        first.insert(1, later("one", day()));
        assert!(wrong(first).contains("comes after everything else"));
        assert!(wrong([club.clone(), vec![later("one", day()), later("one", day())]].concat()).contains("on the page twice"));
        let sooner = Later { day: Some("2028-01-01".into()), blocks: vec![decision("add_member", &[(json!(2), &["committee", "member"])])], ..Default::default() };
        assert!(wrong([club.clone(), vec![later("one", day()), later("two", sooner)]].concat()).contains("needs a later day"));
        // Nothing else than a step is in its block.
        assert!(wrong([club.clone(), vec![Block { text: Some("More".into()), ..later("one", day()) }]].concat()).contains("does not know this block"));
        // And no rule holds until a day beside one.
        let mut ends = club.clone();
        block(&mut ends, "objection").answers.insert("ends.objection".into(), json!({ "until": "2027-06-30" }));
        ends.push(later("one", day()));
        assert!(wrong(ends).contains("holds until a day"));
    }
}
