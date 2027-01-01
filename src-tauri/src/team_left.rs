//! What the Vault itself lets go of once a departure is due.
//!
//! [`crate::team_past`] decides when. This does it, for the Vault's own
//! part: an app does its part when it asks (`team_apps`). In this order, so
//! that it can't undo itself and no other device of the person is left
//! with nothing to read:
//!
//! 1. The team's signed history up to the departure, the mark of which
//!    homes were let go, and the end of their keys are one write, in the
//!    record of the team this person's devices share ([`Left`]). The
//!    history stays: it is what the person agreed to and how it ended.
//! 2. This device writes down that it did, and does it again should
//!    another device that had not heard yet write the keys back.
//! 3. Its conductor stops the homes. It removes none: what is in them is
//!    sealed with keys this Vault uses no more.
//! 4. The saves that name the team go from this device, its own and the
//!    copies it keeps of other devices'. Looked for more than once: one
//!    can arrive later. Where the person keeps a copy of what they added,
//!    an app's saves stay until that app handed the copy over.
//!
//! The mark alone removes nothing anywhere: each of the person's devices
//! reads the history in it for itself, waits for itself and asks for
//! itself. And it can't say that the keys are gone. An earlier version of
//! the record had them, and whoever started the team can make the first
//! ones again. It stops using them.

use crate::commands::AppState;
use crate::team_home::{Held, History, Invite, Pieces};
use crate::team_past::How;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The largest history written into the record, as it is written: one
/// record holds about four million bytes.
const LARGEST: usize = 3_500_000;
/// A team that ended keeps its homes running this long after, unread:
/// someone whose Vault was closed all that time learns of the end there.
const ENDED_RUNS_MS: u64 = 90 * 24 * 60 * 60 * 1000;
/// How often the saves are looked through again.
const LOOK_AGAIN: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// A team this person's devices let go of, in the record they share of it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
pub(crate) struct Left {
    /// The change the person went with.
    pub change: String,
    /// The homes let go of, by their cause. None of them is taken in again:
    /// whoever is let in again is in a newer one.
    pub homes: Vec<String>,
    /// The same, as the apps they are on a conductor.
    #[serde(default)]
    pub apps: Vec<String>,
    /// The number of the last one.
    pub generation: u32,
    pub at: u64,
    /// The signed history up to the departure: JSON, packed, in base64.
    history: String,
}

// Never printed whole: the history is long, and the team's.
impl std::fmt::Debug for Left {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Left {{ change: {}, homes: {}, at: {} }}", self.change, self.homes.len(), self.at)
    }
}

fn packed(history: &History) -> Result<String, String> {
    use std::io::Write;
    let mut to = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    to.write_all(&serde_json::to_vec(history).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let text = crate::key_derivation::base64_standard_encode(&to.finish().map_err(|e| e.to_string())?);
    if text.len() > LARGEST {
        return Err("its history is too large to keep in one record".into());
    }
    Ok(text)
}

impl Left {
    pub(crate) fn of(history: &History, change: &str, homes: &[String], held: &Held, now: u64) -> Result<Left, String> {
        let going: Vec<_> = held.generations.iter().filter(|home| homes.contains(&home.cause)).collect();
        Ok(Left {
            change: change.to_string(),
            homes: homes.to_vec(),
            apps: going.iter().map(|home| home.app_id()).collect(),
            generation: going.iter().map(|home| home.generation).max().unwrap_or_default(),
            at: now,
            history: packed(history)?,
        })
    }

    pub(crate) fn history(&self) -> Option<History> {
        let bytes = crate::commands::base64_standard_decode(&self.history).ok()?;
        serde_json::from_slice(&crate::backup::gunzip_backup(&bytes).ok()?).ok()
    }

    /// Of two: the one of the later departure, which covers more homes,
    /// with everything either of them let go of.
    pub(crate) fn with(self, other: Left) -> Left {
        let (mut stands, less) = if (self.homes.len(), self.at) >= (other.homes.len(), other.at) { (self, other) } else { (other, self) };
        let more = |to: &mut Vec<String>, from: Vec<String>| {
            for one in from {
                if !to.contains(&one) {
                    to.push(one);
                }
            }
        };
        more(&mut stands.homes, less.homes);
        more(&mut stands.apps, less.apps);
        stands
    }
}

/// A team nothing but its history is held of: that is read where a home
/// would be, so that this device goes on waiting, asking and doing its part.
pub(crate) async fn round(state: &Arc<AppState>, me: &str, held: &mut Held, accepted: &[Invite]) -> Result<bool, String> {
    let pieces = crate::team_home::read(state, held).await?;
    let (record, known) = pieces.read_timed(&held.team, &flowsta_certificates::NoRecords)?;
    Box::pin(crate::team_past::follow(state, me, held, &pieces, &record, &known, accepted)).await;
    let_go(state, me, held, &pieces).await
}

/// What is written down of a departure, made from what was read here and
/// what this device was told, and read back: another device reads the same
/// departure from it, or nothing is let go.
fn left_of(pieces: &Pieces, told: &[History], held: &Held, change: &str, homes: &[String], me: &str, now: u64, records: &impl flowsta_certificates::Records) -> Result<Left, String> {
    let all = told.iter().fold(pieces.clone(), |all, history| all.with(history));
    let (record, _) = all.read_timed(&held.team, records)?;
    let history = History::of(&all, &record).ok_or("its founding agreement is not here")?;
    let left = Left::of(&history, change, homes, held, now)?;
    let same = || {
        let back = left.history()?.pieces();
        let (record, known) = back.read_timed(&held.team, records).ok()?;
        crate::team_past::past_of(&back, &record, &known, me, records).filter(|past| past.change == change)
    };
    same().ok_or("its history does not read back the same")?;
    Ok(left)
}

/// Does this device's part for a departure that is due, or that it let go
/// of before. True when anything changed.
pub(crate) async fn let_go(state: &Arc<AppState>, me: &str, held: &mut Held, pieces: &Pieces) -> Result<bool, String> {
    let now = crate::agreements::now_ms();
    let Some(going) = crate::team_past::to_let_go(state, me, &held.team, now) else { return Ok(false) };
    let change = &going.past.change;
    let left = match (going.gone.clone(), held.left.clone()) {
        // Another device wrote it first, or this one did.
        (_, Some(left)) if left.change == *change => left,
        (Some(left), _) => left,
        (None, _) => left_of(pieces, &going.told, held, change, &going.homes, me, now, &flowsta_certificates::NoRecords).map_err(|why| format!("not let go of: {why}"))?,
    };
    let before = held.clone();
    held.let_go(left.clone());
    let wrote = *held != before;
    if wrote {
        crate::team_home::keep_held(state, held).await?;
        log::info!("[team left] the keys of a team this person is no longer in are used no more");
    }
    if going.gone.is_none() && !crate::team_past::has_let_go(state, &held.team, &left) {
        return Err("that it was let go of could not be written down".into());
    }
    if let Err(why) = stop_homes(state, &left, held, going.past.how, now).await {
        log::info!("[team left] its homes run on this round: {}", why);
    }
    if going.saves {
        remove_saves(state, me, &held.team, going.past.copy.then_some(change.as_str()))?;
    }
    Ok(wrote)
}

/// The homes stopped since this Vault started.
static STOPPED: std::sync::Mutex<BTreeSet<String>> = std::sync::Mutex::new(BTreeSet::new());

/// Which of them are stopped now. Never one whose key is held.
fn to_stop(left: &Left, held: &Held, how: How, now: u64) -> Vec<String> {
    if how == How::Ended && now < left.at.saturating_add(ENDED_RUNS_MS) {
        return Vec::new();
    }
    let used: Vec<String> = held.generations.iter().map(|home| home.app_id()).collect();
    left.apps.iter().filter(|app| !used.contains(app)).cloned().collect()
}

async fn stop_homes(state: &Arc<AppState>, left: &Left, held: &Held, how: How, now: u64) -> Result<(), String> {
    let of_this = |app: &str| format!("{}\0{app}", state.identity_root().display());
    let mut apps = to_stop(left, held, how, now);
    apps.retain(|app| !STOPPED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).contains(&of_this(app)));
    if apps.is_empty() {
        return Ok(());
    }
    let (port, _) = crate::hc::line_ports(state, crate::hc::Line::V07)?;
    let admin = flowsta_hc_lines::AdminClient::connect(crate::hc::Line::V07, port, &crate::conductor::node_origin()).await.map_err(|e| format!("The network process did not answer: {e}"))?;
    let here = admin.list_apps().await.map_err(|e| format!("The network process did not list its apps: {e}"))?;
    for app in apps {
        if here.iter().any(|one| one.app_id == app && one.enabled) {
            admin.disable(&app).await.map_err(|e| format!("A home was not stopped: {e}"))?;
            log::info!("[team left] {} stopped, and kept", app);
        }
        crate::team_home::runs_no_more(&app);
        STOPPED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(of_this(&app));
    }
    Ok(())
}

/// When each team's saves were looked through last, and for how many apps.
static LOOKED: std::sync::Mutex<BTreeMap<String, (std::time::Instant, usize)>> = std::sync::Mutex::new(BTreeMap::new());

/// Removes the saves of this team from this device. `copies_for`: the
/// change, where the person keeps a copy of what they added.
fn remove_saves(state: &AppState, me: &str, team: &str, copies_for: Option<&str>) -> Result<(), String> {
    let copied = copies_for.map(|change| crate::team_apps::copied(state, me, team, change)).transpose()?;
    let apps = copied.as_ref().map_or(0, BTreeSet::len);
    let root = state.identity_root();
    let key = format!("{}\0{team}", root.display());
    if LOOKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(&key).is_some_and(|(at, had)| at.elapsed() < LOOK_AGAIN && *had == apps) {
        return Ok(());
    }
    // Another identity was opened meanwhile: its saves are not looked at.
    if crate::agreements::me(state).as_deref() != Some(me) {
        return Ok(());
    }
    let removed = crate::backup::delete_a_teams(&root, team, &|client_id| copied.as_ref().is_none_or(|copied| copied.contains(client_id)))?;
    if removed > 0 {
        crate::team_past::saves_removed(state, team, removed);
    }
    LOOKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(key, (std::time::Instant::now(), apps));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::team_home::Secrets;
    use crate::team_home::tests::{change, did, group};
    use crate::team_past::past_of;
    use flowsta_certificates::NoRecords;
    use flowsta_teams as teams;

    const NOW: u64 = 1_800_000_000_000;

    fn home(team: &str, generation: u32, cause: &str) -> Secrets {
        Secrets { cause: cause.into(), ..Secrets::new(team, generation) }
    }

    #[test]
    fn what_is_left_of_a_team_is_its_history_and_every_device_reads_the_same_departure_from_it() {
        let mut pieces = group(&[1, 2, 3]);
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        change(&mut pieces, teams::Act::Leave, 3, &[3], 3);
        let cause = pieces.entries[0].hash();
        let mut held = Held { team: team.clone(), generations: vec![home(&team, 1, &team)], made: vec![team.clone()], now: Some(team.clone()), looked_at: Some(7), ..Default::default() };
        let app = held.generations[0].app_id();
        let left = left_of(&pieces, &[], &held, &cause, &[team.clone()], &did(3), NOW, &NoRecords).unwrap();
        assert_eq!((left.generation, left.apps.clone(), left.homes.clone(), left.at), (1, vec![app.clone()], vec![team.clone()], NOW));
        // Not where it would say another departure, or none.
        assert!(left_of(&pieces, &[], &held, "another", &[team.clone()], &did(3), NOW, &NoRecords).is_err());
        assert!(left_of(&pieces, &[], &held, &cause, &[team.clone()], &did(1), NOW, &NoRecords).is_err());
        assert!(!format!("{left:?}").contains("founding"));

        held.let_go(left.clone());
        assert!(held.generations.is_empty() && held.made.is_empty() && held.now.is_none() && held.looked_at.is_none());
        assert!(held.current().is_none());
        // The same through the record the devices share.
        let there: Held = serde_json::from_value(serde_json::to_value(&held).unwrap()).unwrap();
        assert_eq!(there, held);
        let back = there.left.as_ref().unwrap().history().unwrap().pieces();
        let (record, known) = back.read_timed(&team, &NoRecords).unwrap();
        let past = past_of(&back, &record, &known, &did(3), &NoRecords).unwrap();
        assert_eq!((past.change, past.homes, past.ask.len()), (cause.clone(), vec![team.clone()], 2));

        // No home that was let go of is taken in again, and a newer one is.
        assert!(!held.take(home(&team, 1, &team)) && held.has_let_go(&team) && !held.has_let_go(&cause));
        assert!(held.take(home(&team, 2, &cause)));
        assert_eq!(held.current().map(|home| home.generation), Some(2));
        // Letting go again says nothing new and takes nothing of the newer one.
        let same = held.clone();
        held.let_go(left);
        assert_eq!(held, same);
    }

    #[test]
    fn a_device_that_had_not_heard_writes_no_key_back() {
        let team = "team".to_string();
        let old = Held { team: team.clone(), generations: vec![home(&team, 1, &team), home(&team, 2, "two")], made: vec!["two".into()], ..Default::default() };
        let left = Left { change: "three".into(), homes: vec![team.clone(), "two".into()], apps: old.generations.iter().map(Secrets::app_id).collect(), generation: 2, at: NOW, history: String::new() };
        let gone = Held { team: team.clone(), left: Some(left.clone()), ..Default::default() };
        for all in [old.beside(&gone), gone.beside(&old)] {
            assert!(all.generations.is_empty() && all.made.is_empty());
            assert_eq!(all.left, Some(left.clone()));
        }
        // In the team again, by a newer home: that one stays, beside what was let go.
        let back = Held { generations: vec![home(&team, 3, "four")], ..gone.clone() };
        assert_eq!(old.beside(&back).generations, back.generations);
        // Gone a second time: the later departure stands, and covers both.
        let again = Left { change: "five".into(), homes: vec![team.clone(), "two".into(), "four".into()], apps: vec!["last".into()], generation: 3, at: NOW - 5, history: String::new() };
        let both = left.clone().with(again.clone());
        assert_eq!((both.change.as_str(), both.homes.len(), both.apps.len()), ("five", 3, 3));
        assert_eq!(again.with(left).change, "five");
    }

    #[test]
    fn homes_stop_but_not_one_that_is_used_and_those_of_an_ended_team_later() {
        let team = "team".to_string();
        let (one, two) = (home(&team, 1, &team), home(&team, 2, "two"));
        let left = Left { change: "x".into(), homes: vec![team.clone()], apps: vec![one.app_id(), two.app_id()], generation: 1, at: NOW, history: String::new() };
        let held = Held { team, generations: vec![two.clone()], left: Some(left.clone()), ..Default::default() };
        assert_eq!(to_stop(&left, &held, How::Left, NOW), [one.app_id()]);
        assert!(to_stop(&left, &held, How::Ended, NOW + ENDED_RUNS_MS - 1).is_empty());
        assert_eq!(to_stop(&left, &held, How::Ended, NOW + ENDED_RUNS_MS), [one.app_id()]);
    }
}
