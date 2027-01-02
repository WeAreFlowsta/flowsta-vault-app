//! Joining a team by asking, through a link the team gave out.
//!
//! Someone who may let people in makes a link. The link is a short code:
//! from it come the id a sealed description of the team is kept under at
//! Flowsta, and the key that opens it, so the server holds bytes it
//! cannot read. The description says what the team is called, how it
//! works, what a person who joins could do, and whom to ask. It names
//! nobody else in the team and no device.
//!
//! A person who opens the link reads that and asks to join. The ask is
//! signed by them and left in the mailbox for the few people the link
//! names. A Vault keeps an ask only when it reads the team's history
//! itself and finds that the link was made by someone who may let people
//! in, under the agreement in force, and has not run out; that this
//! identity may let people in; and that the asker is not in the team and
//! not blocked. An ask changes nothing: letting someone in is adding a
//! member, proposed and signed like any other, and counted as the
//! agreement says. The asker's Vault signs the invite that follows
//! without asking again, when it is for the team and the agreement they
//! were shown.

use crate::commands::AppState;
use crate::team_home::Taken;
use crate::team_words::{AboutOut, NamedOut, Said, WordsOut};
use flowsta_teams as teams;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::Arc;

/// The mail an ask travels as, and the mail that says it was declined.
pub(crate) const KIND: &str = "team-join-ask";
pub(crate) const NO_KIND: &str = "team-join-no";
/// The mail a person's own joining travels as, where the team's
/// agreement lets anyone with the link join.
pub(crate) const OPEN_KIND: &str = "team-join-open";
/// A person's own joining is carried into the team's history within this long, or not at all.
const JOIN_OPEN_MS: u64 = 2 * DAY_MS;
/// The private records: a link its maker keeps, an ask someone who may
/// let people in keeps, and an ask the asker keeps.
const LINK_ENTRY: &str = "team_join_link";
const ASK_ENTRY: &str = "team_join_ask";
const ASKED_ENTRY: &str = "team_join_asked";

/// The longest a link works, whatever the agreement says: Flowsta keeps
/// one for this many days and no more.
pub(crate) const LINK_DAYS_MOST: u64 = 90;
const DAY_MS: u64 = 24 * 60 * 60 * 1000;
/// The most people a link names to ask.
const MAX_ASKED: usize = 5;
/// The most asks kept for one team.
const MAX_HELD: usize = 50;
/// The longest an ask is shown and can be answered, whatever the
/// agreement says. How long it is in a team is [`ask_open_ms`].
const ASK_OPEN_MOST_MS: u64 = 90 * DAY_MS;
/// How far ahead of this device's clock a time may be.
const AHEAD_MS: u64 = 10 * 60 * 1000;
/// A person's ask is not replaced by a newer one sooner than this.
const AGAIN_AFTER_MS: u64 = 60 * 60 * 1000;
/// The letters a code is written in: none that is mistaken for another.
const LETTERS: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
/// A code's length: 20 letters of 32, 100 bits.
const CODE_LETTERS: usize = 20;
/// The most a sealed description may be, and the most sentences in one.
const MAX_BODY: usize = 48_000;
const MAX_SENTENCES: usize = 80;

/// One sentence of how the team works, as its description carries it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Says {
    pub id: String,
    pub says: String,
}

/// What a link's description holds.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Described {
    pub team: String,
    pub title: String,
    #[serde(default)]
    pub is_a: Option<String>,
    pub sentences: Vec<Says>,
    /// The roles a person who joins is given.
    pub roles: Vec<String>,
    /// The agreement in force when the link was made.
    pub agreement: String,
    /// The people an ask is left for.
    pub ask: Vec<String>,
    pub ends: u64,
    /// The maker's signature over [`link_text`].
    pub signed: Value,
    /// The team's agreement lets anyone with this link join by
    /// themselves. The team's own history decides; this only says which
    /// button the page shows.
    #[serde(default)]
    pub anyone: bool,
    /// How many days the team's agreement has an ask wait for an answer.
    /// The people asked go by the agreement itself; this tells the asker
    /// when theirs is over.
    #[serde(default)]
    pub ask_days: Option<u32>,
    /// The words the team's people wrote beside its rules.
    #[serde(default)]
    pub words: Vec<WordsOut>,
    /// What each role is there for, in their words.
    #[serde(default)]
    pub about: Vec<AboutOut>,
    /// Who the agreement names to take over, or to settle a tie.
    #[serde(default)]
    pub named: Vec<NamedOut>,
}

impl Described {
    /// The hash of everything it says about the team.
    fn said(&self) -> String {
        said_hash(&self.title, self.is_a.as_deref(), &self.sentences, &Beside { words: &self.words, about: &self.about, named: &self.named })
    }
}

/// A link as its maker keeps it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Link {
    team: String,
    code: String,
    /// What ends it early at Flowsta.
    token: String,
    agreement: String,
    at: u64,
    ends: u64,
    /// Ended here, and Flowsta has not been told yet: it is told again each round.
    #[serde(default)]
    ended: bool,
}

/// An ask as someone who may let people in keeps it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Ask {
    pub team: String,
    /// The link it came through: its id, what it gives, and its maker's signature.
    pub link: String,
    pub roles: Vec<String>,
    pub agreement: String,
    pub ends: u64,
    pub said: String,
    /// The hash of the people the link's asks go to.
    pub asks: String,
    pub link_signed: Value,
    /// The asker's signature over [`ask_text`].
    pub signed: Value,
    /// Answered here (let in, or declined). Kept, unseen, until it is too
    /// old to be shown, so the same ask sent again is not shown again.
    #[serde(default)]
    pub done: bool,
}

/// An ask as the asker keeps it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Asked {
    team: String,
    title: String,
    agreement: String,
    sentences: Vec<Says>,
    /// The roles the link said a person who joins is given.
    #[serde(default)]
    roles: Vec<String>,
    asked: Vec<String>,
    at: u64,
    /// "asked", "joining", "declined", "entering", or "differs": they are
    /// in, and the team's agreement says something else than the link did.
    state: String,
    /// How many days the link said an ask waits for an answer.
    #[serde(default)]
    ask_days: Option<u32>,
    #[serde(default)]
    words: Vec<WordsOut>,
    #[serde(default)]
    about: Vec<AboutOut>,
    #[serde(default)]
    named: Vec<NamedOut>,
    /// What the link said the team calls itself.
    #[serde(default)]
    is_a: Option<String>,
}

/// How long an ask is shown and can be answered under these rules.
fn ask_open_ms(rules: &teams::Rules) -> u64 {
    (u64::from(rules.lengths.join_ask_days()) * DAY_MS).min(ASK_OPEN_MOST_MS)
}

impl Asked {
    /// The ask as it starts, from what the link said.
    fn of(described: &Described, at: u64, state: &str) -> Asked {
        Asked { team: described.team.clone(), title: described.title.clone(), agreement: described.agreement.clone(), sentences: described.sentences.clone(), roles: described.roles.clone(), asked: described.ask.clone(), at, state: state.into(), ask_days: described.ask_days, words: described.words.clone(), about: described.about.clone(), named: described.named.clone(), is_a: described.is_a.clone() }
    }

    /// Whether the team's agreement says what the link said, all of it.
    fn is_said_by(&self, rules: &teams::Rules, said: &Said) -> bool {
        self.title == rules.title && self.is_a == rules.is_a && self.sentences == says_of(said) && crate::team_words::same_words(&self.words, &said.words) && self.about == said.about && self.named == said.named
    }

    /// Whether the role the link said is the one its agreement has anyone
    /// with the link join as, where it does.
    fn joins_as(&self, rules: &teams::Rules) -> bool {
        rules.join_open.as_ref().is_none_or(|role| self.roles == [role.clone()])
    }

    /// True once the ask has waited as long as the link said one does.
    fn over(&self, now: u64) -> bool {
        let days = self.ask_days.unwrap_or_else(|| teams::Lengths::default().join_ask_days());
        now.saturating_sub(self.at) > (u64::from(days) * DAY_MS).min(ASK_OPEN_MOST_MS)
    }
}

/// What a link's maker signs: the team, the link, what it gives, when it
/// ends, the hash of what the description says about the team, and the
/// hash of the people its asks go to.
#[allow(clippy::too_many_arguments)]
pub(crate) fn link_text(team: &str, link: &str, agreement: &str, roles: &[String], ends: u64, said: &str, asks: &str, by: &str, at: u64) -> String {
    format!("Flowsta team: a link to ask to join\nteam: {team}\nlink: {link}\nagreement: {agreement}\nroles: {}\nends: {ends}\nsays: {said}\nasks: {asks}\nby: {by}\nat: {at}", roles.join(","))
}

/// The hash of the people a link's asks go to, in any order.
pub(crate) fn asks_hash(people: &[String]) -> String {
    let mut people: Vec<&str> = people.iter().map(String::as_str).collect();
    people.sort_unstable();
    people.dedup();
    hex::encode(Sha256::digest(people.join("\n").as_bytes()))
}

/// What an asker signs.
pub(crate) fn ask_text(team: &str, link: &str, by: &str, at: u64) -> String {
    format!("Flowsta team: asking to join\nteam: {team}\nlink: {link}\nby: {by}\nat: {at}")
}

/// What someone who declines signs: it names the one ask it answers.
pub(crate) fn no_text(team: &str, asker: &str, asked_at: u64, by: &str, at: u64) -> String {
    format!("Flowsta team: not let in\nteam: {team}\nasker: {asker}\nasked: {asked_at}\nby: {by}\nat: {at}")
}

fn says_of(said: &Said) -> Vec<Says> {
    said.sentences.iter().map(|sentence| Says { id: sentence.id.clone(), says: sentence.says.clone() }).collect()
}

/// The words of a link or a kept ask, each that comes with a step with what
/// the link itself says of when.
fn words_shown(words: &[WordsOut], sentences: &[Says]) -> Vec<WordsOut> {
    crate::team_words::with_comes(words, |id| sentences.iter().find(|one| one.id == id).map(|one| one.says.as_str()))
}

/// What a description says beside the sentences.
pub(crate) struct Beside<'a> {
    pub words: &'a [WordsOut],
    pub about: &'a [AboutOut],
    pub named: &'a [NamedOut],
}

/// The hash of what a description says about the team: its name, what it
/// calls itself, each sentence, and what is beside them, in order.
pub(crate) fn said_hash(title: &str, is_a: Option<&str>, sentences: &[Says], beside: &Beside) -> String {
    let mut hasher = Sha256::new();
    for part in [title, is_a.unwrap_or("")] {
        hasher.update((part.len() as u64).to_be_bytes());
        hasher.update(part.as_bytes());
    }
    for sentence in sentences {
        for part in [&sentence.id, &sentence.says] {
            hasher.update((part.len() as u64).to_be_bytes());
            hasher.update(part.as_bytes());
        }
    }
    // Each list with its length, so that one never reads as another.
    let Beside { words, about, named } = beside;
    if !words.is_empty() || !about.is_empty() || !named.is_empty() {
        let lists: [Vec<&str>; 3] = [
            // Words that come later are marked with the step they come with.
            words.iter().flat_map(|one| [one.heading.as_deref().map_or("none", |_| "heading"), one.heading.as_deref().unwrap_or(""), &one.text].into_iter().chain(one.step.iter().flat_map(|step| ["step", step]))).collect(),
            about.iter().flat_map(|one| [one.role.as_str(), &one.says]).collect(),
            named.iter().flat_map(|one| [one.what.as_str(), &one.who]).collect(),
        ];
        for list in lists {
            hasher.update((list.len() as u64).to_be_bytes());
            for part in list {
                hasher.update((part.len() as u64).to_be_bytes());
                hasher.update(part.as_bytes());
            }
        }
    }
    hex::encode(hasher.finalize())
}

/// A code as a person types it, made plain: its letters only, in capitals.
/// `None` when it is not a code.
pub(crate) fn plain_code(typed: &str) -> Option<String> {
    let code: String = typed.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect();
    (code.len() == CODE_LETTERS && code.bytes().all(|b| LETTERS.contains(&b))).then_some(code)
}

/// A code as it is shown: four groups of five.
pub(crate) fn shown_code(code: &str) -> String {
    code.as_bytes().chunks(5).map(|group| String::from_utf8_lossy(group).to_string()).collect::<Vec<_>>().join("-")
}

fn new_code() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; CODE_LETTERS];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    // 32 letters: each byte's low five bits choose one, evenly.
    bytes.iter().map(|byte| LETTERS[(byte & 31) as usize] as char).collect()
}

/// The id a code's description is kept under, and the key that opens it.
pub(crate) fn id_and_key(code: &str) -> (String, [u8; 32]) {
    let id = hex::encode(&Sha256::digest(format!("flowsta-team-join:id:{code}").as_bytes())[..20]);
    let key: [u8; 32] = Sha256::digest(format!("flowsta-team-join:key:{code}").as_bytes()).into();
    (id, key)
}

/// The key of a link anyone joins through, worked out from its code:
/// whoever has the code signs their own joining with it, and the team's
/// history holds the other half ([`link_key`]).
fn link_signer(code: &str) -> ed25519_dalek::SigningKey {
    let seed: [u8; 32] = Sha256::digest(format!("flowsta-team-join:open:{code}").as_bytes()).into();
    ed25519_dalek::SigningKey::from_bytes(&seed)
}

/// The half of a link's key that the team's history holds, as it writes it.
pub(crate) fn link_key(code: &str) -> String {
    hex::encode(link_signer(code).verifying_key().to_bytes())
}

/// The link the operating system opens the Vault with.
pub(crate) fn url_of(code: &str) -> String {
    format!("flowsta://teams/v1?join={code}")
}

fn seal(key: &[u8; 32], plain: &[u8]) -> Result<Vec<u8>, String> {
    use aes_gcm::aead::Aead;
    use rand::RngCore;
    let mut nonce = [0u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    let cipher = <aes_gcm::Aes256Gcm as aes_gcm::KeyInit>::new_from_slice(key).map_err(|e| e.to_string())?;
    let sealed = cipher.encrypt(aes_gcm::Nonce::from_slice(&nonce), plain).map_err(|_| "The link could not be made.".to_string())?;
    Ok([nonce.as_slice(), &sealed].concat())
}

/// The roles whose holders let people in: the ones the agreement names,
/// or, where it names none, every role that may add members.
pub(crate) fn let_in_roles(rules: &teams::Rules) -> Vec<String> {
    match &rules.join {
        Some(roles) => roles.clone(),
        None => rules.roles.iter().filter(|(_, may)| may.contains(&teams::May::AddMember)).map(|(role, _)| role.clone()).collect(),
    }
}

/// True when `did` is a person in the team who may let people in.
pub(crate) fn lets_in(state: &teams::State, did: &str) -> bool {
    let roles = let_in_roles(&state.rules);
    !state.ended && state.person(did).is_some_and(|member| member.roles.iter().any(|role| roles.contains(role)) && state.rules.may_of(&member.roles).contains(&teams::May::AddMember))
}

/// The role a person who joins by asking is given: "member" where the
/// team has one, or else the role that may do the least, one with no say
/// in running the team before one that has.
pub(crate) fn joiners_role(rules: &teams::Rules) -> Option<String> {
    if rules.has_role("member") {
        return Some("member".into());
    }
    let has_a_say = |role: &String, may: &[teams::May]| may.iter().any(|power| teams::COUNTED.contains(power)) || rules.all_paths().iter().any(|(_, path)| path.roles().contains(role));
    rules.roles.iter().min_by_key(|(role, may)| (has_a_say(role, may), may.len() + rules.app_may(role).len(), role.clone())).map(|(role, _)| role.clone())
}

fn valid_did(did: &str) -> bool {
    did.len() <= 128 && flowsta_agreements::did_key(did).is_some()
}

/// A description that reads: sizes kept, the maker's signature holding
/// over what it says, and not run out. Gives the maker and when it was made.
pub(crate) fn reads(described: &Described, link: &str, now: u64) -> Result<(String, u64), String> {
    let sized = described.team.len() <= 128
        && described.title.chars().count() <= 200
        && described.is_a.as_ref().is_none_or(|word| word.chars().count() <= 80)
        && described.sentences.len() <= MAX_SENTENCES
        && described.sentences.iter().all(|sentence| sentence.id.len() <= 80 && sentence.says.chars().count() <= 600)
        && (1..=4).contains(&described.roles.len())
        && described.roles.iter().chain(described.about.iter().map(|one| &one.role)).all(|role| (1..=64).contains(&role.len()) && role.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_'))
        && described.agreement.len() <= 128
        && (1..=MAX_ASKED).contains(&described.ask.len())
        && described.ask.iter().all(|did| valid_did(did))
        && described.about.len() <= MAX_SENTENCES
        && described.about.iter().all(|one| one.says.chars().count() <= 200)
        && described.named.len() <= 2
        && described.named.iter().all(|one| ["takes_over", "settles_ties"].contains(&one.what.as_str()) && valid_did(&one.who));
    // What a link's maker wrote is shown, so nothing in it may hide.
    let seen = [Some(&described.title), described.is_a.as_ref()].into_iter().flatten().all(|text| crate::team_rules::plain_title(text))
        && described.sentences.iter().all(|sentence| !sentence.says.chars().any(char::is_control) && !crate::team_words::hidden(&sentence.says))
        && described.about.iter().all(|one| crate::team_rules::plain_title(&one.says))
        && crate::team_words::problem(&described.words).is_none();
    if !sized || !seen {
        return Err("This link does not read.".into());
    }
    let signature = teams::Signature::from_value(&described.signed)?;
    let (by, at) = (signature.signer.clone(), signature.at);
    if !described.ask.contains(&by) {
        return Err("This link does not read.".into());
    }
    if at > now + AHEAD_MS || described.ends > at.saturating_add(LINK_DAYS_MOST * DAY_MS) || now >= described.ends {
        return Err("This link is no longer open.".into());
    }
    let said = described.said();
    signature.holds(&link_text(&described.team, link, &described.agreement, &described.roles, described.ends, &said, &asks_hash(&described.ask), &by, at), &flowsta_certificates::NoRecords)?;
    Ok((by, at))
}

async fn all<T: serde::de::DeserializeOwned>(state: &Arc<AppState>, entry: &str) -> Result<Vec<(T, String)>, String> {
    Ok(crate::sealed::sealed_list_inner(state)
        .await?
        .into_iter()
        .filter(|item| item.entry_type == entry)
        .filter_map(|item| serde_json::from_value::<T>(item.body).ok().map(|kept| (kept, item.action_hash)))
        .collect())
}

async fn keep<T: Serialize>(state: &Arc<AppState>, entry: &str, key: &str, kept: &T, at: Option<&String>) -> Result<(), String> {
    let body = serde_json::to_value(kept).map_err(|e| e.to_string())?;
    let now = crate::agreements::now_ms();
    match at {
        Some(action_hash) => crate::sealed::sealed_replace_inner(state, action_hash, entry.to_string(), body, Vec::new(), now).await.map(|_| ()),
        None => crate::sealed::sealed_store_spec(state, crate::sealed::StoreSpec { entry_type: entry.to_string(), body, refs: Vec::new(), created_at: now, id: Some(format!("{entry}:{key}")), updated_at: Some(now), deleted: false }, None).await.map(|_| ()),
    }
}

/// A team's link as a page shows it to someone who may let people in.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct LinkOut {
    /// The code, in groups, to read out or type.
    pub code: String,
    /// The link that opens a Vault on it.
    pub url: String,
    pub ends: u64,
}

fn link_out(link: &Link) -> LinkOut {
    LinkOut { code: shown_code(&link.code), url: url_of(&link.code), ends: link.ends }
}

/// The link this identity made for a team, while it works: not run out,
/// and made under the agreement in force.
async fn live_link(state: &Arc<AppState>, team: &str, agreement: &str) -> Result<Option<(Link, String)>, String> {
    let now = crate::agreements::now_ms();
    Ok(all::<Link>(state, LINK_ENTRY).await?.into_iter().find(|(link, _)| link.team == team && link.agreement == agreement && now < link.ends && !link.ended))
}

/// True when Flowsta has ended the link, or no longer has it.
async fn end_at_flowsta(link: &Link) -> bool {
    let (id, _) = id_and_key(&link.code);
    match crate::delivery::post_mail("link/end", json!({ "id": id, "token": link.token })).await {
        Ok(_) => true,
        Err(why) => {
            log::info!("[team join] a link was not ended at Flowsta (it stops working here all the same, and Flowsta is told again): {}", why.chars().take(120).collect::<String>());
            !why.starts_with("api_unreachable")
        }
    }
}

/// Ends one link: it stops working here at once. When Flowsta cannot be
/// told now, the link is kept as ended and Flowsta is told on a later round.
///
/// `in_history`: the team's history still holds it open, or may yet (the
/// change that opens it waits). The record is then kept as ended, so a
/// later round ends it there too.
async fn end_one(state: &Arc<AppState>, link: &Link, action_hash: &str, in_history: bool) -> Result<(), String> {
    let (id, _) = id_and_key(&link.code);
    if (end_at_flowsta(link).await || crate::agreements::now_ms() >= link.ends) && !in_history {
        return crate::sealed::sealed_delete_inner(state, action_hash).await.map(|_| ());
    }
    if link.ended {
        return Ok(());
    }
    keep(state, LINK_ENTRY, &format!("{}:{id}", link.team), &Link { ended: true, ..link.clone() }, Some(&action_hash.to_string())).await
}

/// Ends a link in the team's history, where it is one anyone joins
/// through and this identity may: from there on nobody joins with it.
/// True while the history still holds it open, or may yet: the change
/// that opens it waits to be made.
async fn end_in_history(state: &Arc<AppState>, team: &str, key: &str) -> bool {
    let Ok((me, _, _, pieces, record)) = crate::team_home::open_team(state, team).await else { return false };
    let waiting = pieces.waiting(&record);
    let opening = waiting.iter().any(|(have, _)| matches!(&have.act, teams::Act::OpenLink { key: of, .. } if of == key));
    if !record.state.links.iter().any(|open| open.key == key) {
        return opening;
    }
    // Only one this identity signed: written in its name by somebody else, or
    // left without its signature, it never ends the link.
    if waiting.iter().any(|(have, _)| have.by == me && matches!(&have.act, teams::Act::EndLink { key: of } if of == key) && crate::team_home::has_signed(&record.state, have, &me, &pieces.signatures)) {
        return true;
    }
    if let Err(why) = crate::team_home::propose(state, team, json!({ "act": "end_link", "key": key }), None).await {
        log::info!("[team join] a link was not ended in the team's history: {}", why.chars().take(120).collect::<String>());
        return true;
    }
    // Placed at once where one person ends it; read again to know.
    crate::team_home::open_team(state, team).await.is_ok_and(|(_, _, _, _, record)| record.state.links.iter().any(|open| open.key == key))
}

/// Ends the links this identity made for a team, and, where it may let
/// people in, every link the team's history holds open: whoever made
/// one may be gone.
pub(crate) async fn end(state: &Arc<AppState>, team: &str) -> Result<(), String> {
    for (link, action_hash) in all::<Link>(state, LINK_ENTRY).await?.into_iter().filter(|(link, _)| link.team == team) {
        let in_history = end_in_history(state, team, &link_key(&link.code)).await;
        end_one(state, &link, &action_hash, in_history).await?;
    }
    if let Ok((me, _, _, _, record)) = crate::team_home::open_team(state, team).await {
        if lets_in(&record.state, &me) {
            for open in &record.state.links {
                end_in_history(state, team, &open.key).await;
            }
        }
    }
    Ok(())
}

/// Makes a team's link, in place of any this identity made before.
pub(crate) async fn make(state: &Arc<AppState>, team: &str) -> Result<LinkOut, String> {
    let (me, _, _, pieces, record) = crate::team_home::open_team(state, team).await?;
    let team_state = &record.state;
    if !lets_in(team_state, &me) {
        return Err("Only someone who may add people to this team can make its link.".into());
    }
    let rules = &team_state.rules;
    // Where anyone with the link joins by themselves, the role is the one the agreement names for that.
    let anyone = rules.join_open.is_some();
    let role = rules.join_open.clone().or_else(|| joiners_role(rules)).ok_or("This team has no role to give.")?;
    let mine = team_state.person(&me).map(|member| member.roles.clone()).unwrap_or_default();
    if !rules.covered(&[role.as_str()], &mine) {
        return Err("You cannot give the role a person who joins would hold.".into());
    }
    let earlier = all::<Link>(state, LINK_ENTRY).await?.into_iter().filter(|(link, _)| link.team == team).collect::<Vec<_>>();
    // The maker first, then others who may let people in, a few at most.
    let mut ask = vec![me.clone()];
    ask.extend(team_state.members.iter().filter(|member| member.kind == teams::Kind::Person && member.did != me && lets_in(team_state, &member.did)).map(|member| member.did.clone()).take(MAX_ASKED - 1));
    let everything = crate::team_home::current_agreement(&pieces, &record).and_then(|document| crate::team_words::said(&document, Some(&crate::team_words::Stands::of(team_state)))).ok_or("This team's agreement holds something Flowsta Vault cannot show, so there is no link to join it with. Invite people instead.")?;
    let sentences = says_of(&everything);
    // Whoever opens the link reads all of how the team works, or there is no link.
    if sentences.len() > MAX_SENTENCES {
        return Err("This team's agreement is too long to describe in a link. Invite people instead.".into());
    }
    let code = new_code();
    let (id, key) = id_and_key(&code);
    let at = crate::agreements::now_ms();
    let days = u64::from(rules.lengths.join_link_days()).min(LINK_DAYS_MOST);
    let ends = at + days * DAY_MS;
    let roles = vec![role];
    let said = said_hash(&rules.title, rules.is_a.as_deref(), &sentences, &Beside { words: &everything.words, about: &everything.about, named: &everything.named });
    let signed = crate::team_home::sign_in(state, team_state, &me, &link_text(team, &id, &rules.hash, &roles, ends, &said, &asks_hash(&ask), &me, at), at)?;
    let described = Described { team: team.to_string(), title: rules.title.clone(), is_a: rules.is_a.clone(), sentences, roles, agreement: rules.hash.clone(), ask, ends, signed: signed.to_value(), anyone, ask_days: Some(rules.lengths.join_ask_days()), words: everything.words, about: everything.about, named: everything.named };
    let plain = serde_json::to_vec(&described).map_err(|e| e.to_string())?;
    if plain.len() > MAX_BODY {
        return Err("This team's agreement is too long to describe in a link. Invite people instead.".into());
    }
    let mut token = [0u8; 32];
    {
        use rand::RngCore;
        rand::rngs::OsRng.fill_bytes(&mut token);
    }
    let token = hex::encode(token);
    use base64::Engine as _;
    let body = base64::engine::general_purpose::STANDARD.encode(seal(&key, &plain)?);
    crate::delivery::post_mail("link", json!({ "body": body, "id": id, "days": days, "end": hex::encode(Sha256::digest(token.as_bytes())) }))
        .await
        .map_err(|why| if why.starts_with("api_unreachable") { "The link could not be made: Flowsta could not be reached. Try again when you are online.".to_string() } else { format!("The link could not be made ({}).", why.chars().take(80).collect::<String>()) })?;
    let link = Link { team: team.to_string(), code, token, agreement: rules.hash.clone(), at, ends, ended: false };
    keep(state, LINK_ENTRY, &format!("{team}:{id}"), &link, None).await?;
    for (old, action_hash) in &earlier {
        let in_history = end_in_history(state, team, &link_key(&old.code)).await;
        end_one(state, old, action_hash, in_history).await?;
    }
    // The team's history is told of the link: counted as adding someone
    // is, so it may wait for others to sign.
    if anyone {
        if let Err(why) = crate::team_home::propose(state, team, json!({ "act": "open_link", "key": link_key(&link.code), "until": ends }), None).await {
            // Not in the history: the link is taken back, so nobody opens one that lets nobody in.
            if let Some((_, action_hash)) = all::<Link>(state, LINK_ENTRY).await?.into_iter().find(|(have, _)| have.team == team && have.code == link.code) {
                let _ = end_one(state, &link, &action_hash, false).await;
            }
            return Err(why);
        }
    }
    Ok(link_out(&link))
}

/// What a person sees when they open a link.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct LookOut {
    pub team: String,
    pub title: String,
    pub is_a: Option<String>,
    pub sentences: Vec<Says>,
    pub words: Vec<WordsOut>,
    pub about: Vec<AboutOut>,
    pub named: Vec<NamedOut>,
    pub roles: Vec<String>,
    pub by: String,
    pub ends: u64,
    /// "open", "asked", "joining", "declined" or "member".
    pub state: String,
    /// Anyone with the link joins by themselves: nobody lets them in.
    pub anyone: bool,
}

async fn fetch(code: &str) -> Result<(String, Described, String), String> {
    let (id, key) = id_and_key(code);
    let answer = crate::delivery::get_mail(&format!("link/{id}")).await.map_err(|why| {
        if why.starts_with("api_unreachable") {
            "Flowsta could not be reached to open this link. Try again when you are online.".to_string()
        } else {
            "This link is no longer open.".to_string()
        }
    })?;
    use base64::Engine as _;
    // An ended link is kept at Flowsta with nothing in it.
    if answer.get("body").and_then(Value::as_str).is_some_and(str::is_empty) {
        return Err("This link is no longer open.".into());
    }
    let sealed = answer.get("body").and_then(Value::as_str).filter(|body| body.len() <= MAX_BODY * 2).and_then(|body| base64::engine::general_purpose::STANDARD.decode(body).ok()).ok_or("This link does not read.")?;
    let plain = crate::delivery::open_link(&key, &sealed).ok_or("This link does not read.")?;
    let described: Described = serde_json::from_slice(&plain).map_err(|_| "This link does not read.".to_string())?;
    let (by, _) = reads(&described, &id, crate::agreements::now_ms())?;
    Ok((id, described, by))
}

/// Opens a link's description, for the page that shows it.
pub(crate) async fn look(state: &Arc<AppState>, code: &str) -> Result<LookOut, String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let code = plain_code(code).ok_or("That is not a team's code. It is 20 letters and numbers.")?;
    let (_, described, by) = fetch(&code).await?;
    let member = crate::team_home::is_in(state, &me, &described.team).await?;
    let asked = all::<Asked>(state, ASKED_ENTRY).await?.into_iter().map(|(asked, _)| asked).find(|asked| asked.team == described.team);
    let state_now = match (member, asked) {
        (true, _) => "member".to_string(),
        // A joining that did not go through in its time can be tried again.
        (false, Some(asked)) if asked.state == "entering" && crate::agreements::now_ms().saturating_sub(asked.at) > JOIN_OPEN_MS => "open".to_string(),
        (false, Some(asked)) => asked.state,
        (false, None) => "open".to_string(),
    };
    let words = words_shown(&described.words, &described.sentences);
    Ok(LookOut { team: described.team, title: described.title, is_a: described.is_a, sentences: described.sentences, words, about: described.about, named: described.named, roles: described.roles, by, ends: described.ends, state: state_now, anyone: described.anyone })
}

/// Asks to join the team a link is for. Gives how many people were asked.
pub(crate) async fn ask(state: &Arc<AppState>, code: &str) -> Result<usize, String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let code = plain_code(code).ok_or("That is not a team's code. It is 20 letters and numbers.")?;
    let (id, described, _) = fetch(&code).await?;
    if crate::team_home::is_in(state, &me, &described.team).await? {
        return Err("You are in this team already.".into());
    }
    if described.ask.contains(&me) {
        return Err("This link is your own.".into());
    }
    let at = crate::agreements::now_ms();
    let signed = crate::team_home::sign_as(state, &me, &ask_text(&described.team, &id, &me, at), at)?;
    let said = described.said();
    let mail = json!({
        "mail": crate::delivery::MAIL_FORMAT, "kind": KIND, "team": described.team, "link": id, "roles": described.roles, "agreement": described.agreement,
        "ends": described.ends, "said": said, "asks": asks_hash(&described.ask), "link_signed": described.signed, "signed": signed.to_value(),
    })
    .to_string()
    .into_bytes();
    let mut left = 0;
    for person in &described.ask {
        match crate::delivery::leave(person, &mail).await {
            Ok(_) => left += 1,
            Err(why) => log::info!("[team join] an ask to join was not left in the mailbox: {}", why.chars().take(120).collect::<String>()),
        }
    }
    if left == 0 {
        return Err("It could not be sent. Try again in a moment.".into());
    }
    let held = all::<Asked>(state, ASKED_ENTRY).await?;
    let asked = Asked::of(&described, at, "asked");
    keep(state, ASKED_ENTRY, &described.team, &asked, held.iter().find(|(have, _)| have.team == described.team).map(|(_, action_hash)| action_hash)).await?;
    Ok(left)
}

/// Joins the team a link is for, where its agreement lets anyone with
/// the link join: this identity proposes and signs its own joining,
/// named by the link's key, and leaves it for the people the link names.
/// One of their Vaults carries it into the team's history by itself.
pub(crate) async fn join_now(state: &Arc<AppState>, code: &str) -> Result<usize, String> {
    use ed25519_dalek::Signer as _;
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let code = plain_code(code).ok_or("That is not a team's code. It is 20 letters and numbers.")?;
    let (_, described, _) = fetch(&code).await?;
    if crate::team_home::is_in(state, &me, &described.team).await? {
        return Err("You are in this team already.".into());
    }
    if described.ask.contains(&me) {
        return Err("This link is your own.".into());
    }
    if !described.anyone {
        return Err("This team lets people in one by one. Ask to join.".into());
    }
    // Named with the joining: the team knows this identity by it from then on.
    let keys = crate::phrase_keys::mine(state, &me).await?;
    let at = crate::agreements::now_ms();
    if all::<Asked>(state, ASKED_ENTRY).await?.iter().any(|(have, _)| have.team == described.team && have.state == "entering" && at.saturating_sub(have.at) <= JOIN_OPEN_MS) {
        return Err("You are joining this team already. It finishes by itself.".into());
    }
    let key = link_key(&code);
    let named = hex::encode(link_signer(&code).sign(teams::join_text(&described.team, &key, &me, &described.agreement).as_bytes()).to_bytes());
    let proposal = teams::Proposal::from_value(&json!({
        "format": teams::CHANGE_FORMAT, "team": described.team, "by": me, "at": at, "open_until": at + JOIN_OPEN_MS,
        "change": { "act": "join", "key": key, "signed": named, "agreement": described.agreement },
    }))?;
    let signature = crate::team_home::sign_coming_in(state, &me, &described.team, &proposal.hash(), keys, at)?;
    let mail = json!({ "mail": crate::delivery::MAIL_FORMAT, "kind": OPEN_KIND, "team": described.team, "proposal": proposal.to_value(), "signature": signature.to_value() }).to_string().into_bytes();
    let mut left = 0;
    for person in &described.ask {
        match crate::delivery::leave(person, &mail).await {
            Ok(_) => left += 1,
            Err(why) => log::info!("[team join] a joining was not left in the mailbox: {}", why.chars().take(120).collect::<String>()),
        }
    }
    if left == 0 {
        return Err("It could not be sent. Try again in a moment.".into());
    }
    let held = all::<Asked>(state, ASKED_ENTRY).await?;
    let asked = Asked::of(&described, at, "entering");
    keep(state, ASKED_ENTRY, &described.team, &asked, held.iter().find(|(have, _)| have.team == described.team).map(|(_, action_hash)| action_hash)).await?;
    Ok(left)
}

/// A person's own joining arrived in the mail: written into the home,
/// for the round to carry into the history, when the team's history has
/// that link open, the joining is theirs and holds, and they are not in
/// the team. It decides nothing: the team's own rules do, when it is placed.
pub(crate) async fn take_open(state: &Arc<AppState>, me: &str, mail: &Value) -> Result<Taken, String> {
    let (Some(team), Some(proposal), Some(signature)) = (
        mail.get("team").and_then(Value::as_str),
        mail.get("proposal").and_then(|proposal| teams::Proposal::from_value(proposal).ok()),
        mail.get("signature").and_then(|signature| teams::Signature::from_value(signature).ok()),
    ) else {
        return Ok(Taken::No);
    };
    let teams::Act::Join { key, signed, agreement } = &proposal.act else { return Ok(Taken::No) };
    let now = crate::agreements::now_ms();
    let Some(open_until) = proposal.open_until else { return Ok(Taken::No) };
    if proposal.team != team || signature.signer != proposal.by || proposal.by == me || proposal.at > now + AHEAD_MS || now > open_until || open_until > proposal.at.saturating_add(JOIN_OPEN_MS) {
        return Ok(Taken::No);
    }
    // A joining says nothing more than that: no words of a stranger's reach the team's pages.
    if proposal.note.is_some() || proposal.using.is_some() || proposal.rests_on.is_some() {
        return Ok(Taken::No);
    }
    // Its two signatures first, before anything is read for it: the
    // link's over this person joining, and the person's own, dated so
    // that the history would count it.
    let hash = proposal.hash();
    let (mut link, mut named) = ([0u8; 32], [0u8; 64]);
    if hex::decode_to_slice(key, &mut link).is_err() || hex::decode_to_slice(signed, &mut named).is_err() || !flowsta_certificates::signed_by(&link, &named, teams::join_text(team, key, &proposal.by, agreement).as_bytes()) {
        return Ok(Taken::No);
    }
    if signature.at > now + AHEAD_MS || signature.at > open_until || signature.at.saturating_add(flowsta_certificates::CLOCK_ALLOWANCE_MS) < proposal.at || signature.holds(&signature.agreed_text(team, &hash), &flowsta_certificates::NoRecords).is_err() {
        return Ok(Taken::No);
    }
    if crate::delivery::blocked(state).await?.iter().any(|(did, _)| *did == proposal.by) {
        return Ok(Taken::No);
    }
    let Some(held) = crate::team_home::held_all(state).await?.into_iter().map(|(held, _)| held).find(|held| held.team == team) else { return Ok(Taken::No) };
    let Ok(pieces) = crate::team_home::read(state, &held).await else { return Ok(Taken::NotYet) };
    let Ok(record) = pieces.read(team, &flowsta_certificates::NoRecords) else { return Ok(Taken::NotYet) };
    let Some(current) = held.current_by(&pieces, &record) else { return Ok(Taken::No) };
    let team_state = &record.state;
    if team_state.ended || team_state.person(me).is_none() || team_state.rules.join_open.is_none() || *agreement != team_state.rules.hash || team_state.member(&proposal.by).is_some() || team_state.turned_away.contains(&proposal.by) {
        log::info!("[team join] a joining was not taken: the team as it stands here does not take it");
        return Ok(Taken::No);
    }
    match team_state.links.iter().find(|open| open.key == *key) {
        Some(open) if now <= open.until => {}
        Some(_) => return Ok(Taken::No),
        // The link this identity made is not open in the history yet (it
        // waits for a signature, or has not arrived on this device): the
        // joining is kept for a later round. Any other link's is not.
        None => {
            let mine = all::<Link>(state, LINK_ENTRY).await?.into_iter().any(|(mine, _)| mine.team == team && !mine.ended && link_key(&mine.code) == *key);
            return Ok(if mine { Taken::NotYet } else { Taken::No });
        }
    }
    // By a device their recovery phrase vouches for, and not by another
    // phrase's key than the one they are known by.
    if let Err(why) = team_state.would_take(&proposal, &signature) {
        log::info!("[team join] a joining was not taken: {}", why);
        return Ok(Taken::No);
    }
    // So many joinings wait at once, one a person, and no more. One
    // that can no longer be placed is not counted.
    let waiting = pieces.waiting(&record);
    let live: Vec<&teams::Proposal> = waiting
        .iter()
        .map(|(have, _)| have)
        .filter(|have| matches!(&have.act, teams::Act::Join { key, .. } if team_state.links.iter().any(|open| open.key == *key)) && have.open_until.is_some_and(|until| now <= until) && team_state.member(&have.by).is_none())
        .collect();
    if !live.contains(&&proposal) && (live.iter().any(|have| have.by == proposal.by) || live.len() >= MAX_HELD) {
        return Ok(Taken::No);
    }
    match crate::phrase_keys::names_their_own(team_state, &signature).await {
        crate::phrase_keys::Theirs::Yes => {}
        crate::phrase_keys::Theirs::NotAsked => return Ok(Taken::NotYet),
        crate::phrase_keys::Theirs::Another => {
            log::info!("[team join] a joining was not taken: it names another recovery phrase's key than that person's");
            return Ok(Taken::No);
        }
    }
    if !pieces.proposals.contains(&proposal) {
        crate::team_home::write(state, &current, &crate::team_home::Piece::Proposal(proposal.clone())).await?;
    }
    if !crate::team_home::has_signed(team_state, &proposal, &signature.signer, &pieces.signatures) {
        crate::team_home::write(state, &current, &crate::team_home::Piece::Signature { proposal: hash, signature }).await?;
    }
    Ok(Taken::Yes)
}

/// Who asks and when, when the ask's two signatures hold: the asker's
/// over the ask, and the link maker's over the link. It needs nothing of
/// the team, so mail that fails it is dropped before any history is read.
pub(crate) fn signed_by(ask: &Ask, me: &str, now: u64) -> Result<(String, u64, String), String> {
    let signature = teams::Signature::from_value(&ask.signed)?;
    let (by, at) = (signature.signer.clone(), signature.at);
    if by == me {
        return Err("The asker is this identity.".into());
    }
    if now.saturating_sub(at) > ASK_OPEN_MOST_MS || at > now + AHEAD_MS {
        return Err("The ask is too old.".into());
    }
    signature.holds(&ask_text(&ask.team, &ask.link, &by, at), &flowsta_certificates::NoRecords)?;
    let made = teams::Signature::from_value(&ask.link_signed)?;
    if made.at > now + AHEAD_MS || ask.ends > made.at.saturating_add(LINK_DAYS_MOST * DAY_MS) || now >= ask.ends || at < made.at.saturating_sub(AHEAD_MS) {
        return Err("The link is no longer open.".into());
    }
    made.holds(&link_text(&ask.team, &ask.link, &ask.agreement, &ask.roles, ask.ends, &ask.said, &ask.asks, &made.signer, made.at), &flowsta_certificates::NoRecords)?;
    Ok((by, at, made.signer))
}

/// Who asks and when, when the ask holds for `me` in the team as it
/// stands: the link's maker may let people in and made it under the
/// agreement in force, `me` may let people in and can give what the link
/// gives, and the asker is not in the team.
pub(crate) fn holds(ask: &Ask, state: &teams::State, me: &str, now: u64) -> Result<(String, u64), String> {
    let (by, at, maker) = signed_by(ask, me, now)?;
    if now.saturating_sub(at) > ask_open_ms(&state.rules) {
        return Err("The ask has waited longer than the team's agreement has one wait.".into());
    }
    if state.ended || ask.team != state.team {
        return Err("The team has ended.".into());
    }
    if ask.agreement != state.rules.hash {
        return Err("The team's agreement has changed since the link was made.".into());
    }
    if !lets_in(state, &maker) {
        return Err("The link's maker may not let people in.".into());
    }
    let made = teams::Signature::from_value(&ask.link_signed)?;
    state.counts(&made, &link_text(&ask.team, &ask.link, &ask.agreement, &ask.roles, ask.ends, &ask.said, &ask.asks, &maker, made.at), &flowsta_certificates::NoRecords)?;
    if !lets_in(state, me) {
        return Err("This identity may not let people in.".into());
    }
    if state.members.iter().any(|member| member.did == by) {
        return Err("The asker is in the team already.".into());
    }
    let mine = state.person(me).map(|member| member.roles.clone()).unwrap_or_default();
    if ask.roles.is_empty() || !ask.roles.iter().all(|role| state.rules.has_role(role)) || !state.rules.covered(&ask.roles, &mine) || joiners_role(&state.rules).as_ref() != ask.roles.first() || ask.roles.len() != 1 {
        return Err("The link gives a role this identity cannot give.".into());
    }
    Ok((by, at))
}

fn at_of(ask: &Ask) -> u64 {
    teams::Signature::from_value(&ask.signed).map(|signature| signature.at).unwrap_or(0)
}

fn asker_of(ask: &Ask) -> Option<String> {
    teams::Signature::from_value(&ask.signed).ok().map(|signature| signature.signer)
}

/// An ask arrived in the mail: kept when it holds, dropped when not.
pub(crate) async fn take(state: &Arc<AppState>, me: &str, mail: &Value) -> Result<Taken, String> {
    let read = || -> Option<Ask> {
        let short = |key: &str, max: usize| mail.get(key).and_then(Value::as_str).filter(|text| !text.is_empty() && text.len() <= max).map(str::to_string);
        let roles: Vec<String> = mail.get("roles")?.as_array().filter(|roles| (1..=4).contains(&roles.len()))?.iter().map(|role| role.as_str().filter(|role| role.len() <= 64).map(str::to_string)).collect::<Option<_>>()?;
        Some(Ask {
            team: short("team", 128)?,
            link: short("link", 64)?,
            roles,
            agreement: short("agreement", 128)?,
            ends: mail.get("ends")?.as_u64()?,
            said: short("said", 64)?,
            asks: short("asks", 64)?,
            // Kept as the library writes a signature: nothing else rides along.
            link_signed: teams::Signature::from_value(mail.get("link_signed")?).ok()?.to_value(),
            signed: teams::Signature::from_value(mail.get("signed")?).ok()?.to_value(),
            done: false,
        })
    };
    let Some(ask) = read() else { return Ok(Taken::No) };
    let now = crate::agreements::now_ms();
    let (by, at, maker) = match signed_by(&ask, me, now) {
        Ok(read) => read,
        Err(why) => {
            log::info!("[team join] an ask to join was not kept: {}", why);
            return Ok(Taken::No);
        }
    };
    if crate::delivery::blocked(state).await?.iter().any(|(did, _)| *did == by) {
        return Ok(Taken::No);
    }
    let Some(held) = crate::team_home::held_all(state).await?.into_iter().map(|(held, _)| held).find(|held| held.team == ask.team) else { return Ok(Taken::No) };
    let Ok(pieces) = crate::team_home::read(state, &held).await else { return Ok(Taken::NotYet) };
    let Ok(record) = pieces.read(&ask.team, &flowsta_certificates::NoRecords) else { return Ok(Taken::NotYet) };
    if let Err(why) = holds(&ask, &record.state, me, now) {
        log::info!("[team join] an ask to join was not kept: {}", why);
        return Ok(Taken::No);
    }
    // A link this identity made and has ended, or replaced, takes no ask.
    if maker == me && !all::<Link>(state, LINK_ENTRY).await?.iter().any(|(link, _)| link.team == ask.team && !link.ended && id_and_key(&link.code).0 == ask.link) {
        return Ok(Taken::No);
    }
    let mut kept = all::<Ask>(state, ASK_ENTRY).await?;
    // An ask past its time can never be shown again: it goes.
    let open_ms = ask_open_ms(&record.state.rules);
    for (_, action_hash) in kept.iter().filter(|(have, _)| have.team == ask.team && now.saturating_sub(at_of(have)) > open_ms) {
        let _ = crate::sealed::sealed_delete_inner(state, action_hash).await;
    }
    kept.retain(|(have, _)| !(have.team == ask.team && now.saturating_sub(at_of(have)) > open_ms));
    let again = kept.iter().find(|(have, _)| have.team == ask.team && asker_of(have).as_deref() == Some(by.as_str()));
    // Only a newer ask takes the place of the one held: after an answer
    // any newer one (the same ask sent again is not), before it not within the hour.
    if again.is_some_and(|(have, _)| if have.done { at <= at_of(have) } else { at < at_of(have).saturating_add(AGAIN_AFTER_MS) }) {
        return Ok(Taken::No);
    }
    if again.is_none_or(|(have, _)| have.done) && kept.iter().filter(|(have, _)| have.team == ask.team && !have.done).count() >= MAX_HELD {
        return Ok(Taken::No);
    }
    // Answered asks are kept only so far: the oldest go first.
    if again.is_none() {
        let mut done: Vec<&(Ask, String)> = kept.iter().filter(|(have, _)| have.team == ask.team && have.done).collect();
        done.sort_by_key(|(have, _)| at_of(have));
        for (_, action_hash) in done.iter().take(done.len().saturating_sub(MAX_HELD - 1)) {
            let _ = crate::sealed::sealed_delete_inner(state, action_hash).await;
        }
    }
    keep(state, ASK_ENTRY, &format!("{}:{by}", ask.team), &ask, again.map(|(_, action_hash)| action_hash)).await?;
    // Kept for the team's page. Someone this person never dealt with
    // interrupts nobody: no notification.
    Ok(Taken::Yes)
}

/// An ask as a page shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct AskOut {
    pub by: String,
    pub roles: Vec<String>,
    /// The asker's own time.
    pub at: u64,
}

/// The asks this identity is shown for one team, newest first: those
/// that still hold as the team stands.
pub(crate) fn asks_out(kept: &[(Ask, String)], state: &teams::State, me: &str, now: u64) -> Vec<AskOut> {
    let mut out: Vec<AskOut> = kept.iter().filter(|(ask, _)| ask.team == state.team && !ask.done).filter_map(|(ask, _)| holds(ask, state, me, now).ok().map(|(by, at)| AskOut { by, roles: ask.roles.clone(), at })).collect();
    out.sort_by(|a, b| b.at.cmp(&a.at));
    out
}

/// What a team's page shows about joining by link, to someone who may
/// let people in: the link they made, and who is asking.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct JoiningOut {
    /// This identity may make the team's link and let people in.
    pub may: bool,
    /// The team's agreement lets anyone with the link join by themselves.
    pub anyone: bool,
    pub link: Option<LinkOut>,
    pub asks: Vec<AskOut>,
    /// The links the team's history holds open for anyone to join
    /// through, whoever made them: this identity can end them.
    pub open_links: usize,
}

pub(crate) async fn joining(state: &Arc<AppState>, team: &str) -> Result<JoiningOut, String> {
    let (me, _, _, _, record) = crate::team_home::open_team(state, team).await?;
    let may = lets_in(&record.state, &me) && !record.state.ended;
    for (link, action_hash) in all::<Link>(state, LINK_ENTRY).await?.into_iter().filter(|(link, _)| link.team == team && !link.ended && (!may || link.agreement != record.state.rules.hash)) {
        let in_history = end_in_history(state, team, &link_key(&link.code)).await;
        end_one(state, &link, &action_hash, in_history).await?;
    }
    if !may {
        return Ok(JoiningOut { may: false, anyone: false, link: None, asks: Vec::new(), open_links: 0 });
    }
    let link = live_link(state, team, &record.state.rules.hash).await?.map(|(link, _)| link_out(&link));
    let blocked = crate::delivery::blocked(state).await?;
    let mut asks = asks_out(&all::<Ask>(state, ASK_ENTRY).await?, &record.state, &me, crate::agreements::now_ms());
    asks.retain(|ask| !blocked.iter().any(|(did, _)| *did == ask.by));
    Ok(JoiningOut { may: true, anyone: record.state.rules.join_open.is_some(), link, asks, open_links: record.state.links.len() })
}

async fn drop_ask(state: &Arc<AppState>, team: &str, asker: &str) -> Result<Option<Ask>, String> {
    let kept = all::<Ask>(state, ASK_ENTRY).await?;
    let Some((ask, action_hash)) = kept.into_iter().find(|(ask, _)| ask.team == team && !ask.done && asker_of(ask).as_deref() == Some(asker)) else { return Ok(None) };
    keep(state, ASK_ENTRY, &format!("{team}:{asker}"), &Ask { done: true, ..ask.clone() }, Some(&action_hash)).await?;
    Ok(Some(ask))
}

/// An ask that was answered is kept, unseen, until it is too old to show.
/// Lets someone who asked in: the change that adds them is proposed and
/// signed like any other, and they are sent the invite.
pub(crate) async fn let_in(state: &Arc<AppState>, team: &str, asker: &str) -> Result<(String, bool), String> {
    let (me, _, _, _, record) = crate::team_home::open_team(state, team).await?;
    let kept = all::<Ask>(state, ASK_ENTRY).await?;
    let (ask, _) = kept.iter().find(|(ask, _)| ask.team == team && !ask.done && asker_of(ask).as_deref() == Some(asker)).ok_or("Nobody by that identity is asking to join.")?;
    holds(ask, &record.state, &me, crate::agreements::now_ms())?;
    let placed = crate::team_home::propose(state, team, json!({ "act": "add", "member": asker, "kind": "person", "roles": ask.roles }), None).await?;
    drop_ask(state, team, asker).await?;
    Ok(placed)
}

/// Declines someone who asked. They are told in one line.
pub(crate) async fn decline(state: &Arc<AppState>, team: &str, asker: &str) -> Result<(), String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let Some(ask) = drop_ask(state, team, asker).await? else { return Ok(()) };
    let (at, asked_at) = (crate::agreements::now_ms(), at_of(&ask));
    let signed = crate::team_home::sign_as(state, &me, &no_text(team, asker, asked_at, &me, at), at)?;
    let mail = json!({ "mail": crate::delivery::MAIL_FORMAT, "kind": NO_KIND, "team": team, "asked": asked_at, "signed": signed.to_value() }).to_string().into_bytes();
    if let Err(why) = crate::delivery::leave(asker, &mail).await {
        log::info!("[team join] the asker was not told (the ask is put away all the same): {}", why.chars().take(120).collect::<String>());
    }
    Ok(())
}

/// Word that an ask was declined arrived: taken only from one of the
/// people this identity asked, about a team it asked to join.
pub(crate) async fn take_no(state: &Arc<AppState>, me: &str, mail: &Value) -> Result<Taken, String> {
    let (Some(team), Some(signed)) = (mail.get("team").and_then(Value::as_str), mail.get("signed").and_then(|signed| teams::Signature::from_value(signed).ok())) else { return Ok(Taken::No) };
    let held = all::<Asked>(state, ASKED_ENTRY).await?;
    let Some((asked, action_hash)) = held.iter().find(|(asked, _)| asked.team == team) else { return Ok(Taken::No) };
    let now = crate::agreements::now_ms();
    // It answers the ask held now, and no earlier one.
    if asked.state != "asked" || mail.get("asked").and_then(Value::as_u64) != Some(asked.at) || !asked.asked.contains(&signed.signer) || signed.at < asked.at.saturating_sub(AHEAD_MS) || signed.at > now + AHEAD_MS {
        return Ok(Taken::No);
    }
    if signed.holds(&no_text(team, me, asked.at, &signed.signer, signed.at), &flowsta_certificates::NoRecords).is_err() {
        return Ok(Taken::No);
    }
    keep(state, ASKED_ENTRY, team, &Asked { state: "declined".into(), ..asked.clone() }, Some(action_hash)).await?;
    Ok(Taken::Yes)
}

/// A team this identity asked to join, as its Teams page shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct AskedOut {
    pub team: String,
    pub title: String,
    /// "asked", "declined", "entering" (a joining of this identity's own
    /// on its way), "lapsed" (one that was not carried in in time) or
    /// "differs" (they are in, and the team's agreement says something
    /// else than the link they joined with).
    pub state: String,
    pub at: u64,
}

/// The teams asked to join that this identity is in now.
async fn joined(state: &Arc<AppState>, asks: &[(Asked, String)]) -> Result<Vec<String>, String> {
    let Some(me) = crate::agreements::me(state) else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    for (asked, _) in asks {
        if crate::team_home::is_in(state, &me, &asked.team).await? {
            out.push(asked.team.clone());
        }
    }
    Ok(out)
}

/// The asks this identity made that are still waiting, or were declined
/// and not yet put away.
pub(crate) async fn asked_list(state: &Arc<AppState>) -> Result<Vec<AskedOut>, String> {
    let held = all::<Asked>(state, ASKED_ENTRY).await?;
    let in_teams = joined(state, &held).await?;
    let now = crate::agreements::now_ms();
    Ok(held
        .into_iter()
        .map(|(asked, _)| asked)
        .filter(|asked| if asked.state == "differs" { in_teams.contains(&asked.team) } else { !in_teams.contains(&asked.team) && asked.state != "joining" && !asked.over(now) })
        .map(|asked| AskedOut { team: asked.team, title: asked.title, state: if asked.state == "entering" && now.saturating_sub(asked.at) > JOIN_OPEN_MS { "lapsed".into() } else { asked.state }, at: asked.at })
        .collect())
}

/// Puts away an ask this identity made (a declined one, or one it no longer wants).
pub(crate) async fn asked_dismiss(state: &Arc<AppState>, team: &str) -> Result<(), String> {
    for (_, action_hash) in all::<Asked>(state, ASKED_ENTRY).await?.into_iter().filter(|(asked, _)| asked.team == team) {
        crate::sealed::sealed_delete_inner(state, &action_hash).await?;
    }
    Ok(())
}

/// True when a proposal is the invite an ask was for: made after the
/// ask by one of the people asked, and adding this person with the roles
/// the link said and nothing more (no end day, nobody to answer to).
/// Only such an invite is signed without the person reading it first.
fn follows(asked: &Asked, proposal: &teams::Proposal, me: &str) -> bool {
    let teams::Act::Add { member, kind, roles, answers_to, answers_to_role, until, agreement } = &proposal.act else { return false };
    asked.asked.contains(&proposal.by)
        && proposal.team == asked.team
        && proposal.at >= asked.at.saturating_sub(AHEAD_MS)
        && member == me
        && *kind == teams::Kind::Person
        && !asked.roles.is_empty()
        && *roles == asked.roles
        && answers_to.is_none()
        && answers_to_role.is_none()
        && until.is_none()
        && *agreement == asked.agreement
}

/// Whether the team this identity joined by a link says what the link
/// said, where its history has arrived. It signed what the link's maker
/// described, before it could read the agreement itself. `None`: not here yet.
async fn says_as_the_link(state: &Arc<AppState>, asked: &Asked) -> Option<bool> {
    let (_, _, _, pieces, record) = crate::team_home::open_team(state, &asked.team).await.ok()?;
    let (document, rules) = pieces
        .founding
        .iter()
        .chain(record.applied.iter().filter_map(|applied| if let teams::Act::ChangeAgreement { document, .. } = &applied.entry.proposal.act { Some(document) } else { None }))
        .find_map(|document| teams::rules(document).ok().filter(|(rules, _)| rules.hash == asked.agreement).map(|(rules, _)| (document, rules)))?;
    // The link was made under the rules as the agreement opens, or as a day
    // or the steps that had come by then left them; and those may have
    // changed again since. It says one of them.
    let stands = (record.state.rules.hash == rules.hash).then(|| crate::team_words::Stands::of(&record.state));
    Some(asked.joins_as(&rules) && crate::team_words::Stands::each(&rules).iter().chain(&stands).any(|stands| crate::team_words::said(document, Some(stands)).is_some_and(|said| asked.is_said_by(&stands.rules, &said))))
}

/// The round's part: an invite that arrived for a team this identity
/// asked to join is signed without asking again, when it comes from one
/// of the people asked, is for the agreement the link described, and
/// that agreement reads as the link said it does. Anything else stays an
/// ordinary invite, for the person to read. Asks that are over are
/// cleared. True when something changed.
pub(crate) async fn round(state: &Arc<AppState>) -> Result<bool, String> {
    let Some(me) = crate::agreements::me(state) else { return Ok(false) };
    // A link ended while Flowsta could not be reached: Flowsta is told now.
    // One ended before the team's history held it open is ended there once it does.
    for (link, action_hash) in all::<Link>(state, LINK_ENTRY).await?.into_iter().filter(|(link, _)| link.ended) {
        let in_history = end_in_history(state, &link.team, &link_key(&link.code)).await;
        let _ = end_one(state, &link, &action_hash, in_history).await;
    }
    let held = all::<Asked>(state, ASKED_ENTRY).await?;
    if held.is_empty() {
        return Ok(false);
    }
    let now = crate::agreements::now_ms();
    let in_teams = joined(state, &held).await?;
    let invites = crate::team_home::invites_all(state).await?;
    let mut changed = false;
    for (asked, action_hash) in &held {
        if in_teams.contains(&asked.team) && asked.state == "differs" {
            continue;
        }
        if in_teams.contains(&asked.team) && asked.state == "entering" {
            match says_as_the_link(state, asked).await {
                Some(false) => {
                    keep(state, ASKED_ENTRY, &asked.team, &Asked { state: "differs".into(), ..asked.clone() }, Some(action_hash)).await?;
                    changed = true;
                    continue;
                }
                Some(true) => {}
                // Its history is still on its way.
                None => continue,
            }
        }
        if in_teams.contains(&asked.team) || asked.over(now) {
            crate::sealed::sealed_delete_inner(state, action_hash).await?;
            changed = true;
            continue;
        }
        if asked.state != "asked" {
            continue;
        }
        for (invite, _) in invites.iter().filter(|(invite, _)| invite.team == asked.team && invite.answer.is_none() && !invite.declined) {
            let Ok((proposal, team)) = invite.reads(&me, &flowsta_certificates::NoRecords) else { continue };
            let Some(said) = invite.says(&team) else { continue };
            if !follows(asked, &proposal, &me) || team.rules.hash != asked.agreement || !asked.is_said_by(&team.rules, &said) {
                continue;
            }
            match crate::team_home::accept(state, &proposal.hash()).await {
                Ok(()) => {
                    keep(state, ASKED_ENTRY, &asked.team, &Asked { state: "joining".into(), ..asked.clone() }, Some(action_hash)).await?;
                    changed = true;
                }
                Err(why) => log::info!("[team join] the invite that followed an ask was not signed this round: {}", why.chars().take(120).collect::<String>()),
            }
            break;
        }
    }
    Ok(changed)
}

/// Makes this team's link, in place of the one made before.
#[tauri::command]
pub(crate) async fn team_link_make(team: String, state: tauri::State<'_, Arc<AppState>>) -> Result<LinkOut, String> {
    make(state.inner(), &team).await
}

/// Ends this team's link.
#[tauri::command]
pub(crate) async fn team_link_end(team: String, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    end(state.inner(), &team).await
}

/// The team's link and who is asking to join, for someone who may let people in.
#[tauri::command]
pub(crate) async fn team_joining(team: String, state: tauri::State<'_, Arc<AppState>>) -> Result<JoiningOut, String> {
    joining(state.inner(), &team).await
}

/// What a team's link or code says about the team.
#[tauri::command]
pub(crate) async fn team_join_look(code: String, state: tauri::State<'_, Arc<AppState>>) -> Result<LookOut, String> {
    look(state.inner(), &code).await
}

/// Joins the team a link or code is for, where anyone with it joins by themselves.
#[tauri::command]
pub(crate) async fn team_join_now(code: String, state: tauri::State<'_, Arc<AppState>>) -> Result<usize, String> {
    join_now(state.inner(), &code).await
}

/// Asks to join the team a link or code is for.
#[tauri::command]
pub(crate) async fn team_join_ask(code: String, state: tauri::State<'_, Arc<AppState>>) -> Result<usize, String> {
    ask(state.inner(), &code).await
}

/// Lets in someone who asked to join.
#[tauri::command]
pub(crate) async fn team_join_let_in(team: String, asker: String, state: tauri::State<'_, Arc<AppState>>) -> Result<bool, String> {
    let_in(state.inner(), &team, &asker).await.map(|(_, placed)| placed)
}

/// Declines someone who asked to join.
#[tauri::command]
pub(crate) async fn team_join_decline(team: String, asker: String, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    decline(state.inner(), &team, &asker).await
}

/// The teams this identity asked to join.
#[tauri::command]
pub(crate) async fn team_joins_asked(state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<AskedOut>, String> {
    asked_list(state.inner()).await
}

/// Puts away an ask to join.
#[tauri::command]
pub(crate) async fn team_join_asked_dismiss(team: String, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    asked_dismiss(state.inner(), &team).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: u64 = 1_800_000_000_000;

    fn did(seed: u8) -> String {
        flowsta_agreements::did_of(&ed25519_dalek::SigningKey::from_bytes(&[seed; 32]).verifying_key().to_bytes())
    }

    fn signed(seed: u8, text: &str, at: u64) -> Value {
        crate::team_home::tests::sign(seed, text, at).to_value()
    }

    /// A team Sam (1) owns, with Dana (2) as a member.
    fn team() -> teams::State {
        let (me, dana) = (did(1), did(2));
        let setup = crate::team_home::Setup { kind: "owner".into(), ..crate::team_home::Setup::equals() };
        let draft = crate::team_home::new_team_draft("Acme", &me, &[dana], &setup).unwrap();
        let (document, agreement) = crate::agreements::final_document(&crate::team_home::tests::named(&draft), &me, T0).expect("it can be sent");
        let record = |seed: u8, act: flowsta_agreements::Act| {
            crate::team_home::tests::record(act, seed, &agreement.hash, T0 + 1000)
        };
        let signed = vec![record(1, flowsta_agreements::Act::Made), record(1, flowsta_agreements::Act::Sign), record(2, flowsta_agreements::Act::Sign)];
        teams::found(&document, &signed, &flowsta_certificates::NoRecords).expect("the team is founded")
    }

    fn described(state: &teams::State, link: &str, maker: u8, at: u64, ends: u64) -> Described {
        let sentences = vec![Says { id: "a".into(), says: "Owners add members.".into() }];
        let roles = vec![joiners_role(&state.rules).unwrap()];
        let said = said_hash(&state.rules.title, None, &sentences, &Beside { words: &[], about: &[], named: &[] });
        let text = link_text(&state.team, link, &state.rules.hash, &roles, ends, &said, &asks_hash(&[did(maker)]), &did(maker), at);
        Described { team: state.team.clone(), title: state.rules.title.clone(), is_a: None, sentences, roles, agreement: state.rules.hash.clone(), ask: vec![did(maker)], ends, signed: signed(maker, &text, at), anyone: false, ask_days: None, words: Vec::new(), about: Vec::new(), named: Vec::new() }
    }

    fn ask_from(described: &Described, link: &str, asker: u8, at: u64) -> Ask {
        Ask {
            team: described.team.clone(),
            link: link.into(),
            roles: described.roles.clone(),
            agreement: described.agreement.clone(),
            ends: described.ends,
            said: described.said(),
            asks: asks_hash(&described.ask),
            link_signed: described.signed.clone(),
            signed: signed(asker, &ask_text(&described.team, link, &did(asker), at), at),
            done: false,
        }
    }

    #[test]
    fn every_kind_of_joining_mail_is_mail_a_team_acts_on() {
        for kind in [KIND, NO_KIND, OPEN_KIND] {
            let mail = serde_json::json!({ "mail": crate::delivery::MAIL_FORMAT, "kind": kind }).to_string();
            assert!(matches!(crate::delivery::read_mail(mail.as_bytes()), crate::delivery::Mail::TeamKey(_)), "{kind}");
        }
    }

    #[test]
    fn a_code_is_twenty_plain_letters_however_it_is_typed_and_leads_to_one_id_and_key() {
        let code = new_code();
        assert_eq!(plain_code(&code).as_deref(), Some(code.as_str()));
        assert_eq!(plain_code(&shown_code(&code).to_lowercase()).as_deref(), Some(code.as_str()));
        assert_eq!(shown_code(&code).len(), 23);
        // A letter the alphabet leaves out, a short one, and nothing at all are not codes.
        assert_eq!(plain_code(&format!("O{}", &code[1..])), None);
        assert_eq!(plain_code(&code[1..]), None);
        assert_eq!(plain_code(""), None);
        let (id, key) = id_and_key(&code);
        assert_eq!(id.len(), 40);
        assert_eq!((id.clone(), key), id_and_key(&code));
        assert_ne!(id, id_and_key(&new_code()).0);
        // What is sealed under the key opens under it and under no other.
        let sealed = seal(&key, b"a team").unwrap();
        assert_eq!(crate::delivery::open_link(&key, &sealed).as_deref(), Some(b"a team".as_slice()));
        assert_eq!(crate::delivery::open_link(&id_and_key(&new_code()).1, &sealed), None);
    }

    #[test]
    fn a_description_reads_only_as_its_maker_signed_it_and_while_it_is_open() {
        let state = team();
        let ends = T0 + LINK_DAYS_MOST * DAY_MS;
        let link = "a".repeat(40);
        let good = described(&state, &link, 1, T0, ends);
        assert_eq!(reads(&good, &link, T0 + 1000).unwrap(), (did(1), T0));
        // Under another id, with another sentence, another role, or a later end, the signature does not hold.
        assert!(reads(&good, &"b".repeat(40), T0 + 1000).is_err());
        let mut reworded = good.clone();
        reworded.sentences[0].says = "Anyone adds members.".into();
        assert!(reads(&reworded, &link, T0 + 1000).is_err());
        let mut renamed = good.clone();
        renamed.title = "Acme and friends".into();
        assert!(reads(&renamed, &link, T0 + 1000).is_err());
        let mut other_role = good.clone();
        other_role.roles = vec!["owner".into()];
        assert!(reads(&other_role, &link, T0 + 1000).is_err());
        // Run out, dated ahead, or open for longer than a link is.
        assert!(reads(&good, &link, ends).is_err());
        assert!(reads(&described(&state, &link, 1, T0 + AHEAD_MS + 60_000, ends), &link, T0).is_err());
        assert!(reads(&described(&state, &link, 1, T0, ends + DAY_MS), &link, T0 + 1000).is_err());
        // The maker is among the people to ask, and signed for who they are.
        let mut not_asked = good.clone();
        not_asked.ask = vec![did(2)];
        assert!(reads(&not_asked, &link, T0 + 1000).is_err());
        let mut one_more = good.clone();
        one_more.ask.push(did(5));
        assert!(reads(&one_more, &link, T0 + 1000).is_err());
        assert_eq!(asks_hash(&[did(1), did(2)]), asks_hash(&[did(2), did(1)]));
        assert_ne!(asks_hash(&[did(1), did(2)]), asks_hash(&[did(1)]));
    }

    #[test]
    fn an_ask_holds_only_through_a_live_link_of_someone_who_may_let_people_in() {
        let state = team();
        let (sam, dana) = (did(1), did(2));
        let ends = T0 + LINK_DAYS_MOST * DAY_MS;
        let link = "a".repeat(40);
        let now = T0 + 60_000;
        assert!(lets_in(&state, &sam) && !lets_in(&state, &dana) && !lets_in(&state, &did(3)));
        let good = ask_from(&described(&state, &link, 1, T0, ends), &link, 3, T0 + 1000);
        assert_eq!(holds(&good, &state, &sam, now).unwrap(), (did(3), T0 + 1000));
        // Shown only to someone who may let people in, and never the asker's own.
        assert!(holds(&good, &state, &dana, now).is_err());
        assert!(signed_by(&good, &did(3), now).is_err());
        // A link made by a member who may not let people in, or by a stranger.
        assert!(holds(&ask_from(&described(&state, &link, 2, T0, ends), &link, 3, T0 + 1000), &state, &sam, now).is_err());
        assert!(holds(&ask_from(&described(&state, &link, 4, T0, ends), &link, 3, T0 + 1000), &state, &sam, now).is_err());
        // Someone in the team already does not ask.
        assert!(holds(&ask_from(&described(&state, &link, 1, T0, ends), &link, 2, T0 + 1000), &state, &sam, now).is_err());
        // The link's role, end or agreement changed after its maker signed it.
        let mut wider = good.clone();
        wider.roles = vec!["owner".into()];
        assert!(holds(&wider, &state, &sam, now).is_err());
        let mut longer = good.clone();
        longer.ends += DAY_MS;
        assert!(holds(&longer, &state, &sam, now).is_err());
        let mut another = state.clone();
        another.rules.hash = "f".repeat(64);
        assert!(holds(&good, &another, &sam, now).is_err());
        // An ask signed for another link, a link that ran out, an ask older than its time.
        let mut moved = good.clone();
        moved.link = "b".repeat(40);
        assert!(holds(&moved, &state, &sam, now).is_err());
        assert!(holds(&good, &state, &sam, ends).is_err());
        let short = ask_from(&described(&state, &link, 1, T0, T0 + 40 * DAY_MS), &link, 3, T0 + 1000);
        let month = 30 * DAY_MS;
        assert!(holds(&short, &state, &sam, T0 + month).is_ok() && holds(&short, &state, &sam, T0 + month + 2000).is_err());
        // As long as the agreement says one waits, where it says.
        let mut quick = state.clone();
        assert!(quick.rules.lengths.set("join_ask_days", Some(7)));
        assert!(holds(&short, &quick, &sam, T0 + 7 * DAY_MS).is_ok() && holds(&short, &quick, &sam, T0 + 7 * DAY_MS + 2000).is_err());
        assert!(quick.rules.lengths.set("join_ask_days", Some(35)));
        assert!(holds(&short, &quick, &sam, T0 + month + 2000).is_ok());
        // A team that ended takes nobody.
        let mut ended = state.clone();
        ended.ended = true;
        assert!(holds(&good, &ended, &sam, now).is_err());
    }

    #[test]
    fn asks_are_listed_newest_first_for_whoever_may_let_people_in() {
        let state = team();
        let ends = T0 + LINK_DAYS_MOST * DAY_MS;
        let link = "a".repeat(40);
        let made = described(&state, &link, 1, T0, ends);
        let kept = vec![(ask_from(&made, &link, 3, T0 + 1000), "x".to_string()), (ask_from(&made, &link, 4, T0 + 2000), "y".to_string()), (ask_from(&made, &link, 2, T0 + 3000), "z".to_string())];
        let out = asks_out(&kept, &state, &did(1), T0 + 60_000);
        assert_eq!(out.iter().map(|ask| ask.by.clone()).collect::<Vec<_>>(), vec![did(4), did(3)]);
        assert!(asks_out(&kept, &state, &did(2), T0 + 60_000).is_empty());
    }

    #[test]
    fn a_team_that_says_something_else_than_its_link_did_is_told_apart() {
        let template = crate::team_rules::templates().into_iter().next().unwrap();
        let (document, _) = crate::team_rules::from_template(&template, "Acme", &did(1)).unwrap();
        let (mut rules, _) = teams::rules(&document).unwrap();
        let said = crate::team_words::said(&document, None).unwrap();
        let asked = Asked { team: "t".into(), title: "Acme".into(), agreement: rules.hash.clone(), sentences: says_of(&said), roles: vec!["member".into()], asked: vec![did(1)], at: T0, state: "asked".into(), ask_days: None, words: Vec::new(), about: Vec::new(), named: Vec::new(), is_a: None };
        assert!(asked.is_said_by(&rules, &said) && asked.joins_as(&rules));
        let one = || WordsOut { text: "Each owes Dana 1,000 a month.".into(), ..Default::default() };
        for other in [
            Asked { title: "Acne".into(), ..asked.clone() },
            Asked { is_a: Some("club".into()), ..asked.clone() },
            Asked { words: vec![one()], ..asked.clone() },
            Asked { about: vec![AboutOut { role: "member".into(), says: "Helps".into() }], ..asked.clone() },
            Asked { named: vec![NamedOut { what: "takes_over".into(), who: did(2) }], ..asked.clone() },
            Asked { sentences: asked.sentences[1..].to_vec(), ..asked.clone() },
        ] {
            assert!(!other.is_said_by(&rules, &said), "{other:?}");
        }
        assert!(!asked.is_said_by(&rules, &Said { words: vec![one()], ..said.clone() }), "words the link did not have");
        // Words that come with a step say when where the agreement is read. A link and a kept ask carry them without.
        let comes = || Some("Once the team has 50 people, these rules change.".to_string());
        let later = |step: &str| WordsOut { step: Some(step.into()), comes: comes(), ..one() };
        let (reads, kept) = (Said { words: vec![later("size")], ..said.clone() }, Asked { words: vec![later("size")], ..asked.clone() });
        let kept: Asked = serde_json::from_value(serde_json::to_value(&kept).unwrap()).unwrap();
        assert_eq!(kept.words[0].comes, None);
        assert!(kept.is_said_by(&rules, &reads));
        assert!(!kept.is_said_by(&rules, &Said { words: vec![later("day")], ..said.clone() }), "words of another step");
        let mut sentences = kept.sentences.clone();
        sentences.push(Says { id: "later.size".into(), says: comes().unwrap() });
        assert_eq!(words_shown(&kept.words, &sentences)[0].comes, comes());
        rules.join_open = Some("member".into());
        assert!(asked.joins_as(&rules) && !Asked { roles: vec!["organizer".into()], ..asked.clone() }.joins_as(&rules));
    }

    #[test]
    fn only_the_invite_an_ask_was_for_is_signed_without_being_read() {
        let (sam, me, other) = (did(1), did(3), did(4));
        let asked = Asked { team: "t".into(), title: "Acme".into(), agreement: "h".into(), sentences: Vec::new(), roles: vec!["member".into()], asked: vec![sam.clone()], at: T0, state: "asked".into(), ask_days: None, words: Vec::new(), about: Vec::new(), named: Vec::new(), is_a: None };
        let add = |by: &str, roles: &[&str], until: Option<u64>, answers_to: Option<&str>, at: u64| teams::Proposal {
            team: "t".into(),
            act: teams::Act::Add { member: me.clone(), kind: teams::Kind::Person, roles: roles.iter().map(|role| role.to_string()).collect(), answers_to: answers_to.map(str::to_string), answers_to_role: None, until, agreement: "h".into() },
            by: by.into(),
            at,
            open_until: None,
            note: None,
            using: None,
            rests_on: None,
        };
        assert!(follows(&asked, &add(&sam, &["member"], None, None, T0 + 1000), &me));
        // Another role, a role more, a role until a day, someone to answer to.
        assert!(!follows(&asked, &add(&sam, &["owner"], None, None, T0 + 1000), &me));
        assert!(!follows(&asked, &add(&sam, &["member", "owner"], None, None, T0 + 1000), &me));
        assert!(!follows(&asked, &add(&sam, &["member"], Some(T0 + DAY_MS), None, T0 + 1000), &me));
        assert!(!follows(&asked, &add(&sam, &["member"], None, Some(&sam), T0 + 1000), &me));
        // From someone who was not asked, from before the ask, about someone else, or for another team.
        assert!(!follows(&asked, &add(&other, &["member"], None, None, T0 + 1000), &me));
        assert!(!follows(&asked, &add(&sam, &["member"], None, None, T0 - AHEAD_MS - 1), &me));
        assert!(!follows(&asked, &add(&sam, &["member"], None, None, T0 + 1000), &other));
        // Over for the asker when the link said an ask is, or after 30 days where it said nothing.
        assert!(!asked.over(T0 + 30 * DAY_MS) && asked.over(T0 + 30 * DAY_MS + 1));
        let quick = Asked { ask_days: Some(7), ..asked.clone() };
        assert!(!quick.over(T0 + 7 * DAY_MS) && quick.over(T0 + 7 * DAY_MS + 1));
        assert!(!follows(&Asked { team: "u".into(), ..asked.clone() }, &add(&sam, &["member"], None, None, T0 + 1000), &me));
        // An ask kept before roles were kept is never signed for.
        assert!(!follows(&Asked { roles: Vec::new(), ..asked.clone() }, &add(&sam, &[], None, None, T0 + 1000), &me));
        // Any other change is not an invite.
        let mut leave = add(&sam, &["member"], None, None, T0 + 1000);
        leave.act = teams::Act::Leave;
        assert!(!follows(&asked, &leave, &me));
    }
}
