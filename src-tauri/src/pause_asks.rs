//! Asking someone to pause a tool or an AI.
//!
//! A person who may not pause something asks the people who may. The ask
//! is signed by the asker and left for each of them through the mailbox,
//! like any other team mail: the server sees sealed bytes and nothing of
//! the team. A Vault keeps an ask only when it reads the team's history
//! itself and finds that the signer is a person in the team, that the
//! thing can still be paused, and that this identity may pause it. An
//! ask changes nothing in the team: only the pause it leads to does, and
//! that is checked like every pause. An ask names where the team's
//! history stood when it was made, so once the thing is paused, by
//! anyone, the ask is gone for good: resuming it does not bring it back.

use crate::commands::AppState;
use crate::team_home::Taken;
use flowsta_teams as teams;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;

/// The kind of mail an ask travels as.
pub(crate) const KIND: &str = "team-pause-ask";
/// The private record an ask is kept in.
pub(crate) const ENTRY: &str = "team_pause_ask";
/// The most characters of the one line of why.
pub(crate) const MAX_WHY: usize = 140;
/// An ask older than this is no longer shown or kept.
const OPEN_MS: u64 = 7 * 24 * 60 * 60 * 1000;
/// How far ahead of this device's clock an ask's time may be.
const AHEAD_MS: u64 = 10 * 60 * 1000;
/// The most asks kept for one team. One asker has one ask per thing.
const MAX_HELD: usize = 50;
/// An asker's ask for one thing is not replaced by a newer one sooner than this.
const AGAIN_AFTER_MS: u64 = 60 * 60 * 1000;

/// An ask as it is kept: what to pause, why, and the asker's signature.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct PauseAsk {
    pub team: String,
    /// A tool's id, or an AI's identity.
    pub what: String,
    #[serde(default)]
    pub why: Option<String>,
    /// Where the team's history stood when it was asked
    /// (`State::asks_from`): a pause, a resume or a removal after it ends
    /// the ask.
    pub since: String,
    /// The asker's signature over [`ask_text`], as the team library writes one.
    pub signed: Value,
    #[serde(default)]
    pub dismissed: bool,
}

/// An ask as a page shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct PauseAskOut {
    pub by: String,
    pub what: String,
    /// True when it is an AI, false when a tool.
    pub ai: bool,
    pub why: Option<String>,
    /// The asker's own time.
    pub at: u64,
}

/// The words an asker signs.
pub(crate) fn ask_text(team: &str, what: &str, why: Option<&str>, since: &str, by: &str, at: u64) -> String {
    format!("Flowsta team: asking for a pause\nteam: {team}\npause: {what}\nwhy: {}\nsince: {since}\nby: {by}\nat: {at}", why.unwrap_or(""))
}

/// Characters that are not seen, or that change the order text is shown in.
fn unseen(c: char) -> bool {
    c.is_control() || matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
}

/// The line of why as it is kept: one line, trimmed; nothing when empty.
pub(crate) fn tidy_why(why: Option<&str>) -> Result<Option<String>, String> {
    let Some(why) = why.map(str::trim).filter(|why| !why.is_empty()) else { return Ok(None) };
    if why.chars().count() > MAX_WHY || why.chars().any(unseen) {
        return Err(format!("Say why in one line, {MAX_WHY} characters at most."));
    }
    Ok(Some(why.to_string()))
}

/// The people who may pause `what` in the team as it stands, and whether
/// it is paused. `None` when the team has no such tool or AI.
pub(crate) fn can_pause(state: &teams::State, what: &str) -> Option<(Vec<String>, bool)> {
    let people = |members: Vec<&teams::Member>| -> Vec<String> { members.into_iter().filter(|member| member.kind == teams::Kind::Person).map(|member| member.did.clone()).collect() };
    if state.ended {
        return None;
    }
    if what.starts_with("did:") {
        let ai = state.members.iter().find(|member| member.did == what && member.kind == teams::Kind::Ai)?;
        return Some((people(state.may_pause_ai(ai)), ai.paused.is_some()));
    }
    // A tool the team's agreement gives to some role, by the id a page
    // lists it under: nothing broader, and no single part of one.
    if !state.rules.app_powers.iter().any(|(_, powers)| powers.iter().any(|power| teams::tool_of(power) == what)) {
        return None;
    }
    Some((people(state.may_pause_tool(what)), state.tool_paused(what).is_some()))
}

/// True when `act` pauses a tool or an AI of the team that `me` may not
/// pause: a change that could never be placed.
pub(crate) fn not_theirs_to_pause(state: &teams::State, act: &teams::Act, me: &str) -> bool {
    let what = match act {
        teams::Act::PauseTool { tool } => tool,
        teams::Act::PauseAi { ai } => ai,
        _ => return false,
    };
    matches!(can_pause(state, what), Some((who, _)) if !who.iter().any(|did| did == me))
}

/// Who asks and when, when the ask holds for `me` in the team as it
/// stands at `now`: the signer is another person in the team, the
/// signature is theirs over these words, the thing is not paused, and
/// `me` may pause it.
pub(crate) fn reads(ask: &PauseAsk, state: &teams::State, me: &str, now: u64) -> Result<(String, u64), String> {
    let (by, at) = signed_by(ask, me, now)?;
    if state.person(&by).is_none() {
        return Err("The asker is not another person in the team.".into());
    }
    if ask.since != state.asks_from {
        return Err("The team has changed since it was asked.".into());
    }
    let (who, paused) = can_pause(state, &ask.what).ok_or("The team has no such tool or AI.")?;
    if paused {
        return Err("It is paused already.".into());
    }
    if !who.iter().any(|did| did == me) {
        return Err("This identity may not pause it.".into());
    }
    Ok((by, at))
}

/// Who signed the ask and when, when it is someone else's signature over
/// these words from this week. It needs nothing of the team, so mail that
/// fails it is dropped before any history is read.
pub(crate) fn signed_by(ask: &PauseAsk, me: &str, now: u64) -> Result<(String, u64), String> {
    let signature = teams::Signature::from_value(&ask.signed)?;
    let by = signature.signer.clone();
    if by == me {
        return Err("The asker is not another person in the team.".into());
    }
    if ask.why != tidy_why(ask.why.as_deref())? {
        return Err("The line of why is not one line.".into());
    }
    if now.saturating_sub(signature.at) > OPEN_MS || signature.at > now + AHEAD_MS {
        return Err("The ask is not from this week.".into());
    }
    signature.holds(&ask_text(&ask.team, &ask.what, ask.why.as_deref(), &ask.since, &by, signature.at), &flowsta_certificates::NoRecords)?;
    Ok((by, signature.at))
}

fn at_of(ask: &PauseAsk) -> u64 {
    teams::Signature::from_value(&ask.signed).map(|signature| signature.at).unwrap_or(0)
}

fn key_of(ask: &PauseAsk) -> Option<String> {
    let by = teams::Signature::from_value(&ask.signed).ok()?.signer;
    Some(format!("{}:{}:{by}", ask.team, ask.what))
}

pub(crate) async fn asks_all(state: &Arc<AppState>) -> Result<Vec<(PauseAsk, String)>, String> {
    Ok(crate::sealed::sealed_list_inner(state)
        .await?
        .into_iter()
        .filter(|item| item.entry_type == ENTRY)
        .filter_map(|item| serde_json::from_value::<PauseAsk>(item.body).ok().map(|ask| (ask, item.action_hash)))
        .collect())
}

async fn keep(state: &Arc<AppState>, ask: &PauseAsk, held: &[(PauseAsk, String)]) -> Result<(), String> {
    let key = key_of(ask).ok_or("The ask does not read.")?;
    let body = serde_json::to_value(ask).map_err(|e| e.to_string())?;
    let now = crate::agreements::now_ms();
    match held.iter().find(|(have, _)| key_of(have).as_deref() == Some(key.as_str())) {
        Some((have, _)) if have == ask => Ok(()),
        Some((_, action_hash)) => crate::sealed::sealed_replace_inner(state, action_hash, ENTRY.to_string(), body, Vec::new(), now).await.map(|_| ()),
        None => crate::sealed::sealed_store_spec(state, crate::sealed::StoreSpec { entry_type: ENTRY.to_string(), body, refs: Vec::new(), created_at: now, id: Some(format!("{ENTRY}:{key}")), updated_at: Some(now), deleted: false }, None).await.map(|_| ()),
    }
}

/// An ask arrived in the mail: kept when it holds, dropped when not.
pub(crate) async fn take(state: &Arc<AppState>, me: &str, mail: &Value) -> Result<Taken, String> {
    let read = || -> Option<PauseAsk> {
        Some(PauseAsk {
            team: mail.get("team")?.as_str()?.to_string(),
            what: mail.get("what")?.as_str().filter(|what| what.len() <= 200)?.to_string(),
            why: mail.get("why").and_then(Value::as_str).map(str::to_string),
            since: mail.get("since")?.as_str().filter(|since| since.len() <= 64)?.to_string(),
            // Kept as the library writes a signature: nothing else rides along.
            signed: teams::Signature::from_value(mail.get("signed")?).ok()?.to_value(),
            dismissed: false,
        })
    };
    let Some(ask) = read() else { return Ok(Taken::No) };
    let now = crate::agreements::now_ms();
    if let Err(why) = signed_by(&ask, me, now) {
        log::info!("[team home] an ask to pause was not kept: {}", why);
        return Ok(Taken::No);
    }
    let Some(held) = crate::team_home::held_all(state).await?.into_iter().map(|(held, _)| held).find(|held| held.team == ask.team) else { return Ok(Taken::No) };
    let Ok(pieces) = crate::team_home::read(state, &held).await else { return Ok(Taken::NotYet) };
    let Ok(record) = pieces.read(&ask.team, &flowsta_certificates::NoRecords) else { return Ok(Taken::NotYet) };
    if let Err(why) = reads(&ask, &record.state, me, now) {
        log::info!("[team home] an ask to pause was not kept: {}", why);
        return Ok(Taken::No);
    }
    let mut all = asks_all(state).await?;
    // An ask past its week can never be shown or delivered again: it goes.
    for (old, action_hash) in all.iter().filter(|(have, _)| have.team == ask.team && now.saturating_sub(at_of(have)) > OPEN_MS) {
        if let Err(why) = crate::sealed::sealed_delete_inner(state, action_hash).await {
            log::info!("[team home] an old ask to pause was not cleared: {} ({})", why, old.what);
        }
    }
    all.retain(|(have, _)| !(have.team == ask.team && now.saturating_sub(at_of(have)) > OPEN_MS));
    let key = key_of(&ask);
    let again = all.iter().find(|(have, _)| key_of(have) == key);
    // Only a newer ask takes the place of the one held, and not within
    // the hour: the same one delivered again, an older one, or one asked
    // over and over says nothing new, dismissed or not.
    if again.is_some_and(|(have, _)| !replaces(at_of(&ask), at_of(have))) {
        return Ok(Taken::No);
    }
    if again.is_none() && all.iter().filter(|(have, _)| have.team == ask.team).count() >= MAX_HELD {
        return Ok(Taken::No);
    }
    keep(state, &ask, &all).await?;
    Ok(Taken::Asked)
}

/// True when an ask made at `new` takes the place of the one held, made at `held`.
pub(crate) fn replaces(new: u64, held: u64) -> bool {
    new >= held.saturating_add(AGAIN_AFTER_MS)
}

/// The asks this identity is shown for one team, newest first: those
/// that still hold as the team stands.
pub(crate) fn asks_out(all: &[(PauseAsk, String)], state: &teams::State, me: &str, now: u64) -> Vec<PauseAskOut> {
    let mut out: Vec<PauseAskOut> = all
        .iter()
        .filter(|(ask, _)| ask.team == state.team && !ask.dismissed)
        .filter_map(|(ask, _)| reads(ask, state, me, now).ok().map(|(by, at)| PauseAskOut { by, what: ask.what.clone(), ai: ask.what.starts_with("did:"), why: ask.why.clone(), at }))
        .collect();
    out.sort_by(|a, b| b.at.cmp(&a.at));
    out
}

/// Asks the people who may pause `what` to pause it. Gives how many of
/// them it was left for.
pub(crate) async fn send(state: &Arc<AppState>, team: &str, what: &str, why: Option<String>) -> Result<usize, String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let why = tidy_why(why.as_deref())?;
    let (_, _, _, _, record) = crate::team_home::open_team(state, team).await?;
    if record.state.person(&me).is_none() {
        return Err("You are not in this team.".into());
    }
    let (who, paused) = can_pause(&record.state, what).ok_or("The team has no such tool or AI.")?;
    if paused {
        return Err("It is paused already.".into());
    }
    if who.iter().any(|did| *did == me) {
        return Err("You can pause this yourself.".into());
    }
    if who.is_empty() {
        return Err("Nobody in the team can pause this right now.".into());
    }
    let at = crate::agreements::now_ms();
    let since = record.state.asks_from.clone();
    let signed = crate::team_home::sign_as(state, &me, &ask_text(team, what, why.as_deref(), &since, &me, at), at)?;
    let mail = json!({ "mail": crate::delivery::MAIL_FORMAT, "kind": KIND, "team": team, "what": what, "why": why, "since": since, "signed": signed.to_value() }).to_string().into_bytes();
    let mut left = 0;
    for person in &who {
        match crate::delivery::leave(person, &mail).await {
            Ok(_) => left += 1,
            Err(why) => log::info!("[team home] an ask to pause was not left in the mailbox: {}", why),
        }
    }
    if left == 0 {
        return Err("It could not be sent. Try again in a moment.".into());
    }
    Ok(left)
}

/// Puts an ask away without pausing.
pub(crate) async fn dismiss(state: &Arc<AppState>, team: &str, what: &str, by: &str) -> Result<(), String> {
    let all = asks_all(state).await?;
    let key = format!("{team}:{what}:{by}");
    let Some((ask, _)) = all.iter().find(|(ask, _)| key_of(ask).as_deref() == Some(key.as_str())) else { return Ok(()) };
    keep(state, &PauseAsk { dismissed: true, ..ask.clone() }, &all).await
}

/// Asks the people who may pause a tool or an AI to pause it, with one
/// line of why when given. Gives how many people were asked.
#[tauri::command]
pub(crate) async fn team_ask_pause(team: String, what: String, why: Option<String>, state: tauri::State<'_, Arc<AppState>>) -> Result<usize, String> {
    send(state.inner(), &team, &what, why).await
}

/// Puts away an ask to pause, without pausing.
#[tauri::command]
pub(crate) async fn team_pause_ask_dismiss(team: String, what: String, by: String, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    dismiss(state.inner(), &team, &what, &by).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::Signer;

    const T0: u64 = 1_800_000_000_000;

    fn did(seed: u8) -> String {
        flowsta_agreements::did_of(&ed25519_dalek::SigningKey::from_bytes(&[seed; 32]).verifying_key().to_bytes())
    }

    fn signed(seed: u8, text: &str, at: u64) -> Value {
        teams::Signature { signer: did(seed), at, device_key: None, certificate: None, signature: ed25519_dalek::SigningKey::from_bytes(&[seed; 32]).sign(text.as_bytes()).to_bytes().to_vec() }.to_value()
    }

    /// A team Sam (1) owns, with Dana (2) and Erin (3) as members and a
    /// tool only its owners may pause.
    fn team() -> teams::State {
        let (me, dana, erin) = (did(1), did(2), did(3));
        let setup = crate::team_home::Setup { kind: "owner".into(), pause: "owners".into(), ..crate::team_home::Setup::equals() };
        let mut draft = crate::team_home::new_team_draft("Acme", &me, &[dana, erin], &setup).unwrap();
        draft["blocks"][1]["custom"]["roles"]["member"] = json!(["read", "contribute", "app:notes:pin"]);
        draft["blocks"][1]["custom"]["says"] = json!({ "app:notes:pin": "Pin a note" });
        draft["blocks"][2]["custom"]["pause"]["tools"] = json!({ "roles": ["owner"] });
        let (document, agreement) = crate::agreements::final_document(&draft, &me, T0).expect("it can be sent");
        let record = |seed: u8, act: flowsta_agreements::Act| {
            let mut record = flowsta_agreements::Signed { act, party: did(seed), signer: did(seed), at: T0 + 1000, username: None, stated_name: None, note: None, covered: false, promise: None, handed: None, answers: None, asks: None, comment: None, device_key: None, certificate: None, signature: Vec::new() };
            record.signature = ed25519_dalek::SigningKey::from_bytes(&[seed; 32]).sign(record.statement(&agreement.hash).as_bytes()).to_bytes().to_vec();
            record.to_value()
        };
        let signed = vec![record(1, flowsta_agreements::Act::Made), record(1, flowsta_agreements::Act::Sign), record(2, flowsta_agreements::Act::Sign), record(3, flowsta_agreements::Act::Sign)];
        teams::found(&document, &signed, &flowsta_certificates::NoRecords).expect("the team is founded")
    }

    fn ask(state: &teams::State, by: u8, what: &str, why: Option<&str>, at: u64) -> PauseAsk {
        PauseAsk { team: state.team.clone(), what: what.into(), why: why.map(str::to_string), since: state.asks_from.clone(), signed: signed(by, &ask_text(&state.team, what, why, &state.asks_from, &did(by), at), at), dismissed: false }
    }

    #[test]
    fn an_ask_to_pause_is_kept_only_from_a_person_in_the_team_for_someone_who_may_pause() {
        let state = team();
        const TOOL: &str = "app:notes:pin";
        assert_eq!(can_pause(&state, TOOL), Some((vec![did(1)], false)), "only the owner pauses it");
        let pause = teams::Act::PauseTool { tool: TOOL.into() };
        assert!(not_theirs_to_pause(&state, &pause, &did(2)), "a member's pause would wait for good");
        assert!(!not_theirs_to_pause(&state, &pause, &did(1)));
        assert!(!not_theirs_to_pause(&state, &teams::Act::ResumeTool { tool: TOOL.into(), since: state.asks_from.clone() }, &did(2)), "only a pause is looked at");
        assert_eq!(can_pause(&state, "app:other"), None, "a tool the agreement gives nobody is nothing to pause");
        assert_eq!(can_pause(&state, &did(9)), None);
        // Only the id a page lists a tool under: not its app, not a prefix, not one part of it.
        for wider in ["app:notes", "app", "app:notes:pin:one"] {
            assert_eq!(can_pause(&state, wider), None, "{wider}");
            assert!(reads(&ask(&state, 3, wider, None, T0 + 60_000), &state, &did(1), T0 + 60_000).is_err(), "{wider}");
        }
        let now = T0 + 60_000;
        // Erin, a member, asks Sam, who may pause it.
        let asked = ask(&state, 3, TOOL, Some("it pinned the wrong note"), now);
        assert_eq!(reads(&asked, &state, &did(1), now), Ok((did(3), now)));
        // Dana may not pause it: the same ask says nothing to her Vault.
        assert!(reads(&asked, &state, &did(2), now).unwrap_err().contains("may not pause"));
        // Someone outside the team, or the person themself, asks nothing.
        assert!(reads(&ask(&state, 9, TOOL, None, now), &state, &did(1), now).unwrap_err().contains("not another person"));
        assert!(reads(&ask(&state, 1, TOOL, None, now), &state, &did(1), now).unwrap_err().contains("not another person"));
        // The words signed are the words shown: a changed why, thing or team does not hold.
        for edit in [|a: &mut PauseAsk| a.why = Some("something else".into()), |a: &mut PauseAsk| a.why = None, |a: &mut PauseAsk| a.team = "ab".repeat(32), |a: &mut PauseAsk| a.since = "cd".repeat(32)] {
            let mut changed = asked.clone();
            edit(&mut changed);
            assert!(reads(&changed, &state, &did(1), now).is_err());
        }
        // One line, and not long.
        assert!(tidy_why(Some(&"x".repeat(MAX_WHY + 1))).is_err() && tidy_why(Some("two\nlines")).is_err());
        // Nothing unseen, and nothing that changes the order the line is shown in.
        for hidden in ['\u{202E}', '\u{2066}', '\u{200B}', '\u{2028}', '\u{FEFF}'] {
            assert!(tidy_why(Some(&format!("why{hidden}not"))).is_err(), "{hidden:?}");
        }
        assert_eq!((tidy_why(Some("  ")), tidy_why(Some(" why "))), (Ok(None), Ok(Some("why".into()))));
        assert!(reads(&ask(&state, 3, TOOL, Some("two\nlines"), now), &state, &did(1), now).is_err());
        // From this week, and not from the future.
        assert!(reads(&asked, &state, &did(1), now + OPEN_MS + 1).unwrap_err().contains("this week"));
        assert!(reads(&ask(&state, 3, TOOL, None, now + AHEAD_MS + 1), &state, &did(1), now).unwrap_err().contains("this week"));

        // What a page shows: newest first, without the ones put away.
        let later = ask(&state, 2, TOOL, None, now + 5);
        let put_away = PauseAsk { dismissed: true, ..ask(&state, 3, TOOL, None, now + 9) };
        let all = vec![(asked.clone(), "h1".to_string()), (later, "h2".to_string())];
        let shown = asks_out(&all, &state, &did(1), now + 10);
        assert_eq!(shown.iter().map(|ask| (ask.by.clone(), ask.ai, ask.why.as_deref())).collect::<Vec<_>>(), vec![(did(2), false, None), (did(3), false, Some("it pinned the wrong note"))]);
        assert!(asks_out(&[(put_away, "h3".to_string())], &state, &did(1), now + 10).is_empty());
        assert!(asks_out(&all, &state, &did(2), now + 10).is_empty());

        // Once it is paused, by anyone, the ask is gone.
        let mut paused = state.clone();
        paused.paused_tools.push((TOOL.to_string(), teams::Paused { by: did(1), why: None }));
        assert!(asks_out(&all, &paused, &did(1), now + 10).is_empty());
        let mut still = asked.clone();
        still.since = paused.asks_from.clone();
        assert!(reads(&ask(&paused, 3, TOOL, None, now), &paused, &did(1), now).unwrap_err().contains("paused already"));
        // And it does not come back when the tool is resumed: the team's history has moved on since it was asked.
        let mut resumed = state.clone();
        resumed.asks_from = "ef".repeat(32);
        assert!(reads(&asked, &resumed, &did(1), now).unwrap_err().contains("changed since"));
        assert!(asks_out(&all, &resumed, &did(1), now + 10).is_empty());
        let _ = still;
        // Only a newer ask, an hour on, takes the place of the one held.
        assert!(!replaces(now, now) && !replaces(now - 1, now) && !replaces(now + AGAIN_AFTER_MS - 1, now) && replaces(now + AGAIN_AFTER_MS, now));
    }
}
