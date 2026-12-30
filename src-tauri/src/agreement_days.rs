//! "Show on my public profile when I signed agreements" (off to begin with).
//!
//! The person's choice is kept with their private data, so every device of
//! theirs has it. Flowsta's server follows it: on, the Vault names the seals
//! of its agreements by their roots, which say nothing by themselves, and
//! the server shows a day for each one the public signing network holds.
//! What an agreement says, who else signed it and how many a seal covers is
//! never sent. Off, the server's list is removed; the seals stay on the
//! public record, where they were before.
//!
//! Nothing is asked of the server by someone who never touched the switch.

use crate::agreements;
use crate::commands::AppState;
use crate::seals::{SealedThing, SEAL_TYPE};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

const CHOICE_TYPE: &str = "agreement-days";
const CHOICE_ID: &str = "agreement-days";
/// The server takes this many roots in one call.
const A_CALL: usize = 20;
/// A seal the network does not show yet, or a server that was not reached.
const TRY_AGAIN_MS: u64 = 10 * 60 * 1000;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
struct Choice {
    on: bool,
    at: u64,
    /// The server has been told. Until then any device of this identity
    /// tells it; after that a device never turns it back, because another
    /// one may have changed it since.
    told: bool,
}

/// What Settings shows.
#[derive(Serialize, Debug, PartialEq)]
pub struct DaysShown {
    pub on: bool,
    /// The server has not been reached with the change yet.
    pub waiting: bool,
}

impl From<Option<Choice>> for DaysShown {
    fn from(choice: Option<Choice>) -> Self {
        DaysShown { on: choice.is_some_and(|c| c.on), waiting: choice.is_some_and(|c| !c.told) }
    }
}

/// What the server is known to show, for one identity, and when to ask again.
#[derive(Default)]
struct Session {
    of: String,
    known: Option<BTreeSet<String>>,
    not_before: u64,
}

static SESSION: Mutex<Session> = Mutex::new(Session { of: String::new(), known: None, not_before: 0 });

/// The roots of this identity's seals that cover an agreement. A seal of
/// something else (a team's time, what an app asked for) is not a day the
/// person signed an agreement.
fn agreement_roots(things: &[SealedThing]) -> BTreeSet<String> {
    things.iter().filter(|thing| thing.kind == "agreement").map(|thing| thing.root.clone()).collect()
}

/// The next roots to name: those the server does not show, a few at a time.
fn next(mine: &BTreeSet<String>, known: &BTreeSet<String>) -> Vec<String> {
    mine.difference(known).take(A_CALL).cloned().collect()
}

async fn choice(state: &Arc<AppState>) -> Result<Option<Choice>, String> {
    Ok(crate::seals::records::<Choice>(state, CHOICE_TYPE).await?.into_iter().map(|(c, _)| c).max_by_key(|c| c.at))
}

async fn keep(state: &Arc<AppState>, choice: &Choice) -> Result<(), String> {
    crate::seals::store(state, CHOICE_TYPE, CHOICE_ID.to_string(), choice).await
}

async fn call(state: &Arc<AppState>, api_url: &str, method: reqwest::Method, body: Option<Value>) -> Result<Value, String> {
    let token = crate::commands::account_grant_token(api_url, state).await?;
    // The server reads the public network for each root it is given.
    let seconds = if method == reqwest::Method::POST { 45 } else { 15 };
    let mut request = reqwest::Client::new()
        .request(method, format!("{}/auth/agreement-days", api_url.trim_end_matches('/')))
        .bearer_auth(&token)
        .timeout(std::time::Duration::from_secs(seconds));
    if let Some(body) = body {
        request = request.json(&body);
    }
    let answer = request.send().await.map_err(|e| format!("not reached: {}", e.without_url()))?;
    if !answer.status().is_success() {
        return Err(format!("answered {}", answer.status().as_u16()));
    }
    answer.json().await.map_err(|_| "an answer that does not read".to_string())
}

fn roots_in(answer: &Value, field: &str) -> BTreeSet<String> {
    answer[field].as_array().into_iter().flatten().filter_map(|root| root.as_str().map(str::to_string)).collect()
}

/// Tells the server the choice, and remembers that it knows.
async fn tell(state: &Arc<AppState>, api_url: &str, chosen: Choice) -> Result<Choice, String> {
    call(state, api_url, reqwest::Method::PUT, Some(json!({ "on": chosen.on }))).await?;
    let told = Choice { told: true, ..chosen };
    // Changed again while the server was asked: that change is told next.
    if choice(state).await?.is_some_and(|c| c.at > chosen.at) {
        return Ok(chosen);
    }
    keep(state, &told).await?;
    Ok(told)
}

async fn follow(state: &Arc<AppState>, api_url: &str, me: &str) -> Result<(), String> {
    let Some(mut chosen) = choice(state).await? else { return Ok(()) };
    if !chosen.told {
        chosen = tell(state, api_url, chosen).await?;
    }
    if !chosen.on || !chosen.told {
        SESSION.lock().unwrap().known = None;
        return Ok(());
    }
    let things: Vec<SealedThing> = crate::seals::records::<SealedThing>(state, SEAL_TYPE).await?.into_iter().map(|(thing, _)| thing).collect();
    let mine = agreement_roots(&things);
    let known = SESSION.lock().unwrap().known.clone();
    let mut known = match known {
        Some(known) => known,
        None if mine.is_empty() => return Ok(()),
        None => {
            let answer = call(state, api_url, reqwest::Method::GET, None).await?;
            if answer["on"] != true {
                return Err("switched off from another device, which this one has not heard of yet".into());
            }
            roots_in(&answer, "roots")
        }
    };
    loop {
        let asked = next(&mine, &known);
        if asked.is_empty() {
            break;
        }
        let answer = call(state, api_url, reqwest::Method::POST, Some(json!({ "roots": asked }))).await?;
        if answer["on"] != true {
            return Err("switched off from another device, which this one has not heard of yet".into());
        }
        let missing = roots_in(&answer, "missing");
        known.extend(asked.into_iter().filter(|root| !missing.contains(root)));
        if !missing.is_empty() {
            remember(me, known);
            return Err(format!("{} of its seals cannot be read on the public network yet", missing.len()));
        }
    }
    remember(me, known);
    Ok(())
}

fn remember(me: &str, known: BTreeSet<String>) {
    let mut session = SESSION.lock().unwrap();
    if session.of == me {
        session.known = Some(known);
    }
}

/// One round now, with what kept it waiting: what the tests' route asks.
#[cfg(debug_assertions)]
pub(crate) async fn follow_now(state: &Arc<AppState>, api_url: &str) -> Result<(), String> {
    let me = agreements::me(state).ok_or("locked")?;
    {
        let mut session = SESSION.lock().unwrap();
        if session.of != me {
            *session = Session { of: me.clone(), ..Session::default() };
        }
    }
    follow(state, api_url, &me).await
}

/// With the minute's round: the server follows the choice and the seals.
pub(crate) async fn round(state: &Arc<AppState>, api_url: &str) {
    let Some(me) = agreements::me(state) else { return };
    {
        let mut session = SESSION.lock().unwrap();
        if session.of != me {
            *session = Session { of: me.clone(), ..Session::default() };
        }
        if agreements::now_ms() < session.not_before {
            return;
        }
    }
    if let Err(why) = follow(state, api_url, &me).await {
        SESSION.lock().unwrap().not_before = agreements::now_ms() + TRY_AGAIN_MS;
        log::info!("[agreement days] the public profile does not follow yet: {}", why.chars().take(140).collect::<String>());
    }
}

#[tauri::command]
pub async fn agreement_days(state: tauri::State<'_, Arc<AppState>>) -> Result<DaysShown, String> {
    Ok(choice(state.inner()).await?.into())
}

#[tauri::command]
pub async fn set_agreement_days(api_url: String, on: bool, state: tauri::State<'_, Arc<AppState>>) -> Result<DaysShown, String> {
    set_agreement_days_inner(state.inner(), &api_url, on).await
}

pub(crate) async fn set_agreement_days_inner(state: &Arc<AppState>, api_url: &str, on: bool) -> Result<DaysShown, String> {
    let chosen = Choice { on, at: agreements::now_ms(), told: false };
    keep(state, &chosen).await.map_err(|_| "That could not be saved just now. Try again in a minute.".to_string())?;
    {
        // What was known of the server's list is not so any more.
        let mut session = SESSION.lock().unwrap();
        session.known = None;
        session.not_before = 0;
    }
    state.activity.record(
        if on { "agreement_days_on" } else { "agreement_days_off" },
        if on { "Your public profile shows when you signed agreements" } else { "Your public profile no longer shows when you signed agreements" },
        None, None, None,
    );
    // The seals themselves follow with the next round.
    match tell(state, api_url, chosen).await {
        Ok(told) => Ok(Some(told).into()),
        Err(why) => {
            log::info!("[agreement days] the server was not told yet: {}", why.chars().take(140).collect::<String>());
            Ok(Some(chosen).into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thing(kind: &str, root: &str) -> SealedThing {
        SealedThing { sealed: format!("{kind}{root}"), kind: kind.into(), about: "a".into(), root: root.into(), sealed_at: 1, proof: Value::Null, record: String::new() }
    }

    #[test]
    fn only_a_seal_that_covers_an_agreement_is_a_day_shown() {
        let roots = agreement_roots(&[thing("agreement", "r1"), thing("team-time", "r2"), thing("app", "r1"), thing("agreement", "r1"), thing("promise", "r3")]);
        assert_eq!(roots.into_iter().collect::<Vec<_>>(), ["r1"]);
    }

    #[test]
    fn what_the_server_shows_already_is_not_named_again_and_a_call_is_bounded() {
        let mine: BTreeSet<String> = (0..50).map(|i| format!("{i:02}")).collect();
        let known: BTreeSet<String> = (0..10).map(|i| format!("{i:02}")).collect();
        let asked = next(&mine, &known);
        assert_eq!((asked.len(), asked[0].as_str()), (A_CALL, "10"));
        assert!(next(&mine, &mine).is_empty());
    }

    #[test]
    fn the_switch_is_off_until_chosen_and_says_when_the_server_does_not_know() {
        assert_eq!(DaysShown::from(None), DaysShown { on: false, waiting: false });
        assert_eq!(DaysShown::from(Some(Choice { on: true, at: 1, told: true })), DaysShown { on: true, waiting: false });
        assert_eq!(DaysShown::from(Some(Choice { on: false, at: 2, told: false })), DaysShown { on: false, waiting: true });
    }
}
