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
}

impl Kept {
    fn id(&self) -> String {
        logical_id(&self.key)
    }
}

fn logical_id(key: &str) -> String {
    format!("{ENTRY_TYPE}:{key}")
}

/// One party as the list shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PartyRow {
    pub role: String,
    /// "person", "team" or "open".
    pub kind: &'static str,
    /// The identity, the team's id, or the label of a place held open.
    pub who: String,
    /// "waiting", "signed", "declined" or "held_open".
    pub state: &'static str,
    pub is_me: bool,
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
    /// True when this identity is a party that has not answered yet.
    pub waiting_for_me: bool,
    pub made_by_me: bool,
    pub written_by_program: bool,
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
/// do not left out. A record this Vault cannot check is never counted.
fn checked(agreement: &format::Agreement, signed: &[Value]) -> Vec<format::Checked> {
    signed.iter().filter_map(|record| format::check_signed(agreement, record, &NoRecords).ok()).collect()
}

/// A team's own rule is checked with the team's record, which arrives with
/// Teams. Until then a team that is a party reads as waiting.
fn no_team_rule(_: &str, _: format::Act, _: &[&format::Checked]) -> Option<u64> {
    None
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
                waiting_for_me: false,
                made_by_me: kept.came == Came::Here,
                written_by_program: kept.came == Came::Program,
                problems: problems.len(),
                open_until: None,
                ends_at: None,
                updated_at,
            }
        }
    };
    let standing = format::standing(&agreement, &checked(&agreement, &kept.signed), now, &no_team_rule);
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
    Row {
        key: kept.key.clone(),
        hash: Some(agreement.hash.clone()),
        title: agreement.title.clone(),
        state: if kept.draft { "draft" } else { state_name(standing.state) },
        waiting_for_me: !kept.draft && open && parties.iter().any(|p| p.is_me && p.state == "waiting"),
        made_by_me: kept.came == Came::Here || (me.is_some() && agreement.made_by.as_deref() == me),
        written_by_program: agreement.written_by_program,
        problems: if kept.draft { agreement.before_sending().len() } else { 0 },
        open_until: agreement.open_until.as_ref().map(|m| m.ms),
        ends_at: standing.ends_at,
        parties,
        updated_at,
    }
}

/// The summary as the page reads it.
fn summary_json(agreement: &format::Agreement) -> Value {
    let s = format::summary(agreement, &format::Plain);
    json!({
        "which_wins": s.which_wins,
        "enforced": s.enforced,
        "ais": s.ais,
        "public": s.public,
        "written": s.written.iter().map(|w| json!({ "heading": w.heading, "text": w.text })).collect::<Vec<_>>(),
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
    match format::read_file(text) {
        Ok(file) => CheckedText {
            ok: true,
            problems: Vec::new(),
            to_give_back: String::new(),
            hash: Some(file.agreement.hash.clone()),
            title: Some(file.agreement.title.clone()),
            summary: Some(summary_json(&file.agreement)),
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
        return Ok(Kept { key: draft_key.to_string(), draft: true, document, signed: Vec::new(), came: Came::Program, sent_at: None });
    }
    Ok(Kept { key: file.agreement.hash, draft: false, document: file.document, signed: file.signed, came: Came::File, sent_at: None })
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn new_draft_key() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut bytes);
    format!("draft-{}", hex::encode(bytes))
}

fn me(state: &AppState) -> Option<String> {
    state.vault_config.lock().unwrap().as_ref().map(|c| c.did.clone())
}

/// Every agreement this identity holds, with the record's hash and time.
async fn all(state: &Arc<AppState>) -> Result<Vec<(Kept, String, u64)>, String> {
    Ok(crate::sealed::sealed_list_inner(state)
        .await?
        .into_iter()
        .filter(|item| item.entry_type == ENTRY_TYPE)
        .filter_map(|item| serde_json::from_value::<Kept>(item.body).ok().map(|kept| (kept, item.action_hash, item.updated_at)))
        .collect())
}

async fn find(state: &Arc<AppState>, key: &str) -> Result<Option<(Kept, String, u64)>, String> {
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

/// The list: what is waiting for this person first, then the newest.
#[tauri::command]
pub async fn agreements_list(state: State<'_, Arc<AppState>>) -> Result<Vec<Row>, String> {
    let (me, now) = (me(&state), now_ms());
    let mut rows: Vec<Row> = all(&state).await?.iter().map(|(kept, _, updated_at)| row(kept, *updated_at, me.as_deref(), now)).collect();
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
}

#[tauri::command]
pub async fn agreement_open(key: String, state: State<'_, Arc<AppState>>) -> Result<Option<Detail>, String> {
    let Some((kept, _, updated_at)) = find(&state, &key).await? else { return Ok(None) };
    let text = serde_json::to_string(&kept.document).map_err(|e| e.to_string())?;
    Ok(Some(Detail { row: row(&kept, updated_at, me(&state).as_deref(), now_ms()), checked: check_text(&text), document: kept.document, came: kept.came }))
}

/// Checks a text against the format without keeping anything.
#[tauri::command]
pub fn agreement_check(text: String) -> CheckedText {
    check_text(&text)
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
            Some((held, _, _)) if held.draft => Kept { document, ..held },
            Some(_) => return Err("This agreement was sent and can no longer be edited. Use \"Suggest a change\".".into()),
            None => return Err("This draft is no longer here.".into()),
        },
        None => Kept { key: new_draft_key(), draft: true, document, signed: Vec::new(), came: Came::Here, sent_at: None },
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
}

/// Brings in the text of a file: a document a program wrote opens as a
/// draft, a file from another Vault as the agreement it is. A text that is
/// not a valid agreement is not kept; the answer says what is wrong.
#[tauri::command]
pub async fn agreement_bring_in(text: String, state: State<'_, Arc<AppState>>) -> Result<Brought, String> {
    let checked = check_text(&text);
    let Ok(kept) = kept_from_file(&text, &new_draft_key()) else {
        return Ok(Brought { key: None, draft: false, checked });
    };
    // A file from another Vault that is already held: its records are added
    // to the ones held, never taken away.
    let kept = match find(&state, &kept.key).await? {
        Some((held, _, _)) if !kept.draft => {
            let mut signed = held.signed.clone();
            for record in &kept.signed {
                if !signed.contains(record) {
                    signed.push(record.clone());
                }
            }
            Kept { signed, ..held }
        }
        _ => kept,
    };
    keep(&state, &kept).await?;
    Ok(Brought { key: Some(kept.key), draft: kept.draft, checked })
}

/// Removes a draft, on every device. An agreement that was sent or received
/// is not removed this way.
#[tauri::command]
pub async fn agreement_delete_draft(key: String, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    match find(&state, &key).await? {
        Some((kept, action_hash, _)) if kept.draft => crate::sealed::sealed_delete_inner(&state, &action_hash).await,
        Some(_) => Err("Only a draft can be deleted.".into()),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use ed25519_dalek::{Signer, SigningKey};

    const ME: [u8; 32] = [1; 32];
    const DANA: [u8; 32] = [2; 32];
    const NOW: u64 = 1_799_323_200_000; // 2027-01-07T12:00:00Z

    fn did(seed: &[u8; 32]) -> String {
        let mut raw = vec![0x84, 0x20, 0x24];
        raw.extend_from_slice(&SigningKey::from_bytes(seed).verifying_key().to_bytes());
        raw.extend_from_slice(&[0; 4]);
        format!("did:flowsta:u{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw))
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
        let mut signed = format::Signed { act, party: signer.clone(), signer, at, username: None, stated_name: None, note: None, device_key: None, certificate: None, signature: Vec::new() };
        signed.signature = SigningKey::from_bytes(seed).sign(signed.statement(&hash).as_bytes()).to_bytes().to_vec();
        signed.to_value()
    }

    fn kept(signed: Vec<Value>) -> Kept {
        Kept { key: format::check(&document()).unwrap().hash, draft: false, document: document(), signed, came: Came::Delivered, sent_at: None }
    }

    #[test]
    fn a_row_says_where_the_agreement_stands_and_whether_it_waits_for_me() {
        let me = did(&ME);
        let waiting = row(&kept(vec![]), 5, Some(&me), NOW);
        assert_eq!((waiting.state, waiting.waiting_for_me, waiting.made_by_me), ("waiting", true, true));
        assert_eq!(waiting.parties.iter().map(|p| (p.role.as_str(), p.state, p.is_me)).collect::<Vec<_>>(), [("client", "waiting", true), ("contractor", "waiting", false)]);

        let i_signed = row(&kept(vec![sign(&ME, format::Act::Sign, NOW - 1000)]), 5, Some(&me), NOW);
        assert_eq!((i_signed.state, i_signed.waiting_for_me), ("partly_signed", false));
        let both = row(&kept(vec![sign(&ME, format::Act::Sign, NOW - 1000), sign(&DANA, format::Act::Sign, NOW - 500)]), 5, Some(&me), NOW);
        assert_eq!((both.state, both.waiting_for_me), ("in_force", false));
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
    fn a_draft_is_listed_whatever_the_check_says() {
        let unfinished = Kept { key: "draft-1".into(), draft: true, document: json!({ "format": "flowsta.agreement.v1", "title": "  A loan  ", "blocks": [] }), signed: vec![], came: Came::Here, sent_at: None };
        let r = row(&unfinished, 9, None, NOW);
        assert_eq!((r.state, r.title.as_str(), r.hash.is_none(), r.problems > 0), ("draft", "A loan", true, true));
        let nameless = Kept { document: json!({}), ..unfinished.clone() };
        assert_eq!(row(&nameless, 9, None, NOW).title, "Untitled");
        // A complete draft: still a draft until it is sent, with nothing missing.
        let complete = Kept { key: "draft-2".into(), draft: true, document: document(), signed: vec![], came: Came::Here, sent_at: None };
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
        let text = format::write_file(&document(), &[sign(&ME, format::Act::Sign, NOW - 1000)]);
        let kept = kept_from_file(&text, "draft-9").unwrap();
        assert_eq!((kept.key, kept.draft, kept.came, kept.document), (hash, false, Came::File, document()));

        // A text that is not an agreement: what is wrong, ready to hand back.
        let checked = check_text(r#"{"format":"flowsta.agreement.v1","title":"","blocks":[{"block":"script"}]}"#);
        assert!(!checked.ok && checked.problems.len() >= 2);
        assert!(checked.to_give_back.starts_with("This is not yet a valid Flowsta agreement") && checked.to_give_back.contains("- title: "));
        assert!(kept_from_file("not json", "draft-9").is_err());
    }

    #[test]
    fn the_summary_is_the_checkers_own() {
        let checked = check_text(&document().to_string());
        assert!(checked.ok && checked.before_sending.is_empty());
        let summary = checked.summary.unwrap();
        assert!(summary["enforced"].as_array().unwrap().iter().any(|line| line == "It is in force once all 2 parties have signed."));
        assert_eq!(summary["written"][0]["text"], "Dana delivers the site design in three stages.");
        assert!(summary["public"].as_str().unwrap().starts_with("Private, with public proof of the date."));
    }
}
