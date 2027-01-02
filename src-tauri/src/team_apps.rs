//! What an app that was given a team's space is told once its person is no
//! longer in the team.
//!
//! An app keeps a team's data on networks of its own, one for each space
//! this Vault gave it. Only the app can take them off. So this device
//! writes down which connected app was given which space, and only those
//! apps are told, whatever became of the app in the team since. An app is
//! told what to do and never why: not who, not how.
//!
//! What is told is signed over a fresh value the app made up, for that app
//! alone and for a few minutes, so an answer shown again does nothing.
//! Where the agreement leaves the person a copy of what they added, the
//! copy is made, read back and checked before the app is told to remove
//! anything.

use crate::commands::AppState;
use crate::team_home::Space;
use crate::team_past::{Departure, Wait};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// How long what an app is told counts.
const GOOD_MS: u64 = 5 * 60 * 1000;
/// A copy's label begins so. No app can save, replace or delete one under
/// such a label itself.
pub(crate) const COPY_LABEL: &str = "flowsta-team-copy-";
/// The most spaces written down: the oldest that were taken off go first.
const SPACES_KEPT: usize = 2000;

/// A connected app: its registered id, and where it asks from. One app's
/// website and its program each answer for what they hold themselves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Link {
    pub client_id: String,
    pub origin: String,
    /// Every address this app is connected from now.
    pub connected: Vec<String>,
}

impl Link {
    fn is_own(&self, origin: &str) -> bool {
        self.origin == origin
    }

    /// Whether what was given there is for this connection to answer for:
    /// its own, and what an address of the same app held that is connected
    /// no more.
    fn answers_for(&self, client_id: &str, origin: &str) -> bool {
        self.client_id == client_id && (self.origin == origin || !self.connected.iter().any(|one| one == origin))
    }
}

/// A space an app was given on this device.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Given {
    client_id: String,
    origin: String,
    team: String,
    /// The home it came from, by its cause, and its number.
    home: String,
    generation: u32,
    /// The space's own name.
    space: String,
    at: u64,
    /// When the app said it removed it.
    #[serde(default)]
    removed: Option<u64>,
    /// How many things it said were in it.
    #[serde(default)]
    count: Option<u64>,
    /// When it was first told to remove it.
    #[serde(default)]
    told: Option<u64>,
    /// Other addresses of the app that answered for it while its own was
    /// not connected. What they say closes it for them alone: the own one
    /// may still hold it, and hears once it is connected again.
    #[serde(default)]
    passed: Vec<String>,
}

impl Given {
    /// Whether this connection still has to hear of it.
    fn open_to(&self, link: &Link) -> bool {
        link.answers_for(&self.client_id, &self.origin) && self.removed.is_none() && !self.passed.contains(&link.origin)
    }
}

/// The copy an app handed over for a departure, on this device.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Copy {
    client_id: String,
    origin: String,
    team: String,
    /// The change the person went with.
    change: String,
    /// The label it is kept under.
    label: String,
    /// SHA-256 of what was handed over, 64 hex characters.
    hash: String,
    size: u64,
    at: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
struct Book {
    /// How it is written. One of a later Vault is left as it is.
    #[serde(default)]
    version: u32,
    #[serde(default)]
    given: Vec<Given>,
    #[serde(default)]
    copies: Vec<Copy>,
    /// When an earlier list did not read and this one was begun: apps that
    /// hold something of a team their person had left by then do not hear.
    /// The person is told, on the page.
    #[serde(default)]
    begun_anew: Option<u64>,
}

const BOOK_VERSION: u32 = 1;

/// What an app is to do with what it holds of one team.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Do {
    /// Nothing yet. Until when, where a day is known.
    Wait { until: Option<u64> },
    /// Hand over a copy of what the person added. Everything stays.
    Copy,
    /// Hand over a copy of what the person added, and then ask again.
    CopyAndRemove,
    /// Remove it. `copy`: the one this rests on, by its hash.
    Remove { copy: Option<String> },
}

impl Do {
    fn word(&self) -> &'static str {
        match self {
            Do::Wait { .. } => "wait",
            Do::Copy => "copy",
            Do::CopyAndRemove => "copy_and_remove",
            Do::Remove { .. } => "remove",
        }
    }
}

/// What one app is told of one team.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Told {
    pub team: String,
    /// The last of the team's homes it is about, by its number.
    pub generation: u32,
    /// The spaces it is about, by their own names.
    pub spaces: Vec<String>,
    pub what: Do,
    /// It is not `wait` only because the app said that the team has what
    /// its person added. Signed with the rest, so that an app that never
    /// said so can tell.
    pub shared: bool,
}

/// What an app says of its own when it asks.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Said {
    /// The copies it handed over, by team: each by its hash.
    pub copies: BTreeMap<String, String>,
    /// The teams that have what its person added there: it is on the
    /// device of someone else in the team.
    pub shared: Vec<String>,
}

impl Book {
    fn of<'a>(&'a self, link: &'a Link, team: &'a str, homes: &'a [String]) -> impl Iterator<Item = &'a Given> + 'a {
        self.given.iter().filter(move |given| given.open_to(link) && given.team == team && homes.contains(&given.home))
    }

    /// Whether this app was ever given a space of this team here, at any
    /// of its addresses.
    fn knows(&self, link: &Link, team: &str) -> bool {
        self.given.iter().any(|given| given.client_id == link.client_id && given.team == team)
    }

    fn holds(&self, link: &Link, team: &str) -> bool {
        self.given.iter().any(|given| given.open_to(link) && given.team == team)
    }

    fn gave(&mut self, link: &Link, space: &Space, now: u64) {
        match self.given.iter_mut().find(|given| given.client_id == link.client_id && given.origin == link.origin && given.team == space.team && given.space == space.space) {
            // Given again after it was removed: it is there again.
            Some(given) if given.removed.is_some() => (given.removed, given.count, given.told, given.at, given.passed) = (None, None, None, now, Vec::new()),
            Some(_) => {}
            None => self.given.push(Given { client_id: link.client_id.clone(), origin: link.origin.clone(), team: space.team.clone(), home: space.home.clone(), generation: space.generation, space: space.space.clone(), at: now, removed: None, count: None, told: None, passed: Vec::new() }),
        }
        while self.given.len() > SPACES_KEPT {
            // One that is still there is never let go: its app would not hear.
            let Some(oldest) = self.given.iter().enumerate().filter(|(_, given)| given.removed.is_some()).min_by_key(|(_, given)| given.at).map(|(at, _)| at) else { break };
            self.given.remove(oldest);
        }
    }

    fn copy(&self, link: &Link, team: &str, change: &str, hash: &str) -> Option<&Copy> {
        self.copies.iter().find(|copy| link.answers_for(&copy.client_id, &copy.origin) && copy.team == team && copy.change == change && copy.hash == hash)
    }

    /// What this app is told of the teams its person is no longer in.
    /// `said`: what it says of its own. Nothing of a team that it removed
    /// already, or where everything stays and no copy is owed any more.
    fn tells(&self, link: &Link, departures: &[Departure], said: &Said) -> Vec<Told> {
        departures
            .iter()
            .filter_map(|departure| {
                let past = &departure.past;
                let mut spaces: Vec<(u32, String)> = self.of(link, &past.team, &departure.homes).map(|given| (given.generation, given.space.clone())).collect();
                spaces.sort();
                // Two addresses of an app can have been given the same one.
                spaces.dedup();
                let generation = spaces.last()?.0;
                let what = match &departure.wait {
                    Wait::Nothing if past.copy && departure.caught_up && !self.copies.iter().any(|copy| link.answers_for(&copy.client_id, &copy.origin) && copy.team == past.team && copy.change == past.change) => Do::Copy,
                    Wait::Nothing | Wait::Kept => return None,
                    Wait::Days { until } => Do::Wait { until: Some(*until) },
                    Wait::Due if !departure.caught_up => Do::Wait { until: None },
                    Wait::Due if departure.unless_shared.is_some() && !said.shared.contains(&past.team) => Do::Wait { until: departure.unless_shared },
                    Wait::Due if !past.copy => Do::Remove { copy: None },
                    // Only on the copy that is kept here and that the app means.
                    Wait::Due => match said.copies.get(&past.team).and_then(|hash| self.copy(link, &past.team, &past.change, hash)) {
                        Some(copy) => Do::Remove { copy: Some(copy.hash.clone()) },
                        None => Do::CopyAndRemove,
                    },
                    Wait::Newer | Wait::Doubt { .. } | Wait::Withdrawn { .. } | Wait::Answer { .. } | Wait::Yes => Do::Wait { until: None },
                };
                Some(Told { team: past.team.clone(), generation, spaces: spaces.into_iter().map(|(_, space)| space).collect(), shared: departure.unless_shared.is_some() && matches!(what, Do::CopyAndRemove | Do::Remove { .. }), what })
            })
            .collect()
    }

    /// Writes down that the app was told to remove these.
    fn told(&mut self, link: &Link, told: &Told, now: u64) {
        for given in self.given.iter_mut().filter(|given| given.open_to(link) && given.team == told.team && told.spaces.contains(&given.space)) {
            given.told = given.told.or(Some(now));
        }
    }

    /// The app removed these spaces: how many of them it was given and told
    /// to remove. One it was not told to remove it is told of again.
    fn removed(&mut self, link: &Link, team: &str, spaces: &[String], count: Option<u64>, now: u64) -> usize {
        let mut gone = BTreeSet::new();
        for given in self.given.iter_mut().filter(|given| given.open_to(link) && given.team == team && given.told.is_some() && spaces.contains(&given.space)) {
            if link.is_own(&given.origin) {
                (given.removed, given.count) = (Some(now), count);
            } else {
                given.passed.push(link.origin.clone());
            }
            gone.insert(given.space.clone());
        }
        gone.len()
    }
}

/// The words an app is told with, as this device signs them. They begin
/// with `flowsta-`, which no app can have signed through the Vault.
pub(crate) fn told_text(client_id: &str, nonce: &str, did: &str, told: &Told, ends: u64) -> String {
    let copy = match &told.what {
        Do::Remove { copy: Some(hash) } => hash.as_str(),
        _ => "-",
    };
    let until = match &told.what {
        Do::Wait { until: Some(until) } => until.to_string(),
        _ => "-".to_string(),
    };
    let shared = if told.shared { "shared" } else { "-" };
    format!("flowsta-team-past:v1:{client_id}:{nonce}:{}:{did}:{}:{}:{until}:{copy}:{shared}:{}:{ends}", told.team, told.generation, told.what.word(), told.spaces.join(","))
}

/// The words that say a copy is kept.
pub(crate) fn copied_text(client_id: &str, nonce: &str, did: &str, team: &str, hash: &str, size: u64, ends: u64) -> String {
    format!("flowsta-team-copy:v1:{client_id}:{nonce}:{team}:{did}:{hash}:{size}:{ends}")
}

/// True for a fresh value as an app sends it: 32 bytes as hex.
pub(crate) fn plain_nonce(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn sha256(bytes: &[u8]) -> String {
    hex::encode(<sha2::Sha256 as sha2::Digest>::digest(bytes))
}

/// The label of a copy: one for each departure, device and address the app
/// asks from, so that no two of them write over each other's.
fn copy_label(team: &str, change: &str, origin: &str, device: &[u8]) -> String {
    format!("{COPY_LABEL}{}", &sha256(format!("{team}\n{change}\n{origin}\n{}", hex::encode(device)).as_bytes())[..32])
}

// ── On this device ───────────────────────────────────────────────────────

static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

const NOT_KEPT: &str = "Your Vault could not write this down just now. Try again in a moment.";

/// How the file of a book reads.
#[derive(Debug, PartialEq)]
enum Read {
    Whole(Book),
    /// A later version of this Vault wrote it: left as it is.
    Later,
    /// It does not open or read.
    Not,
}

fn book_of(plain: Option<Vec<u8>>) -> Read {
    let value: Option<Value> = plain.and_then(|plain| serde_json::from_slice(&plain).ok());
    if value.as_ref().and_then(|value| value.get("version")?.as_u64()).is_some_and(|version| version > u64::from(BOOK_VERSION)) {
        return Read::Later;
    }
    value.and_then(|value| serde_json::from_value(value).ok()).map_or(Read::Not, Read::Whole)
}

/// Changes what this device keeps for `me` and gives what `change` gives.
fn with_book<T>(state: &AppState, me: &str, change: impl FnOnce(&mut Book) -> T) -> Result<T, String> {
    let quiet = |why: String| {
        log::info!("[team apps] {}", why);
        NOT_KEPT.to_string()
    };
    let at = crate::news::place(state).ok_or("Unlock your Vault first.")?;
    still(state, me)?;
    let file = at.root.join("teams_apps.bin");
    let now = crate::agreements::now_ms();
    let _one = ONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut book = match std::fs::read(&file) {
        Ok(bytes) => match book_of(crate::news::opened(&bytes, at.key())) {
            Read::Whole(book) => book,
            Read::Later => return Err("This device's list of apps was written by a later version of Flowsta Vault. Update the Vault.".into()),
            // Put aside and begun anew: an app is written down again the
            // next time it asks for its space, in a team its person is in.
            // Otherwise none would ever be given one again.
            Read::Not => {
                std::fs::rename(&file, at.root.join(format!("teams_apps.unread-{now}"))).map_err(|why| quiet(format!("what apps were given does not read, and could not be put aside: {why}")))?;
                log::warn!("[team apps] what apps were given did not read, and was put aside");
                Book { begun_anew: Some(now), ..Default::default() }
            }
        },
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Book::default(),
        Err(why) => return Err(quiet(format!("what apps were given could not be read: {why}"))),
    };
    // One begun anew is written at once, with the note that it was.
    let before = if book.begun_anew == Some(now) { Book::default() } else { book.clone() };
    let given = change(&mut book);
    if book != before {
        book.version = BOOK_VERSION;
        let bytes = serde_json::to_vec(&book).ok().and_then(|plain| crate::news::sealed(&plain, at.key())).ok_or(NOT_KEPT)?;
        crate::news::put_whole(&file, &bytes).map_err(|why| quiet(format!("what apps were given could not be written: {why}")))?;
    }
    Ok(given)
}

/// An error once another identity was opened: what is said of one person's
/// teams is never signed as another.
fn still(state: &AppState, me: &str) -> Result<(), String> {
    (crate::agreements::me(state).as_deref() == Some(me)).then_some(()).ok_or_else(|| "Another identity was opened. Ask again.".to_string())
}

/// Whether this app holds a space of this team here: it was given one and
/// has not said that it removed it.
pub(crate) fn holds(state: &AppState, me: &str, link: &Link, team: &str) -> Result<bool, String> {
    with_book(state, me, |book| book.holds(link, team))
}

/// Writes down that this app is given this space, before it is: an app
/// that holds one this device does not know of would never hear.
pub(crate) fn gave(state: &AppState, me: &str, link: &Link, space: &Space) -> Result<(), String> {
    with_book(state, me, |book| book.gave(link, space, crate::agreements::now_ms()))
}

/// What this app is told, signed for it: a list, one for each team.
pub(crate) fn tell(state: &AppState, link: &Link, nonce: &str, said: &Said) -> Result<Value, String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let now = crate::agreements::now_ms();
    let departures = crate::team_past::departures(state, &me, now)?;
    let (mut told, labels) = with_book(state, &me, |book| {
        let change = |team: &str| departures.iter().find(|departure| departure.past.team == team).map(|departure| departure.past.change.clone());
        let label = |told: &Told| match &told.what {
            Do::Remove { copy: Some(hash) } => Some((told.team.clone(), book.copy(link, &told.team, &change(&told.team)?, hash)?.label.clone())),
            _ => None,
        };
        let told = book.tells(link, &departures, said);
        let labels: BTreeMap<String, String> = told.iter().filter_map(label).collect();
        (told, labels)
    })?;
    // The copy is looked at once more: a file can be deleted, or go bad.
    for one in told.iter_mut() {
        let Do::Remove { copy: Some(hash) } = &one.what else { continue };
        let kept = labels.get(&one.team).and_then(|label| crate::backup::retrieve_backup(state, &link.client_id, Some(label)).ok());
        if !kept.is_some_and(|(data, _)| sha256(&data) == *hash) {
            one.what = Do::CopyAndRemove;
        }
    }
    for one in &told {
        match &one.what {
            Do::Wait { .. } => crate::team_past::wanted(state, &one.team, now),
            // Written down before it is said.
            Do::Remove { .. } => with_book(state, &me, |book| book.told(link, one, now))?,
            Do::Copy | Do::CopyAndRemove => {}
        }
    }
    let ends = now + GOOD_MS;
    let past = told
        .iter()
        .map(|told| {
            let signed = crate::team_home::sign_as(state, &me, &told_text(&link.client_id, nonce, &me, told, ends), now)?;
            let mut out = json!({ "team": told.team, "generation": told.generation, "spaces": told.spaces, "do": told.what.word(), "ends": ends, "signed": signed.to_value() });
            match &told.what {
                Do::Wait { until: Some(until) } => out["until"] = json!(until),
                Do::Remove { copy: Some(copy) } => out["copy"] = json!(copy),
                _ => {}
            }
            if told.shared {
                out["shared"] = json!(true);
            }
            Ok(out)
        })
        .collect::<Result<Vec<Value>, String>>()?;
    still(state, &me)?;
    Ok(json!({ "did": me, "past": past }))
}

/// The apps that handed over their copy for this departure on this device.
pub(crate) fn copied(state: &AppState, me: &str, team: &str, change: &str) -> Result<BTreeSet<String>, String> {
    with_book(state, me, |book| book.copies.iter().filter(|copy| copy.team == team && copy.change == change).map(|copy| copy.client_id.clone()).collect())
}

/// What one app held of a team on this device, for the page of a team the
/// person is no longer in.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct AppHere {
    pub client_id: String,
    /// As Flowsta's registry gave it. None for one this Vault has no name of.
    pub name: Option<String>,
    pub connected: bool,
    /// When it said it removed the last of it. None while it holds some.
    pub removed: Option<u64>,
    /// How many things it said were in it, where it said.
    pub count: Option<u64>,
    /// The copies it handed over, by their labels among the saves.
    pub copies: Vec<String>,
    /// Its registration says it can take a team's data off a device, and
    /// that it can hand over a copy of what its person added.
    pub removes: bool,
    pub copies_it: bool,
}

impl Book {
    /// The apps that were given a space of these homes, by their ids.
    fn held_by(&self, team: &str, change: &str, homes: &[String]) -> Vec<AppHere> {
        let mut ids: Vec<&String> = self.given.iter().filter(|given| given.team == team && homes.contains(&given.home)).map(|given| &given.client_id).collect();
        ids.sort();
        ids.dedup();
        ids.into_iter()
            .map(|id| {
                let given: Vec<&Given> = self.given.iter().filter(|given| given.client_id == *id && given.team == team && homes.contains(&given.home)).collect();
                let removed = given.iter().map(|given| given.removed).collect::<Option<Vec<u64>>>().and_then(|times| times.into_iter().max());
                // Said once for all the spaces it removed at once.
                let counts: BTreeSet<(u64, u64)> = given.iter().filter_map(|given| Some((given.removed?, given.count?))).collect();
                let copies = self.copies.iter().filter(|copy| copy.client_id == *id && copy.team == team && copy.change == change).map(|copy| copy.label.clone()).collect();
                AppHere { client_id: id.clone(), name: None, connected: false, removed, count: (!counts.is_empty()).then(|| counts.iter().map(|(_, count)| count).sum()), copies, removes: false, copies_it: false }
            })
            .collect()
    }
}

/// The apps that held something of this team here, and since when this
/// device's list of them goes back only that far.
pub(crate) fn held_by(state: &AppState, me: &str, departure: &Departure) -> Result<(Vec<AppHere>, Option<u64>), String> {
    let (mut apps, begun_anew) = with_book(state, me, |book| (book.held_by(&departure.past.team, &departure.past.change, &departure.homes), book.begun_anew))?;
    let linked: BTreeSet<String> = state.linked_third_party_apps.lock().unwrap().iter().filter_map(|app| app.client_id.clone()).collect();
    let known = state.verified_apps.lock().unwrap();
    for app in &mut apps {
        app.connected = linked.contains(&app.client_id);
        if let Some(info) = known.get(&app.client_id) {
            app.name = Some(info.name.clone());
            app.removes = info.team_powers.as_ref().is_some_and(|powers| crate::team_home::leaving(powers, "remove"));
            app.copies_it = info.team_powers.as_ref().is_some_and(|powers| crate::team_home::leaving(powers, "copy"));
        }
    }
    Ok((apps, begun_anew))
}

/// Whether this app's new saves of this team are refused: its person is no
/// longer in it, and what the app kept of it goes. Only an app that was
/// given a space of the team is told so. Where it can't be told, the save
/// is taken: it names its team, so it can go with the others later, and a
/// save refused by mistake is work lost.
pub(crate) fn saves_closed(state: &AppState, link: &Link, team: &str) -> bool {
    let Some(me) = crate::agreements::me(state) else { return false };
    let departures = crate::team_past::departures(state, &me, crate::agreements::now_ms()).unwrap_or_default();
    departures.iter().any(|departure| departure.past.team == team && departure.closes_saves()) && with_book(state, &me, |book| book.knows(link, team)).unwrap_or(false)
}

/// The departure this app can hand over a copy for: due, or one where
/// everything stays, and it still holds a space.
fn due(state: &AppState, me: &str, link: &Link, team: &str) -> Result<Option<Departure>, String> {
    let departures = crate::team_past::departures(state, me, crate::agreements::now_ms())?;
    let Some(departure) = departures.into_iter().find(|departure| departure.past.team == team && matches!(departure.wait, Wait::Due | Wait::Nothing) && departure.caught_up) else { return Ok(None) };
    let holds = with_book(state, me, |book| book.of(link, team, &departure.homes).next().is_some())?;
    Ok(holds.then_some(departure))
}

/// Why a copy was not taken.
pub(crate) enum NoCopy {
    /// None is due for this team and app.
    NotDue,
    /// It holds nothing. An app that could not read what its person added
    /// must not pass for one that handed it over.
    Empty,
    TooBig(String),
    Failed(String),
}

/// Keeps the copy an app hands over of what its person added, reads it
/// back, and says so, signed. In place of an earlier one by the same app
/// for the same departure on this device, until the app has removed its data.
pub(crate) fn take_copy(state: &AppState, link: &Link, app_name: &str, team: &str, nonce: &str, data: &[u8], content_type: Option<&str>) -> Result<Value, NoCopy> {
    let failed = NoCopy::Failed;
    let me = crate::agreements::me(state).ok_or_else(|| failed("Unlock your Vault first.".into()))?;
    let departure = due(state, &me, link, team).map_err(failed)?.filter(|departure| departure.past.copy).ok_or(NoCopy::NotDue)?;
    if data.is_empty() {
        return Err(NoCopy::Empty);
    }
    if data.len() > crate::backup::MAX_BACKUP_SIZE {
        return Err(NoCopy::TooBig(format!("The copy is too large: {} bytes, and {} at most.", data.len(), crate::backup::MAX_BACKUP_SIZE)));
    }
    let device = crate::device_registry::device_public().ok_or_else(|| failed("Unlock your Vault first.".into()))?;
    let label = copy_label(team, &departure.past.change, &link.origin, &device);
    let hash = sha256(data);
    still(state, &me).map_err(failed)?;
    // Where everything stays this is asked once. The copy that is kept and
    // reads back is the person's: nothing the app hands over later takes
    // its place. The same one again is an answer that did not arrive.
    if departure.wait == Wait::Nothing {
        let kept = with_book(state, &me, |book| book.copies.iter().find(|copy| copy.label == label).map(|copy| copy.hash.clone())).map_err(failed)?;
        let reads = |kept: &String| crate::backup::retrieve_backup(state, &link.client_id, Some(&label)).is_ok_and(|(data, _)| sha256(&data) == *kept);
        if kept.is_some_and(|kept| kept != hash && reads(&kept)) {
            return Err(NoCopy::NotDue);
        }
    }
    crate::backup::save_backup(state, &link.client_id, app_name, Some(&label), data, content_type).map_err(failed)?;
    let (kept, _) = crate::backup::retrieve_backup(state, &link.client_id, Some(&label)).map_err(failed)?;
    if sha256(&kept) != hash {
        return Err(failed("The copy did not read back as it was handed over. Nothing was removed.".into()));
    }
    let (now, size) = (crate::agreements::now_ms(), data.len() as u64);
    with_book(state, &me, |book| {
        book.copies.retain(|copy| copy.label != label);
        book.copies.push(Copy { client_id: link.client_id.clone(), origin: link.origin.clone(), team: team.to_string(), change: departure.past.change.clone(), label: label.clone(), hash: hash.clone(), size, at: now });
    })
    .map_err(failed)?;
    let ends = now + GOOD_MS;
    let signed = crate::team_home::sign_as(state, &me, &copied_text(&link.client_id, nonce, &me, team, &hash, size, ends), now).map_err(failed)?;
    still(state, &me).map_err(failed)?;
    Ok(json!({ "did": me, "team": team, "hash": hash, "size": size, "ends": ends, "signed": signed.to_value() }))
}

/// The app says it removed these spaces of a team. `None` when it was told
/// to remove none of them; otherwise how many of them it was.
pub(crate) fn app_removed(state: &AppState, link: &Link, team: &str, spaces: &[String], count: Option<u64>) -> Result<Option<usize>, String> {
    let me = crate::agreements::me(state).ok_or("Unlock your Vault first.")?;
    let gone = with_book(state, &me, |book| book.removed(link, team, spaces, count, crate::agreements::now_ms()))?;
    Ok((gone > 0).then_some(gone))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::team_past::{How, Past};

    fn link(origin: &str) -> Link {
        Link { client_id: "polls".into(), origin: origin.into(), connected: vec!["polls://here".into(), "https://polls.example".into()] }
    }

    fn space(home: &str, generation: u32, name: &str) -> Space {
        Space { team: "team".into(), app: "polls".into(), generation, home: home.into(), space: name.into(), network_seed: String::new(), key: String::new(), caught_up: true }
    }

    fn departure(copy: bool, wait: Wait) -> Departure {
        let past = Past { team: "team".into(), how: How::Left, at: 0, placed: 0, change: "change".into(), proposal: "proposal".into(), copy, keeps: false, homes: vec!["one".into(), "two".into()], answered: 0, ask: Vec::new() };
        Departure { homes: [past.homes.clone(), vec!["lost".into()]].concat(), past, wait, unless_shared: None, caught_up: true }
    }

    fn told(book: &Book, origin: &str, departure: Departure, copy: Option<&str>) -> Option<Told> {
        let said = Said { copies: copy.map(|hash| ("team".to_string(), hash.to_string())).into_iter().collect(), shared: Vec::new() };
        book.tells(&link(origin), &[departure], &said).pop()
    }

    #[test]
    fn only_an_app_that_was_given_a_space_hears_and_only_of_homes_before_the_leaving() {
        let (mut book, app) = (Book::default(), link("polls://here"));
        for space in [space("two", 2, "b"), space("one", 1, "a"), space("one", 1, "a"), space("three", 3, "c")] {
            book.gave(&app, &space, 1);
        }
        assert_eq!(book.given.len(), 3);
        assert!(book.knows(&app, "team") && book.knows(&link("https://polls.example"), "team"));
        assert!(!book.knows(&app, "another") && !book.knows(&Link { client_id: "other".into(), ..app.clone() }, "team"));
        let due = told(&book, "polls://here", departure(false, Wait::Due), None).unwrap();
        assert_eq!(due, Told { team: "team".into(), generation: 2, spaces: vec!["a".into(), "b".into()], what: Do::Remove { copy: None }, shared: false });
        assert_eq!(told(&book, "https://polls.example", departure(false, Wait::Due), None), None, "its website was given none");
        assert!(book.tells(&Link { client_id: "other".into(), ..app.clone() }, &[departure(false, Wait::Due)], &Said::default()).is_empty());
        let elsewhere = Departure { past: Past { team: "another".into(), ..departure(false, Wait::Due).past }, ..departure(false, Wait::Due) };
        assert_eq!(told(&book, "polls://here", elsewhere, None), None);

        // Connected from that address no more: the same app at another one answers for it.
        let moved = Link { connected: vec!["polls://new".into()], ..link("polls://new") };
        assert_eq!(book.tells(&moved, &[departure(false, Wait::Due)], &Said::default())[0].spaces, ["a", "b"]);
        // What that one says closes it for itself: the first address still
        // holds its own, and hears of it once it is connected again.
        let mut back = book.clone();
        back.told(&moved, &due, 4);
        assert_eq!(back.removed(&moved, "team", &due.spaces, None, 5), 2);
        assert!(back.tells(&moved, &[departure(false, Wait::Due)], &Said::default()).is_empty());
        assert_eq!(told(&back, "polls://here", departure(false, Wait::Due), None).unwrap().spaces, ["a", "b"]);
        // One space given to two addresses is named once.
        let mut both = book.clone();
        both.gave(&moved, &space("one", 1, "a"), 1);
        assert_eq!(both.tells(&moved, &[departure(false, Wait::Due)], &Said::default())[0].spaces, ["a", "b"]);
        // A home whose change lost its place is part of it.
        let mut lost = book.clone();
        lost.gave(&app, &space("lost", 2, "x"), 1);
        assert_eq!(told(&lost, "polls://here", departure(false, Wait::Due), None).unwrap().spaces, ["a", "b", "x"]);

        assert!(book.holds(&app, "team") && !book.holds(&app, "another") && !book.holds(&link("https://polls.example"), "team") && !book.holds(&Link { client_id: "other".into(), ..app.clone() }, "team"));

        // Removed: it hears no more of those, and hears again once given one again.
        assert_eq!(book.removed(&app, "team", &["a".into()], None, 5), 0, "it was not told to");
        book.told(&app, &due, 4);
        assert_eq!(book.removed(&app, "team", &["a".into(), "c".into()], Some(4), 5), 1, "one of a later home is not part of it");
        assert_eq!(told(&book, "polls://here", departure(false, Wait::Due), None).unwrap().spaces, ["b"]);
        assert_eq!(book.removed(&app, "team", &["b".into()], None, 5), 1);
        assert_eq!(told(&book, "polls://here", departure(false, Wait::Due), None), None);
        book.gave(&app, &space("one", 1, "a"), 9);
        assert_eq!(told(&book, "polls://here", departure(false, Wait::Due), None).unwrap().spaces, ["a"]);
        assert_eq!(book.given.len(), 3);
    }

    #[test]
    fn nothing_is_removed_before_it_is_due_nor_without_the_copy_the_agreement_leaves() {
        let (mut book, app) = (Book::default(), link("polls://here"));
        book.gave(&app, &space("one", 1, "a"), 1);
        let what = |book: &Book, departure: Departure, copy: Option<&str>| told(book, "polls://here", departure, copy).map(|told| told.what);
        assert_eq!(what(&book, departure(false, Wait::Days { until: 7 }), None), Some(Do::Wait { until: Some(7) }));
        for wait in [Wait::Newer, Wait::Yes, Wait::Answer { since: None }, Wait::Doubt { by: "x".into() }, Wait::Withdrawn { by: "x".into() }] {
            assert_eq!(what(&book, departure(false, wait), None), Some(Do::Wait { until: None }));
        }
        assert_eq!((what(&book, departure(false, Wait::Nothing), None), what(&book, departure(true, Wait::Kept), None)), (None, None));
        // Everything stays, and a copy is theirs: asked for until one is kept.
        assert_eq!(what(&book, departure(true, Wait::Nothing), None), Some(Do::Copy));
        assert_eq!(what(&book, Departure { caught_up: false, ..departure(true, Wait::Nothing) }, None), None);
        assert_eq!(what(&book, Departure { caught_up: false, ..departure(false, Wait::Due) }, None), Some(Do::Wait { until: None }), "what the team did while this device was off has to arrive first");
        // Leave pressed here: a day, unless the app says the team has what was added.
        let pressed = Departure { unless_shared: Some(9), ..departure(false, Wait::Due) };
        assert_eq!(what(&book, pressed.clone(), None), Some(Do::Wait { until: Some(9) }));
        let says = Said { shared: vec!["team".into()], ..Default::default() };
        let told_for = |departure: Departure| { let told = book.tells(&app, &[departure], &says).remove(0); (told.what, told.shared) };
        assert_eq!(told_for(pressed.clone()), (Do::Remove { copy: None }, true), "and the answer says it rests on that");
        assert_eq!(told_for(Departure { past: Past { copy: true, ..pressed.past.clone() }, ..pressed.clone() }), (Do::CopyAndRemove, true));
        assert_eq!(told_for(Departure { caught_up: false, ..pressed }), (Do::Wait { until: None }, false));
        assert_eq!(told_for(departure(false, Wait::Due)), (Do::Remove { copy: None }, false), "due whether the app says so or not");

        // The copy: the one kept here, for this departure, that the app means.
        assert_eq!(what(&book, departure(true, Wait::Due), Some("h1")), Some(Do::CopyAndRemove), "none is kept here");
        book.copies.push(Copy { client_id: "polls".into(), origin: "polls://here".into(), team: "team".into(), change: "change".into(), label: "l".into(), hash: "h1".into(), size: 1, at: 1 });
        assert_eq!(what(&book, departure(true, Wait::Due), None), Some(Do::CopyAndRemove));
        assert_eq!(what(&book, departure(true, Wait::Due), Some("h2")), Some(Do::CopyAndRemove));
        assert_eq!(what(&book, departure(true, Wait::Due), Some("h1")), Some(Do::Remove { copy: Some("h1".into()) }));
        assert_eq!(what(&book, departure(true, Wait::Nothing), None), None);
        let again = Departure { past: Past { change: "gone again".into(), ..departure(true, Wait::Due).past }, ..departure(true, Wait::Due) };
        assert_eq!(what(&book, again, Some("h1")), Some(Do::CopyAndRemove), "a copy from an earlier leaving is not this one's");
    }

    #[test]
    fn what_is_signed_names_all_of_it_and_a_label_is_one_device_and_one_leaving() {
        let one = Told { team: "team".into(), generation: 2, spaces: vec!["a".into(), "b".into()], what: Do::Remove { copy: None }, shared: false };
        let text = |told: &Told, client: &str, nonce: &str, ends: u64| told_text(client, nonce, "did:flowsta:me", told, ends);
        let first = text(&one, "polls", "n", 5);
        assert_eq!(first, "flowsta-team-past:v1:polls:n:team:did:flowsta:me:2:remove:-:-:-:a,b:5");
        for other in [
            text(&one, "notes", "n", 5),
            text(&one, "polls", "m", 5),
            text(&one, "polls", "n", 6),
            text(&Told { generation: 3, ..one.clone() }, "polls", "n", 5),
            text(&Told { spaces: vec!["a".into()], ..one.clone() }, "polls", "n", 5),
            text(&Told { what: Do::CopyAndRemove, ..one.clone() }, "polls", "n", 5),
            text(&Told { shared: true, ..one.clone() }, "polls", "n", 5),
            text(&Told { what: Do::Copy, ..one.clone() }, "polls", "n", 5),
            text(&Told { what: Do::Wait { until: Some(1) }, ..one.clone() }, "polls", "n", 5),
            text(&Told { what: Do::Remove { copy: Some("h".into()) }, ..one.clone() }, "polls", "n", 5),
        ] {
            assert_ne!(other, first);
        }
        assert!(copied_text("polls", "n", "me", "team", "h", 1, 5).starts_with("flowsta-team-copy:"));
        assert!(plain_nonce(&"0a".repeat(32)) && !plain_nonce(&"0A".repeat(32)) && !plain_nonce("0a"));
        let label = copy_label("team", "change", "polls://here", b"device");
        assert!(label.starts_with(COPY_LABEL) && label.len() == COPY_LABEL.len() + 32);
        for other in [copy_label("team", "change", "polls://here", b"another"), copy_label("team", "another", "polls://here", b"device"), copy_label("team", "change", "https://polls.example", b"device")] {
            assert_ne!(other, label);
        }
    }

    #[test]
    fn what_apps_were_given_reads_or_is_put_aside_and_one_of_a_later_vault_is_left() {
        let mut book = Book { version: BOOK_VERSION, ..Default::default() };
        book.gave(&link("polls://here"), &space("one", 1, "a"), 1);
        assert_eq!(book_of(Some(serde_json::to_vec(&book).unwrap())), Read::Whole(book));
        for (bytes, reads) in [(None, Read::Not), (Some(&b"no"[..]), Read::Not), (Some(&br#"{"given":7}"#[..]), Read::Not), (Some(&br#"{"version":2,"given":7}"#[..]), Read::Later)] {
            assert_eq!(book_of(bytes.map(<[u8]>::to_vec)), reads);
        }
        // A full list lets go of what was removed, and of nothing that is there.
        let mut full = Book::default();
        for n in 0..SPACES_KEPT + 2 {
            full.gave(&link("polls://here"), &space("one", 1, &format!("s{n}")), n as u64);
        }
        assert_eq!(full.given.len(), SPACES_KEPT + 2);
        let some = Told { team: "team".into(), generation: 1, spaces: vec!["s1".into(), "s2".into(), "s3".into()], what: Do::Remove { copy: None }, shared: false };
        full.told(&link("polls://here"), &some, 1);
        assert_eq!(full.removed(&link("polls://here"), "team", &some.spaces, None, 1), 3);
        full.gave(&link("polls://here"), &space("one", 1, "last"), 9);
        assert!(full.given.len() == SPACES_KEPT && full.given.iter().any(|given| given.space == "s0"));
    }
}
