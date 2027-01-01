//! What the Vault itself lets go of once a departure is due.
//!
//! [`crate::team_past`] decides when. This does it, for the Vault's own
//! part: an app does its part when it asks (`team_apps`). In this order, so
//! that it can't undo itself and no other device of the person is left
//! with nothing to read:
//!
//! 1. This device writes down for itself what it is about to do.
//! 2. The team's signed history up to the departure, the mark of which
//!    homes were let go, and the end of their keys are one write, in the
//!    record of the team this person's devices share ([`Left`]). The
//!    history stays: it is what the person agreed to and how it ended.
//!    Should another device that had not heard yet write the keys back, it
//!    is done again from what was written down here.
//! 3. Its conductor stops the homes. It removes none: what is in them is
//!    sealed with keys this Vault uses no more. Where someone in the team
//!    may still have to learn something there, they run on for a while.
//! 4. The saves that name the team go from this device, its own and the
//!    copies it keeps of other devices'. Looked for more than once: one
//!    can arrive later. Where the person keeps a copy of what they added,
//!    an app's saves stay until that app handed the copy over.
//!
//! The mark is believed as far as its own history proves it: each device
//! reads that for itself, and by one that does not say that this person
//! went, no home is let go of, refused or stopped ([`Left::covers`]). Nor
//! does it remove a save or stop a home anywhere by itself: each of the
//! person's devices waits for itself and asks for itself. And it can't say
//! that the keys are gone. An earlier version of the record had them, and
//! whoever started the team can make the first ones again. It stops using
//! them.

use crate::commands::AppState;
use crate::team_home::{Held, History, Invite, Pieces};
use crate::team_past::{How, Past, Shown, ToLetGo, Wait};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The largest history written into the record, as it is written: one
/// record holds about four million bytes.
const LARGEST: usize = 3_500_000;
/// How often the saves are looked through again, and how soon where one
/// could not be removed.
const LOOK_AGAIN: Duration = Duration::from_secs(24 * 60 * 60);
const TRY_AGAIN: Duration = Duration::from_secs(60 * 60);
/// A history that did not read is read again after this long.
const READ_AGAIN: Duration = Duration::from_secs(10 * 60);

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A home that was let go of.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(crate) struct Home {
    pub cause: String,
    pub generation: u32,
    /// As in `team_home::Secrets`.
    #[serde(default)]
    pub unnamed: bool,
}

/// A team this person's devices let go of, in the record they share of it.
#[derive(Serialize, Deserialize, Clone, Default)]
pub(crate) struct Left {
    /// The change the person went with.
    pub change: String,
    /// The homes let go of. None of them is taken in again: whoever is let
    /// in again is in a newer one.
    pub homes: Vec<Home>,
    /// The number of the last one the team was in.
    pub generation: u32,
    pub at: u64,
    /// The signed history up to the departure: JSON, packed, in base64.
    history: String,
    /// The homes up to the departure as the history itself has them, once
    /// this device read it. None: it proves nothing, and has no effect.
    #[serde(skip)]
    read: Option<Vec<String>>,
}

impl PartialEq for Left {
    /// The same as it is written.
    fn eq(&self, other: &Left) -> bool {
        (&self.change, &self.homes, self.generation, self.at, &self.history) == (&other.change, &other.homes, other.generation, other.at, &other.history)
    }
}

// Never printed whole: the history is long, and the team's.
impl std::fmt::Debug for Left {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Left {{ change: {}, homes: {}, at: {}, reads: {} }}", self.change, self.homes.len(), self.at, self.reads())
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

/// What a kept history was found to say: the homes, or nothing, and when.
type Found = (Instant, Option<Vec<String>>);
static READ: Mutex<BTreeMap<[u8; 32], Found>> = Mutex::new(BTreeMap::new());
/// More teams than anyone left: then it is begun anew.
const READ_KEPT: usize = 200;

impl Left {
    /// Made from what reads as this departure, and read back: another
    /// device reads the same one from it, or there is none.
    fn of(history: &History, change: &str, team: &str, me: &str, now: u64, records: &impl flowsta_certificates::Records) -> Result<Left, String> {
        let mut left = Left { change: change.to_string(), at: now, history: packed(history)?, ..Default::default() };
        let past = left.past(team, me, records).ok_or("its history does not read back the same")?;
        left.generation = past.homes.len() as u32;
        left.homes = past.homes.iter().zip(1..).map(|(cause, generation)| Home { cause: cause.clone(), generation, unnamed: false }).collect();
        left.read = Some(past.homes);
        Ok(left)
    }

    /// With those of the homes held that it covers: as they are named on a
    /// conductor, and those that lost their place, which no history names.
    fn naming(mut self, homes: &[String], held: &Held) -> Left {
        for home in held.generations.iter().filter(|home| homes.contains(&home.cause)) {
            match self.homes.iter_mut().find(|one| one.cause == home.cause && one.generation == home.generation) {
                Some(one) => one.unnamed = home.unnamed,
                None => self.homes.push(Home { cause: home.cause.clone(), generation: home.generation, unnamed: home.unnamed }),
            }
        }
        self
    }

    pub(crate) fn history(&self) -> Option<History> {
        let bytes = crate::commands::base64_standard_decode(&self.history).ok()?;
        serde_json::from_slice(&crate::backup::gunzip_backup(&bytes).ok()?).ok()
    }

    /// The departure its own history shows, if it is the one it names.
    fn past(&self, team: &str, me: &str, records: &impl flowsta_certificates::Records) -> Option<Past> {
        let pieces = self.history()?.pieces();
        let (record, known) = pieces.read_timed(team, records).ok()?;
        crate::team_past::past_of(&pieces, &record, &known, me, records).filter(|past| past.change == self.change)
    }

    /// Reads its history, once for each time it is written. A mark alone,
    /// or one beside another history, has no effect. A device of this
    /// person's that was stolen can still sign a leaving as them: what is
    /// read then is a leaving like any other, and the page lets the person
    /// say that it was not theirs.
    pub(crate) fn check(&mut self, team: &str, me: &str) {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        // A history can rest on the nodes' times: one read before they were known is read again.
        let nodes = if crate::node_time::in_use().is_some() { "nodes" } else { "" };
        for part in [me, team, &self.change, nodes, &self.history] {
            hash.update((part.len() as u64).to_le_bytes());
            hash.update(part.as_bytes());
        }
        let key: [u8; 32] = hash.finalize().into();
        let found = lock(&READ).get(&key).filter(|(at, read)| read.is_some() || at.elapsed() < READ_AGAIN).map(|(_, read)| read.clone());
        self.read = found.unwrap_or_else(|| {
            let read = self.past(team, me, &flowsta_certificates::NoRecords).map(|past| past.homes);
            if read.is_none() {
                log::info!("[team left] what is kept of a team this person left does not show that they did, and has no effect");
            }
            let mut all = lock(&READ);
            if all.len() >= READ_KEPT {
                all.clear();
            }
            all.insert(key, (Instant::now(), read.clone()));
            read
        });
    }

    /// True where its history shows the departure.
    pub(crate) fn reads(&self) -> bool {
        self.read.is_some()
    }

    /// Whether this home was let go of: one the history has up to the
    /// departure, or one named here that lost its place to one of those, or
    /// to the one the departure itself made. Never a newer one, whoever
    /// names it: in that the person is in the team again.
    pub(crate) fn covers(&self, cause: &str, generation: u32) -> bool {
        let Some(read) = &self.read else { return false };
        let last = read.len() as u32;
        read.iter().any(|home| home == cause) || (self.homes.iter().any(|home| home.cause == cause && home.generation == generation) && (generation <= last || (generation == last + 1 && cause != self.change)))
    }

    /// The homes it covers, by their cause.
    pub(crate) fn causes(&self) -> Vec<String> {
        let named = self.homes.iter().filter(|home| self.covers(&home.cause, home.generation)).map(|home| home.cause.clone());
        self.read.iter().flatten().cloned().chain(named).collect::<BTreeSet<_>>().into_iter().collect()
    }

    /// Of two: the one that shows its departure. Where both do, the one of
    /// the later departure, which covers more homes, with those the other names.
    pub(crate) fn with(self, other: Left) -> Left {
        let rank = |left: &Left| (left.read.as_ref().map(Vec::len), left.at);
        let (mut stands, less) = if rank(&self) >= rank(&other) { (self, other) } else { (other, self) };
        if less.reads() {
            for home in less.homes {
                if !stands.homes.iter().any(|one| one.cause == home.cause && one.generation == home.generation) {
                    stands.homes.push(home);
                }
            }
        }
        stands
    }
}

// ── What this device wrote down ──────────────────────────────────────────

/// One change to the file at a time.
static NOTES: Mutex<()> = Mutex::new(());

fn notes_file(at: &crate::news::Place) -> std::path::PathBuf {
    at.root.join("teams_left.bin")
}

fn notes_in(at: &crate::news::Place) -> Result<BTreeMap<String, Left>, String> {
    let file = notes_file(at);
    let bytes = match std::fs::read(&file) {
        Ok(bytes) => bytes,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(why) => return Err(format!("what was written down could not be read: {why}")),
    };
    if let Some(notes) = crate::news::opened(&bytes, at.key()).and_then(|plain| serde_json::from_slice(&plain).ok()) {
        return Ok(notes);
    }
    // Put aside and begun anew: the record the devices share has it too.
    std::fs::rename(&file, at.root.join(format!("teams_left.unread-{}", crate::agreements::now_ms()))).map_err(|why| format!("what was written down does not read, and could not be put aside: {why}"))?;
    log::warn!("[team left] what was written down did not read, and was put aside");
    Ok(BTreeMap::new())
}

/// What this device let go of in this team, as its own history proves it.
fn noted(state: &AppState, me: &str, team: &str) -> Option<Left> {
    let at = crate::news::place(state)?;
    let mut left = {
        let _one = lock(&NOTES);
        notes_in(&at).ok()?.remove(team)?
    };
    left.check(team, me);
    left.reads().then_some(left)
}

fn note(state: &AppState, team: &str, left: &Left) -> Result<(), String> {
    let at = crate::news::place(state).ok_or("the Vault is locked")?;
    let _one = lock(&NOTES);
    let mut notes = notes_in(&at)?;
    if notes.get(team) == Some(left) {
        return Ok(());
    }
    notes.insert(team.to_string(), left.clone());
    let bytes = serde_json::to_vec(&notes).ok().and_then(|plain| crate::news::sealed(&plain, at.key())).ok_or("it could not be sealed")?;
    crate::news::put_whole(&notes_file(&at), &bytes).map_err(|why| format!("it could not be written down: {why}"))
}

// ── Its part ─────────────────────────────────────────────────────────────

/// The identity the round is for is still the open one.
fn still(state: &AppState, me: &str) -> bool {
    crate::agreements::me(state).as_deref() == Some(me)
}

/// A team nothing but its history is held of: that is read where a home
/// would be, so that this device goes on waiting, asking and doing its part.
pub(crate) async fn round(state: &Arc<AppState>, me: &str, held: &mut Held, accepted: &[Invite]) -> Result<bool, String> {
    let mut mended = false;
    if !held.left.as_ref().is_some_and(Left::reads) {
        // What the record says proves nothing. What this device wrote down may.
        let left = noted(state, me, &held.team).ok_or("what is kept of it does not read")?;
        held.let_go(left);
        if !still(state, me) {
            return Ok(false);
        }
        crate::team_home::keep_held(state, me, held).await?;
        mended = true;
    }
    let pieces = crate::team_home::read(state, held).await?;
    let (record, known) = pieces.read_timed(&held.team, &flowsta_certificates::NoRecords)?;
    Box::pin(crate::team_past::follow(state, me, held, &pieces, &record, &known, accepted)).await;
    Ok(let_go(state, me, held, &pieces).await? || mended)
}

/// What is written down of a departure, made from what was read here and
/// what this device was told. Where the two together read as another
/// departure, or as none, and the person said to remove it all the same:
/// from what was read here alone.
fn left_of(pieces: &Pieces, told: &[History], team: &str, change: &str, me: &str, now: u64, records: &impl flowsta_certificates::Records) -> Result<Left, String> {
    let from = |all: &Pieces| -> Result<Left, String> {
        let (record, _) = all.read_timed(team, records)?;
        let history = History::of(all, &record).ok_or("its founding agreement is not here")?;
        Left::of(&history, change, team, me, now, records)
    };
    if !told.is_empty() {
        if let Ok(left) = from(&told.iter().fold(pieces.clone(), |all, history| all.with(history))) {
            return Ok(left);
        }
    }
    from(pieces)
}

/// Does this device's part for a departure that is due, or that it let go
/// of before. True when anything changed in the record.
pub(crate) async fn let_go(state: &Arc<AppState>, me: &str, held: &mut Held, pieces: &Pieces) -> Result<bool, String> {
    if !still(state, me) {
        return Ok(false);
    }
    let now = crate::agreements::now_ms();
    let Some(going) = crate::team_past::to_let_go(state, me, held, now) else { return Ok(false) };
    // Theirs, and due: what they said to keep of an earlier one is over.
    if held.keeps_all() && !crate::team_past::keep_over(state, held) {
        return Ok(false);
    }
    let wrote = keys_go(state, me, held, pieces, &going, now).await;
    // The saves do not wait for the keys: a history can be too large to keep.
    // And by what is so now: the person may have said meanwhile to keep everything.
    let now = crate::agreements::now_ms();
    if still(state, me) && crate::team_past::to_let_go(state, me, held, now).is_some_and(|going| going.saves) {
        if let Err(why) = remove_saves(state, me, &held.team, going.past.copy.then_some(going.past.change.as_str())).await {
            log::info!("[team left] not every save went: {}", why);
        }
    }
    wrote
}

/// The teams whose history could not be kept, each with when that was found.
static NOT_KEPT: Mutex<BTreeMap<String, Instant>> = Mutex::new(BTreeMap::new());

async fn keys_go(state: &Arc<AppState>, me: &str, held: &mut Held, pieces: &Pieces, going: &ToLetGo, now: u64) -> Result<bool, String> {
    let change = &going.past.change;
    let this = |left: &Left| left.reads() && left.change == *change;
    let tried = format!("{me} {} {change}", held.team);
    // Another device wrote it first, or this one did.
    let have = held.left.clone().filter(this).or_else(|| going.gone.then(|| noted(state, me, &held.team)).flatten().filter(this));
    let left = match have {
        Some(left) => left,
        None if lock(&NOT_KEPT).get(&tried).is_some_and(|at| at.elapsed() < TRY_AGAIN) => return Ok(false),
        None => left_of(pieces, &going.told, &held.team, change, me, now, &flowsta_certificates::NoRecords).map_err(|why| {
            lock(&NOT_KEPT).insert(tried, Instant::now());
            format!("not let go of: {why}")
        })?,
    }
    .naming(&going.homes, held);
    let mut after = held.clone();
    after.let_go(left.clone());
    let wrote = !after.same_as(held);
    if wrote || !going.gone {
        note(state, &held.team, &left)?;
    }
    if wrote {
        if !still(state, me) {
            return Ok(false);
        }
        crate::team_home::keep_held(state, me, &after).await?;
        log::info!("[team left] the keys of a team this person is no longer in are used no more");
    }
    *held = after;
    // Another identity was opened meanwhile: what follows is done when this one is open again.
    if !still(state, me) {
        return Ok(wrote);
    }
    if held.generations.is_empty() {
        crate::team_home::stands_nowhere(state, &held.team);
    }
    if !going.gone && !crate::team_past::has_let_go(state, &held.team, change, now) {
        return Err("that it was let go of could not be written down".into());
    }
    if !going.runs_on {
        if let Err(why) = stop_homes(state, held).await {
            log::info!("[team left] its homes run on this round: {}", why);
        }
    }
    Ok(wrote)
}

/// The homes stopped since this Vault started.
static STOPPED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// The homes that are stopped, as the apps they are on a conductor: those
/// of this team that were let go of, and never one whose key is held.
fn to_stop(held: &Held) -> Vec<String> {
    let used: Vec<String> = held.generations.iter().map(|home| home.app_id()).collect();
    let Some(left) = &held.left else { return Vec::new() };
    let mut apps: Vec<String> = left.homes.iter().filter(|home| left.covers(&home.cause, home.generation)).map(|home| crate::team_home::home_app_id(&held.team, home.generation, &home.cause, home.unnamed)).collect();
    apps.retain(|app| !used.contains(app));
    apps
}

async fn stop_homes(state: &Arc<AppState>, held: &Held) -> Result<(), String> {
    let root = state.identity_root();
    let of_this = |app: &str| format!("{}\0{app}", root.display());
    let mut apps = to_stop(held);
    // One that was started again since, its key having been put back, is stopped again.
    apps.retain(|app| !lock(&STOPPED).contains(&of_this(app)) || crate::team_home::is_running(app));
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
        lock(&STOPPED).insert(of_this(&app));
    }
    Ok(())
}

/// When each team's saves are looked through next, and for how many apps they were.
static LOOK: Mutex<BTreeMap<String, (Instant, usize)>> = Mutex::new(BTreeMap::new());

/// Removes the saves of this team from this device. `copies_for`: the
/// change, where the person keeps a copy of what they added.
async fn remove_saves(state: &Arc<AppState>, me: &str, team: &str, copies_for: Option<&str>) -> Result<(), String> {
    let copied = copies_for.map(|change| crate::team_apps::copied(state, me, team, change)).transpose()?;
    let apps = copied.as_ref().map_or(0, BTreeSet::len);
    let root = state.identity_root();
    let key = format!("{}\0{team}", root.display());
    if lock(&LOOK).get(&key).is_some_and(|(next, had)| Instant::now() < *next && *had == apps) {
        return Ok(());
    }
    // Another identity was opened meanwhile: its saves are not looked at.
    if !still(state, me) {
        return Ok(());
    }
    // There can be many, and large ones.
    let of = team.to_string();
    let went = tokio::task::spawn_blocking(move || crate::backup::delete_a_teams(&root, &of, &|client_id| copied.as_ref().is_none_or(|copied| copied.contains(client_id)))).await.map_err(|e| e.to_string())?;
    lock(&LOOK).insert(key, (Instant::now() + if went.is_ok() { LOOK_AGAIN } else { TRY_AGAIN }, apps));
    let (removed, held_back) = went?;
    if still(state, me) {
        crate::team_past::saves_removed(state, team, removed, held_back);
    }
    Ok(())
}

// ── For its page ─────────────────────────────────────────────────────────

/// A team this person is no longer in, or that ended, as its page shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct LeftOut {
    /// The change they went with: what a press on the page is about.
    pub change: String,
    pub how: How,
    /// Leave was pressed on this device.
    pub pressed: bool,
    /// By the agreement as it stood: a copy of what they added is theirs,
    /// and what they received stays.
    pub copy: bool,
    pub keeps: bool,
    /// When those answers last became what they are. 0: the team began so.
    pub answered: u64,
    pub wait: Wait,
    pub unless_shared: Option<u64>,
    pub caught_up: bool,
    /// The person said to remove it now, on this device.
    pub now: bool,
    /// When this device did the Vault's own part.
    pub gone: Option<u64>,
    /// Another of the person's devices let go of the keys first.
    pub elsewhere: bool,
    /// What speaks against it now: handed back with "Remove now".
    pub shown: Shown,
    pub apps: Vec<crate::team_apps::AppHere>,
    /// Which apps hold something of it could not be read just now.
    pub apps_unread: bool,
    /// What this device had written down of it could not be read.
    pub unsure: bool,
    /// When the list of apps was begun anew, if it was: one that was given
    /// something before that may not be in it.
    pub begun_anew: Option<u64>,
    pub saves_removed: usize,
    pub saves_waiting: usize,
}

/// None while this device waits for nothing of it, or can't read what it does.
pub(crate) fn out(state: &AppState, me: &str, held: &Held) -> Option<LeftOut> {
    let now = crate::agreements::now_ms();
    let waiting = crate::team_past::waits(state, &held.team).ok()??;
    let departure = waiting.departure(now, crate::team_past::caught_up(me, &held.team, now));
    let held_by = crate::team_apps::held_by(state, me, &departure);
    if let Err(why) = &held_by {
        log::info!("[team left] the apps that held something of it are not known just now: {}", why);
    }
    let apps_unread = held_by.is_err();
    let (apps, begun_anew) = held_by.unwrap_or_default();
    Some(LeftOut {
        elsewhere: waiting.gone.is_none() && held.generations.is_empty() && held.left.as_ref().is_some_and(Left::reads),
        shown: waiting.shown(),
        now: waiting.now.is_some(),
        gone: waiting.gone,
        pressed: waiting.pressed,
        saves_removed: waiting.saves_removed,
        saves_waiting: waiting.saves_waiting,
        change: departure.past.change,
        how: departure.past.how,
        copy: departure.past.copy,
        keeps: departure.past.keeps,
        answered: departure.past.answered,
        unsure: waiting.unsure,
        wait: departure.wait,
        unless_shared: departure.unless_shared,
        caught_up: departure.caught_up,
        apps,
        apps_unread,
        begun_anew,
    })
}

/// "This wasn't me, keep everything", for all of this person's devices, or
/// taking it back. Only for a leaving that was not pressed here: what a
/// person agreed to when they signed is not undone by a button.
pub(crate) async fn keep_everything(state: &Arc<AppState>, team: &str, change: &str, keep: bool) -> Result<(), String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let waiting = crate::team_past::waits(state, team)?.filter(|waiting| waiting.past.change == change).ok_or("This changed meanwhile. Look at it again.")?;
    if keep && (waiting.past.how != How::Left || waiting.pressed) {
        return Err("This is for a leaving that was not yours.".into());
    }
    let (mut held, _) = crate::team_home::held_all(state).await?.into_iter().find(|(held, _)| held.team == team).ok_or("This team is not on this device.")?;
    if !still(state, &me) {
        return Err("Another identity was opened. Try again.".into());
    }
    // Here first, with the keys: another device may be letting go of them now.
    if !crate::team_past::say_keep(state, &mut held, keep, change) {
        return Err("Your Vault could not write this down just now. Try again in a moment.".into());
    }
    // Written down here, so the next round brings it to the record if this does not.
    if let Err(why) = crate::team_home::keep_held(state, &me, &held).await {
        log::info!("[team left] what was said to keep is not in the record yet: {}", why);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::team_home::Secrets;
    use crate::team_home::tests::{change, did, group};
    use crate::team_past::Keep;
    use flowsta_certificates::NoRecords;
    use flowsta_teams as teams;

    const NOW: u64 = 1_800_000_000_000;

    fn home(team: &str, generation: u32, cause: &str) -> Secrets {
        Secrets { cause: cause.into(), ..Secrets::new(team, generation) }
    }

    fn named(cause: &str, generation: u32) -> Home {
        Home { cause: cause.into(), generation, unnamed: false }
    }

    /// One whose history was read and has these homes.
    fn proved(change: &str, homes: &[&str], at: u64) -> Left {
        Left { change: change.into(), homes: homes.iter().zip(1..).map(|(cause, generation)| named(cause, generation)).collect(), generation: homes.len() as u32, at, history: String::new(), read: Some(homes.iter().map(|cause| cause.to_string()).collect()) }
    }

    #[test]
    fn what_is_left_of_a_team_is_its_history_and_every_device_reads_the_same_departure_from_it() {
        let mut pieces = group(&[1, 2, 3]);
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        change(&mut pieces, teams::Act::Leave, 3, &[3], 3);
        let cause = pieces.entries[0].hash();
        let mut held = Held { team: team.clone(), generations: vec![home(&team, 1, &team)], made: vec![team.clone()], now: Some(team.clone()), looked_at: Some(7), ..Default::default() };
        let app = held.generations[0].app_id();
        let left = left_of(&pieces, &[], &team, &cause, &did(3), NOW, &NoRecords).unwrap().naming(&[team.clone()], &held);
        assert_eq!((left.generation, left.homes.clone(), left.at), (1, vec![named(&team, 1)], NOW));
        // Not where it would say another departure, or none.
        assert!(left_of(&pieces, &[], &team, "another", &did(3), NOW, &NoRecords).is_err());
        assert!(left_of(&pieces, &[], &team, &cause, &did(1), NOW, &NoRecords).is_err());
        assert!(!format!("{left:?}").contains("founding"));

        held.let_go(left.clone());
        assert!(held.generations.is_empty() && held.made.is_empty() && held.now.is_none() && held.looked_at.is_none());
        assert!(held.current().is_none());
        assert_eq!(to_stop(&held), [app]);
        // The same through the record the devices share, once it is read there.
        let mut there: Held = serde_json::from_value(serde_json::to_value(&held).unwrap()).unwrap();
        assert_eq!(there, held);
        assert!(!there.has_let_go(&home(&team, 1, &team)) && to_stop(&there).is_empty());
        there.left.as_mut().unwrap().check(&team, &did(3));
        assert!(there.has_let_go(&home(&team, 1, &team)));
        let past = there.left.as_ref().unwrap().past(&team, &did(3), &NoRecords).unwrap();
        assert_eq!((past.change, past.homes, past.ask.len()), (cause.clone(), vec![team.clone()], 2));

        // No home that was let go of is taken in again, and a newer one is.
        assert!(!held.take(home(&team, 1, &team)) && held.take(home(&team, 2, &cause)));
        assert_eq!(held.current().map(|home| home.generation), Some(2));
        // Letting go again says nothing new and takes nothing of the newer one.
        let same = held.clone();
        held.let_go(left);
        assert_eq!(held, same);
    }

    #[test]
    fn a_mark_counts_as_far_as_its_own_history_shows_it() {
        let mut pieces = group(&[1, 2, 3]);
        let team = flowsta_agreements::check(pieces.founding.as_ref().unwrap()).unwrap().hash;
        change(&mut pieces, teams::Act::Leave, 3, &[3], 3);
        let cause = pieces.entries[0].hash();
        let (one, two) = (home(&team, 1, &team), home(&team, 2, &cause));
        let held = Held { team: team.clone(), generations: vec![one.clone(), two.clone()], ..Default::default() };
        // No history, or that of someone else's leaving: nothing goes, nothing is refused.
        let real = left_of(&pieces, &[], &team, &cause, &did(3), NOW, &NoRecords).unwrap();
        for (mut forged, me) in [(Left { homes: vec![named(&team, 1), named(&cause, 2)], ..Default::default() }, 3), (real.clone(), 1), (Left { change: "another".into(), ..real.clone() }, 3)] {
            forged.check(&team, &did(me));
            assert!(!forged.reads() && forged.causes().is_empty());
            let mut with = held.clone();
            with.let_go(forged.clone());
            assert!(with.generations == held.generations && !with.has_let_go(&one) && to_stop(&with).is_empty());
            // And it takes the place of none that does, however late it is dated.
            let late = Left { at: NOW + 5, ..forged };
            assert!(late.clone().with(real.clone()) == real && real.clone().with(late) == real);
        }
        // With a history that shows a leaving, the home they are in by now is not theirs to name.
        let mut more = Left { homes: vec![named(&team, 1), named(&cause, 2), named("later", 3)], ..real };
        more.check(&team, &did(3));
        assert!(more.reads() && more.covers(&team, 1) && !more.covers(&cause, 2) && !more.covers("later", 3));
        assert_eq!(more.causes(), [team.clone()]);
        let mut with = held.clone();
        with.let_go(more);
        assert!(with.generations == [two] && to_stop(&with) == [one.app_id()]);
    }

    #[test]
    fn a_home_that_lost_its_place_goes_with_the_others() {
        let team = "team".to_string();
        let held = Held { team: team.clone(), generations: vec![home(&team, 1, &team), home(&team, 2, "lost"), home(&team, 2, "two"), home(&team, 3, "aside")], ..Default::default() };
        let left = proved("gone", &["team", "two"], NOW).naming(&["team".into(), "two".into(), "lost".into(), "aside".into()], &held);
        assert!(left.covers("lost", 2) && left.covers("aside", 3) && !left.covers("gone", 3) && !left.covers("other", 3));
        assert_eq!(left.causes().len(), 4);
        let mut after = held.clone();
        after.let_go(left);
        assert!(after.generations.is_empty());
        assert_eq!(to_stop(&after).len(), 4);
    }

    #[test]
    fn a_device_that_had_not_heard_writes_no_key_back() {
        let team = "team".to_string();
        let old = Held { team: team.clone(), generations: vec![home(&team, 1, &team), home(&team, 2, "two")], made: vec!["two".into()], ..Default::default() };
        let left = proved("three", &["team", "two"], NOW);
        let gone = Held { team: team.clone(), left: Some(left.clone()), ..Default::default() };
        for all in [old.beside(&gone), gone.beside(&old)] {
            assert!(all.generations.is_empty() && all.made.is_empty());
            assert_eq!(all.left, Some(left.clone()));
        }
        // In the team again, by a newer home: that one stays, beside what was let go.
        let back = Held { generations: vec![home(&team, 3, "three")], ..gone.clone() };
        assert_eq!(old.beside(&back).generations, back.generations);
        // Gone a second time: the later departure stands, and covers both.
        let again = proved("five", &["team", "two", "three"], NOW - 5);
        let both = left.clone().with(again.clone());
        assert_eq!((both.change.as_str(), both.homes.len()), ("five", 3));
        assert_eq!(again.with(left).change, "five");
    }

    #[test]
    fn keep_everything_wins_over_what_another_device_let_go_of() {
        let team = "team".to_string();
        let now = crate::agreements::now_ms();
        let keep = |on: bool, at: u64| Some(Keep { on, change: "two".into(), at });
        let here = Held { team: team.clone(), generations: vec![home(&team, 1, &team)], keep: keep(true, now), ..Default::default() };
        let gone = Held { team: team.clone(), left: Some(proved("two", &["team"], NOW)), ..Default::default() };
        for all in [here.beside(&gone), gone.beside(&here)] {
            assert!(all.keeps_all() && all.generations == here.generations && all.left.is_some());
        }
        // Taken back later: gone again, and that word stays.
        let back = Held { keep: keep(false, now + 1), ..gone };
        for all in [here.beside(&back), back.beside(&here)] {
            assert!(!all.keeps_all() && all.generations.is_empty() && all.keep == back.keep);
        }
    }

    #[test]
    fn homes_stop_but_not_one_that_is_used() {
        let team = "team".to_string();
        let (one, two) = (home(&team, 1, &team), home(&team, 2, "two"));
        let held = Held { team: team.clone(), generations: vec![two.clone()], left: Some(proved("two", &["team"], NOW)), ..Default::default() };
        assert_eq!(to_stop(&held), [one.app_id()]);
        // Kept from before homes were named by their cause: under the name it has.
        let old = Secrets { unnamed: true, ..two };
        let held = Held { team, generations: vec![one, old.clone()], ..Default::default() };
        let mut after = held.clone();
        after.let_go(proved("three", &["team", "two"], NOW).naming(&["team".into(), "two".into()], &held));
        assert!(after.generations.is_empty() && to_stop(&after).contains(&old.app_id()));
    }
}
