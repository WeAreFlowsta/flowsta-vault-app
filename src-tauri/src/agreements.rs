//! Agreements, kept in the person's own private data.
//!
//! An agreement is a document in the public format `flowsta.agreement.v1`
//! and the signed records about it (it was made, signed, declined,
//! withdrawn, ended). The Vault keeps each one as an encrypted private
//! record, so it follows the person to their other devices and into their
//! backups like the rest of their data. Nothing of an agreement is written
//! to a public network here.
//!
//! One record per agreement. A draft is kept under an id of its own, since
//! its hash changes with every edit; once it is sent or received it is kept
//! under the document's hash, which is what every signature is over.
//!
//! The format is checked by `flowsta-agreements`, the one checker the
//! `flowsta` tool and the web page also use, and the summary a person reads
//! is written by it from the blocks, never taken from the document's author.

use crate::commands::AppState;
use crate::sealed::StoreSpec;
use flowsta_agreements as format;
use flowsta_certificates::NoRecords;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::State;

/// The private record type of an agreement.
pub(crate) const ENTRY_TYPE: &str = "agreement";

/// How an agreement reached this Vault.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Came {
    /// Made in this Vault.
    Here,
    /// Opened from a file a program wrote, or sent through the `flowsta` tool.
    Program,
    /// Opened from a file another Vault wrote.
    File,
    /// Delivered by another person's Vault.
    Delivered,
}

/// What the Vault keeps of one agreement.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Kept {
    /// A draft's own id, or the document's hash.
    pub key: String,
    pub draft: bool,
    /// The document as written. A draft may not pass the check yet.
    pub document: Value,
    /// The signed records about it, as they arrived.
    #[serde(default)]
    pub signed: Vec<Value>,
    pub came: Came,
    /// When this Vault sent it, if it did.
    #[serde(default)]
    pub sent_at: Option<u64>,
    /// What this identity has delivered to each of the others.
    #[serde(default)]
    pub sent: Vec<Sent>,
    /// Delivered by an identity this person has never dealt with, and not
    /// yet acted on: it waits under "Requests".
    #[serde(default)]
    pub request: bool,
    /// The link last made for it, for someone without a Vault.
    #[serde(default)]
    pub link: Option<Linked>,
    /// The app that drafted it through the Vault, if one did.
    #[serde(default)]
    pub proposal: Option<Proposal>,
    /// The keys of the signatures this identity has counted on its
    /// allowance for this agreement (allowance.rs), on any of its devices.
    #[serde(default)]
    pub counted: Vec<String>,
    /// Those keys have been reported to the API.
    #[serde(default)]
    pub count_reported: bool,
    /// The attached files this person has checked a copy of, by SHA-256.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seen: Vec<String>,
    /// The document a draft's words were pulled in from (words.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brought_from: Option<crate::words::BroughtFrom>,
    /// This person said no to an agreement that names a key for them which
    /// is not theirs. Their no counts with nobody there, so it is kept here,
    /// where it closes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub put_away: bool,
}

/// A draft an app handed to the Vault for its person to read and send. The
/// app can ask later where it stands, by this id and no other way.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Proposal {
    pub id: String,
    /// The app's client id.
    pub by: String,
    /// The app's name as the person approved it when they connected it.
    pub app: String,
}

/// A link made for an agreement: what it carried, so a later signature
/// makes a new one, and when, since a link works for 30 days.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Linked {
    pub url: String,
    pub at: u64,
    pub records: usize,
}

/// What this identity has delivered of an agreement to one of the others.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub(crate) struct Sent {
    pub to: String,
    /// When it was last left in the mailbox.
    #[serde(default)]
    pub at: u64,
    /// How many of this identity's own records the last send carried.
    #[serde(default)]
    pub records: usize,
    /// The mailbox's receipt for a send that has not been collected yet.
    #[serde(default)]
    pub receipt: Option<String>,
    /// When the other Vault first collected it.
    #[serde(default)]
    pub delivered_at: Option<u64>,
    /// The last send waited its 30 days and was never collected.
    #[serde(default)]
    pub gone: bool,
    /// No Vault answers for this identity: a link reaches them instead.
    #[serde(default)]
    pub no_vault: bool,
}

impl Kept {
    fn id(&self) -> String {
        logical_id(&self.key)
    }
}

fn logical_id(key: &str) -> String {
    format!("{ENTRY_TYPE}:{key}")
}

/// One party's ask that another sign with a certain name.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct AskedOut {
    pub by: String,
    /// The asker as this Vault names them.
    pub by_name: Option<String>,
    pub by_me: bool,
    pub name: String,
}

/// One party as the list shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PartyRow {
    pub role: String,
    /// "person", "team" or "open".
    pub kind: &'static str,
    /// The identity, the team's id, or the label of a place held open.
    pub who: String,
    /// For a person: "@username", from this Vault's own lookup of them, or
    /// else the name their own signed record gives. `None` when neither.
    pub name: Option<String>,
    /// The name they stated when they made or signed it, from their own
    /// checked record. `None` until then, and when they stated none.
    pub signed_as: Option<String>,
    /// The names they are asked to sign with, while they have not signed:
    /// each other party's latest ask. An ask binds nobody.
    pub asked: Vec<AskedOut>,
    /// Who the agreement says this person signs for, by role. The
    /// agreement's own claim: nothing checks it.
    pub signs_for: Vec<SignsForOut>,
    /// "waiting", "signed", "declined" or "held_open".
    pub state: &'static str,
    pub is_me: bool,
    /// For another person, once this identity has something to deliver:
    /// "not_sent", "sent" (waiting in the mailbox), "delivered",
    /// "not_collected" (30 days passed) or "no_vault".
    pub delivery: Option<&'static str>,
}

/// Who a person signs for in one role, as the agreement says it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct SignsForOut {
    pub role: String,
    #[serde(rename = "for")]
    pub for_whom: String,
    #[serde(rename = "as")]
    pub as_what: Option<String>,
}

/// One agreement as the list shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Row {
    pub key: String,
    /// The document's hash, once it passes the check.
    pub hash: Option<String>,
    pub title: String,
    /// "draft", "waiting", "partly_signed", "in_force", "declined",
    /// "withdrawn", "expired", "ending" or "ended".
    pub state: &'static str,
    pub parties: Vec<PartyRow>,
    /// What the parties have said about it while it is open: their own
    /// words, no part of the agreement. Oldest first.
    pub comments: Vec<CommentOut>,
    /// True while this identity can add a comment.
    pub can_comment: bool,
    /// What happened to it since this person last opened it.
    pub news: Vec<crate::news::NewsOut>,
    /// True when this identity is a party that has not answered yet.
    pub waiting_for_me: bool,
    /// From an identity this person has never dealt with.
    pub request: bool,
    /// Set when an emailed invite that already made an agreement was used
    /// again to make this one: when this one was made.
    pub second_use_at: Option<u64>,
    /// The hash of the version this one replaces, if it is a new version.
    pub replaces: Option<String>,
    /// The key of a newer version this identity holds, if there is one.
    pub newer: Option<String>,
    pub made_by_me: bool,
    pub written_by_program: bool,
    /// The name of the app that drafted it through the Vault, if one did.
    pub drafted_by: Option<String>,
    /// How many things the check found wrong (a draft being written).
    pub problems: usize,
    pub open_until: Option<u64>,
    pub ends_at: Option<u64>,
    pub updated_at: u64,
}

/// A problem, as the page shows it and as it is handed back to a program.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ProblemOut {
    pub at: String,
    pub says: String,
}

fn problems_out(problems: &[format::Problem]) -> Vec<ProblemOut> {
    problems.iter().map(|p| ProblemOut { at: p.at.clone(), says: p.says.clone() }).collect()
}

/// The records about an agreement whose signatures hold, with the ones that
/// do not left out, and without those that count for nothing in the team it
/// starts ([`crate::phrase_keys::that_count`]). A record this Vault cannot
/// check is never counted.
pub(crate) fn checked(document: &Value, agreement: &format::Agreement, signed: &[Value]) -> Vec<format::Checked> {
    crate::phrase_keys::that_count(document, signed).into_iter().filter_map(|record| format::check_signed(agreement, record, &NoRecords).ok()).collect()
}

/// A team's own rule is checked with the team's record, which arrives with
/// Teams. Until then a team that is a party reads as waiting.
fn no_team_rule(_: &str, _: format::Act, _: &[&format::Checked]) -> Option<u64> {
    None
}

/// The text of the file another Vault opens: the document and every record held.
pub(crate) fn file_text(kept: &Kept) -> String {
    format::write_file(&kept.document, &kept.signed)
}

/// The other people of an agreement: every person who is a party, and its
/// maker, without `me`.
pub(crate) fn others(agreement: &format::Agreement, me: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let people = agreement.parties().into_iter().filter_map(|party| match party {
        format::Party::Person(did) => Some(did.clone()),
        _ => None,
    });
    for did in people.chain(agreement.made_by.clone()) {
        if did != me && !found.contains(&did) {
            found.push(did);
        }
    }
    found
}

/// Everyone a copy goes to: the other people agreeing, the maker, and the
/// witnesses, who read the agreement and are sent every change.
pub(crate) fn reached(agreement: &format::Agreement, me: &str) -> Vec<String> {
    let mut found = others(agreement, me);
    for block in &agreement.blocks {
        if let format::Block::Witnesses { who } = block {
            for did in who {
                if did != me && !found.contains(did) {
                    found.push(did.clone());
                }
            }
        }
    }
    found
}

/// How many of the records held are this identity's own.
pub(crate) fn own_records(kept: &Kept, me: &str) -> usize {
    kept.signed.iter().filter(|record| record.get("signer").and_then(Value::as_str) == Some(me)).count()
}

/// Who still has to be sent this identity's latest records.
pub(crate) fn sends_due(kept: &Kept, me: &str) -> Vec<String> {
    if kept.draft || kept.request {
        return Vec::new();
    }
    let Ok(agreement) = format::check(&kept.document) else { return Vec::new() };
    let mine = own_records(kept, me);
    if mine == 0 {
        return Vec::new();
    }
    reached(&agreement, me)
        .into_iter()
        .filter(|to| match kept.sent.iter().find(|sent| sent.to == *to) {
            Some(sent) => !sent.no_vault && sent.records < mine,
            None => true,
        })
        .collect()
}

/// A person this identity already has an agreement with.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct KnownPerson {
    pub did: String,
    /// From a record they signed, or from this Vault's own lookup of them.
    pub username: Option<String>,
}

/// The people this identity has dealt with (an agreement it holds, not a
/// draft and not a request, has them as its maker or a party), each once.
/// Offered when a new agreement is addressed, so nobody is looked up twice.
pub(crate) fn known_people(held: &[Kept], me: &str, found: &std::collections::HashMap<String, String>) -> Vec<KnownPerson> {
    let mut people: Vec<KnownPerson> = Vec::new();
    for kept in held.iter().filter(|kept| !kept.draft && !kept.request) {
        let Ok(agreement) = format::check(&kept.document) else { continue };
        let records = checked(&kept.document, &agreement, &kept.signed);
        for did in others(&agreement, me) {
            let signed_as = records.iter().filter(|c| c.signed.signer == did && !matches!(c.signed.act, format::Act::AskName | format::Act::Comment)).find_map(|c| c.signed.username.clone());
            let username = signed_as.or_else(|| found.get(&did).cloned());
            match people.iter_mut().find(|p| p.did == did) {
                Some(known) => known.username = known.username.take().or(username),
                None => people.push(KnownPerson { did, username }),
            }
        }
    }
    people
}

#[tauri::command]
pub async fn people_known(state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<KnownPerson>, String> {
    let Some(me) = me(&state) else { return Ok(Vec::new()) };
    let held: Vec<Kept> = all(&state).await?.into_iter().map(|(kept, _, _)| kept).collect();
    Ok(known_people(&held, &me, &crate::delivery::found_names(&state.identity_root())))
}

/// The names this Vault knows people by, whether or not they share an
/// agreement: `(username, the name they show)`, by identity.
#[tauri::command]
pub fn people_names(state: tauri::State<'_, Arc<AppState>>) -> std::collections::HashMap<String, (Option<String>, Option<String>)> {
    let root = state.identity_root();
    let mut names: std::collections::HashMap<String, (Option<String>, Option<String>)> = std::collections::HashMap::new();
    for (did, username) in crate::delivery::found_names(&root) {
        names.entry(did).or_default().0 = Some(username);
    }
    for (did, shown) in crate::delivery::shown_names(&root) {
        names.entry(did).or_default().1 = Some(shown);
    }
    names
}

/// True when this identity has dealt with `who` before: an agreement it
/// holds, that is not itself a request, has them as its maker or a party.
pub(crate) fn dealt_with(held: &[Kept], who: &str, me: &str) -> bool {
    held.iter().filter(|kept| !kept.draft && !kept.request).any(|kept| match format::check(&kept.document) {
        Ok(agreement) => others(&agreement, me).iter().any(|did| did == who),
        Err(_) => false,
    })
}

/// The most records kept about one agreement, whoever sends them.
const RECORDS_KEPT: usize = 1000;
/// The most comments, and the most asks for a name, kept from one person:
/// what a person can make, and a few more for one who writes from two
/// devices.
const COMMENTS_KEPT: usize = COMMENTS_PER_PERSON + 4;
const ASKS_KEPT: usize = 40;

/// Adds to `held` the records of `incoming` that are new here and whose
/// signatures hold; nothing held is taken away. What is said beside an
/// agreement is kept in measure, by arrival: a person's comments and asks
/// up to a count, so nobody fills another's Vault or pushes the file past
/// what can be sent, and a comment only while the agreement, as it stood
/// here before these records, was still open, so nobody adds words under
/// a clause after it was signed or turned down.
pub(crate) fn take_in(document: &Value, agreement: &format::Agreement, held: &mut Vec<Value>, incoming: &[Value], now: u64) {
    let act_of = |record: &Value| record.get("act").and_then(Value::as_str).map(str::to_string);
    let from = |record: &Value| record.get("signer").and_then(Value::as_str).map(str::to_string);
    let open = held.is_empty() || matches!(format::standing(agreement, &checked(document, agreement, held), now, &no_team_rule).state, format::State::Waiting | format::State::PartlySigned);
    for record in incoming {
        if held.len() >= RECORDS_KEPT {
            return;
        }
        if held.contains(record) || format::check_signed(agreement, record, &NoRecords).is_err() {
            continue;
        }
        let act = act_of(record);
        let limit = match act.as_deref() {
            Some("comment") if !open => continue,
            Some("comment") => Some(COMMENTS_KEPT),
            Some("ask_name") => Some(ASKS_KEPT),
            _ => None,
        };
        if let Some(limit) = limit {
            let signer = from(record);
            if held.iter().filter(|kept| act_of(kept) == act && from(kept) == signer).count() >= limit {
                continue;
            }
        }
        held.push(record.clone());
    }
}

/// What a delivered file becomes, or `None` when it is not kept: it is not
/// an agreement with its maker's own record, it does not name this
/// identity, or its maker is blocked. Records are added to the ones held,
/// never taken away. The second value is true when the agreement is new here.
pub(crate) fn from_delivery(text: &str, me: &str, held: &[Kept], blocked: &[String]) -> Option<(Kept, bool)> {
    let file = format::read_file(text).ok()?;
    let maker = file.agreement.made_by.clone()?;
    if blocked.contains(&maker) {
        return None;
    }
    if let Some(have) = held.iter().find(|kept| kept.key == file.agreement.hash && !kept.draft) {
        let mut signed = have.signed.clone();
        take_in(&have.document, &file.agreement, &mut signed, &file.signed, now_ms());
        return Some((Kept { signed, ..have.clone() }, false));
    }
    let mut records = Vec::new();
    take_in(&file.document, &file.agreement, &mut records, &file.signed, now_ms());
    let made = records.iter().any(|record| record.get("act").and_then(Value::as_str) == Some("made") && record.get("signer").and_then(Value::as_str) == Some(maker.as_str()));
    let names_me = maker == me || reached(&file.agreement, &maker).iter().any(|did| did == me);
    if !made || !names_me {
        return None;
    }
    let request = maker != me && !dealt_with(held, &maker, me);
    Some((Kept { key: file.agreement.hash, draft: false, document: file.document, signed: records, came: Came::Delivered, sent_at: None, sent: Vec::new(), request, link: None, proposal: None, counted: Vec::new(), count_reported: false, seen: Vec::new(), brought_from: None, put_away: false }, true))
}

fn state_name(state: format::State) -> &'static str {
    match state {
        format::State::Waiting => "waiting",
        format::State::PartlySigned => "partly_signed",
        format::State::InForce => "in_force",
        format::State::Declined => "declined",
        format::State::Withdrawn => "withdrawn",
        format::State::Expired => "expired",
        format::State::Ending => "ending",
        format::State::Ended => "ended",
    }
}

/// The key of an emailed invite and the time, when this agreement's
/// "made" record was signed with one: the sender's Vault did not write it,
/// whoever opened the invite's link did, under the sender's certificate.
fn made_with_invite(kept: &Kept) -> Option<(String, u64)> {
    let made = kept.signed.iter().find(|record| record.get("act").and_then(Value::as_str) == Some("made") && record.get("certificate").is_some_and(|certificate| !certificate.is_null()))?;
    Some((made.get("device_key").filter(|key| !key.is_null())?.to_string(), made.get("at").and_then(Value::as_u64)?))
}

/// When an emailed invite made more than one agreement (its link was
/// opened by more than one person, or twice): for every one after the
/// first, when it was made. The first is the one made earliest; two made
/// in the same millisecond are told apart by their keys, so every device
/// names the same one.
pub(crate) fn second_use_at(kept: &Kept, held: &[&Kept]) -> Option<u64> {
    if kept.draft {
        return None;
    }
    let (invite, at) = made_with_invite(kept)?;
    held.iter()
        .filter(|other| !other.draft && other.key != kept.key)
        .filter_map(|other| made_with_invite(other).filter(|(key, _)| *key == invite).map(|(_, other_at)| (other_at, other.key.as_str())))
        .any(|first| first < (at, kept.key.as_str()))
        .then_some(at)
}

/// The one person an agreement names beside `me`, when there is exactly one.
pub(crate) fn other_person(document: &Value, me: &str) -> Option<String> {
    let agreement = format::check(document).ok()?;
    let mut others: Vec<String> = agreement.parties().into_iter().filter_map(|party| if let format::Party::Person(did) = party { Some(did.clone()) } else { None }).filter(|did| did != me).collect();
    others.sort();
    others.dedup();
    (others.len() == 1).then(|| others.remove(0))
}

/// Marks each row that is a later use of an emailed invite.
fn mark_second_uses(rows: &mut [Row], held: &[&Kept]) {
    for row in rows.iter_mut() {
        row.second_use_at = held.iter().find(|kept| kept.key == row.key).and_then(|kept| second_use_at(kept, held));
    }
}

/// The row of one kept agreement, for the identity `me` at the time `now`.
pub(crate) fn row(kept: &Kept, updated_at: u64, me: Option<&str>, now: u64) -> Row {
    let untitled = || kept.document.get("title").and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()).unwrap_or("Untitled").chars().take(200).collect::<String>();
    let agreement = match format::check(&kept.document) {
        Ok(agreement) => agreement,
        Err(problems) => {
            return Row {
                key: kept.key.clone(),
                hash: None,
                title: untitled(),
                state: "draft",
                parties: Vec::new(),
                comments: Vec::new(),
                can_comment: false,
                news: Vec::new(),
                waiting_for_me: false,
                request: false,
                second_use_at: None,
                replaces: None,
                newer: None,
                made_by_me: kept.came == Came::Here,
                written_by_program: kept.came == Came::Program,
                drafted_by: kept.proposal.as_ref().map(|p| p.app.clone()),
                problems: problems.len(),
                open_until: None,
                ends_at: None,
                updated_at,
            }
        }
    };
    let records = checked(&kept.document, &agreement, &kept.signed);
    let standing = format::standing(&agreement, &records, now, &no_team_rule);
    let delivery: Vec<(String, &'static str)> = match me {
        Some(me) if own_records(kept, me) > 0 => others(&agreement, me).into_iter().map(|to| {
            let state = match kept.sent.iter().find(|sent| sent.to == to) {
                Some(sent) if sent.delivered_at.is_some() => "delivered",
                Some(sent) if sent.no_vault => "no_vault",
                Some(sent) if sent.gone => "not_collected",
                Some(sent) if sent.receipt.is_some() => "sent",
                _ => "not_sent",
            };
            (to, state)
        }).collect(),
        _ => Vec::new(),
    };
    let parties: Vec<PartyRow> = standing
        .parties
        .iter()
        .map(|(party, state)| {
            let (kind, who) = match party {
                format::Party::Person(did) => ("person", did.clone()),
                format::Party::Team(id) => ("team", id.clone()),
                format::Party::Open(label) => ("open", label.clone()),
            };
            PartyRow {
                role: agreement.roles_of(party).join(", "),
                kind,
                is_me: kind == "person" && me == Some(who.as_str()),
                delivery: delivery.iter().find(|(to, _)| *to == who).map(|(_, state)| *state),
                name: if kind == "person" { records.iter().filter(|c| c.signed.signer == who && !matches!(c.signed.act, format::Act::AskName | format::Act::Comment)).find_map(|c| c.signed.username.as_ref()).map(|name| format!("@{name}")) } else { None },
                signed_as: if kind == "person" {
                    // The name they stated in their own record when they made or signed it: theirs, and fixed with their signature.
                    records.iter().filter(|c| c.signed.signer == who && matches!(c.signed.act, format::Act::Sign | format::Act::Made)).find_map(|c| c.signed.stated_name.clone())
                } else {
                    None
                },
                signs_for: agreement.signs_for().iter().filter(|stated| kind == "person" && stated.person == who).map(|stated| SignsForOut { role: stated.role.clone(), for_whom: stated.for_whom.clone(), as_what: stated.as_what.clone() }).collect(),
                asked: if kind == "person" && matches!(state, format::PartyState::Waiting) {
                    format::names_asked(&records, &who).into_iter().map(|ask| AskedOut { by_me: me == Some(ask.by.as_str()), by: ask.by, by_name: None, name: ask.name }).collect()
                } else {
                    Vec::new()
                },
                who,
                state: match state {
                    format::PartyState::Waiting => "waiting",
                    format::PartyState::Signed(_) => "signed",
                    format::PartyState::Declined(_) => "declined",
                    format::PartyState::HeldOpen => "held_open",
                },
            }
        })
        .collect();
    let open = matches!(standing.state, format::State::Waiting | format::State::PartlySigned);
    let put_away = kept.put_away && open;
    Row {
        key: kept.key.clone(),
        hash: Some(agreement.hash.clone()),
        title: agreement.title.clone(),
        state: if kept.draft { "draft" } else if put_away { state_name(format::State::Declined) } else { state_name(standing.state) },
        waiting_for_me: !kept.draft && open && !put_away && parties.iter().any(|p| p.is_me && p.state == "waiting"),
        request: kept.request,
        second_use_at: None,
        replaces: agreement.replaces.clone(),
        newer: None,
        made_by_me: kept.came == Came::Here || (me.is_some() && agreement.made_by.as_deref() == me),
        written_by_program: agreement.written_by_program,
        drafted_by: kept.proposal.as_ref().map(|p| p.app.clone()),
        problems: match me { Some(me) if kept.draft => final_document(&kept.document, me, now).err().map_or(0, |lacks| lacks.len()), _ if kept.draft => agreement.before_sending().len(), _ => 0 },
        open_until: agreement.open_until.as_ref().map(|m| m.ms),
        ends_at: standing.ends_at,
        news: Vec::new(),
        comments: comments_out(&records, me, now),
        can_comment: !kept.draft && !kept.request && !put_away && matches!(standing.state, format::State::Waiting | format::State::PartlySigned) && me.is_some_and(|me| parties.iter().any(|party| party.kind == "person" && party.who == me) && records.iter().filter(|c| c.signed.act == format::Act::Comment && c.signed.signer == me).count() < COMMENTS_PER_PERSON),
        parties,
        updated_at,
    }
}

/// One thing a party said about an agreement.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct CommentOut {
    pub by: String,
    /// Its writer as this Vault names them; `None` when it knows no name.
    pub by_name: Option<String>,
    pub by_me: bool,
    /// The clause it is about; 0 for the agreement as a whole.
    pub on: u32,
    pub text: String,
    pub at: u64,
}

/// The most comments of one party that are shown, and that this identity
/// makes: each is a signed record every party carries.
const COMMENTS_PER_PERSON: usize = 20;

/// How many agreements have something new, for the mark beside
/// Agreements in the menu.
#[tauri::command]
pub async fn agreements_news_count(state: State<'_, Arc<AppState>>) -> Result<usize, String> {
    if me(&state).is_none() {
        crate::news::closed();
        return Ok(0);
    }
    // News of an agreement that is gone (a blocked request, a deleted one) is not counted.
    let held: Vec<String> = all(&state).await?.into_iter().map(|(kept, _, _)| kept.key).collect();
    Ok(crate::news::place(&state).map(|place| crate::news::keep_only(&place, &|key| held.iter().any(|have| have == key)).len()).unwrap_or(0))
}

/// The comments among the records as the page shows them: each party's
/// first few as they arrived here, so nobody fills another's screen or
/// pushes an earlier comment of their own off it with later ones dated
/// before it.
fn comments_out(records: &[format::Checked], me: Option<&str>, now: u64) -> Vec<CommentOut> {
    let mut made: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    let first: Vec<format::Checked> = records
        .iter()
        .filter(|record| record.signed.act == format::Act::Comment)
        .filter(|record| {
            let count = made.entry(record.signed.signer.as_str()).or_insert(0);
            *count += 1;
            *count <= COMMENTS_PER_PERSON
        })
        .cloned()
        .collect();
    format::comments(&first, now)
        .into_iter()
        .map(|said| CommentOut { by_me: me == Some(said.by.as_str()), by: said.by, by_name: None, on: said.on, text: said.text, at: said.at })
        .collect()
}

/// The summary as the page reads it.
fn summary_json(agreement: &format::Agreement, names: &std::collections::HashMap<String, String>) -> Value {
    let s = format::summary(agreement, &Named(names));
    json!({
        "which_wins": s.which_wins,
        "enforced": s.enforced,
        "ais": s.ais,
        "public": s.public,
        "promised": s.promised,
        "written": s.written.iter().map(|w| json!({ "heading": w.heading, "text": w.text })).collect::<Vec<_>>(),
        "in_order": s.in_order.iter().map(|section| section.to_value()).collect::<Vec<_>>(),
        "references": s.references.iter().map(|referred| referred.to_value()).collect::<Vec<_>>(),
        "terms": s.terms.iter().map(|term| term.to_value()).collect::<Vec<_>>(),
        "attachments": s.attachments.iter().map(|(name, sha256)| json!({ "name": name, "sha256": sha256 })).collect::<Vec<_>>(),
        "notes": s.notes,
    })
}

/// The answer to "is this text an agreement": the problems, or its summary.
#[derive(Serialize, Clone, Debug)]
pub struct CheckedText {
    pub ok: bool,
    pub problems: Vec<ProblemOut>,
    /// What the text can be copied as, to give back to whoever wrote it.
    pub to_give_back: String,
    pub hash: Option<String>,
    pub title: Option<String>,
    pub summary: Option<Value>,
    /// What it still lacks before it can be sent.
    pub before_sending: Vec<ProblemOut>,
}

pub(crate) fn check_text(text: &str) -> CheckedText {
    check_text_named(text, &std::collections::HashMap::new())
}

/// The same, with the people in its summary named as this Vault knows them.
pub(crate) fn check_text_named(text: &str, names: &std::collections::HashMap<String, String>) -> CheckedText {
    match format::read_file(text) {
        Ok(file) => CheckedText {
            ok: true,
            problems: Vec::new(),
            to_give_back: String::new(),
            hash: Some(file.agreement.hash.clone()),
            title: Some(file.agreement.title.clone()),
            summary: Some(summary_json(&file.agreement, names)),
            before_sending: problems_out(&file.agreement.before_sending()),
        },
        Err(problems) => CheckedText {
            ok: false,
            to_give_back: format!(
                "This is not yet a valid Flowsta agreement (format {}). Fix each of these and send it again:\n{}",
                format::FORMAT,
                problems.iter().map(|p| format!("- {p}")).collect::<Vec<_>>().join("\n")
            ),
            problems: problems_out(&problems),
            hash: None,
            title: None,
            summary: None,
            before_sending: Vec::new(),
        },
    }
}

/// The check of a draft this identity is writing. Who made it, when, and
/// until when it can be signed are filled in at sending, so they are not
/// said to be missing; anything else it lacks before it can be sent is.
pub(crate) fn check_draft_text(text: &str, maker: &str, now: u64, names: &std::collections::HashMap<String, String>) -> CheckedText {
    // "I pay for everyone" is the maker's to offer, so the format asks who
    // the maker is. In a draft that is this identity, written in at sending:
    // it is read so here too, never said to be missing.
    let as_mine = serde_json::from_str::<Value>(text).ok().filter(|draft| draft.get("cover").is_some() && draft.get("made_by").is_none()).and_then(|mut draft| {
        draft.as_object_mut()?.insert("made_by".into(), json!(maker));
        serde_json::to_string(&draft).ok()
    });
    let mut checked = check_text_named(as_mine.as_deref().unwrap_or(text), names);
    if checked.ok {
        if let Ok(draft) = serde_json::from_str::<Value>(text) {
            checked.before_sending = final_document(&draft, maker, now).err().map(|lacks| problems_out(&lacks)).unwrap_or_default();
        }
    }
    checked
}

/// What a file becomes when it is brought in: a draft when it is the
/// document alone (a program wrote it, and the Vault marks it so), the
/// agreement itself when it carries its records (another Vault wrote it).
pub(crate) fn kept_from_file(text: &str, draft_key: &str) -> Result<Kept, Vec<format::Problem>> {
    let file = format::read_file(text)?;
    if file.signed.is_empty() {
        let mut document = file.document;
        if let Some(map) = document.as_object_mut() {
            map.insert("written_by".into(), json!("program"));
        }
        return Ok(Kept { key: draft_key.to_string(), draft: true, document, signed: Vec::new(), came: Came::Program, sent_at: None, sent: Vec::new(), request: false, link: None, proposal: None, counted: Vec::new(), count_reported: false, seen: Vec::new(), brought_from: None, put_away: false });
    }
    // A signed agreement is kept only with its maker's own record, as one
    // that arrives by delivery is: without it nothing shows who made it,
    // and it could never come into force.
    let made = file.signed.iter().filter_map(|record| format::check_signed(&file.agreement, record, &NoRecords).ok()).any(|c| c.signed.act == format::Act::Made);
    if !made {
        return Err(vec![format::Problem { at: "signed".into(), says: "has no record from the one who made this agreement, so nothing shows it is theirs.".into() }]);
    }
    Ok(Kept { key: file.agreement.hash, draft: false, document: file.document, signed: file.signed, came: Came::File, sent_at: None, sent: Vec::new(), request: false, link: None, proposal: None, counted: Vec::new(), count_reported: false, seen: Vec::new(), brought_from: None, put_away: false })
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn new_draft_key() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut bytes);
    format!("draft-{}", hex::encode(bytes))
}

/// This Vault's identity as agreements name it.
pub(crate) fn me(state: &AppState) -> Option<String> {
    state.vault_config.lock().unwrap().as_ref().map(|c| written_one_way(&c.did))
}

/// An identity in the one spelling agreements read. A stored identity
/// that ends its key another way (one first made by a conductor) names the
/// same key, so it is written again from the key; anything else is left.
pub(crate) fn written_one_way(did: &str) -> String {
    use base64::Engine;
    did.strip_prefix("did:flowsta:u")
        .and_then(|text| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(text).ok())
        .filter(|raw| raw.len() == 39 && raw[..3] == [0x84, 0x20, 0x24])
        .and_then(|raw| <[u8; 32]>::try_from(&raw[3..35]).ok())
        .map_or_else(|| did.to_string(), |key| flowsta_agreements::did_of(&key))
}

/// Every agreement this identity holds, with the record's hash and time.
pub(crate) async fn all(state: &Arc<AppState>) -> Result<Vec<(Kept, String, u64)>, String> {
    Ok(crate::sealed::sealed_list_inner(state)
        .await?
        .into_iter()
        .filter(|item| item.entry_type == ENTRY_TYPE)
        .filter_map(|item| serde_json::from_value::<Kept>(item.body).ok().map(|kept| (kept, item.action_hash, item.updated_at)))
        .collect())
}

pub(crate) async fn find(state: &Arc<AppState>, key: &str) -> Result<Option<(Kept, String, u64)>, String> {
    Ok(all(state).await?.into_iter().find(|(kept, _, _)| kept.key == key))
}

/// Write an agreement, replacing the version this identity already holds.
pub(crate) async fn keep(state: &Arc<AppState>, kept: &Kept) -> Result<(), String> {
    let body = serde_json::to_value(kept).map_err(|e| e.to_string())?;
    match find(state, &kept.key).await? {
        Some((held, _, _)) if held == *kept => Ok(()),
        Some((_, action_hash, _)) => crate::sealed::sealed_replace_inner(state, &action_hash, ENTRY_TYPE.to_string(), body, Vec::new(), now_ms()).await.map(|_| ()),
        None => {
            let now = now_ms();
            crate::sealed::sealed_store_spec(
                state,
                StoreSpec { entry_type: ENTRY_TYPE.to_string(), body, refs: Vec::new(), created_at: now, id: Some(kept.id()), updated_at: Some(now), deleted: false },
                None,
            )
            .await
            .map(|_| ())
        }
    }
}

/// A template: blocks already arranged, to fill in a few fields.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Template {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    /// The role of whoever starts it, then the other party's.
    pub roles: [&'static str; 2],
    /// Days of notice to end it; `None` for no ending block.
    pub notice_days: Option<u32>,
}

pub(crate) const TEMPLATES: [Template; 5] = [
    Template { id: "blank", name: "Blank", about: "Two people to begin with, and whatever you add.", roles: ["first_party", "second_party"], notice_days: None },
    Template {
        id: "loan",
        name: "A loan between friends",
        about: "Who lends, who borrows, and how it is repaid. The Vault records the promise; it does not move or enforce money.",
        roles: ["lender", "borrower"],
        notice_days: None,
    },
    Template {
        id: "contractor",
        name: "Work for a client",
        about: "What is delivered, by when, and how either side can end it.",
        roles: ["client", "contractor"],
        notice_days: Some(14),
    },
    Template {
        id: "confidentiality",
        name: "Keeping something confidential",
        about: "One side shares something; the other agrees to keep it to themselves.",
        roles: ["discloser", "recipient"],
        notice_days: None,
    },
    Template {
        id: "consent",
        name: "Consent",
        about: "One side agrees to something the other asks, and can take it back.",
        roles: ["asking", "consenting"],
        notice_days: Some(0),
    },
];

#[tauri::command]
pub fn agreement_templates() -> Vec<Template> {
    TEMPLATES.to_vec()
}

/// A draft from a template: this identity in the first role, the other
/// party in the second (a place held open when their identity is not known
/// yet), and a written clause only if one was typed.
pub(crate) fn draft_from_template(template: &Template, me: &str, title: &str, other: &str, text: &str) -> Value {
    let other = other.trim();
    let other_party = if other.is_empty() { json!({ "open": "The other party" }) } else { json!(other) };
    let (mine, theirs) = (template.roles[0], template.roles[1]);
    let mut roles = serde_json::Map::new();
    roles.insert(mine.to_string(), json!([me]));
    roles.insert(theirs.to_string(), json!([other_party]));
    let mut blocks = vec![json!({ "block": "parties", "roles": roles })];
    if let Some(notice_days) = template.notice_days {
        blocks.push(json!({ "block": "ending", "who": [mine, theirs], "notice_days": notice_days }));
    }
    let text = text.trim();
    if !text.is_empty() {
        blocks.push(json!({ "block": "clause", "text": text }));
    }
    // A draft needs a title to be kept: the kind of agreement stands in until its maker names it.
    let title = match title.trim() {
        "" if template.id == "blank" => "An agreement",
        "" => template.name,
        typed => typed,
    };
    let mut document = json!({ "format": format::FORMAT, "title": title, "blocks": blocks });
    if template.notice_days.is_some() && !text.is_empty() {
        document["if_words_and_rules_disagree"] = json!("words");
    }
    document
}

/// Starts a draft from a template and keeps it.
#[tauri::command]
pub async fn agreement_new(template: String, title: String, other: String, text: String, state: State<'_, Arc<AppState>>) -> Result<String, String> {
    let me = me(&state).ok_or("Unlock your Vault first.")?;
    let template = TEMPLATES.iter().find(|t| t.id == template).ok_or("There is no such template.")?;
    let kept = Kept { key: new_draft_key(), draft: true, document: draft_from_template(template, &me, &title, &other, &text), signed: Vec::new(), came: Came::Here, sent_at: None, sent: Vec::new(), request: false, link: None, proposal: None, counted: Vec::new(), count_reported: false, seen: Vec::new(), brought_from: None, put_away: false };
    keep(&state, &kept).await?;
    Ok(kept.key)
}

/// Keeps a document as a new draft of this identity's own. Gives its key.
pub(crate) async fn keep_draft(state: &Arc<AppState>, document: Value) -> Result<String, String> {
    let kept = Kept { key: new_draft_key(), draft: true, document, signed: Vec::new(), came: Came::Here, sent_at: None, sent: Vec::new(), request: false, link: None, proposal: None, counted: Vec::new(), count_reported: false, seen: Vec::new(), brought_from: None, put_away: false };
    keep(state, &kept).await?;
    Ok(kept.key)
}

/// A moment written as the format wants it, to the whole minute.
pub(crate) fn moment_text(ms: u64) -> String {
    // "2027-01-10 09:00 UTC" -> "2027-01-10T09:00:00Z"
    let utc = format::utc_text(ms);
    format!("{}T{}:00Z", &utc[..10], &utc[11..16])
}

/// How long an agreement can be signed for when its maker set no date.
const OPEN_FOR_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// A draft made final: who made it, when, and until when it can be signed
/// are filled in where the draft left them out. The document is then fixed,
/// and its hash is what every signature is over.
pub(crate) fn final_document(draft: &Value, maker: &str, now: u64) -> Result<(Value, format::Agreement), Vec<format::Problem>> {
    let mut document = draft.clone();
    if let Some(map) = document.as_object_mut() {
        map.entry("made_by").or_insert_with(|| json!(maker));
        map.entry("made_at").or_insert_with(|| json!(moment_text(now)));
        map.entry("open_until").or_insert_with(|| json!(moment_text(now + OPEN_FOR_MS)));
    }
    let agreement = format::check(&document)?;
    let mut problems = agreement.before_sending();
    if agreement.made_by.as_deref() != Some(maker) {
        problems.push(format::Problem { at: "made_by".into(), says: "names someone else. An agreement is sent by whoever made it.".into() });
    }
    if agreement.open_until.as_ref().is_some_and(|until| until.ms <= now) {
        problems.push(format::Problem { at: "open_until".into(), says: "has already passed.".into() });
    }
    if problems.is_empty() { Ok((document, agreement)) } else { Err(problems) }
}

/// One record about an agreement, signed by this device for the identity
/// `me`, and checked here as anyone else will check it: nothing is kept
/// that another party's Vault would refuse.
pub(crate) fn signed_record(
    agreement: &format::Agreement,
    act: format::Act,
    me: &str,
    at: u64,
    username: Option<String>,
    stated_name: Option<String>,
    note: Option<String>,
    covered: bool,
    sign: &dyn Fn(&[u8]) -> Option<([u8; 32], Vec<u8>)>,
    certificate: Option<flowsta_certificates::DeviceCertificate>,
) -> Result<Value, String> {
    sign_as(agreement, format::Signed { act, party: me.to_string(), signer: me.to_string(), at, username, stated_name, note, covered, promise: None, handed: None, answers: None, asks: None, comment: None, phrase_key: None, device_key: None, certificate: None, signature: Vec::new() }, sign, certificate)
}

/// Signs a record this device wrote for its own identity (`signed.signer`),
/// and checks it as anyone else will.
pub(crate) fn sign_as(agreement: &format::Agreement, mut signed: format::Signed, sign: &dyn Fn(&[u8]) -> Option<([u8; 32], Vec<u8>)>, certificate: Option<flowsta_certificates::DeviceCertificate>) -> Result<Value, String> {
    let me = signed.signer.clone();
    let me = me.as_str();
    let (device_key, signature) = sign(signed.statement(&agreement.hash).as_bytes()).ok_or("Unlock your Vault to sign.")?;
    signed.signature = signature;
    if format::did_key(me) != Some(device_key) {
        signed.device_key = Some(device_key);
        signed.certificate = Some(certificate.ok_or("This device has not finished registering with your identity yet. Try again in a minute.")?);
    }
    let record = signed.to_value();
    format::check_signed(agreement, &record, &NoRecords)?;
    Ok(record)
}

/// This identity's username, as its records carry it.
pub(crate) fn my_username(state: &AppState) -> Option<String> {
    clean(state.vault_config.lock().unwrap().as_ref().and_then(|c| c.web_username.clone())).filter(|name| name.chars().count() <= 64)
}

fn clean(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
}

/// Makes a draft final, with the maker's record that it is theirs, and
/// signs it too when asked ("Sign and send"; without, "Send without signing
/// yet"). The draft is replaced by the agreement, kept under its hash.
/// Delivering it to the other parties is its own step.
#[tauri::command]
pub async fn agreement_make_final(key: String, sign: bool, stated_name: Option<String>, state: State<'_, Arc<AppState>>) -> Result<Result<String, Vec<ProblemOut>>, String> {
    make_final(&state, &key, sign, stated_name).await
}

pub(crate) async fn make_final(state: &Arc<AppState>, key: &str, sign: bool, stated_name: Option<String>) -> Result<Result<String, Vec<ProblemOut>>, String> {
    make_final_with(state, key, sign, stated_name, false).await
}

/// `as_is`: the draft already holds who made it, when, until when and its
/// cover, fixed when an invite by email went out. Nothing is worked out
/// again, so the document is the one the invite's key was certified for.
pub(crate) async fn make_final_with(state: &Arc<AppState>, key: &str, sign: bool, stated_name: Option<String>, as_is: bool) -> Result<Result<String, Vec<ProblemOut>>, String> {
    let me = me(state).ok_or("Unlock your Vault first.")?;
    let Some((draft, draft_action, _)) = find(state, key).await? else { return Err("This draft is no longer here.".into()) };
    if !draft.draft {
        return Err("This agreement was already sent.".into());
    }
    let now = now_ms();
    let (cache, reserved) = crate::allowance::now(&state, &me).await?;
    let with_cover = match if as_is { Ok(draft.document.clone()) } else { with_cover(&draft.document, &me, now, cache.as_ref(), reserved) } {
        Ok(document) => document,
        Err(why) => return Ok(Err(vec![ProblemOut { at: String::new(), says: why }])),
    };
    let (document, _) = match final_document(&with_cover, &me, now) {
        Ok(done) => done,
        Err(problems) => return Ok(Err(problems_out(&problems))),
    };
    // A team's first agreement names the keys of everyone who starts it.
    // Asked once it is whole: a draft with the maker's cover in it that
    // leaves out who makes it does not read as anything.
    let document = match crate::phrase_keys::with_founders(state, &me, document).await {
        Ok(document) => document,
        Err(why) => return Ok(Err(vec![ProblemOut { at: String::new(), says: why }])),
    };
    let (document, agreement) = match final_document(&document, &me, now) {
        Ok(done) => done,
        Err(problems) => return Ok(Err(problems_out(&problems))),
    };
    let certificate = crate::certificate::held(&state);
    let username = my_username(&state);
    let signer = |message: &[u8]| crate::device_registry::sign_as_device(message);
    let mut signed = vec![signed_record(&agreement, format::Act::Made, &me, now, username.clone(), None, None, false, &signer, certificate.clone())?];
    if sign {
        if let Some(why) = crate::team_words::not_signed(&document) {
            return Ok(Err(vec![ProblemOut { at: String::new(), says: why }]));
        }
        let blocking = agreement.before_signing();
        if !blocking.is_empty() {
            return Ok(Err(problems_out(&blocking)));
        }
        // Whoever signs has held each attached file, the maker too: a draft
        // that came from a program or a file names files this Vault never read.
        let left = attachments_left(&agreement, &draft.seen);
        if !left.is_empty() {
            return Ok(Err(vec![ProblemOut { at: "attachments".into(), says: format!("Check your copy of each attached file before you sign. Still to check: {}.", left.join(", ")) }]));
        }
        if let crate::allowance::Cost::Out { period_end, held, .. } = crate::allowance::cost_to_sign(&agreement, &me, cache.as_ref(), reserved) {
            let says = crate::allowance::out_message("", true, period_end.as_deref(), held);
            return Ok(Err(vec![ProblemOut { at: String::new(), says: if held > 0 { format!("{says} You can also send this one without signing yet.") } else { says } }]));
        }
        signed.push(signed_record(&agreement, format::Act::Sign, &me, now, username, clean(stated_name), None, false, &signer, certificate)?);
    }
    // The files the maker attached are their own copies: checked already.
    let seen = seen_carried(&draft.seen, &agreement);
    let kept = Kept { key: agreement.hash.clone(), draft: false, document, signed, came: Came::Here, sent_at: Some(now), sent: Vec::new(), request: false, link: None, proposal: draft.proposal.clone(), counted: Vec::new(), count_reported: false, seen, brought_from: None, put_away: false };
    keep(&state, &kept).await?;
    crate::sealed::sealed_delete_inner(&state, &draft_action).await?;
    Ok(Ok(kept.key))
}

/// Sign, decline, withdraw or end an agreement this identity holds. The
/// record is added to the ones kept; the page reads the new state back.
#[tauri::command]
pub async fn agreement_act(key: String, act: String, stated_name: Option<String>, note: Option<String>, state: State<'_, Arc<AppState>>) -> Result<Row, String> {
    let me = me(&state).ok_or("Unlock your Vault first.")?;
    let act = format::Act::parse(&act).filter(|act| *act != format::Act::Made).ok_or("Not something that can be done to an agreement.")?;
    let Some((mut kept, _, _)) = find(&state, &key).await? else { return Err("This agreement is no longer here.".into()) };
    if kept.draft {
        return Err("A draft is sent before anything else can be done with it.".into());
    }
    let agreement = format::check(&kept.document).map_err(|_| "This agreement no longer passes the check.".to_string())?;
    let now = now_ms();
    let standing = format::standing(&agreement, &checked(&kept.document, &agreement, &kept.signed), now, &no_team_rule).state;
    let open = !kept.put_away && matches!(standing, format::State::Waiting | format::State::PartlySigned);
    let in_force = matches!(standing, format::State::InForce | format::State::Ending);
    let allowed = match act {
        format::Act::Sign | format::Act::Decline | format::Act::Withdraw => open,
        format::Act::End => in_force,
        // Looking at it again is for an agreement that asks for it.
        format::Act::Review => in_force && agreement.blocks.iter().any(|b| matches!(b, format::Block::Review { .. })),
        // What was promised has its own steps, on the promise.
        format::Act::Made | format::Act::Done | format::Act::Received | format::Act::Problem => false,
        // Asking for a name has its own step, with who is asked.
        format::Act::AskName => false,
        // A comment has its own step, with what is said.
        format::Act::Comment => false,
    };
    if !allowed {
        return Err(match act {
            format::Act::End => "Only an agreement that is in force can be ended.".into(),
            format::Act::Review => "Only an agreement that is in force and asks for a review can be looked at again.".into(),
            _ => "This agreement is no longer open.".to_string(),
        });
    }
    // In an agreement a team starts with, a word of this identity's counts
    // only from a device the team would know as its own, a no as well.
    if let Some(why) = crate::phrase_keys::not_mine(&state, &me, &kept.document, act == format::Act::Sign).await? {
        // It names somebody else's key for them: nobody would count their
        // no, so it closes here and nothing is sent.
        if act == format::Act::Decline {
            kept.put_away = true;
            kept.request = false;
            keep(&state, &kept).await?;
            return Ok(row(&kept, now, Some(&me), now));
        }
        return Err(why);
    }
    if act == format::Act::Sign {
        if let Some(why) = crate::team_words::not_signed(&kept.document) {
            return Err(why);
        }
        // Whoever signs starts a team with these people by these keys.
        crate::phrase_keys::all_their_own(&state, crate::phrase_keys::named_beside(&me, &kept.document)).await?;
        let left = attachments_left(&agreement, &kept.seen);
        if !left.is_empty() {
            return Err(format!("Check your copy of each attached file before you sign. Still to check: {}.", left.join(", ")));
        }
    }
    // A signature draws on the signer's own allowance, or on the maker's
    // cover when they have none left; with neither, it waits for an upgrade
    // or the next month.
    let mut covered = false;
    if act == format::Act::Sign {
        let (cache, reserved) = crate::allowance::now(&state, &me).await?;
        match crate::allowance::cost_to_sign(&agreement, &me, cache.as_ref(), reserved) {
            crate::allowance::Cost::Out { i_am_the_maker, period_end, held, .. } => {
                let maker = maker_name(&agreement, &kept.signed).unwrap_or_default();
                return Err(crate::allowance::out_message(&maker, i_am_the_maker, period_end.as_deref(), held));
            }
            crate::allowance::Cost::Covered { marked, .. } => covered = marked,
            crate::allowance::Cost::Own { .. } => {}
        }
    }
    let record = signed_record(&agreement, act, &me, now, my_username(&state), clean(stated_name), clean(note), covered, &|message| crate::device_registry::sign_as_device(message), crate::certificate::held(&state))?;
    kept.signed.push(record);
    kept.request = false;
    keep(&state, &kept).await?;
    Ok(row(&kept, now, Some(&me), now))
}

/// The records a proof carries: every one but the asks for a name and
/// the comments, which
/// prove nothing about the agreement and which an older checker does not
/// know.
pub(crate) fn for_a_proof(signed: &[Value]) -> Vec<Value> {
    let left_out = [format::Act::AskName.as_str(), format::Act::Comment.as_str()];
    signed.iter().filter(|record| !record.get("act").and_then(Value::as_str).is_some_and(|act| left_out.contains(&act))).cloned().collect()
}

/// The most asks one party keeps making of another on one agreement:
/// each is a signed record every party carries.
const ASKS_PER_PERSON: usize = 5;

/// Ask another party to sign with a certain name, while they have not
/// signed. It is a signed record of this identity's, delivered like any
/// other; the name they sign with stays theirs to state.
#[tauri::command]
pub async fn agreement_ask_name(key: String, whom: String, name: String, state: State<'_, Arc<AppState>>) -> Result<Row, String> {
    let me = me(&state).ok_or("Unlock your Vault first.")?;
    let Some((mut kept, _, _)) = find(&state, &key).await? else { return Err("This agreement is no longer here.".into()) };
    let now = now_ms();
    let record = ask_name_record(&kept, &me, &whom, &name, now, my_username(&state), &|message| crate::device_registry::sign_as_device(message), crate::certificate::held(&state))?;
    kept.signed.push(record);
    keep(&state, &kept).await?;
    Ok(row(&kept, now, Some(&me), now))
}

/// Say something about an agreement, or one clause of it, to the other
/// parties while it is open. It is a signed record of this identity's,
/// delivered like any other, and no part of the agreement.
#[tauri::command]
pub async fn agreement_comment(key: String, on: u32, text: String, state: State<'_, Arc<AppState>>) -> Result<Row, String> {
    let me = me(&state).ok_or("Unlock your Vault first.")?;
    let Some((mut kept, _, _)) = find(&state, &key).await? else { return Err("This agreement is no longer here.".into()) };
    let now = now_ms();
    let record = comment_record(&kept, &me, on, &text, now, &|message| crate::device_registry::sign_as_device(message), crate::certificate::held(&state))?;
    kept.signed.push(record);
    keep(&state, &kept).await?;
    Ok(row(&kept, now, Some(&me), now))
}

/// The record of a comment by `me` on clause `on`, or why it cannot be
/// made: the agreement is not open, `me` is not a party, there is no such
/// clause, or the words cannot be shown.
#[allow(clippy::too_many_arguments)]
pub(crate) fn comment_record(kept: &Kept, me: &str, on: u32, text: &str, now: u64, sign: &dyn Fn(&[u8]) -> Option<([u8; 32], Vec<u8>)>, certificate: Option<flowsta_certificates::DeviceCertificate>) -> Result<Value, String> {
    if kept.draft {
        return Err("A draft is sent before anything else can be done with it.".into());
    }
    if kept.request {
        return Err("Accept this request before commenting on it.".into());
    }
    let agreement = format::check(&kept.document).map_err(|_| "This agreement no longer passes the check.".to_string())?;
    let records = checked(&kept.document, &agreement, &kept.signed);
    let standing = format::standing(&agreement, &records, now, &no_team_rule);
    if !matches!(standing.state, format::State::Waiting | format::State::PartlySigned) {
        return Err("This agreement is no longer open, so it takes no more comments.".into());
    }
    if !standing.parties.iter().any(|(party, _)| matches!(party, format::Party::Person(did) if did == me)) {
        return Err("Only the people agreeing can comment on it.".into());
    }
    let text: String = text.chars().filter(|c| !c.is_control()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return Err("Type what you want to say.".into());
    }
    if text.chars().count() > format::MAX_COMMENT {
        return Err(format!("A comment is {} characters at most.", format::MAX_COMMENT));
    }
    if records.iter().filter(|c| c.signed.act == format::Act::Comment && c.signed.signer == me).count() >= COMMENTS_PER_PERSON {
        return Err("You have commented many times on this one. Suggest a change, or talk it through.".into());
    }
    sign_as(&agreement, format::Signed { act: format::Act::Comment, party: me.to_string(), signer: me.to_string(), at: now, username: None, stated_name: None, note: None, covered: false, promise: None, handed: None, answers: None, asks: None, comment: Some(format::Comment { on, text }), phrase_key: None, device_key: None, certificate: None, signature: Vec::new() }, sign, certificate)
}

/// The record that asks `whom` to sign with `name`, or why it cannot be
/// made: the agreement is not open, the person is not a party still to
/// sign, or the name cannot be shown.
#[allow(clippy::too_many_arguments)]
pub(crate) fn ask_name_record(kept: &Kept, me: &str, whom: &str, name: &str, now: u64, username: Option<String>, sign: &dyn Fn(&[u8]) -> Option<([u8; 32], Vec<u8>)>, certificate: Option<flowsta_certificates::DeviceCertificate>) -> Result<Value, String> {
    if kept.draft {
        return Err("A draft is sent before anything else can be done with it.".into());
    }
    if kept.request {
        return Err("Accept this request before asking anything about it.".into());
    }
    let agreement = format::check(&kept.document).map_err(|_| "This agreement no longer passes the check.".to_string())?;
    let records = checked(&kept.document, &agreement, &kept.signed);
    let standing = format::standing(&agreement, &records, now, &no_team_rule);
    if !matches!(standing.state, format::State::Waiting | format::State::PartlySigned) {
        return Err("This agreement is no longer open.".into());
    }
    let waiting = standing.parties.iter().any(|(party, state)| matches!(party, format::Party::Person(did) if did == whom) && matches!(state, format::PartyState::Waiting));
    if whom == me || !waiting {
        return Err("Only someone who has not signed yet can be asked to change their name.".into());
    }
    let name = crate::delivery::clean_shown(name).ok_or("Type the name you would like them to sign with.")?;
    let asked_before = records.iter().filter(|c| c.signed.act == format::Act::AskName && c.signed.signer == me && c.signed.asks.as_ref().is_some_and(|asks| asks.whom == whom)).count();
    if asked_before >= ASKS_PER_PERSON {
        return Err("You have asked them a few times already. Talk to them about the name.".into());
    }
    sign_as(&agreement, format::Signed { act: format::Act::AskName, party: me.to_string(), signer: me.to_string(), at: now, username, stated_name: None, note: None, covered: false, promise: None, handed: None, answers: None, asks: Some(format::Ask { whom: whom.to_string(), name }), comment: None, phrase_key: None, device_key: None, certificate: None, signature: Vec::new() }, sign, certificate)
}

/// Ties the versions of an agreement together. A version that a newer one
/// replaces reads "replaced" while the newer one is open or has come into
/// force: only one version is open for signing at a time, and a signature
/// never moves from one version to another. A newer version that was
/// declined, withdrawn or ran out leaves the older one as it stands.
pub(crate) fn link_versions(rows: &mut [Row]) {
    let newer: Vec<(String, String, &'static str)> = rows
        .iter()
        .filter(|row| row.state != "draft" && !row.request)
        .filter_map(|row| row.replaces.clone().map(|hash| (hash, row.key.clone(), row.state)))
        .collect();
    for row in rows.iter_mut().filter(|row| row.state != "draft") {
        let Some(hash) = row.hash.as_deref() else { continue };
        let Some((_, key, state)) = newer.iter().find(|(replaced, _, state)| replaced == hash && !matches!(*state, "declined" | "withdrawn" | "expired")) else { continue };
        row.newer = Some(key.clone());
        if matches!(row.state, "waiting" | "partly_signed") || matches!(*state, "in_force" | "ending" | "ended") {
            row.state = "replaced";
            row.waiting_for_me = false;
        }
    }
}

/// What a new version starts from: the document as it stands, without who
/// made it and when, pointing at the version it replaces.
pub(crate) fn next_version(document: &Value, replaces: &str) -> Value {
    let mut next = document.clone();
    if let Some(map) = next.as_object_mut() {
        for member in ["made_by", "made_at", "open_until", "written_by"] {
            map.remove(member);
        }
        map.insert("replaces".into(), json!(replaces));
    }
    next
}

/// "Suggest a change": a draft of a new version, opened in the builder. It
/// is this person's until they send it; the version it replaces stands
/// until the new one is signed.
#[tauri::command]
pub async fn agreement_suggest_change(key: String, state: State<'_, Arc<AppState>>) -> Result<String, String> {
    let Some((kept, _, _)) = find(&state, &key).await? else { return Err("This agreement is no longer here.".into()) };
    if kept.draft {
        return Err("A draft is edited as it is.".into());
    }
    let draft = Kept { key: new_draft_key(), draft: true, document: next_version(&kept.document, &kept.key), signed: Vec::new(), came: Came::Here, sent_at: None, sent: Vec::new(), request: false, link: None, proposal: None, counted: Vec::new(), count_reported: false, seen: Vec::new(), brought_from: None, put_away: false };
    keep(&state, &draft).await?;
    Ok(draft.key)
}

/// Names this Vault found by looking a person up come before the name a
/// record gives: the lookup was this Vault's own, the record's is a claim.
pub(crate) fn name_parties(rows: &mut [Row], found: &std::collections::HashMap<String, String>) {
    for party in rows.iter_mut().flat_map(|row| row.parties.iter_mut()).filter(|party| party.kind == "person") {
        // The name a person signed with is theirs and fixed: it comes
        // before anything this Vault has looked up since.
        if let Some(signed) = party.signed_as.clone() {
            party.name = Some(match party.name.as_deref() {
                Some(username) if username.starts_with('@') => format!("{signed} ({username})"),
                _ => signed,
            });
        } else if let Some(name) = found.get(&party.who) {
            party.name = Some(name.clone());
        }
    }
    // Whoever asked for a name is named as their own row names them.
    for row in rows.iter_mut() {
        let names: Vec<(String, Option<String>)> = row.parties.iter().map(|party| (party.who.clone(), party.name.clone())).collect();
        for ask in row.parties.iter_mut().flat_map(|party| party.asked.iter_mut()) {
            ask.by_name = names.iter().find(|(who, _)| *who == ask.by).and_then(|(_, name)| name.clone());
        }
        for said in row.comments.iter_mut() {
            said.by_name = names.iter().find(|(who, _)| *who == said.by).and_then(|(_, name)| name.clone());
        }
    }
}

/// How people are named on this identity's screens: everyone it has
/// looked up, and itself by the name it shows.
pub(crate) fn people_labels(state: &AppState) -> std::collections::HashMap<String, String> {
    let mut labels = crate::delivery::labels(&state.identity_root());
    let mine = state.vault_config.lock().unwrap().as_ref().and_then(|c| Some((written_one_way(&c.did), crate::delivery::clean_shown(c.display_name.as_deref()?)?)));
    if let Some((me, name)) = mine {
        let label = match labels.get(&me) {
            Some(username) if username.starts_with('@') => format!("{name} ({username})"),
            _ => name,
        };
        labels.insert(me, label);
    }
    labels
}

/// Shows a person by whole identity, with the name this Vault knows them
/// by in front when there is one. Never the identity cut short: two
/// identities can share a beginning and an end.
pub(crate) struct Named<'a>(pub &'a std::collections::HashMap<String, String>);
impl format::Show for Named<'_> {
    fn person(&self, did: &str) -> String {
        match self.0.get(did) {
            Some(name) => format!("{name}, {did}"),
            None => did.to_string(),
        }
    }
}

/// The list: what is waiting for this person first, then the newest.
#[tauri::command]
pub async fn agreements_list(state: State<'_, Arc<AppState>>) -> Result<Vec<Row>, String> {
    let (me, now) = (me(&state), now_ms());
    let held = all(&state).await?;
    let mut rows: Vec<Row> = held.iter().map(|(kept, _, updated_at)| row(kept, *updated_at, me.as_deref(), now)).collect();
    mark_second_uses(&mut rows, &held.iter().map(|(kept, _, _)| kept).collect::<Vec<_>>());
    link_versions(&mut rows);
    let labels = people_labels(&state);
    name_parties(&mut rows, &labels);
    // What is new since each was last opened; news of one no longer held is forgotten.
    let news = crate::news::place(&state).map(|place| crate::news::keep_only(&place, &|key| rows.iter().any(|row| row.key == key))).unwrap_or_default();
    for row in rows.iter_mut() {
        if let Some(items) = news.get(&row.key) {
            row.news = crate::news::named(items.clone(), &labels);
        }
    }
    // Every version of one agreement is one row: the newest this identity
    // holds, carrying what is new in the ones before it.
    let newest = |rows: &[Row], from: &Row| {
        let (mut key, mut steps) = (from.newer.clone(), 0);
        while let Some(next) = key.as_ref().and_then(|key| rows.iter().find(|row| &row.key == key)).and_then(|row| row.newer.clone()).filter(|_| steps < 50) {
            key = Some(next);
            steps += 1;
        }
        key
    };
    let older: Vec<(Option<String>, Vec<crate::news::NewsOut>)> = rows.iter().filter(|row| row.newer.is_some() && !row.news.is_empty()).map(|row| (newest(&rows, row), row.news.clone())).collect();
    for (newer, items) in older {
        if let Some(row) = rows.iter_mut().find(|row| Some(&row.key) == newer.as_ref()) {
            row.news.extend(items);
        }
    }
    rows.retain(|row| row.newer.is_none());
    rows.sort_by(|a, b| b.waiting_for_me.cmp(&a.waiting_for_me).then(b.updated_at.cmp(&a.updated_at)));
    Ok(rows)
}

/// One agreement, for its page: the row, the document, and the Vault's own
/// summary when the document passes the check (the problems when not).
#[derive(Serialize, Clone, Debug)]
pub struct Detail {
    pub row: Row,
    pub document: Value,
    pub checked: CheckedText,
    pub came: Came,
    /// Where this identity's seal of it stands, once it is in force.
    pub seal: Option<crate::seals::SealRow>,
    /// The version this one replaces, when this identity holds it.
    pub before: Option<Value>,
    /// That version clause by clause, as the summary of this one is, so
    /// the page can show what changed where it changed.
    pub before_in_order: Option<Value>,
    /// True when the version this one names as the one it replaces has
    /// already been replaced by another that came into force: what
    /// changed is then shown against a version that no longer stands.
    pub before_passed_over: bool,
    /// What signing it costs this person, while they can still sign it.
    pub cost: Option<crate::allowance::Cost>,
    /// The maker as the page names them: the username they gave when they
    /// made it, or the short form of their identity.
    pub maker_name: Option<String>,
    /// The name this identity shows: what "your name as you state it" starts as.
    pub my_name: Option<String>,
    /// The attached files this person has checked a copy of, by SHA-256.
    pub seen: Vec<String>,
    /// Where its review stands, when it asks for one and is in force.
    pub review: Option<ReviewOut>,
    /// The document its words were pulled in from, while it is a draft.
    pub brought_from: Option<crate::words::BroughtFrom>,
    /// When it is a team's agreement: its tools and what it says is kept.
    pub team: Option<crate::team_home::WrittenOut>,
    /// Where each thing promised in it stands.
    pub promises: Vec<crate::promises::PromiseOut>,
    /// Its signed records, oldest first: who did what, when.
    pub happened: Vec<HappenedOut>,
}

/// One signed record of an agreement, for the page's list of what has
/// happened: who did what, when.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct HappenedOut {
    /// "made", "sign", "decline", "withdraw", "end" or "review".
    pub kind: String,
    pub who: String,
    /// The person as this Vault names them; `None` when it knows no name.
    pub who_name: Option<String>,
    pub mine: bool,
    pub at: u64,
}

/// What has happened to an agreement, oldest first, from its signed
/// records. Comments, asks for a name and what was said about a promise
/// are shown where they belong and are left out here.
pub(crate) fn happened(kept: &Kept, me: Option<&str>, labels: &std::collections::HashMap<String, String>) -> Vec<HappenedOut> {
    let mut out: Vec<HappenedOut> = kept
        .signed
        .iter()
        .filter_map(|record| {
            let kind = record.get("act").and_then(Value::as_str)?;
            if !["made", "sign", "decline", "withdraw", "end", "review"].contains(&kind) {
                return None;
            }
            let who = record.get("signer").and_then(Value::as_str)?.to_string();
            let at = record.get("at").and_then(Value::as_u64)?;
            Some(HappenedOut { kind: kind.to_string(), who_name: labels.get(&who).cloned(), mine: me == Some(who.as_str()), who, at })
        })
        .collect();
    out.sort_by_key(|one| one.at);
    out
}

/// One line of Activity about an agreement: who did what to which one, when.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ActivityOut {
    pub key: String,
    pub title: String,
    #[serde(flatten)]
    pub what: HappenedOut,
    /// True for the signature that brought it into force.
    pub in_force: bool,
    /// Who this person signed for, as the agreement says it.
    pub signed_for: Option<String>,
}

/// What has happened to one agreement, as Activity takes it. A draft and a
/// request this person has not accepted have nothing to say there.
pub(crate) fn activity_lines(kept: &Kept, me: Option<&str>, labels: &std::collections::HashMap<String, String>, now: u64) -> Vec<ActivityOut> {
    if kept.draft || kept.request {
        return Vec::new();
    }
    let this = row(kept, 0, me, now);
    let lines = happened(kept, me, labels);
    // The state it reached is read from the last signature: nothing is
    // signed after an agreement is in force.
    let last = lines.iter().rposition(|one| one.kind == "sign").filter(|_| matches!(this.state, "in_force" | "ending" | "ended"));
    let for_whom = |what: &HappenedOut| {
        let mine = this.parties.iter().find(|party| what.mine && what.kind == "sign" && party.is_me)?;
        mine.signs_for.first().map(|one| one.for_whom.clone())
    };
    lines.into_iter().enumerate().map(|(i, what)| ActivityOut { key: kept.key.clone(), title: this.title.clone(), signed_for: for_whom(&what), what, in_force: last == Some(i) }).collect()
}

/// What has happened to every agreement this identity holds, newest first.
#[tauri::command]
pub async fn agreements_activity(state: State<'_, Arc<AppState>>) -> Result<Vec<ActivityOut>, String> {
    let (me, now, labels) = (me(&state), now_ms(), people_labels(&state));
    let mut lines: Vec<ActivityOut> = all(&state).await?.iter().flat_map(|(kept, _, _)| activity_lines(kept, me.as_deref(), &labels, now)).collect();
    lines.sort_by_key(|line| std::cmp::Reverse(line.what.at));
    lines.truncate(500);
    Ok(lines)
}

/// The review of an agreement, as its page shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ReviewOut {
    /// When everyone was last asked to look at it again, if they have been.
    pub asked_at: Option<u64>,
    pub next_at: u64,
    /// True when this person is asked and has not looked since.
    pub waits_for_me: bool,
    /// The people who have looked since they were asked, and when.
    pub looked: Vec<(String, u64)>,
}

pub(crate) fn review_out(kept: &Kept, me: Option<&str>, now: u64) -> Option<ReviewOut> {
    if kept.draft {
        return None;
    }
    let agreement = format::check(&kept.document).ok()?;
    let records = checked(&kept.document, &agreement, &kept.signed);
    let standing = format::standing(&agreement, &records, now, &no_team_rule);
    let review = format::review(&agreement, &records, &standing, now)?;
    let looked: Vec<(String, u64)> = review.looked.iter().filter_map(|(party, at)| match (party, at) {
        (format::Party::Person(did), Some(at)) => Some((did.clone(), *at)),
        _ => None,
    }).collect();
    let i_am_a_party = me.is_some_and(|me| review.looked.iter().any(|(party, _)| matches!(party, format::Party::Person(did) if did == me)));
    let waits_for_me = review.asked_at.is_some() && i_am_a_party && !looked.iter().any(|(did, _)| Some(did.as_str()) == me);
    Some(ReviewOut { asked_at: review.asked_at, next_at: review.next_at, waits_for_me, looked })
}

/// "Print or save as PDF": the system's own print dialog for the page the
/// person is reading. Nothing leaves the device; the PDF is the system's.
#[tauri::command]
pub fn agreement_print(window: tauri::WebviewWindow) -> Result<(), String> {
    window.print().map_err(|e| format!("The print dialog could not be opened: {e}"))
}

/// The attached files this person has not checked a copy of yet, by name.
pub(crate) fn attachments_left(agreement: &format::Agreement, seen: &[String]) -> Vec<String> {
    agreement.attachments.iter().filter(|a| !seen.contains(&a.sha256)).map(|a| a.name.clone()).collect()
}

/// The SHA-256 of a file, read in pieces.
#[cfg(test)]
fn file_sha256(path: &str) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = std::fs::File::open(path).map_err(|e| format!("The file could not be read: {e}"))?;
    let (mut hasher, mut piece) = (Sha256::new(), vec![0u8; 1 << 16]);
    loop {
        let n = file.read(&mut piece).map_err(|e| format!("The file could not be read: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&piece[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// "Check my copy": true when the file the person picked is, byte for byte,
/// the file the agreement names. The agreement carries a file's name and
/// fingerprint, never the file; a signer checks the copy they were given
/// before they sign.
#[tauri::command]
pub async fn agreement_check_attachment(key: String, name: String, path: String, state: State<'_, Arc<AppState>>) -> Result<CopyCheck, String> {
    let named = |kept: &Kept| -> Result<format::Attachment, String> {
        let agreement = format::check(&kept.document).map_err(|_| "This agreement no longer passes the check.".to_string())?;
        agreement.attachments.iter().find(|a| a.name == name).cloned().ok_or_else(|| "The agreement names no such file.".to_string())
    };
    let Some((kept, _, _)) = find(&state, &key).await? else { return Err("This agreement is no longer here.".into()) };
    named(&kept)?;
    let found = tokio::task::spawn_blocking(move || crate::promises::fingerprints(&path)).await.map_err(|e| e.to_string())??;
    // Read again: reading a large file takes a while, and a record may
    // have arrived, or the file's entry changed, in the meantime.
    let Some((mut kept, _, _)) = find(&state, &key).await? else { return Err("This agreement is no longer here.".into()) };
    let check = copy_check(&named(&kept)?, &found);
    if let Some(seen) = seen_after(&kept.seen, &check, &found.sha256) {
        kept.seen = seen;
        keep(&state, &kept).await?;
    }
    Ok(check)
}

/// How a person's copy compares with an attached file.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct CopyCheck {
    /// Byte for byte the file the agreement names.
    pub same: bool,
    /// When it is not, and both are pictures: how alike they look, 0 to 100.
    /// A hint for the person and nothing more.
    pub alike: Option<u32>,
    /// It is the very file, and the agreement says it looks like some
    /// other picture: whoever wrote the agreement described it wrongly.
    pub described_wrongly: bool,
}

/// From this on, two pictures are said to look alike.
const LOOKS_ALIKE: u32 = 90;

/// The same file by its SHA-256, or not, with how alike two pictures look
/// as a hint. The look an agreement gives for a file is its maker's claim:
/// when the very file does not look like it, that is said, so a look
/// written for one picture cannot vouch for another.
pub(crate) fn copy_check(attached: &format::Attachment, found: &format::Handed) -> CopyCheck {
    let claimed = format::Handed { name: attached.name.clone(), sha256: attached.sha256.clone(), perceptual: attached.perceptual.clone() };
    let compared = crate::promises::compare(&claimed, found);
    let described_wrongly = compared.same
        && attached.perceptual.is_some()
        && !crate::promises::compare(&format::Handed { sha256: String::new(), ..claimed }, found).alike.is_some_and(|alike| alike >= LOOKS_ALIKE);
    CopyCheck { same: compared.same, alike: compared.alike, described_wrongly }
}

/// The checked copies after one more check, when that adds one: only the
/// very file counts, and not one the agreement describes as another picture.
pub(crate) fn seen_after(seen: &[String], check: &CopyCheck, sha256: &str) -> Option<Vec<String>> {
    (check.same && !check.described_wrongly && !seen.iter().any(|known| known == sha256)).then(|| seen.iter().cloned().chain([sha256.to_string()]).collect())
}

/// The checked copies a sent agreement starts with: the ones its maker
/// checked on the draft, for the files the final document names.
pub(crate) fn seen_carried(draft_seen: &[String], agreement: &format::Agreement) -> Vec<String> {
    draft_seen.iter().filter(|sha| agreement.attachments.iter().any(|a| a.sha256 == **sha)).cloned().collect()
}

/// A file to attach to a draft, as the document will name it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ToAttach {
    pub name: String,
    pub sha256: String,
    /// For a picture: how it looks, so a resized copy can be told apart from another file.
    pub perceptual: Option<String>,
}

/// The fingerprints of a file its maker attaches to a draft. The file is
/// read and nothing of it is kept or sent: the agreement names it by its
/// hash, and the maker's own copy counts as checked.
#[tauri::command]
pub async fn agreement_attach(key: String, path: String, state: State<'_, Arc<AppState>>) -> Result<ToAttach, String> {
    let editable = |state: &Arc<AppState>, key: &str| {
        let (state, key) = (state.clone(), key.to_string());
        async move {
            let Some((kept, _, _)) = find(&state, &key).await? else { return Err("This draft is no longer here.".to_string()) };
            if !kept.draft {
                return Err("This agreement was sent and can no longer be edited. Use \"Suggest a change\".".to_string());
            }
            if crate::email_invites::waits_on_invites(&state, &key).await? {
                return Err("This draft is waiting for someone to open their invite, and is sent as it stands when they do. Take the invite back to change it.".to_string());
            }
            Ok(kept)
        }
    };
    editable(&state, &key).await?;
    let found = tokio::task::spawn_blocking(move || crate::promises::fingerprints(&path)).await.map_err(|e| e.to_string())??;
    // Read again after the file: the draft may have been sent meanwhile.
    let mut kept = editable(&state, &key).await?;
    if !kept.seen.contains(&found.sha256) {
        kept.seen.push(found.sha256.clone());
        keep(&state, &kept).await?;
    }
    Ok(ToAttach { name: attachment_name(&found.name), sha256: found.sha256, perceptual: found.perceptual })
}

/// A file's name as the format takes it: nothing that cannot be shown.
pub(crate) fn attachment_name(name: &str) -> String {
    let shown: String = name.chars().filter(|c| !c.is_control() && !matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{2028}' | '\u{2029}')).take(200).collect();
    let shown = shown.trim();
    if shown.is_empty() { "file".into() } else { shown.to_string() }
}

/// The maker's name as their own `made` record gives it, or their short identity.
pub(crate) fn maker_name(agreement: &format::Agreement, signed: &[Value]) -> Option<String> {
    let maker = agreement.made_by.as_deref()?;
    let given = signed.iter().filter_map(|record| format::check_signed(agreement, record, &NoRecords).ok()).find(|c| c.signed.act == format::Act::Made && c.signed.signer == maker).and_then(|c| c.signed.username);
    Some(given.map(|name| format!("@{name}")).unwrap_or_else(|| format::short(maker)))
}

/// The cover this maker's draft gets when it is sent: asked for in the
/// draft ("I cover everyone"), or the one every agreement gets when the
/// maker has signatures free (for a signer who has run out).
pub(crate) fn with_cover(draft: &Value, maker: &str, now: u64, cache: Option<&crate::quota_cache::QuotaCache>, reserved: u32) -> Result<Value, String> {
    let mut document = draft.clone();
    let for_everyone = document.get("cover").and_then(|c| c.get("when")).and_then(Value::as_str) == Some("always");
    if let Some(map) = document.as_object_mut() {
        map.remove("cover");
    }
    // Who is agreeing, read from the document as it will be sent.
    let Ok((_, agreement)) = final_document(&document, maker, now) else { return Ok(document) };
    let parties = agreement.parties();
    let own = parties.iter().any(|p| matches!(p, format::Party::Person(did) if did == maker)) as u32;
    let others = parties.len() as u32 - own;
    if let Some((everyone, up_to)) = crate::allowance::cover_to_write(for_everyone, others, own, cache, reserved)? {
        document["cover"] = json!({ "when": if everyone { "always" } else { "signer_is_out" }, "up_to": up_to });
    }
    Ok(document)
}

/// "Seal now": this identity's seal of the agreement goes on the public
/// record at once, where it would have waited for the day's batch.
#[tauri::command]
pub async fn agreement_seal_now(key: String, state: State<'_, Arc<AppState>>) -> Result<Option<crate::seals::SealRow>, String> {
    crate::seals::seal_now(&state, &key).await?;
    Ok(crate::seals::seal_of(&state, &key).await)
}

/// Whether the version `key` says it replaces was already replaced by a
/// different version that came into force. A sender picks what a new
/// version names; the reader is told when it is not the one that stands.
pub(crate) fn passed_over(rows: &[Row], key: &str) -> bool {
    let Some(replaced) = rows.iter().find(|row| row.key == key).and_then(|row| row.replaces.as_ref()) else { return false };
    rows.iter().any(|row| row.key != key && row.replaces.as_ref() == Some(replaced) && matches!(row.state, "in_force" | "ending" | "ended"))
}

#[tauri::command]
pub async fn agreement_open(key: String, seen: Option<bool>, state: State<'_, Arc<AppState>>, app: tauri::AppHandle) -> Result<Option<Detail>, String> {
    // `seen`: a person is looking at it. A reload behind a hidden window
    // says false, and what is new stays marked.
    open_detail(key, state, if seen.unwrap_or(false) { Some(app) } else { None }).await
}

/// An agreement as it is read. With `seen_by_person` (the window opened
/// it) what was new in it is given this once and no longer counted; a
/// program reading it for the person leaves their marks as they are.
pub async fn open_detail(key: String, state: State<'_, Arc<AppState>>, seen_by_person: Option<tauri::AppHandle>) -> Result<Option<Detail>, String> {
    let Some((kept, _, updated_at)) = find(&state, &key).await? else { return Ok(None) };
    let text = serde_json::to_string(&kept.document).map_err(|e| e.to_string())?;
    let seal = crate::seals::seal_of(&state, &kept.key).await;
    let (me, now) = (me(&state), now_ms());
    let held = all(&state).await?;
    let mut rows: Vec<Row> = held.iter().map(|(kept, _, updated_at)| row(kept, *updated_at, me.as_deref(), now)).collect();
    mark_second_uses(&mut rows, &held.iter().map(|(kept, _, _)| kept).collect::<Vec<_>>());
    link_versions(&mut rows);
    name_parties(&mut rows, &people_labels(&state));
    let before_passed_over = passed_over(&rows, &kept.key);
    // Every version before this one, however many there were.
    let mut versions_before: Vec<String> = Vec::new();
    let mut at = vec![kept.key.clone()];
    while let Some(key) = at.pop() {
        for row in rows.iter().filter(|row| row.newer.as_deref() == Some(key.as_str())) {
            if !versions_before.contains(&row.key) && row.key != kept.key {
                versions_before.push(row.key.clone());
                at.push(row.key.clone());
            }
        }
    }
    let Some(mut this) = rows.into_iter().find(|row| row.key == kept.key) else { return Ok(None) };
    // Opened is seen: what was new, in it and in the version it replaced,
    // is shown this once and no longer counted.
    let mut seen_now = Vec::new();
    let place = crate::news::place(&state);
    match (seen_by_person, place) {
        (_, None) => {}
        (Some(app), Some(place)) => {
            for key in std::iter::once(&kept.key).chain(&versions_before) {
                seen_now.extend(crate::news::take(&place, key));
            }
            if !seen_now.is_empty() {
                use tauri::Emitter;
                let _ = app.emit("agreements-news", json!({}));
            }
        }
        (None, Some(place)) => {
            let news = crate::news::read(&place);
            for key in std::iter::once(&kept.key).chain(&versions_before) {
                seen_now.extend(news.get(key).cloned().unwrap_or_default());
            }
        }
    }
    this.news = crate::news::named(seen_now, &people_labels(&state));
    let before = this.replaces.as_ref().and_then(|hash| held.iter().find(|(kept, _, _)| !kept.draft && kept.key == *hash)).map(|(kept, _, _)| kept.document.clone());
    let _ = updated_at;
    // What signing costs, for the maker of a draft and for a party who has not answered.
    let (mut cost, mut maker) = (None, None);
    if let Some(me) = me.as_deref() {
        let as_sent = if kept.draft { final_document(&kept.document, me, now).ok().map(|(_, agreement)| agreement) } else { format::check(&kept.document).ok() };
        if let Some(agreement) = as_sent {
            maker = maker_name(&agreement, &kept.signed);
            if kept.draft || this.waiting_for_me {
                let cache = crate::quota_cache::read(&state.identity_root()).ok().flatten();
                let kepts: Vec<Kept> = held.iter().map(|(kept, _, _)| kept.clone()).collect();
                cost = Some(crate::allowance::cost_to_sign(&agreement, me, cache.as_ref(), crate::allowance::reserved(&kepts, me, now)).naming(crate::allowance::holding(&kepts, me, now)));
            }
        }
    }
    let review = review_out(&kept, me.as_deref(), now);
    let promises = crate::promises::shown(&state, &kept, me.as_deref(), now).await;
    // The summary names each person as the parties card does: by the name
    // they signed with once they have, by what this Vault knows until then.
    let mut names = people_labels(&state);
    for party in this.parties.iter().filter(|party| party.signed_as.is_some()) {
        if let Some(name) = &party.name {
            names.insert(party.who.clone(), name.clone());
        }
    }
    let my_name = state.vault_config.lock().unwrap().as_ref().and_then(|c| crate::delivery::clean_shown(c.display_name.as_deref()?));
    Ok(Some(Detail { happened: happened(&kept, me.as_deref(), &names), promises, team: crate::team_home::written(&kept.document), row: this, review, brought_from: kept.brought_from.clone().filter(|_| kept.draft), checked: match me.as_deref() { Some(me) if kept.draft => check_draft_text(&text, me, now, &names), _ => check_text_named(&text, &names) }, my_name, seen: kept.seen, document: kept.document, came: kept.came, seal, before_passed_over, before_in_order: before.as_ref().and_then(|document| format::check(document).ok()).map(|agreement| summary_json(&agreement, &names)["in_order"].clone()), before, cost, maker_name: maker }))
}

/// One signed record this identity made on an agreement, as the Signatures
/// lists take it: every record on one agreement is one row there.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct SignatureRecord {
    pub kind: &'static str,
    /// The agreement's key: what the record was made on.
    pub thing_id: String,
    pub action_hash: String,
    pub title: String,
    pub signed_at: u64,
    /// "made", "sign", "decline", "withdraw", "end" or "review".
    pub act: &'static str,
    /// For a signature: "own", "covered", "held" or "none" (allowance.rs).
    /// Empty for any other act: only signing draws on the allowance.
    pub counts: &'static str,
    /// The agreement's state now, as its row gives it.
    pub state: &'static str,
}

pub(crate) fn signature_records(kept: &Kept, me: &str, now: u64) -> Vec<SignatureRecord> {
    if kept.draft {
        return Vec::new();
    }
    let Ok(agreement) = format::check(&kept.document) else { return Vec::new() };
    let this = row(kept, 0, Some(me), now);
    checked(&kept.document, &agreement, &kept.signed)
        .iter()
        // An ask for a name is no signature a person looks for in a list.
        .filter(|record| record.signed.signer == me && !matches!(record.signed.act, format::Act::AskName | format::Act::Comment))
        .map(|record| SignatureRecord {
            kind: "agreement",
            thing_id: kept.key.clone(),
            action_hash: format!("agreement:{}:{}:{}", kept.key, record.signed.act.as_str(), record.signed.at),
            title: this.title.clone(),
            signed_at: record.signed.at,
            act: record.signed.act.as_str(),
            counts: if record.signed.act == format::Act::Sign { crate::allowance::counts_of(kept, me, now) } else { "" },
            state: this.state,
        })
        .collect()
}

/// Every signed record this identity has made on the agreements it holds,
/// for the Signatures lists.
#[tauri::command]
pub async fn agreement_signatures(state: State<'_, Arc<AppState>>) -> Result<Vec<SignatureRecord>, String> {
    let Some(me) = me(&state) else { return Ok(Vec::new()) };
    let now = now_ms();
    Ok(all(&state).await?.iter().flat_map(|(kept, _, _)| signature_records(kept, &me, now)).collect())
}

/// Checks a text against the format without keeping anything.
#[tauri::command]
pub fn agreement_check(text: String, state: State<'_, Arc<AppState>>) -> CheckedText {
    let names = people_labels(&state);
    match me(&state) {
        Some(me) => check_draft_text(&text, &me, now_ms(), &names),
        None => check_text_named(&text, &names),
    }
}

/// Saves a draft made in this Vault, new or being edited. A draft is saved
/// whatever the check says of it: it is being written.
#[tauri::command]
pub async fn agreement_save_draft(key: Option<String>, document: Value, state: State<'_, Arc<AppState>>) -> Result<String, String> {
    if !document.is_object() {
        return Err("A draft is a JSON object.".into());
    }
    let kept = match key {
        Some(key) => match find(&state, &key).await? {
            Some((held, _, _)) if held.draft && held.document != document && crate::email_invites::waits_on_invites(&state, &key).await? => {
                return Err("This draft is waiting for someone to open their invite, and is sent as it stands when they do. Take the invite back to change it.".into())
            }
            Some((held, _, _)) if held.draft => Kept { document, ..held },
            Some(_) => return Err("This agreement was sent and can no longer be edited. Use \"Suggest a change\".".into()),
            None => return Err("This draft is no longer here.".into()),
        },
        None => Kept { key: new_draft_key(), draft: true, document, signed: Vec::new(), came: Came::Here, sent_at: None, sent: Vec::new(), request: false, link: None, proposal: None, counted: Vec::new(), count_reported: false, seen: Vec::new(), brought_from: None, put_away: false },
    };
    keep(&state, &kept).await?;
    Ok(kept.key)
}

/// What bringing a file in did: the key it is kept under, or what is wrong
/// with it.
#[derive(Serialize, Clone, Debug)]
pub struct Brought {
    pub key: Option<String>,
    pub draft: bool,
    pub checked: CheckedText,
    /// The file was a proof: what it proves. Nothing of it is kept.
    pub proof: Option<ProofOut>,
}

/// What a proof file someone handed over proves, checked on this device.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ProofOut {
    pub title: String,
    /// Every record and seal in it holds, and it carries a signature.
    pub proves: bool,
    /// How many records in it did not hold and were left out.
    pub refused: usize,
    /// It shows seals, and the public signing network was read for them.
    pub looked_up: bool,
    /// It shows seals.
    pub sealed: bool,
    /// A seal it shows could not be settled yet: the public record was not
    /// read, or a seal made a short time ago is not on this device's copy
    /// of it. Checking the same file again later can find it.
    pub look_again: bool,
    pub says: Vec<String>,
}

/// How long after it was made a seal may still be on its way to this
/// device's copy of the public record. A seal older than this that is not
/// found is said to be missing.
const SEAL_ON_ITS_WAY_MS: u64 = 24 * 60 * 60 * 1000;

/// A proof checked against the seals found on the public record: `found`
/// holds a list for every root the proof shows, or is `None` when the
/// record could not be read (then no seal is said to be on it or missing).
/// A seal made within the last day and not found is said to be on its way,
/// not missing: the record reaches each device in its own time.
pub(crate) fn proof_out(file: &format::ProofFile, found: Option<&[([u8; 32], Vec<format::PublicSeal>)]>, now: u64) -> ProofOut {
    let look = |root: &[u8; 32]| found.into_iter().flatten().find(|(have, _)| have == root).map(|(_, list)| list.clone()).unwrap_or_default();
    let proven = format::check_proof(file, &flowsta_certificates::NoRecords, found.map(|_| &look as &dyn Fn(&[u8; 32]) -> Vec<format::PublicSeal>));
    // The checker lists a finding for each seal in the file's order, and
    // its sentences end with one line for each seal and a closing line.
    let on_its_way: Vec<bool> = proven.seals.iter().zip(&file.seals).map(|((_, finding), shown)| *finding == format::SealFinding::NotOnRecord && now.saturating_sub(shown.sealed_at) < SEAL_ON_ITS_WAY_MS).collect();
    let seals_hold = proven.seals.iter().zip(&on_its_way).all(|((_, finding), waiting)| *waiting || matches!(finding, format::SealFinding::Sealed { .. } | format::SealFinding::NotLookedUp));
    let mut says = proven.says(&|did: &str| format::short(did));
    let first_seal_line = says.len().saturating_sub(proven.seals.len() + 1);
    for (i, ((signer, _), _)) in proven.seals.iter().zip(&on_its_way).enumerate().filter(|(_, (_, waiting))| **waiting) {
        if let Some(line) = says.get_mut(first_seal_line + i) {
            *line = format!("{}'s signature matches the seal this file shows. The seal was made a short time ago and is not on this device's copy of the public record yet, so no date is proved yet.", format::short(signer));
        }
    }
    let not_read = found.is_none() && proven.seals.iter().any(|(_, finding)| *finding == format::SealFinding::NotLookedUp);
    ProofOut {
        title: file.agreement.title.clone(),
        proves: proven.refused == 0 && seals_hold && !proven.records.is_empty(),
        refused: proven.refused,
        looked_up: found.is_some() && !file.seals.is_empty(),
        sealed: !file.seals.is_empty(),
        look_again: not_read || on_its_way.iter().any(|waiting| *waiting),
        says,
    }
}

/// A proof file, checked here with no server: the records by the shared
/// checker, and each seal against the public signing network as this
/// device reads it. A network that does not answer in time leaves the
/// seals not looked up.
async fn check_proof_file(state: &Arc<AppState>, file: &format::ProofFile) -> ProofOut {
    let now = now_ms();
    let mut roots: Vec<[u8; 32]> = file.seals.iter().map(|shown| shown.root).collect();
    roots.sort();
    roots.dedup();
    let mut found = Vec::new();
    for root in &roots {
        match tokio::time::timeout(std::time::Duration::from_secs(20), crate::seals::on_record(state, root)).await {
            Ok(Ok((list, true))) => found.push((*root, list)),
            // This device's own seals alone say nothing of the other signers'.
            Ok(Ok((_, false))) => return proof_out(file, None, now),
            Ok(Err(e)) => {
                log::info!("[proof] the public record was not read: {}", e);
                return proof_out(file, None, now);
            }
            Err(_) => return proof_out(file, None, now),
        }
    }
    proof_out(file, (!roots.is_empty()).then_some(found.as_slice()), now)
}

/// "Bring in a document": the words of a Word file, Markdown or plain text
/// become the written clauses of a new draft, shown and saved in the
/// agreement format. The person reads and corrects it in the builder and
/// sets who signs and the rules as fields. The file is read on this device
/// and goes nowhere; the draft remembers its name and fingerprint.
#[tauri::command]
pub async fn agreement_bring_in_document(name: String, bytes: Vec<u8>, state: State<'_, Arc<AppState>>) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let name: String = std::path::Path::new(&name).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default().chars().take(200).collect();
    let (read_name, held) = (name.clone(), bytes);
    let (words, sha256) = tokio::task::spawn_blocking(move || crate::words::read(&read_name, &held).map(|words| (words, hex::encode(Sha256::digest(&held))))).await.map_err(|e| e.to_string())??;
    let document = crate::words::draft(&name, &words);
    let brought_from = Some(crate::words::BroughtFrom { name, sha256, left_out: words.left_out });
    let kept = Kept { key: new_draft_key(), draft: true, document, signed: Vec::new(), came: Came::Here, sent_at: None, sent: Vec::new(), request: false, link: None, proposal: None, counted: Vec::new(), count_reported: false, seen: Vec::new(), brought_from, put_away: false };
    keep(&state, &kept).await?;
    Ok(kept.key)
}

/// Brings in the text of a file: a document a program wrote opens as a
/// draft, a file from another Vault as the agreement it is. A text that is
/// not a valid agreement is not kept; the answer says what is wrong.
#[tauri::command]
pub async fn agreement_bring_in(text: String, state: State<'_, Arc<AppState>>) -> Result<Brought, String> {
    // A proof is checked and shown; it is not an agreement to keep.
    let is_proof = serde_json::from_str::<Value>(&text).ok().and_then(|v| v.get("file").and_then(Value::as_str).map(|f| f == format::PROOF_FORMAT)).unwrap_or(false);
    if is_proof {
        return Ok(match format::read_proof(&text) {
            Ok(file) => {
                let checked = CheckedText { ok: true, problems: Vec::new(), to_give_back: String::new(), hash: Some(file.agreement.hash.clone()), title: Some(file.agreement.title.clone()), summary: None, before_sending: Vec::new() };
                Brought { key: None, draft: false, checked, proof: Some(check_proof_file(&state, &file).await) }
            }
            Err(found) => {
                let to_give_back = format!("This is not a valid proof of a Flowsta agreement:\n{}", found.iter().map(|p| format!("- {p}")).collect::<Vec<_>>().join("\n"));
                Brought { key: None, draft: false, checked: CheckedText { ok: false, problems: problems_out(&found), to_give_back, hash: None, title: None, summary: None, before_sending: Vec::new() }, proof: None }
            }
        });
    }
    let checked = check_text(&text);
    let Ok(kept) = kept_from_file(&text, &new_draft_key()) else {
        return Ok(Brought { key: None, draft: false, checked, proof: None });
    };
    // A file from another Vault that is already held: its records are added
    // to the ones held, never taken away.
    let kept = match find(&state, &kept.key).await? {
        Some((held, _, _)) if !kept.draft => {
            let mut signed = held.signed.clone();
            match format::check(&held.document) {
                Ok(agreement) => take_in(&held.document, &agreement, &mut signed, &kept.signed, now_ms()),
                Err(_) => return Err("The agreement held here no longer passes the check.".into()),
            }
            Kept { signed, ..held }
        }
        _ => kept,
    };
    keep(&state, &kept).await?;
    Ok(Brought { key: Some(kept.key), draft: kept.draft, checked, proof: None })
}

/// Removes a draft, on every device. An agreement that was sent or received
/// is not removed this way.
#[tauri::command]
pub async fn agreement_delete_draft(key: String, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    match find(&state, &key).await? {
        Some((kept, action_hash, _)) if kept.draft => {
            crate::email_invites::forget_draft(&state, &kept.key).await?;
            crate::sealed::sealed_delete_inner(&state, &action_hash).await
        }
        Some(_) => Err("Only a draft can be deleted.".into()),
        None => Ok(()),
    }
}

/// How many drafts of one app may wait unsent at a time.
pub(crate) const MAX_WAITING_PROPOSALS: usize = 20;

/// Why a proposal was not taken.
#[derive(Debug, PartialEq)]
pub(crate) enum NotTaken {
    /// The document is not a valid agreement: what is wrong, in sentences.
    Problems(Vec<ProblemOut>),
    /// This app already has as many drafts waiting as it may.
    TooMany,
}

/// The draft an app's proposal becomes. The document must pass the check
/// whole: a person fixes their own half-written draft, a program is told
/// what is wrong and sends it again. It is marked as written by a program,
/// which the reading page says for as long as the agreement lives.
pub(crate) fn proposed(document: &Value, by: &str, app: &str, held: &[Kept], id: String, draft_key: String) -> Result<Kept, NotTaken> {
    let mut document = document.clone();
    if let Some(map) = document.as_object_mut() {
        map.insert("written_by".into(), json!("program"));
        // A new version is made in the Vault, from the agreement it changes.
        map.remove("replaces");
    }
    if let Err(problems) = format::check(&document) {
        return Err(NotTaken::Problems(problems_out(&problems)));
    }
    let waiting = held.iter().filter(|k| k.draft && k.proposal.as_ref().is_some_and(|p| p.by == by)).count();
    if waiting >= MAX_WAITING_PROPOSALS {
        return Err(NotTaken::TooMany);
    }
    let proposal = Proposal { id, by: by.to_string(), app: app.chars().take(80).collect() };
    Ok(Kept { key: draft_key, draft: true, document, signed: Vec::new(), came: Came::Program, sent_at: None, sent: Vec::new(), request: false, link: None, proposal: Some(proposal), counted: Vec::new(), count_reported: false, seen: Vec::new(), brought_from: None, put_away: false })
}

/// The agreement an app proposed, if this identity still holds it. Only
/// the app that proposed it finds it.
pub(crate) fn proposal_of<'a>(held: &'a [Kept], id: &str, by: &str) -> Option<&'a Kept> {
    held.iter().find(|k| k.proposal.as_ref().is_some_and(|p| p.id == id && p.by == by))
}

/// Where a proposal stands, for the app that made it: a draft the person
/// has not sent, or the agreement's state and who has answered.
pub(crate) fn proposal_status(kept: &Kept, me: Option<&str>, now: u64) -> Value {
    let row = row(kept, 0, me, now);
    json!({
        "state": row.state,
        "title": row.title,
        "hash": if kept.draft { None } else { row.hash },
        "parties": row.parties.iter().map(|p| json!({ "role": p.role, "kind": p.kind, "who": p.who, "state": p.state })).collect::<Vec<_>>(),
        "before_sending": if kept.draft { format::check(&kept.document).map(|a| problems_out(&a.before_sending())).unwrap_or_default() } else { Vec::new() },
        "open_until": row.open_until,
        "ends_at": row.ends_at,
    })
}

/// Takes an app's proposal in as a draft and tells the page.
pub(crate) async fn propose(state: &Arc<AppState>, document: &Value, by: &str, app: &str) -> Result<Result<Kept, NotTaken>, String> {
    let held: Vec<Kept> = all(state).await?.into_iter().map(|(kept, _, _)| kept).collect();
    let mut id = [0u8; 16];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut id);
    let kept = match proposed(document, by, app, &held, hex::encode(id), new_draft_key()) {
        Ok(kept) => kept,
        Err(why) => return Ok(Err(why)),
    };
    keep(state, &kept).await?;
    Ok(Ok(kept))
}

/// The agreement behind an app's proposal, as this identity holds it now.
pub(crate) async fn proposal(state: &Arc<AppState>, id: &str, by: &str) -> Result<Option<Kept>, String> {
    let held: Vec<Kept> = all(state).await?.into_iter().map(|(kept, _, _)| kept).collect();
    Ok(proposal_of(&held, id, by).cloned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proof_handed_over_is_checked_with_the_seals_found_for_it() {
        let document = document();
        let agreement = format::check(&document).expect("the test's agreement is valid");
        let record = sign(&DANA, format::Act::Sign, NOW - 1000);
        let signed = format::check_signed(&agreement, &record, &flowsta_certificates::NoRecords).expect("the record holds").signed;
        let key = SigningKey::from_bytes(&DANA);
        let sealed = format::sealed_of_signature(&agreement.hash, &signed.signature);
        let secret = format::seal_secret(&[3; 32], &sealed);
        let (root, steps) = format::seal_tree(&[format::seal_leaf(&sealed, &secret)], 0).unwrap();
        let at = 1_799_200_100_000u64;
        let shown = format::ShownSeal { signer: did(&DANA), root, sealed_at: at, proof: format::SealProof { secret, steps } };
        let file = format::read_proof(&format::write_proof(&document, &[record], &[shown])).expect("the proof reads");
        let identity = key.verifying_key().to_bytes();
        let on_record = format::PublicSeal { root, identity, sealed_at: at, writer: identity, signature: ed25519_dalek::Signer::sign(&key, format::seal_statement(&root, &identity, at).as_bytes()).to_bytes().to_vec(), certificate: None };

        let soon = at + 60_000;
        let later = at + SEAL_ON_ITS_WAY_MS;
        let unread = proof_out(&file, None, later);
        assert_eq!((unread.proves, unread.looked_up, unread.sealed, unread.refused, unread.look_again), (true, false, true, 0, true), "a record that was not read is read again");
        let there = proof_out(&file, Some(&[(root, vec![on_record.clone()])]), soon);
        assert_eq!((there.proves, there.looked_up, there.look_again), (true, true, false));
        assert_ne!(there.says, unread.says, "a seal found on the record proves a date");
        let missing = proof_out(&file, Some(&[(root, Vec::new())]), later);
        assert_eq!((missing.proves, missing.looked_up, missing.look_again), (false, true, false), "looked for and not there");
        assert!(missing.says.iter().any(|line| line.contains("no such seal of theirs was found")));
        let on_its_way = proof_out(&file, Some(&[(root, Vec::new())]), soon);
        assert_eq!((on_its_way.proves, on_its_way.looked_up, on_its_way.look_again), (true, true, true), "a seal a minute old is not called missing");
        assert_eq!(on_its_way.says.len(), missing.says.len());
        assert!(on_its_way.says.iter().any(|line| line.contains("not on this device's copy of the public record yet")), "{:?}", on_its_way.says);
        assert!(!on_its_way.says.iter().any(|line| line.contains("no such seal")), "{:?}", on_its_way.says);
        assert_eq!(on_its_way.says.last(), missing.says.last(), "the closing line is left as it is");
        let forged = format::PublicSeal { identity: [9; 32], ..on_record };
        assert!(!proof_out(&file, Some(&[(root, vec![forged.clone()])]), later).proves, "a seal in another identity's name is no seal of hers");
        assert!(proof_out(&file, Some(&[(root, vec![forged])]), soon).look_again, "and while hers may be on its way, it is looked for again");
    }
    use base64::Engine as _;
    use ed25519_dalek::{Signer, SigningKey};

    const ME: [u8; 32] = [1; 32];
    const DANA: [u8; 32] = [2; 32];
    const NOW: u64 = 1_799_323_200_000; // 2027-01-07T12:00:00Z

    fn did(seed: &[u8; 32]) -> String {
        flowsta_agreements::did_of(&SigningKey::from_bytes(seed).verifying_key().to_bytes())
    }

    #[test]
    fn this_vaults_identity_is_written_the_one_way_agreements_read() {
        let key = SigningKey::from_bytes(&ME).verifying_key().to_bytes();
        // What this Vault writes for an identity is what agreements read.
        assert_eq!(crate::names::did_of(&key), did(&ME));
        assert_eq!(flowsta_agreements::did_key(&did(&ME)), Some(key));
        assert_eq!(written_one_way(&did(&ME)), did(&ME));
        // The same key as a conductor ends it reads as the same identity.
        let network = format!("did:flowsta:u{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(crate::key_derivation::holo_agent_pub_key_bytes(&key)));
        assert_ne!(network, did(&ME));
        assert_eq!(flowsta_agreements::did_key(&network), None);
        assert_eq!(written_one_way(&network), did(&ME));
        // What is not an identity is left as it is.
        assert_eq!(written_one_way("did:flowsta:unothing"), "did:flowsta:unothing");
    }

    fn document() -> Value {
        json!({
            "format": "flowsta.agreement.v1",
            "title": "Freelance web design",
            "made_by": did(&ME),
            "made_at": "2027-01-05T09:00:00Z",
            "open_until": "2027-02-04T09:00:00Z",
            "blocks": [
                { "block": "parties", "roles": { "client": [did(&ME)], "contractor": [did(&DANA)] } },
                { "block": "clause", "text": "Dana delivers the site design in three stages." }
            ]
        })
    }

    fn sign(seed: &[u8; 32], act: format::Act, at: u64) -> Value {
        let hash = format::check(&document()).unwrap().hash;
        let signer = did(seed);
        let mut signed = format::Signed { act, party: signer.clone(), signer, at, username: None, stated_name: None, note: None, covered: false, promise: None, handed: None, answers: None, asks: None, comment: None, phrase_key: None, device_key: None, certificate: None, signature: Vec::new() };
        signed.signature = SigningKey::from_bytes(seed).sign(signed.statement(&hash).as_bytes()).to_bytes().to_vec();
        signed.to_value()
    }

    fn kept(signed: Vec<Value>) -> Kept {
        Kept { key: format::check(&document()).unwrap().hash, draft: false, document: document(), signed, came: Came::Delivered, sent_at: None, sent: Vec::new(), request: false, link: None, proposal: None, counted: Vec::new(), count_reported: false, seen: Vec::new(), brought_from: None, put_away: false }
    }

    #[test]
    fn what_has_happened_is_the_signed_records_oldest_first() {
        let (me, dana) = (did(&ME), did(&DANA));
        let held = kept(vec![sign(&ME, format::Act::Sign, NOW - 1000), sign(&DANA, format::Act::Made, NOW - 3000), sign(&DANA, format::Act::Sign, NOW - 3000)]);
        let labels = std::collections::HashMap::from([(dana.clone(), "@dana".to_string())]);
        let lines = happened(&held, Some(&me), &labels);
        assert_eq!(lines.iter().map(|one| (one.kind.as_str(), one.mine, one.at)).collect::<Vec<_>>(), vec![("made", false, NOW - 3000), ("sign", false, NOW - 3000), ("sign", true, NOW - 1000)]);
        assert_eq!((lines[0].who.as_str(), lines[0].who_name.as_deref(), lines[2].who_name.as_deref()), (dana.as_str(), Some("@dana"), None));
    }

    #[test]
    fn activity_names_the_signature_that_brought_an_agreement_into_force() {
        let (me, dana) = (did(&ME), did(&DANA));
        let labels = std::collections::HashMap::from([(dana, "@dana".to_string())]);
        let mut held = kept(vec![sign(&ME, format::Act::Made, NOW - 3000), sign(&ME, format::Act::Sign, NOW - 2000)]);
        let lines = |held: &Kept| activity_lines(held, Some(&me), &labels, NOW).into_iter().filter(|line| line.what.kind == "sign").map(|line| (line.what.kind, line.what.mine, line.in_force)).collect::<Vec<_>>();
        assert_eq!(lines(&held), vec![("sign".to_string(), true, false)], "it still waits on Dana");
        held.signed.push(sign(&DANA, format::Act::Sign, NOW - 1000));
        assert_eq!(lines(&held), vec![("sign".to_string(), true, false), ("sign".to_string(), false, true)]);
        held.request = true;
        assert!(lines(&held).is_empty(), "a request not accepted says nothing");
        (held.request, held.draft) = (false, true);
        assert!(lines(&held).is_empty(), "nor does a draft");
    }

    #[test]
    fn the_signatures_lists_get_every_record_i_made_and_what_each_signature_counts_as() {
        let (me, dana) = (did(&ME), did(&DANA));
        // I signed and wait on Dana: one record, holding one of mine, and
        // named as what my held signature is set aside for.
        let waiting = kept(vec![sign(&ME, format::Act::Sign, NOW - 2000)]);
        let mine = signature_records(&waiting, &me, NOW);
        assert_eq!(mine.len(), 1);
        assert_eq!((mine[0].kind, mine[0].act, mine[0].counts, mine[0].state), ("agreement", "sign", "held", "partly_signed"));
        assert_eq!((mine[0].thing_id.as_str(), mine[0].title.as_str(), mine[0].signed_at), (waiting.key.as_str(), "Freelance web design", NOW - 2000));
        assert!(signature_records(&waiting, &dana, NOW).is_empty(), "Dana has made no record yet");
        let holding = crate::allowance::holding(std::slice::from_ref(&waiting), &me, NOW);
        assert_eq!(holding, vec![crate::allowance::Holding { key: waiting.key.clone(), title: "Freelance web design".into(), held: 1 }]);
        assert!(crate::allowance::holding(std::slice::from_ref(&waiting), &dana, NOW).is_empty());
        // Both signed: each signature counts on its own signer, nothing is held.
        let in_force = kept(vec![sign(&ME, format::Act::Made, NOW - 3000), sign(&ME, format::Act::Sign, NOW - 2000), sign(&DANA, format::Act::Sign, NOW - 1000)]);
        assert_eq!(signature_records(&in_force, &me, NOW).iter().find(|record| record.act == "sign").unwrap().counts, "own");
        assert_eq!(signature_records(&in_force, &dana, NOW)[0].counts, "own");
        assert!(crate::allowance::holding(std::slice::from_ref(&in_force), &me, NOW).is_empty());
        // Dana declined: my signature never counted, and her record is no signature.
        let declined = kept(vec![sign(&ME, format::Act::Sign, NOW - 2000), sign(&DANA, format::Act::Decline, NOW - 1000)]);
        assert_eq!(signature_records(&declined, &me, NOW)[0].counts, "none");
        let hers = signature_records(&declined, &dana, NOW);
        assert_eq!((hers[0].act, hers[0].counts), ("decline", ""));
        // The notice names what holds a signature only when one is held.
        let out = |held| crate::allowance::Cost::Out { maker: String::new(), i_am_the_maker: true, limit: 2, period_end: None, held, holding: Vec::new() };
        assert_eq!(out(1).naming(holding.clone()), crate::allowance::Cost::Out { maker: String::new(), i_am_the_maker: true, limit: 2, period_end: None, held: 1, holding });
        assert_eq!(out(0).naming(vec![crate::allowance::Holding { key: "k".into(), title: "t".into(), held: 1 }]), out(0));
    }

    #[test]
    fn the_people_already_dealt_with_are_listed_once_with_the_name_this_vault_knows() {
        let me = did(&ME);
        let dana = did(&DANA);
        let none = std::collections::HashMap::new();
        assert_eq!(known_people(&[kept(vec![]), kept(vec![])], &me, &none), [KnownPerson { did: dana.clone(), username: None }]);

        // A name this Vault looked up before.
        let found = std::collections::HashMap::from([(dana.clone(), "dana".to_string())]);
        assert_eq!(known_people(&[kept(vec![])], &me, &found), [KnownPerson { did: dana.clone(), username: Some("dana".into()) }]);

        // A draft and a request are not dealings.
        let draft = Kept { draft: true, ..kept(vec![]) };
        let request = Kept { request: true, ..kept(vec![]) };
        assert!(known_people(&[draft, request], &me, &found).is_empty());

        // From the other side, the maker is the person known.
        assert_eq!(known_people(&[kept(vec![])], &dana, &none), [KnownPerson { did: me, username: None }]);
    }

    #[test]
    fn a_row_says_where_the_agreement_stands_and_whether_it_waits_for_me() {
        let me = did(&ME);
        let waiting = row(&kept(vec![]), 5, Some(&me), NOW);
        assert_eq!((waiting.state, waiting.waiting_for_me, waiting.made_by_me), ("waiting", true, true));
        assert_eq!(waiting.parties.iter().map(|p| (p.role.as_str(), p.state, p.is_me)).collect::<Vec<_>>(), [("client", "waiting", true), ("contractor", "waiting", false)]);

        let i_signed = row(&kept(vec![sign(&ME, format::Act::Sign, NOW - 1000)]), 5, Some(&me), NOW);
        assert_eq!((i_signed.state, i_signed.waiting_for_me), ("partly_signed", false));
        let both = row(&kept(vec![sign(&ME, format::Act::Made, NOW - 2000), sign(&ME, format::Act::Sign, NOW - 1000), sign(&DANA, format::Act::Sign, NOW - 500)]), 5, Some(&me), NOW);
        assert_eq!((both.state, both.waiting_for_me), ("in_force", false));
        // Signed by both without the maker's own record: it is not in force.
        let unmade = row(&kept(vec![sign(&ME, format::Act::Sign, NOW - 1000), sign(&DANA, format::Act::Sign, NOW - 500)]), 5, Some(&me), NOW);
        assert_eq!(unmade.state, "partly_signed");
        let declined = row(&kept(vec![sign(&DANA, format::Act::Decline, NOW - 500)]), 5, Some(&me), NOW);
        assert_eq!((declined.state, declined.waiting_for_me), ("declined", false));
        // Past the day it was open until, unanswered.
        assert_eq!(row(&kept(vec![]), 5, Some(&me), NOW + 40 * 24 * 60 * 60 * 1000).state, "expired");

        // A record whose signature does not hold is not counted.
        let mut forged = sign(&DANA, format::Act::Sign, NOW - 500);
        forged["at"] = json!(NOW - 400);
        let with_forged = row(&kept(vec![sign(&ME, format::Act::Sign, NOW - 1000), forged]), 5, Some(&me), NOW);
        assert_eq!(with_forged.state, "partly_signed");
    }

    #[test]
    fn the_name_a_party_signed_with_comes_before_anything_looked_up_since() {
        let (me, dana) = (did(&ME), did(&DANA));
        let hash = format::check(&document()).unwrap().hash;
        let signed = {
            let mut signed = format::Signed { act: format::Act::Sign, party: dana.clone(), signer: dana.clone(), at: NOW - 500, username: Some("dana".into()), stated_name: Some("Dana Reyes".into()), note: None, covered: false, promise: None, handed: None, answers: None, asks: None, comment: None, phrase_key: None, device_key: None, certificate: None, signature: Vec::new() };
            signed.signature = SigningKey::from_bytes(&DANA).sign(signed.statement(&hash).as_bytes()).to_bytes().to_vec();
            signed.to_value()
        };
        let party = |row: &Row| row.parties.iter().find(|p| p.who == dana).cloned().unwrap();
        // Not signed yet: no signed name, and the looked-up name is shown.
        let looked_up = crate::delivery::label_map(&[(dana.clone(), "dana".to_string())].into_iter().collect(), &[(dana.clone(), "Dana the Great".to_string())].into_iter().collect());
        let mut waiting = vec![row(&kept(vec![]), 5, Some(&me), NOW)];
        name_parties(&mut waiting, &looked_up);
        assert_eq!((party(&waiting[0]).signed_as, party(&waiting[0]).name.as_deref()), (None, Some("Dana the Great (@dana)")));
        // Signed: the name in her own record, whatever she shows herself as now.
        let mut rows = vec![row(&kept(vec![signed]), 5, Some(&me), NOW)];
        name_parties(&mut rows, &looked_up);
        assert_eq!(party(&rows[0]).signed_as.as_deref(), Some("Dana Reyes"));
        assert_eq!(party(&rows[0]).name.as_deref(), Some("Dana Reyes (@dana)"));
    }

    #[test]
    fn only_the_very_file_is_the_attached_file_and_a_look_alike_is_only_told_apart() {
        let attached = format::Attachment { name: "plan.png".into(), sha256: "ab".repeat(32), perceptual: Some("ff00ff00ff00ff00".into()) };
        let copy = |sha: &str, look: Option<&str>| format::Handed { name: "my copy.png".into(), sha256: sha.repeat(32), perceptual: look.map(str::to_string) };
        let none: Vec<String> = Vec::new();
        // The same bytes, looking as the agreement says: the file, whatever it is called, and it counts as checked.
        let very = copy_check(&attached, &copy("ab", Some("ff00ff00ff00ff00")));
        assert_eq!(very, CopyCheck { same: true, alike: None, described_wrongly: false });
        assert_eq!(seen_after(&none, &very, &"ab".repeat(32)), Some(vec!["ab".repeat(32)]));
        assert_eq!(seen_after(&["ab".repeat(32)], &very, &"ab".repeat(32)), None, "once");
        // Other bytes that look the same: not the file, said to look alike, and never counted as checked.
        let resized = copy_check(&attached, &copy("cd", Some("ff00ff00ff00ff01")));
        assert!(!resized.same && !resized.described_wrongly && resized.alike.is_some_and(|alike| alike >= 90), "{resized:?}");
        assert_eq!(seen_after(&none, &resized, &"cd".repeat(32)), None);
        // Other bytes that look different, or are no picture: not the file, no more to say.
        let other = copy_check(&attached, &copy("cd", Some("00ff00ff00ff00ff")));
        assert!(!other.same && other.alike.is_some_and(|alike| alike < 90));
        assert_eq!(copy_check(&attached, &copy("cd", None)), CopyCheck { same: false, alike: None, described_wrongly: false });
        // The very file, described in the agreement as some other picture (or as a picture when it is none): said, and not counted.
        for look in [Some("00ff00ff00ff00ff"), None] {
            let swapped = copy_check(&attached, &copy("ab", look));
            assert!(swapped.same && swapped.described_wrongly, "{look:?}");
            assert_eq!(seen_after(&none, &swapped, &"ab".repeat(32)), None);
        }
        // A file attached with no look is matched by its hash alone.
        let plain = format::Attachment { perceptual: None, ..attached.clone() };
        assert_eq!(copy_check(&plain, &copy("cd", Some("ff00ff00ff00ff00"))), CopyCheck { same: false, alike: None, described_wrongly: false });
        assert_eq!(copy_check(&plain, &copy("ab", None)), CopyCheck { same: true, alike: None, described_wrongly: false });

        // What a sent agreement starts with: the maker's checked copies of the files it names, and no others.
        let mut doc = document();
        doc["attachments"] = json!([{ "name": "brief.pdf", "sha256": "ab".repeat(32) }, { "name": "terms.pdf", "sha256": "cd".repeat(32) }]);
        doc["if_words_and_rules_disagree"] = json!("rules");
        let agreement = format::check(&doc).unwrap();
        let carried = seen_carried(&["ab".repeat(32), "ee".repeat(32)], &agreement);
        assert_eq!(carried, ["ab".repeat(32)]);
        assert_eq!(attachments_left(&agreement, &carried), ["terms.pdf"], "one file still to check before signing");
        assert!(attachments_left(&agreement, &seen_carried(&["ab".repeat(32), "cd".repeat(32)], &agreement)).is_empty());
        // A name the format would refuse is cleaned when the file is attached.
        assert_eq!(attachment_name("pl\u{202E}an\u{7}.png\u{2028}"), "plan.png");
        assert_eq!(attachment_name(" \u{7} "), "file");
    }

    #[test]
    fn the_page_is_given_the_clauses_numbered_in_the_authors_order() {
        let mut doc = document();
        doc["blocks"][1]["text"] = json!("Dana delivers the design.\n\nShe is paid when:\n- the files arrive\n- they are approved");
        doc["blocks"].as_array_mut().unwrap().push(json!({ "block": "dates", "from": "2027-01-10T00:00:00Z" }));
        doc["if_words_and_rules_disagree"] = json!("rules");
        let summary = summary_json(&format::check(&doc).unwrap(), &Default::default());
        let clauses = summary["in_order"].as_array().unwrap();
        assert_eq!(clauses.iter().map(|c| (c["number"].as_u64().unwrap(), c["kind"].as_str().unwrap())).collect::<Vec<_>>(), [(1, "clause"), (2, "dates")]);
        let references: Vec<&str> = clauses[0]["lines"].as_array().unwrap().iter().map(|l| l["reference"].as_str().unwrap()).collect();
        assert_eq!(references, ["1.1", "1.2", "1.2(a)", "1.2(b)"]);

        // A reference reads as the number of what it points at, and is listed for a last look.
        doc["blocks"][1]["name"] = json!("work");
        doc["blocks"].as_array_mut().unwrap().push(json!({ "block": "clause", "text": "Late delivery under [[work.2(a)]] costs nothing." }));
        let summary = summary_json(&format::check(&doc).unwrap(), &Default::default());
        assert_eq!(summary["in_order"][2]["lines"][0]["text"], "Late delivery under clause 1.2(a) costs nothing.");
        assert_eq!(summary["references"], json!([{ "from": "3", "to": "1.2(a)", "heading": null, "text": "the files arrive" }]));
        // One that points at nothing is a problem a draft is told about.
        // Bold, a defined term and a table reach the page as they are to be shown.
        doc["blocks"][3] = json!({ "block": "clause", "name": "late", "text": "\"**Late**\" means after [[rates]]. Late work is free." });
        doc["blocks"].as_array_mut().unwrap().push(json!({ "block": "table", "name": "rates", "header": true, "rows": [["Role", "Rate"], ["Designer", "600"]] }));
        doc["terms"] = json!([{ "term": "Late", "defined_in": "late" }]);
        let summary = summary_json(&format::check(&doc).expect("a term and a table"), &Default::default());
        let pieces = summary["in_order"][2]["lines"][0]["pieces"].as_array().unwrap();
        assert_eq!(pieces[1], json!({ "text": "Late", "bold": true, "italic": false, "refers_to": null, "term": "Late" }));
        assert!(pieces.iter().any(|piece| piece["refers_to"] == "4" && piece["text"] == "clause 4"));
        assert_eq!(summary["in_order"][3]["table"], json!({ "header": true, "rows": [["Role", "Rate"], ["Designer", "600"]] }));
        assert_eq!(summary["terms"][0]["term"], "Late");
        assert_eq!(summary["terms"][0]["defined_at"], "3");
        doc["blocks"][3]["text"] = json!("See [[gone]].");
        assert!(format::check(&doc).unwrap_err()[0].says.contains("nothing in this agreement is named"));
    }

    #[test]
    fn a_party_comments_on_a_clause_while_it_is_open() {
        let (me, dana) = (did(&ME), did(&DANA));
        let by = |seed: &'static [u8; 32]| move |message: &[u8]| { let key = SigningKey::from_bytes(seed); Some((key.verifying_key().to_bytes(), key.sign(message).to_bytes().to_vec())) };
        let mut held = kept(vec![sign(&ME, format::Act::Made, NOW - 1000)]);
        assert!(row(&held, 5, Some(&me), NOW).can_comment);
        assert!(row(&held, 5, Some(&dana), NOW).can_comment);
        assert!(!row(&held, 5, Some(&did(&[9; 32])), NOW).can_comment);
        let said = comment_record(&held, &me, 1, "  Can this\u{7} be   30 days? ", NOW, &by(&ME), None).expect("I may comment");
        assert_eq!(said["comment"], json!({ "on": 1, "text": "Can this be 30 days?" }));
        held.signed.push(said);
        held.signed.push(comment_record(&held, &dana, 0, "Yes.", NOW + 10, &by(&DANA), None).expect("so may she"));

        // Both see both, each knowing which is theirs.
        let looked_up: std::collections::HashMap<String, String> = [(me.clone(), "Me (@me)".to_string())].into_iter().collect();
        let mut rows = vec![row(&held, 5, Some(&dana), NOW + 20)];
        name_parties(&mut rows, &looked_up);
        assert_eq!(rows[0].comments, [
            CommentOut { by: me.clone(), by_name: Some("Me (@me)".into()), by_me: false, on: 1, text: "Can this be 30 days?".into(), at: NOW },
            CommentOut { by: dana.clone(), by_name: None, by_me: true, on: 0, text: "Yes.".into(), at: NOW + 10 },
        ]);
        // Mine is mine to deliver, and no signature in the lists or in a proof.
        assert_eq!(own_records(&held, &me), 2);
        assert!(signature_records(&held, &me, NOW).iter().all(|record| record.act != "comment"));

        // Taken in from another Vault: a person's comments up to a count, and none once it is signed by everyone.
        let agreement = format::check(&document()).unwrap();
        let flood: Vec<Value> = (0..COMMENTS_KEPT + 10).map(|n| comment_record(&Kept { signed: vec![held.signed[0].clone()], ..held.clone() }, &dana, 0, &format!("More {n}"), NOW + 100 + n as u64, &by(&DANA), None).unwrap()).collect();
        let mut taken = held.signed.clone();
        take_in(&document(), &agreement, &mut taken, &flood, NOW + 500);
        assert_eq!(taken.iter().filter(|record| record["act"] == "comment" && record["signer"] == json!(dana)).count(), COMMENTS_KEPT);
        let mut closed = vec![held.signed[0].clone(), sign(&ME, format::Act::Sign, NOW), sign(&DANA, format::Act::Sign, NOW + 1)];
        let before = closed.len();
        take_in(&document(), &agreement, &mut closed, &flood[..1], NOW + 500);
        assert_eq!(closed.len(), before, "nothing is said under a clause once it is signed");
        // Put away here, it is closed here: nothing waits for this person.
        let waits = kept(vec![sign(&ME, format::Act::Made, NOW - 1000)]);
        let (open, away) = (row(&waits, 5, Some(&dana), NOW), row(&Kept { put_away: true, ..waits.clone() }, 5, Some(&dana), NOW));
        assert!(open.waiting_for_me && open.state == "waiting" && !away.waiting_for_me && !away.can_comment && away.state == "declined");
        assert_eq!(for_a_proof(&held.signed).len(), 1);
        // Where the agreement stands is as it was.
        assert_eq!(row(&held, 5, Some(&me), NOW).state, row(&kept(vec![sign(&ME, format::Act::Made, NOW - 1000)]), 5, Some(&me), NOW).state);

        // Not someone outside it, not empty, not too long, not a clause there is none of, not unseen words, not a draft or a request.
        assert!(comment_record(&held, &did(&[9; 32]), 1, "Hello", NOW, &by(&ME), None).is_err());
        assert!(comment_record(&held, &me, 1, " \u{7} ", NOW, &by(&ME), None).is_err());
        assert!(comment_record(&held, &me, 1, &"x".repeat(format::MAX_COMMENT + 1), NOW, &by(&ME), None).is_err());
        assert!(comment_record(&held, &me, 99, "Hello", NOW, &by(&ME), None).is_err());
        assert!(comment_record(&held, &me, 1, "a\u{200b}b", NOW, &by(&ME), None).is_err());
        assert!(comment_record(&Kept { request: true, ..held.clone() }, &me, 1, "Hello", NOW, &by(&ME), None).is_err());
        assert!(comment_record(&Kept { draft: true, ..held.clone() }, &me, 1, "Hello", NOW, &by(&ME), None).is_err());
        // Many times, then no more; and no more of one writer's are shown than that.
        let mut many = held.clone();
        for n in 1..COMMENTS_PER_PERSON {
            many.signed.push(comment_record(&many, &me, 0, &format!("Again {n}"), NOW + n as u64, &by(&ME), None).expect("still allowed"));
        }
        assert!(comment_record(&many, &me, 0, "Once more", NOW + 99, &by(&ME), None).unwrap_err().contains("many times"));
        assert_eq!(row(&many, 5, Some(&me), NOW + 100).comments.iter().filter(|said| said.by_me).count(), COMMENTS_PER_PERSON);
    }

    #[test]
    fn a_draft_whose_maker_pays_for_everyone_passes_the_check_before_it_is_sent() {
        let mut draft = document();
        for key in ["made_by", "made_at", "open_until"] {
            draft.as_object_mut().unwrap().remove(key);
        }
        draft["cover"] = json!({ "when": "always", "up_to": 1 });
        let text = serde_json::to_string(&draft).unwrap();
        // Read as a file it lacks its maker; as my draft it does not.
        assert!(!check_text(&text).ok);
        let checked = check_draft_text(&text, &did(&ME), NOW, &Default::default());
        assert!(checked.ok, "{:?}", checked.problems.iter().map(|p| p.says.clone()).collect::<Vec<_>>());
        assert!(checked.summary.is_some());
    }

    #[test]
    fn what_another_person_did_is_news_and_my_own_doing_is_not() {
        use crate::news::{of_delivery, News};
        let (me, dana) = (did(&ME), did(&DANA));
        let by = |seed: &'static [u8; 32]| move |message: &[u8]| { let key = SigningKey::from_bytes(seed); Some((key.verifying_key().to_bytes(), key.sign(message).to_bytes().to_vec())) };
        let before = kept(vec![sign(&ME, format::Act::Made, NOW - 1000)]);
        let kinds = |news: Vec<News>| news.into_iter().map(|item| (item.kind, item.who)).collect::<Vec<_>>();

        // New here: arrived from its maker, or a request; nothing when it is my own from another device.
        assert_eq!(kinds(of_delivery(None, &before, &dana, NOW)), [("arrived".to_string(), me.clone())]);
        assert_eq!(kinds(of_delivery(None, &Kept { request: true, ..before.clone() }, &dana, NOW)), [("request".to_string(), me.clone())]);
        assert!(of_delivery(None, &before, &me, NOW).is_empty());

        // She comments and asks me for a name; my own comment from another device is no news to me.
        let mut after = before.clone();
        after.signed.push(comment_record(&before, &dana, 1, "Can this be 30 days?", NOW, &by(&DANA), None).unwrap());
        after.signed.push(ask_name_record(&before, &dana, &me, "Me Example", NOW + 1, None, &by(&DANA), None).unwrap());
        after.signed.push(comment_record(&before, &me, 0, "Mine.", NOW + 2, &by(&ME), None).unwrap());
        assert_eq!(kinds(of_delivery(Some(&before), &after, &me, NOW + 5)), [("commented".to_string(), dana.clone()), ("asked_name".to_string(), dana.clone())]);
        // An ask of hers to someone else would be none of my news: here she is the one asked.
        assert_eq!(kinds(of_delivery(Some(&before), &after, &dana, NOW + 5)), [("commented".to_string(), me.clone())]);

        // The last signature: she signed, and it is now signed by everyone.
        let mine = kept(vec![sign(&ME, format::Act::Made, NOW - 1000), sign(&ME, format::Act::Sign, NOW)]);
        let mut both = mine.clone();
        both.signed.push(sign(&DANA, format::Act::Sign, NOW + 1));
        assert_eq!(kinds(of_delivery(Some(&mine), &both, &me, NOW + 5)), [("signed".to_string(), dana.clone()), ("in_force".to_string(), String::new())]);
        // The same file again is no news.
        assert!(of_delivery(Some(&both), &both, &me, NOW + 5).is_empty());
    }

    #[test]
    fn a_party_asks_another_to_sign_with_a_name_until_they_sign() {
        let (me, dana) = (did(&ME), did(&DANA));
        let by = |seed: &'static [u8; 32]| move |message: &[u8]| { let key = SigningKey::from_bytes(seed); Some((key.verifying_key().to_bytes(), key.sign(message).to_bytes().to_vec())) };
        let mut held = kept(vec![sign(&ME, format::Act::Made, NOW - 1000)]);
        let ask = ask_name_record(&held, &me, &dana, "  Dana\u{7}   Kovacs ", NOW, Some("me".into()), &by(&ME), None).expect("I may ask her");
        assert_eq!(ask["asks"], json!({ "whom": dana, "name": "Dana Kovacs" }));
        held.signed.push(ask.clone());

        // Both see it on her row: she as an ask to her, I as my own ask.
        let looked_up: std::collections::HashMap<String, String> = [(me.clone(), "Me (@me)".to_string())].into_iter().collect();
        let asked_of = |viewer: &str| {
            let mut rows = vec![row(&held, 5, Some(viewer), NOW)];
            name_parties(&mut rows, &looked_up);
            rows[0].parties.iter().find(|p| p.who == dana).unwrap().asked.clone()
        };
        assert_eq!(asked_of(&dana), [AskedOut { by: me.clone(), by_name: Some("Me (@me)".into()), by_me: false, name: "Dana Kovacs".into() }]);
        assert!(asked_of(&me)[0].by_me);
        // It is mine to deliver, and no signature in the lists or in a proof.
        assert_eq!(own_records(&held, &me), 2);
        assert!(signature_records(&held, &me, NOW).iter().all(|record| record.act != "ask_name"));
        assert_eq!(for_a_proof(&held.signed).len(), 1);
        // Where the agreement stands is as it was.
        assert_eq!(row(&held, 5, Some(&me), NOW).state, row(&kept(vec![sign(&ME, format::Act::Made, NOW - 1000)]), 5, Some(&me), NOW).state);

        // Not myself, not someone outside it, not a name with nothing in it, not a draft or a request.
        assert!(ask_name_record(&held, &me, &me, "Me", NOW, None, &by(&ME), None).is_err());
        assert!(ask_name_record(&held, &me, &did(&[9; 32]), "Sam", NOW, None, &by(&ME), None).is_err());
        assert!(ask_name_record(&held, &me, &dana, " \u{7} ", NOW, None, &by(&ME), None).is_err());
        assert!(ask_name_record(&held, &me, &dana, "Dana \"signed\" it", NOW, None, &by(&ME), None).is_err(), "the library refuses a quotation mark");
        assert!(ask_name_record(&Kept { request: true, ..held.clone() }, &me, &dana, "Dana", NOW, None, &by(&ME), None).is_err());
        assert!(ask_name_record(&Kept { draft: true, ..held.clone() }, &me, &dana, "Dana", NOW, None, &by(&ME), None).is_err());
        // A few times, then no more.
        let mut many = held.clone();
        for n in 1..ASKS_PER_PERSON {
            many.signed.push(ask_name_record(&many, &me, &dana, &format!("Dana {n}"), NOW + n as u64, None, &by(&ME), None).expect("still allowed"));
        }
        assert!(ask_name_record(&many, &me, &dana, "Dana again", NOW + 99, None, &by(&ME), None).unwrap_err().contains("a few times"));

        // Once she has signed, with the name she chose, the ask is gone and she cannot be asked.
        let hash = format::check(&document()).unwrap().hash;
        let mut hers = format::Signed { act: format::Act::Sign, party: dana.clone(), signer: dana.clone(), at: NOW + 500, username: None, stated_name: Some("Dana K.".into()), note: None, covered: false, promise: None, handed: None, answers: None, asks: None, comment: None, phrase_key: None, device_key: None, certificate: None, signature: Vec::new() };
        hers.signature = SigningKey::from_bytes(&DANA).sign(hers.statement(&hash).as_bytes()).to_bytes().to_vec();
        held.signed.push(hers.to_value());
        let after = row(&held, 5, Some(&me), NOW + 1000);
        let her = after.parties.iter().find(|p| p.who == dana).unwrap();
        assert_eq!((her.asked.len(), her.signed_as.as_deref()), (0, Some("Dana K.")));
        assert!(ask_name_record(&held, &me, &dana, "Dana Kovacs", NOW + 1000, None, &by(&ME), None).is_err());
    }

    #[test]
    fn a_party_is_named_by_this_vaults_lookup_first_then_by_their_own_record() {
        let (me, dana) = (did(&ME), did(&DANA));
        let named = |name: &str| {
            let hash = format::check(&document()).unwrap().hash;
            let mut signed = format::Signed { act: format::Act::Sign, party: dana.clone(), signer: dana.clone(), at: NOW - 500, username: Some(name.into()), stated_name: None, note: None, covered: false, promise: None, handed: None, answers: None, asks: None, comment: None, phrase_key: None, device_key: None, certificate: None, signature: Vec::new() };
            signed.signature = SigningKey::from_bytes(&DANA).sign(signed.statement(&hash).as_bytes()).to_bytes().to_vec();
            signed.to_value()
        };
        let name_of = |row: &Row| row.parties.iter().find(|p| p.who == dana).and_then(|p| p.name.clone());
        // Nobody has said: no name, and the page falls back to the short identity.
        assert_eq!(name_of(&row(&kept(vec![]), 5, Some(&me), NOW)), None);
        // Her own signed record gives one.
        let mut rows = vec![row(&kept(vec![named("dana")]), 5, Some(&me), NOW)];
        assert_eq!(name_of(&rows[0]).as_deref(), Some("@dana"));
        // A name changed after signing is not her record: nothing is shown from it.
        let mut changed = named("dana");
        changed["username"] = json!("acme");
        assert_eq!(name_of(&row(&kept(vec![changed]), 5, Some(&me), NOW)), None);
        // What this Vault found by looking her up comes first.
        name_parties(&mut rows, &crate::delivery::label_map(&[(dana.clone(), "dana.k".to_string())].into_iter().collect(), &Default::default()));
        assert_eq!(name_of(&rows[0]).as_deref(), Some("@dana.k"));
    }

    #[test]
    fn a_witness_is_sent_the_agreement_and_keeps_it_without_being_asked_to_sign() {
        const WITNESS: [u8; 32] = [3; 32];
        let (me, dana, witness) = (did(&ME), did(&DANA), did(&WITNESS));
        let mut doc = document();
        doc["blocks"].as_array_mut().unwrap().push(json!({ "block": "witnesses", "who": [witness] }));
        doc["if_words_and_rules_disagree"] = json!("words");
        let agreement = format::check(&doc).unwrap();
        assert_eq!(others(&agreement, &me), [dana.clone()]);
        assert_eq!(reached(&agreement, &me), [dana.clone(), witness.clone()]);

        let mut made = format::Signed { act: format::Act::Made, party: me.clone(), signer: me.clone(), at: NOW - 1000, username: None, stated_name: None, note: None, covered: false, promise: None, handed: None, answers: None, asks: None, comment: None, phrase_key: None, device_key: None, certificate: None, signature: Vec::new() };
        made.signature = SigningKey::from_bytes(&ME).sign(made.statement(&agreement.hash).as_bytes()).to_bytes().to_vec();
        let text = format::write_file(&doc, &[made.to_value()]);
        // The witness's Vault keeps it; nothing waits for them.
        let (kept, new) = from_delivery(&text, &witness, &[], &[]).unwrap();
        assert!(new);
        let r = row(&kept, 5, Some(&witness), NOW);
        assert_eq!((r.state, r.waiting_for_me), ("waiting", false));
        // Someone the agreement does not name keeps nothing.
        assert!(from_delivery(&text, &did(&[4; 32]), &[], &[]).is_none());
    }

    #[test]
    fn an_attached_file_is_checked_by_its_fingerprint_before_signing() {
        let dir = std::env::temp_dir().join(format!("flowsta-attachment-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("brief.pdf");
        std::fs::write(&path, b"the brief").unwrap();
        let fingerprint = file_sha256(path.to_str().unwrap()).unwrap();
        assert_eq!(fingerprint, hex::encode(<sha2::Sha256 as sha2::Digest>::digest(b"the brief")));
        let mut doc = document();
        doc["attachments"] = json!([{ "name": "brief.pdf", "sha256": fingerprint }, { "name": "terms.pdf", "sha256": "a".repeat(64) }]);
        let agreement = format::check(&doc).unwrap();
        assert_eq!(attachments_left(&agreement, &[]), ["brief.pdf", "terms.pdf"]);
        assert_eq!(attachments_left(&agreement, &[fingerprint]), ["terms.pdf"]);
        assert!(attachments_left(&format::check(&document()).unwrap(), &[]).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_review_waits_for_me_once_asked_until_i_have_looked() {
        const DAY: u64 = 24 * 60 * 60 * 1000;
        let me = did(&ME);
        let mut doc = document();
        doc["blocks"].as_array_mut().unwrap().push(json!({ "block": "review", "every_days": 30 }));
        doc["if_words_and_rules_disagree"] = json!("words");
        let hash = format::check(&doc).unwrap().hash;
        let rec = |seed: &[u8; 32], act: format::Act, at: u64| {
            let signer = did(seed);
            let mut signed = format::Signed { act, party: signer.clone(), signer, at, username: None, stated_name: None, note: None, covered: false, promise: None, handed: None, answers: None, asks: None, comment: None, phrase_key: None, device_key: None, certificate: None, signature: Vec::new() };
            signed.signature = SigningKey::from_bytes(seed).sign(signed.statement(&hash).as_bytes()).to_bytes().to_vec();
            signed.to_value()
        };
        let with = |signed: Vec<Value>| Kept { key: hash.clone(), document: doc.clone(), signed, ..kept(vec![]) };
        let both = vec![rec(&ME, format::Act::Sign, NOW), rec(&DANA, format::Act::Sign, NOW), rec(&ME, format::Act::Made, NOW - 1000)];
        // Not in force yet: no review.
        assert_eq!(review_out(&with(both[..1].to_vec()), Some(&me), NOW), None);
        // First period: nobody is asked.
        let first = review_out(&with(both.clone()), Some(&me), NOW + DAY).unwrap();
        assert_eq!((first.asked_at, first.next_at, first.waits_for_me), (None, NOW + 30 * DAY, false));
        // Asked: it waits for me until my own record says I looked.
        assert!(review_out(&with(both.clone()), Some(&me), NOW + 31 * DAY).unwrap().waits_for_me);
        let mut looked = both.clone();
        looked.push(rec(&ME, format::Act::Review, NOW + 31 * DAY));
        let after = review_out(&with(looked), Some(&me), NOW + 32 * DAY).unwrap();
        assert_eq!((after.waits_for_me, after.looked), (false, vec![(me.clone(), NOW + 31 * DAY)]));
        // Someone who is not agreeing (a witness) is never asked.
        assert!(!review_out(&with(both), Some(&did(&[7; 32])), NOW + 31 * DAY).unwrap().waits_for_me);
    }

    #[test]
    fn a_draft_is_listed_whatever_the_check_says() {
        let unfinished = Kept { key: "draft-1".into(), draft: true, document: json!({ "format": "flowsta.agreement.v1", "title": "  A loan  ", "blocks": [] }), signed: vec![], came: Came::Here, sent_at: None, sent: Vec::new(), request: false, link: None, proposal: None, counted: Vec::new(), count_reported: false, seen: Vec::new(), brought_from: None, put_away: false };
        let r = row(&unfinished, 9, None, NOW);
        assert_eq!((r.state, r.title.as_str(), r.hash.is_none(), r.problems > 0), ("draft", "A loan", true, true));
        let nameless = Kept { document: json!({}), ..unfinished.clone() };
        assert_eq!(row(&nameless, 9, None, NOW).title, "Untitled");
        // A complete draft: still a draft until it is sent, with nothing missing.
        let complete = Kept { key: "draft-2".into(), draft: true, document: document(), signed: vec![], came: Came::Here, sent_at: None, sent: Vec::new(), request: false, link: None, proposal: None, counted: Vec::new(), count_reported: false, seen: Vec::new(), brought_from: None, put_away: false };
        let r = row(&complete, 9, Some(&did(&ME)), NOW);
        assert_eq!((r.state, r.problems, r.waiting_for_me), ("draft", 0, false));
    }

    #[test]
    fn a_file_from_a_program_becomes_a_draft_marked_as_written_by_a_program() {
        let mut bare = document();
        bare.as_object_mut().unwrap().remove("made_by");
        let kept = kept_from_file(&bare.to_string(), "draft-9").unwrap();
        assert_eq!((kept.key.as_str(), kept.draft, kept.came), ("draft-9", true, Came::Program));
        assert_eq!(kept.document["written_by"], "program");
        assert!(format::check(&kept.document).unwrap().written_by_program);

        // A file another Vault wrote is kept as it is, under its hash.
        let hash = format::check(&document()).unwrap().hash;
        let text = format::write_file(&document(), &[sign(&ME, format::Act::Made, NOW - 2000), sign(&ME, format::Act::Sign, NOW - 1000)]);
        let kept = kept_from_file(&text, "draft-9").unwrap();
        // Signed, with no record from its maker: not kept, and it says why.
        let unmade = format::write_file(&document(), &[sign(&ME, format::Act::Sign, NOW - 1000)]);
        assert!(kept_from_file(&unmade, "draft-9").unwrap_err()[0].says.contains("no record from the one who made this agreement"));
        assert_eq!((kept.key, kept.draft, kept.came, kept.document), (hash, false, Came::File, document()));

        // A text that is not an agreement: what is wrong, ready to hand back.
        let checked = check_text(r#"{"format":"flowsta.agreement.v1","title":"","blocks":[{"block":"script"}]}"#);
        assert!(!checked.ok && checked.problems.len() >= 2);
        assert!(checked.to_give_back.starts_with("This is not yet a valid Flowsta agreement") && checked.to_give_back.contains("- title: "));
        assert!(kept_from_file("not json", "draft-9").is_err());
    }

    fn device(seed: [u8; 32]) -> impl Fn(&[u8]) -> Option<([u8; 32], Vec<u8>)> {
        move |message| {
            let key = SigningKey::from_bytes(&seed);
            Some((key.verifying_key().to_bytes(), key.sign(message).to_bytes().to_vec()))
        }
    }

    #[test]
    fn a_draft_is_made_final_and_signed_by_this_device() {
        let me = did(&ME);
        let draft = json!({
            "format": "flowsta.agreement.v1",
            "title": "A loan between friends",
            "blocks": [
                { "block": "parties", "roles": { "lender": [did(&ME)], "borrower": [did(&DANA)] } },
                { "block": "clause", "text": "The borrower repays 200 in four parts." }
            ]
        });
        let (document, agreement) = final_document(&draft, &me, NOW).unwrap();
        assert_eq!((document["made_by"].as_str(), document["made_at"].as_str(), document["open_until"].as_str()), (Some(me.as_str()), Some("2027-01-07T12:00:00Z"), Some("2027-02-06T12:00:00Z")));
        // Someone else named as the maker, or a date already past, is said and nothing is made.
        let mut theirs = draft.clone();
        theirs["made_by"] = json!(did(&DANA));
        assert!(final_document(&theirs, &me, NOW).unwrap_err()[0].says.contains("names someone else"));
        let mut past = draft.clone();
        past["made_at"] = json!("2026-01-01T00:00:00Z");
        past["open_until"] = json!("2026-02-01T00:00:00Z");
        assert!(final_document(&past, &me, NOW).unwrap_err()[0].says.contains("already passed"));

        // A device signs with its certificate; the record is the one anyone checks.
        const DEVICE: [u8; 32] = [7; 32];
        let certificate = crate::certificate::issue(&ME, &DEVICE, "install-1", NOW - 1000, None);
        let made = signed_record(&agreement, format::Act::Made, &me, NOW, None, None, None, false, &device(DEVICE), Some(certificate.clone())).unwrap();
        let signed = signed_record(&agreement, format::Act::Sign, &me, NOW, None, Some("Sam Example".into()), None, false, &device(DEVICE), Some(certificate)).unwrap();
        assert_eq!(signed["stated_name"], "Sam Example");
        let kept = Kept { key: agreement.hash.clone(), draft: false, document, signed: vec![made, signed], came: Came::Here, sent_at: Some(NOW), sent: Vec::new(), request: false, link: None, proposal: None, counted: Vec::new(), count_reported: false, seen: Vec::new(), brought_from: None, put_away: false };
        let r = row(&kept, NOW, Some(&me), NOW);
        assert_eq!((r.state, r.waiting_for_me, r.made_by_me), ("partly_signed", false, true));

        // With no certificate a device cannot sign; the identity's own key needs none.
        assert!(signed_record(&agreement, format::Act::Sign, &me, NOW, None, None, None, false, &device(DEVICE), None).unwrap_err().contains("not finished registering"));
        assert!(signed_record(&agreement, format::Act::Sign, &me, NOW, None, None, None, false, &device(ME), None).is_ok());
        // Locked: nothing signs.
        assert!(signed_record(&agreement, format::Act::Sign, &me, NOW, None, None, None, false, &|_| None, None).unwrap_err().contains("Unlock"));
        // Not a party: refused here, before anything is kept.
        let stranger = did(&[9; 32]);
        assert!(signed_record(&agreement, format::Act::Sign, &stranger, NOW, None, None, None, false, &device([9; 32]), None).unwrap_err().contains("not a party"));
    }

    /// Every set of blocks the page's builder can write (the page's own
    /// tests keep the file in step with the builder), made final here as a
    /// sent agreement is: each must pass the check, lack nothing before
    /// signing unless somebody is still to be named, and say every block
    /// it holds in its summary.
    #[test]
    fn every_combination_the_builder_writes_passes_the_check() {
        let me = did(&ME);
        let text = include_str!("fixtures/builder_combinations.json")
            .replace("did:flowsta:ME", &me)
            .replace("did:flowsta:DANA", &did(&DANA))
            .replace("did:flowsta:THIRD", &did(&[3; 32]))
            .replace("did:flowsta:HELPER", &did(&[4; 32]));
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 300, "only {} combinations", cases.len());
        let mut wrong = Vec::new();
        for case in &cases {
            let name = case["name"].as_str().unwrap();
            let holds = |block: &str| case["holds"][block].as_u64().unwrap_or(0) as usize;
            let agreement = match final_document(&case["document"], &me, NOW) {
                Ok((_, agreement)) => agreement,
                Err(problems) => {
                    wrong.push(format!("{name}: {problems:?}"));
                    continue;
                }
            };
            let before = agreement.before_signing();
            if case["open"].as_bool().unwrap() {
                if !before.iter().all(|p| p.says.contains("held open")) || before.is_empty() {
                    wrong.push(format!("{name}: before signing: {before:?}"));
                }
            } else if !before.is_empty() {
                wrong.push(format!("{name}: before signing: {before:?}"));
            }
            let summary = summary_json(&agreement, &Default::default());
            let said = |part: &str| summary[part].as_array().map_or(0, Vec::len);
            if said("promised") != holds("promise") {
                wrong.push(format!("{name}: {} promise(s), the summary says {:?}", holds("promise"), summary["promised"]));
            }
            if said("written") != holds("clause") + holds("table") {
                wrong.push(format!("{name}: {} part(s) in words, the summary has {}", holds("clause") + holds("table"), said("written")));
            }
            let tables = summary["in_order"].as_array().map_or(0, |all| all.iter().filter(|section| section["table"].is_object()).count());
            if tables != holds("table") {
                wrong.push(format!("{name}: {} table(s), the summary shows {tables}", holds("table")));
            }
            let terms = case["document"]["terms"].as_array().map_or(0, Vec::len);
            if said("terms") != terms {
                wrong.push(format!("{name}: {terms} defined term(s), the summary lists {}", said("terms")));
            }
            if (holds("ais") > 0) != (said("ais") > 0) {
                wrong.push(format!("{name}: AIs: the summary says {:?}", summary["ais"]));
            }
            let rules = ["dates", "review", "ending", "changing", "witnesses"].iter().filter(|b| holds(b) > 0).count();
            if said("enforced") < rules {
                wrong.push(format!("{name}: {rules} rule block(s), the summary enforces {:?}", summary["enforced"]));
            }
            if (said("which_wins") > 0) != case["document"].get("if_words_and_rules_disagree").is_some() {
                wrong.push(format!("{name}: which wins: {:?}", summary["which_wins"]));
            }
        }
        assert!(wrong.is_empty(), "{} problem(s) in {} combinations:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
    }

    /// Fields at their edges, as the page's builder writes them (the
    /// page's own tests keep the file in step). Each is sent or refused as
    /// the file says, and a refusal names where and why.
    #[test]
    fn what_the_builder_writes_at_the_edges_is_sent_or_refused_in_words() {
        let me = did(&ME);
        let text = include_str!("fixtures/builder_edges.json").replace("did:flowsta:ME", &me).replace("did:flowsta:DANA", &did(&DANA));
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 15, "only {} edge cases", cases.len());
        let mut wrong = Vec::new();
        for case in &cases {
            let name = case["name"].as_str().unwrap();
            let sent = case["sent"].as_bool().unwrap();
            match final_document(&case["document"], &me, NOW) {
                Ok((_, agreement)) => {
                    let before = agreement.before_signing();
                    if !sent || !before.is_empty() {
                        wrong.push(format!("{name}: passed the check (to be sent: {sent}); before signing: {before:?}"));
                    }
                }
                Err(problems) => {
                    if sent {
                        wrong.push(format!("{name}: refused: {problems:?}"));
                    } else if problems.is_empty() || problems.iter().any(|p| p.at.trim().is_empty() || p.says.trim().is_empty()) {
                        wrong.push(format!("{name}: refused without words: {problems:?}"));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{} of {} edge cases:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
    }

    #[test]
    fn a_draft_being_written_is_not_told_what_sending_fills_in() {
        let me = did(&ME);
        let draft = draft_from_template(&TEMPLATES[0], &me, "", &did(&DANA), "We meet on Fridays.");
        // Checked as any text, it lacks who made it, when, and until when.
        assert_eq!(check_text(&draft.to_string()).before_sending.len(), 3);
        // Checked as this identity's draft, it lacks nothing.
        let checked = check_draft_text(&draft.to_string(), &me, NOW, &Default::default());
        assert!(checked.ok && checked.before_sending.is_empty(), "{:?}", checked.before_sending);
        // What sending cannot fill in is still said.
        let open = draft_from_template(&TEMPLATES[0], &me, "", "", "We meet on Fridays.");
        let checked = check_draft_text(&open.to_string(), &me, NOW, &Default::default());
        assert!(checked.before_sending.iter().all(|p| !["made_by", "made_at", "open_until"].contains(&p.at.as_str())), "{:?}", checked.before_sending);
    }

    #[test]
    fn a_summary_names_people_by_whole_identity_with_their_name_in_front() {
        let (me, dana) = (did(&ME), did(&DANA));
        let draft = draft_from_template(&TEMPLATES[0], &me, "", &dana, "We meet on Fridays.");
        let usernames = [(dana.clone(), "dana".to_string())].into_iter().collect();
        let shown = [(dana.clone(), "Dana R.".to_string())].into_iter().collect();
        let names = crate::delivery::label_map(&usernames, &shown);
        let checked = check_text_named(&draft.to_string(), &names);
        let enforced = checked.summary.unwrap()["enforced"].to_string();
        assert!(enforced.contains(&format!("First party: {me}.")), "{enforced}");
        assert!(enforced.contains(&format!("Second party: Dana R. (@dana), {dana}.")), "{enforced}");
        assert!(!enforced.contains("..."), "no identity is cut short: {enforced}");
        // A shown name is kept as one clean line.
        assert_eq!(crate::delivery::clean_shown(" Dana \u{7}  R.\n"), Some("Dana R.".into()));
        assert_eq!(crate::delivery::clean_shown(" \n"), None);
    }

    #[test]
    fn every_template_makes_a_draft_that_passes_the_check() {
        let me = did(&ME);
        for template in &TEMPLATES {
            // With the other party known: it can be made final and signed.
            let draft = draft_from_template(template, &me, "", &did(&DANA), if template.id == "blank" { "We agree to meet on Fridays." } else { "" });
            let (_, agreement) = final_document(&draft, &me, NOW).unwrap_or_else(|p| panic!("{}: {:?}", template.id, p));
            assert!(agreement.before_signing().is_empty(), "{}", template.id);
            assert_eq!(agreement.title, if template.id == "blank" { "An agreement" } else { template.name });
            // No template writes words for its maker: what is agreed is theirs to add.
            if template.id != "blank" {
                assert!(!draft["blocks"].as_array().unwrap().iter().any(|block| block["block"] == "clause"), "{}", template.id);
            }
            // With nobody named yet: a draft with a place held open.
            let open = draft_from_template(template, &me, "Mine", "  ", "");
            let agreement = format::check(&open).unwrap_or_else(|p| panic!("{}: {:?}", template.id, p));
            assert!(agreement.before_signing().iter().any(|p| p.says.contains("held open")), "{}", template.id);
        }
        // What is typed as the other party is checked like any identity.
        let wrong = draft_from_template(&TEMPLATES[0], &me, "", "@dana", "x");
        assert!(format::check(&wrong).unwrap_err()[0].says.contains("must be a Flowsta identity"));
    }

    #[test]
    fn the_summary_is_the_checkers_own() {
        let checked = check_text(&document().to_string());
        assert!(checked.ok && checked.before_sending.is_empty());
        let summary = checked.summary.unwrap();
        assert!(summary["enforced"].as_array().unwrap().iter().any(|line| line == "It is in force once all 2 parties have signed."));
        assert_eq!(summary["written"][0]["text"], "Dana delivers the site design in three stages.");
        assert!(summary["public"].as_str().unwrap().starts_with("Private agreement, with public signature."));
    }

    fn sign_on(document: &Value, seed: &[u8; 32], act: format::Act, at: u64) -> Value {
        let hash = format::check(document).unwrap().hash;
        let signer = did(seed);
        let mut signed = format::Signed { act, party: signer.clone(), signer, at, username: None, stated_name: None, note: None, covered: false, promise: None, handed: None, answers: None, asks: None, comment: None, phrase_key: None, device_key: None, certificate: None, signature: Vec::new() };
        signed.signature = SigningKey::from_bytes(seed).sign(signed.statement(&hash).as_bytes()).to_bytes().to_vec();
        signed.to_value()
    }

    #[test]
    fn an_invite_that_made_two_agreements_marks_every_one_after_the_first() {
        let kept = |key: &str, invite: Option<&str>, at: u64, draft: bool| {
            let mut made = json!({ "act": "made", "at": at });
            if let Some(invite) = invite {
                made["device_key"] = json!(invite);
                made["certificate"] = json!({ "by": "the sender" });
            }
            Kept { key: key.into(), draft, document: document(), signed: vec![made, json!({ "act": "sign", "at": at + 1 })], came: Came::Delivered, sent_at: None, sent: Vec::new(), request: false, link: None, proposal: None, counted: Vec::new(), count_reported: false, seen: Vec::new(), brought_from: None, put_away: false }
        };
        let (first, second, third) = (kept("bb", Some("invite-1"), NOW, false), kept("aa", Some("invite-1"), NOW + 5000, false), kept("cc", Some("invite-1"), NOW + 9000, false));
        let (other_invite, own, draft) = (kept("dd", Some("invite-2"), NOW + 1, false), kept("ee", None, NOW + 2, false), kept("ff", Some("invite-1"), NOW - 1, true));
        let held = [&first, &second, &third, &other_invite, &own, &draft];
        assert_eq!(second_use_at(&first, &held), None, "the first to be made is the agreement");
        assert_eq!(second_use_at(&second, &held), Some(NOW + 5000));
        assert_eq!(second_use_at(&third, &held), Some(NOW + 9000));
        assert_eq!(second_use_at(&other_invite, &held), None, "another invite's is its own first");
        assert_eq!(second_use_at(&own, &held), None, "one this Vault made itself was made by no invite");
        assert_eq!(second_use_at(&draft, &held), None);
        // Made in the same millisecond: every device names the same one as first.
        let (x, y) = (kept("aa", Some("invite-3"), NOW, false), kept("bb", Some("invite-3"), NOW, false));
        assert_eq!((second_use_at(&x, &[&x, &y]), second_use_at(&y, &[&x, &y])), (None, Some(NOW)));
        // Alone, nothing is a second use.
        assert_eq!(second_use_at(&second, &[&second]), None);
    }

    #[test]
    fn a_delivered_agreement_is_kept_when_it_is_its_makers_and_names_me() {
        let dana = did(&DANA);
        let made = sign(&ME, format::Act::Made, NOW - 5000);
        let file = format::write_file(&document(), &[made.clone()]);

        let (kept, new) = from_delivery(&file, &dana, &[], &[]).expect("kept");
        assert!(new);
        assert_eq!((kept.came, kept.draft, kept.signed.len()), (Came::Delivered, false, 1));
        assert!(kept.request, "from an identity Dana has never dealt with");
        let listed = row(&kept, NOW, Some(&dana), NOW);
        assert!(listed.request && listed.waiting_for_me);

        // Not its maker's: no `made` record, or one signed by somebody else.
        assert!(from_delivery(&format::write_file(&document(), &[sign(&DANA, format::Act::Sign, NOW)]), &dana, &[], &[]).is_none());
        let mut forged = made.clone();
        forged["signature"] = sign(&DANA, format::Act::Sign, NOW)["signature"].clone();
        assert!(from_delivery(&format::write_file(&document(), &[forged]), &dana, &[], &[]).is_none());
        // Not for this identity.
        assert!(from_delivery(&file, &did(&[9; 32]), &[], &[]).is_none());
        // From a blocked identity.
        assert!(from_delivery(&file, &dana, &[], &[did(&ME)]).is_none());
        // The document alone, as a program writes it, is not mail.
        assert!(from_delivery(&document().to_string(), &dana, &[], &[]).is_none());
    }

    #[test]
    fn delivered_records_are_added_to_the_ones_held_and_a_known_maker_is_no_request() {
        let (me, dana) = (did(&ME), did(&DANA));
        let made = sign(&ME, format::Act::Made, NOW - 5000);
        let held = Kept { key: format::check(&document()).unwrap().hash, draft: false, document: document(), signed: vec![made.clone()], came: Came::Here, sent_at: Some(NOW), sent: vec![Sent { to: dana.clone(), records: 1, ..Sent::default() }], request: false, link: None, proposal: None, counted: Vec::new(), count_reported: false, seen: Vec::new(), brought_from: None, put_away: false };

        let danas = sign(&DANA, format::Act::Sign, NOW);
        let mut altered = danas.clone();
        altered["at"] = json!(NOW + 1);
        let file = format::write_file(&document(), &[made.clone(), danas.clone(), altered]);
        let (merged, new) = from_delivery(&file, &me, &[held.clone()], &[]).expect("kept");
        assert!(!new);
        assert_eq!(merged.signed, vec![made.clone(), danas], "the record that does not check is left out");
        assert_eq!((merged.came, merged.sent.len()), (Came::Here, 1), "what was held stays as it was");

        // Dana holds that agreement; a second one from the same maker is no request.
        let danas_copy = Kept { came: Came::Delivered, sent: Vec::new(), ..held.clone() };
        let mut second = document();
        second["title"] = json!("A second job");
        let file = format::write_file(&second, &[sign_on(&second, &ME, format::Act::Made, NOW)]);
        assert!(!from_delivery(&file, &dana, &[danas_copy.clone()], &[]).unwrap().0.request);
        // A request Dana has not acted on is not "dealt with".
        let unanswered = Kept { request: true, ..danas_copy };
        assert!(from_delivery(&file, &dana, &[unanswered], &[]).unwrap().0.request);
    }

    #[test]
    fn a_version_that_names_one_already_replaced_is_known() {
        let me = did(&ME);
        let first = row(&kept(Vec::new()), NOW, Some(&me), NOW);
        let hash = first.hash.clone().unwrap();
        let next = |key: &str, state: &'static str| Row { key: key.into(), hash: Some(key.into()), replaces: Some(hash.clone()), state, ..first.clone() };
        // The second version came into force; a third names the first again.
        assert!(passed_over(&[first.clone(), next("two", "in_force"), next("three", "waiting")], "three"));
        assert!(!passed_over(&[first.clone(), next("two", "in_force"), next("three", "waiting")], "two"));
        // Two suggestions for the same version, neither in force: neither is passed over.
        assert!(!passed_over(&[first.clone(), next("two", "waiting"), next("three", "waiting")], "three"));
        assert!(!passed_over(&[first.clone()], &first.key));
    }

    #[test]
    fn who_a_person_signs_for_is_shown_on_their_row_and_nobody_elses() {
        let (me, dana) = (did(&ME), did(&DANA));
        let mut stated = document();
        stated["blocks"][0]["roles"]["contractor"] = json!([{ "person": dana, "for": "Dana Design Ltd", "as": "Director" }]);
        let draft = Kept { key: "d".into(), draft: true, document: stated, ..kept(Vec::new()) };
        let shown = row(&draft, NOW, Some(&me), NOW);
        assert!(shown.parties.iter().find(|p| p.who == me).unwrap().signs_for.is_empty());
        assert_eq!(
            shown.parties.iter().find(|p| p.who == dana).unwrap().signs_for,
            vec![SignsForOut { role: "contractor".into(), for_whom: "Dana Design Ltd".into(), as_what: Some("Director".into()) }]
        );
        assert_eq!(serde_json::to_value(&shown.parties[1].signs_for[0]).unwrap(), json!({ "role": "contractor", "for": "Dana Design Ltd", "as": "Director" }));
    }

    #[test]
    fn my_records_are_sent_to_the_others_once_each() {
        let (me, dana) = (did(&ME), did(&DANA));
        let made = sign(&ME, format::Act::Made, NOW - 5000);
        let mut mine = kept(vec![made.clone()]);
        assert_eq!(sends_due(&mine, &me), vec![dana.clone()]);
        assert_eq!(row(&mine, NOW, Some(&me), NOW).parties.iter().map(|p| p.delivery).collect::<Vec<_>>(), vec![None, Some("not_sent")]);

        mine.sent = vec![Sent { to: dana.clone(), records: 1, receipt: Some("r".into()), ..Sent::default() }];
        assert!(sends_due(&mine, &me).is_empty());
        assert_eq!(row(&mine, NOW, Some(&me), NOW).parties[1].delivery, Some("sent"));
        mine.sent[0].delivered_at = Some(NOW);
        assert_eq!(row(&mine, NOW, Some(&me), NOW).parties[1].delivery, Some("delivered"));

        // Dana's signature arriving sends nothing; my own does.
        mine.signed.push(sign(&DANA, format::Act::Sign, NOW));
        assert!(sends_due(&mine, &me).is_empty());
        mine.signed.push(sign(&ME, format::Act::Sign, NOW));
        assert_eq!(sends_due(&mine, &me), vec![dana.clone()]);

        mine.sent[0] = Sent { to: dana.clone(), no_vault: true, ..Sent::default() };
        assert!(sends_due(&mine, &me).is_empty(), "nobody answers for that identity: a link, not the mailbox");
        assert_eq!(row(&mine, NOW, Some(&me), NOW).parties[1].delivery, Some("no_vault"));

        // Dana, who has done nothing yet, has nothing to send; nor does a request.
        let danas = kept(vec![made.clone()]);
        assert!(sends_due(&danas, &dana).is_empty());
        assert!(row(&danas, NOW, Some(&dana), NOW).parties.iter().all(|p| p.delivery.is_none()));
        let request = Kept { request: true, ..kept(vec![made, sign(&DANA, format::Act::Decline, NOW)]) };
        assert!(sends_due(&request, &dana).is_empty());
    }

    #[test]
    fn my_signature_is_sealed_once_the_agreement_is_in_force_unless_it_wants_no_public_record() {
        let (me, dana) = (did(&ME), did(&DANA));
        let made = sign(&ME, format::Act::Made, NOW - 5000);
        let mine = sign(&ME, format::Act::Sign, NOW - 4000);
        let half = kept(vec![made.clone(), mine.clone()]);
        assert_eq!(crate::seals::to_seal(&half, &me, NOW), None, "not in force yet");

        let danas = sign(&DANA, format::Act::Sign, NOW - 3000);
        let whole = kept(vec![made.clone(), mine.clone(), danas.clone()]);
        let signature = |record: &Value| -> Vec<u8> { format::Signed::from_value(record).unwrap().signature };
        let hash = format::check(&document()).unwrap().hash;
        assert_eq!(crate::seals::to_seal(&whole, &me, NOW), Some(crate::seals::sealed_of_signature(&hash, &signature(&mine))));
        assert_eq!(crate::seals::to_seal(&whole, &dana, NOW), Some(crate::seals::sealed_of_signature(&hash, &signature(&danas))), "each party seals its own signature");
        assert_eq!(crate::seals::to_seal(&whole, &did(&[9; 32]), NOW), None, "nothing of a stranger's");

        let mut quiet = document();
        quiet["public"] = json!("none");
        let records = vec![sign_on(&quiet, &ME, format::Act::Made, NOW - 5000), sign_on(&quiet, &ME, format::Act::Sign, NOW - 4000), sign_on(&quiet, &DANA, format::Act::Sign, NOW - 3000)];
        let private = Kept { key: format::check(&quiet).unwrap().hash, document: quiet, signed: records, ..whole.clone() };
        assert_eq!(row(&private, NOW, Some(&me), NOW).state, "in_force");
        assert_eq!(crate::seals::to_seal(&private, &me, NOW), None, "no public record was asked for");
    }

    #[test]
    fn a_new_version_replaces_the_one_before_while_it_is_open_or_in_force() {
        let me = did(&ME);
        let first = kept(vec![sign(&ME, format::Act::Made, NOW - 5000), sign(&ME, format::Act::Sign, NOW - 4000), sign(&DANA, format::Act::Sign, NOW - 3000)]);
        let second_doc = {
            let mut next = next_version(&document(), &first.key);
            next["title"] = json!("Freelance web design, with a fourth stage");
            next["made_by"] = json!(me);
            next["made_at"] = json!("2027-01-07T09:00:00Z");
            next["open_until"] = json!("2027-02-06T09:00:00Z");
            next
        };
        assert_eq!(second_doc["replaces"], json!(first.key));
        let second_hash = format::check(&second_doc).expect("a new version passes the check").hash;
        let version = |records: Vec<Value>| Kept { key: second_hash.clone(), document: second_doc.clone(), signed: records, ..first.clone() };
        let listed = |second: &Kept| {
            let mut rows = vec![row(&first, NOW, Some(&me), NOW), row(second, NOW, Some(&me), NOW)];
            link_versions(&mut rows);
            (rows[0].state, rows[0].newer.clone(), rows[1].state, rows[1].replaces.clone())
        };

        // Sent and still open: the first is in force and stands, and points at the newer one.
        let made = sign_on(&second_doc, &ME, format::Act::Made, NOW - 100);
        assert_eq!(listed(&version(vec![made.clone()])), ("in_force", Some(second_hash.clone()), "waiting", Some(first.key.clone())));
        // Signed by both: the first is replaced.
        let both = version(vec![made.clone(), sign_on(&second_doc, &ME, format::Act::Sign, NOW - 90), sign_on(&second_doc, &DANA, format::Act::Sign, NOW - 80)]);
        assert_eq!(listed(&both).0, "replaced");
        // Declined: the first stands as if nothing was suggested.
        let declined = version(vec![made.clone(), sign_on(&second_doc, &DANA, format::Act::Decline, NOW - 80)]);
        assert_eq!(listed(&declined), ("in_force", None, "declined", Some(first.key.clone())));
        // A draft of a new version changes nothing for anyone.
        let draft = Kept { key: "draft-9".into(), draft: true, signed: vec![], ..version(vec![]) };
        assert_eq!(listed(&draft).0, "in_force");
        assert_eq!(listed(&draft).1, None);

        // A first version that was still open is closed by a newer one that was sent.
        let open_first = kept(vec![sign(&ME, format::Act::Made, NOW - 5000)]);
        let mut rows = vec![row(&open_first, NOW, Some(&me), NOW), row(&version(vec![made]), NOW, Some(&me), NOW)];
        link_versions(&mut rows);
        assert_eq!((rows[0].state, rows[0].waiting_for_me), ("replaced", false));
    }

    #[test]
    fn a_draft_gets_its_cover_when_it_is_sent() {
        use crate::quota_cache::QuotaCache;
        let cache = |used, limit, tier: &str| QuotaCache { tier: tier.into(), used, limit, period_end: None, last_synced_at: 0, write_counter: 0 };
        let me = did(&ME);
        let mut draft = document();
        for member in ["made_by", "made_at", "open_until"] {
            draft.as_object_mut().unwrap().remove(member);
        }
        // A paid plan with signatures to spare: a cover of one for a signer who has run out.
        let sent = with_cover(&draft, &me, NOW, Some(&cache(0, 100, "premium")), 0).unwrap();
        assert_eq!(sent["cover"], json!({ "when": "signer_is_out", "up_to": 1 }));
        assert!(final_document(&sent, &me, NOW).is_ok());
        // None spare: no cover, and nothing refused.
        assert!(with_cover(&draft, &me, NOW, Some(&cache(99, 100, "premium")), 0).unwrap().get("cover").is_none());
        // The free plan sets nothing aside for the other party.
        assert!(with_cover(&draft, &me, NOW, Some(&cache(0, 2, "free")), 0).unwrap().get("cover").is_none());
        // "I cover everyone" from the builder: kept on a paid plan, said plainly on a free one.
        draft["cover"] = json!({ "when": "always", "up_to": 1 });
        assert_eq!(with_cover(&draft, &me, NOW, Some(&cache(0, 100, "premium")), 0).unwrap()["cover"], json!({ "when": "always", "up_to": 1 }));
        assert!(with_cover(&draft, &me, NOW, Some(&cache(0, 2, "free")), 0).unwrap_err().contains("paid plan"));
        // A cover a program wrote into a draft is never taken as written.
        draft["cover"] = json!({ "when": "signer_is_out", "up_to": 500 });
        assert_eq!(with_cover(&draft, &me, NOW, Some(&cache(0, 100, "premium")), 0).unwrap()["cover"]["up_to"], 1);
        assert!(with_cover(&draft, &me, NOW, Some(&cache(0, 2, "free")), 0).unwrap().get("cover").is_none());
    }

    #[test]
    fn an_agreement_file_from_outside_goes_to_agreements() {
        use crate::commands::{is_agreement_path, part_agreement_paths, read_agreement_file};
        use std::path::PathBuf;
        assert!(is_agreement_path(std::path::Path::new("/tmp/Loan.flowsta-agreement")));
        assert!(is_agreement_path(std::path::Path::new("C:\\Users\\a\\Loan.FLOWSTA-AGREEMENT")));
        assert!(!is_agreement_path(std::path::Path::new("/tmp/Loan.pdf")));
        assert!(!is_agreement_path(std::path::Path::new("/tmp/flowsta-agreement")));
        let (agreements, rest) = part_agreement_paths(vec![PathBuf::from("a.pdf"), PathBuf::from("b.flowsta-agreement"), PathBuf::from("c.json")]);
        assert_eq!(agreements, [PathBuf::from("b.flowsta-agreement")]);
        assert_eq!(rest, [PathBuf::from("a.pdf"), PathBuf::from("c.json")]);

        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("Loan.flowsta-agreement");
        std::fs::write(&good, document().to_string()).unwrap();
        let read = read_agreement_file(&good);
        assert_eq!(read.name, "Loan.flowsta-agreement");
        assert!(check_text(&read.text.unwrap()).ok);
        // Too large to be an agreement: not read into memory at all.
        let large = dir.path().join("Large.flowsta-agreement");
        std::fs::write(&large, vec![b' '; format::MAX_FILE_BYTES + 1]).unwrap();
        assert!(read_agreement_file(&large).text.is_none());
        assert!(read_agreement_file(&dir.path().join("gone.flowsta-agreement")).text.is_none());
    }

    #[test]
    fn an_apps_proposal_becomes_a_draft_only_it_can_follow() {
        let kept = proposed(&document(), "app-1", "Drafting app", &[], "p1".into(), "draft-9".into()).unwrap();
        assert!(kept.draft);
        assert_eq!(kept.came, Came::Program);
        assert_eq!(kept.document["written_by"], "program");
        let shown = row(&kept, 0, None, 0);
        assert_eq!(shown.drafted_by.as_deref(), Some("Drafting app"));
        assert!(shown.written_by_program);
        let held = vec![kept];
        assert!(proposal_of(&held, "p1", "app-1").is_some());
        assert!(proposal_of(&held, "p1", "app-2").is_none(), "another app does not find it");
        assert!(proposal_of(&held, "p2", "app-1").is_none());
        let status = proposal_status(&held[0], None, 0);
        assert_eq!(status["state"], "draft");
        assert!(status["hash"].is_null(), "a draft has no hash to stand on yet");
    }

    #[test]
    fn a_proposal_that_is_not_an_agreement_is_handed_back() {
        let mut wrong = document();
        wrong["blocks"] = json!([]);
        let Err(NotTaken::Problems(problems)) = proposed(&wrong, "app-1", "App", &[], "p".into(), "d".into()) else { panic!("it was taken") };
        assert!(!problems.is_empty());
        // A program cannot name the agreement its draft replaces.
        let mut newer = document();
        newer["replaces"] = json!("ab".repeat(32));
        let kept = proposed(&newer, "app-1", "App", &[], "p".into(), "d".into()).unwrap();
        assert!(kept.document.get("replaces").is_none());
    }

    #[test]
    fn an_app_cannot_fill_the_drafts() {
        let held: Vec<Kept> = (0..MAX_WAITING_PROPOSALS).map(|i| proposed(&document(), "app-1", "App", &[], format!("p{i}"), format!("d{i}")).unwrap()).collect();
        assert_eq!(proposed(&document(), "app-1", "App", &held, "p".into(), "d".into()), Err(NotTaken::TooMany));
        assert!(proposed(&document(), "app-2", "Other", &held, "p".into(), "d".into()).is_ok(), "another app is not held back by it");
        // A draft the person sent no longer counts.
        let mut sent = held.clone();
        sent[0].draft = false;
        assert!(proposed(&document(), "app-1", "App", &sent, "p".into(), "d".into()).is_ok());
    }
}
