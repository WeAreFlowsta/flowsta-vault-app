//! Asking someone to pause a tool or an AI.
//!
//! A person who may not pause something asks the people who may. The ask
//! is signed by the asker and left for each of them through the mailbox,
//! like any other team mail: the server sees sealed bytes and nothing of
//! the team. A Vault keeps an ask only when it reads the team's history
//! itself and finds that the signer is a person in the team, that the
//! thing can still be paused, and that this identity may pause it. An
//! ask changes nothing in the team: only the pause it leads to does, and
//! that is checked like every pause. Once the thing is paused, by anyone,
//! the ask is no longer shown.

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

/// An ask as it is kept: what to pause, why, and the asker's signature.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct PauseAsk {
    pub team: String,
    /// A tool's id, or an AI's identity.
    pub what: String,
    #[serde(default)]
    pub why: Option<String>,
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
pub(crate) fn ask_text(team: &str, what: &str, why: Option<&str>, by: &str, at: u64) -> String {
    format!("Flowsta team: asking for a pause\nteam: {team}\npause: {what}\nwhy: {}\nby: {by}\nat: {at}", why.unwrap_or(""))
}

/// The line of why as it is kept: one line, trimmed; nothing when empty.
pub(crate) fn tidy_why(why: Option<&str>) -> Result<Option<String>, String> {
    let Some(why) = why.map(str::trim).filter(|why| !why.is_empty()) else { return Ok(None) };
    if why.chars().count() > MAX_WHY || why.chars().any(char::is_control) {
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
    // A tool the team's agreement gives to some role.
    if !state.rules.app_powers.iter().any(|(_, powers)| powers.iter().any(|power| power == what || power.starts_with(&format!("{what}:")))) {
        return None;
    }
    Some((people(state.may_pause_tool(what)), state.tool_paused(what).is_some()))
}

/// Who asks and when, when the ask holds for `me` in the team as it
/// stands at `now`: the signer is another person in the team, the
/// signature is theirs over these words, the thing is not paused, and
/// `me` may pause it.
pub(crate) fn reads(ask: &PauseAsk, state: &teams::State, me: &str, now: u64) -> Result<(String, u64), String> {
    let signature = teams::Signature::from_value(&ask.signed)?;
    let by = signature.signer.clone();
    if by == me || state.person(&by).is_none() {
        return Err("The asker is not another person in the team.".into());
    }
    if ask.why != tidy_why(ask.why.as_deref())? {
        return Err("The line of why is not one line.".into());
    }
    if now.saturating_sub(signature.at) > OPEN_MS || signature.at > now + AHEAD_MS {
        return Err("The ask is not from this week.".into());
    }
    signature.holds(&ask_text(&ask.team, &ask.what, ask.why.as_deref(), &by, signature.at), &flowsta_certificates::NoRecords)?;
    let (who, paused) = can_pause(state, &ask.what).ok_or("The team has no such tool or AI.")?;
    if paused {
        return Err("It is paused already.".into());
    }
    if !who.iter().any(|did| did == me) {
        return Err("This identity may not pause it.".into());
    }
    Ok((by, signature.at))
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
            signed: mail.get("signed")?.clone(),
            dismissed: false,
        })
    };
    let Some(ask) = read() else { return Ok(Taken::No) };
    let Some(held) = crate::team_home::held_all(state).await?.into_iter().map(|(held, _)| held).find(|held| held.team == ask.team) else { return Ok(Taken::No) };
    let Ok(pieces) = crate::team_home::read(state, &held).await else { return Ok(Taken::NotYet) };
    let Ok(record) = pieces.read(&ask.team, &flowsta_certificates::NoRecords) else { return Ok(Taken::NotYet) };
    if let Err(why) = reads(&ask, &record.state, me, crate::agreements::now_ms()) {
        log::info!("[team home] an ask to pause was not kept: {}", why);
        return Ok(Taken::No);
    }
    let all = asks_all(state).await?;
    let key = key_of(&ask);
    let again = all.iter().find(|(have, _)| key_of(have) == key);
    // The same ask delivered twice, or one already answered with Dismiss, says nothing new.
    if again.is_some_and(|(have, _)| have.signed == ask.signed) {
        return Ok(Taken::No);
    }
    if again.is_none() && all.iter().filter(|(have, _)| have.team == ask.team).count() >= MAX_HELD {
        return Ok(Taken::No);
    }
    keep(state, &ask, &all).await?;
    Ok(Taken::Asked)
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
    let signed = crate::team_home::sign_as(state, &me, &ask_text(team, what, why.as_deref(), &me, at), at)?;
    let mail = json!({ "mail": crate::delivery::MAIL_FORMAT, "kind": KIND, "team": team, "what": what, "why": why, "signed": signed.to_value() }).to_string().into_bytes();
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
            let mut record = flowsta_agreements::Signed { act, party: did(seed), signer: did(seed), at: T0 + 1000, username: None, stated_name: None, note: None, covered: false, device_key: None, certificate: None, signature: Vec::new() };
            record.signature = ed25519_dalek::SigningKey::from_bytes(&[seed; 32]).sign(record.statement(&agreement.hash).as_bytes()).to_bytes().to_vec();
            record.to_value()
        };
        let signed = vec![record(1, flowsta_agreements::Act::Made), record(1, flowsta_agreements::Act::Sign), record(2, flowsta_agreements::Act::Sign), record(3, flowsta_agreements::Act::Sign)];
        teams::found(&document, &signed, &flowsta_certificates::NoRecords).expect("the team is founded")
    }

    fn ask(state: &teams::State, by: u8, what: &str, why: Option<&str>, at: u64) -> PauseAsk {
        PauseAsk { team: state.team.clone(), what: what.into(), why: why.map(str::to_string), signed: signed(by, &ask_text(&state.team, what, why, &did(by), at), at), dismissed: false }
    }

    #[test]
    fn an_ask_to_pause_is_kept_only_from_a_person_in_the_team_for_someone_who_may_pause() {
        let state = team();
        const TOOL: &str = "app:notes:pin";
        assert_eq!(can_pause(&state, TOOL), Some((vec![did(1)], false)), "only the owner pauses it");
        assert_eq!(can_pause(&state, "app:other"), None, "a tool the agreement gives nobody is nothing to pause");
        assert_eq!(can_pause(&state, &did(9)), None);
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
        for edit in [|a: &mut PauseAsk| a.why = Some("something else".into()), |a: &mut PauseAsk| a.why = None, |a: &mut PauseAsk| a.team = "ab".repeat(32)] {
            let mut changed = asked.clone();
            edit(&mut changed);
            assert!(reads(&changed, &state, &did(1), now).is_err());
        }
        // One line, and not long.
        assert!(tidy_why(Some(&"x".repeat(MAX_WHY + 1))).is_err() && tidy_why(Some("two\nlines")).is_err());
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
        assert!(reads(&asked, &paused, &did(1), now).unwrap_err().contains("paused already"));
        assert!(asks_out(&all, &paused, &did(1), now + 10).is_empty());
    }
}
