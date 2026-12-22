//! The move of an identity's records from the 0.6 line to the 0.7 line.
//!
//! Design: `planning/VAULT_0_7_TRANSITION.md` § 3a. The move is a pass that
//! copies what the 0.6 cells hold and the 0.7 cells do not - private
//! records by logical id and version time (R2), the person's own
//! signatures, revocations and thumbnails by `carry_*` (R1, idempotent by
//! the old action hash) - compares, and only then writes the `moved-07`
//! marker that sends this identity's writes to 0.7. Nothing on 0.6 is ever
//! written, disabled or uninstalled by it. The pass keeps running after
//! the flip while the 0.6 line runs, so a record written on 0.6 by a
//! device that has not updated reaches the 0.7 view within a round.
//!
//! Every step is idempotent: a Vault killed anywhere in the pass reopens on
//! the line the marker says and the next pass carries on from what the
//! destination holds.
//!
//! The pass runs on flowsta-hc-lines' `pass` runner; this module gives it
//! the Vault's kinds and the flip's marker fields.

use crate::commands::AppState;
use crate::hc::Line;
use crate::sealed::{StoreSpec, StoredVersion};
use flowsta_hc_lines::pass::{
    self as lines_pass, Carried, CarriedRecords, CarryReport, CopyUnit, CopyUnits, FlipHook, HookError, OwnKind, PassApp, PassCx, PassRunner, Version, VersionedKind,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// What `moved-07` holds: when the identity's writes went to 0.7 and what
/// had been carried by then.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Marker {
    pub v: u32,
    pub moved_at_ms: u64,
    pub vault_version: String,
    pub private_records: usize,
    pub signatures: usize,
    pub revocations: usize,
    pub thumbnails: usize,
    /// The identity was created on 1.7.0 or later: it never had a 0.6 line
    /// and nothing was moved.
    #[serde(default)]
    pub born: bool,
    /// The signatures made by the web key this identity came from (a
    /// migrated account) have been carried to the 0.7 network, or there
    /// was no web key. Until true the 0.6 line is still needed.
    #[serde(default)]
    pub web_era_carried: bool,
    /// How many web-era records were carried (for the words).
    #[serde(default)]
    pub web_era_signatures: usize,
    /// The identity was restored from its phrase, added from another device
    /// or brought over from a web account ON this version: nothing of it
    /// was on this device's 0.6 line; its records are read and written on
    /// 0.7 from the first, and the 0.6 line is attached only when a device
    /// record names 0.6 or nothing has been heard from any other device.
    #[serde(default)]
    pub restored: bool,
    /// What the last start decided about the 0.6 line (the one bit a later
    /// Vault without the 0.6 kit reads before starting anything).
    #[serde(default)]
    pub line_06_needed: Option<bool>,
}

/// The marker as flowsta-hc-lines reads it: `moved-07` under the identity
/// root, the old-line decision under its 1.7.0 key. The library's rule: no
/// file, writes go to 0.6; any file, even one that does not read, to 0.7.
pub(crate) const MARKER_SPEC: flowsta_hc_lines::marker::MarkerSpec = flowsta_hc_lines::marker::MarkerSpec {
    file_name: "moved-07",
    old_line_key: "line_06_needed",
    previous: Line::V06,
    current: Line::V07,
};

/// Write the marker. `creating`: this write moves the identity's writes to
/// 0.7 (born, restored, the flip) and says so in `writes_to`. Keys this
/// version does not know (a later version's) are kept as they are.
fn write_marker(root: &Path, m: &Marker, creating: bool) -> Result<(), String> {
    use flowsta_hc_lines::marker::{Marker as LineMarker, MarkerRead};
    let serde_json::Value::Object(ours) = serde_json::to_value(m).map_err(|e| e.to_string())? else {
        return Err("the marker is not an object".into());
    };
    let mut map = match LineMarker::load(root, &MARKER_SPEC) {
        MarkerRead::Present(found) => found.to_map(&MARKER_SPEC),
        _ => serde_json::Map::new(),
    };
    map.extend(ours);
    let mut line = LineMarker::from_map(map, &MARKER_SPEC)?;
    if creating {
        line.writes_to = Some(Line::V07);
    }
    line.save(root, &MARKER_SPEC).map_err(|e| e.to_string())
}

/// Rewrite the marker in place (the fields a later pass learns).
fn update_marker(root: &Path, change: impl FnOnce(&mut Marker)) -> Result<(), String> {
    let mut m = marker(root).ok_or("no marker")?;
    change(&mut m);
    write_marker(root, &m, false)
}

pub fn marker(root: &Path) -> Option<Marker> {
    match flowsta_hc_lines::marker::Marker::load(root, &MARKER_SPEC) {
        flowsta_hc_lines::marker::MarkerRead::Present(m) => serde_json::from_value(serde_json::Value::Object(m.to_map(&MARKER_SPEC))).ok(),
        _ => None,
    }
}

/// Whether this identity's records have moved (its writes go to 0.7).
pub fn moved(root: &Path) -> bool {
    let read = flowsta_hc_lines::marker::Marker::load(root, &MARKER_SPEC);
    flowsta_hc_lines::marker::Marker::writes_to(&read, &MARKER_SPEC) == Line::V07
}

/// Nothing still has to be read from this install's 0.6 chain: its records
/// have moved, and an earlier web account's signatures are carried.
pub fn settled(root: &Path) -> bool {
    moved(root) && marker(root).map(|m| m.born || m.web_era_carried).unwrap_or(false)
}

/// This install was given a key of its own (`own_key`): its conductors
/// start empty, as a restored identity's do, so it decides about the 0.6
/// line the way one does (a device record naming 0.6, or nothing heard
/// while it listens). An identity born on 0.7 never has a 0.6 line.
pub fn mark_own_key(root: &Path) -> Result<(), String> {
    let m = marker(root).ok_or("no marker")?;
    if m.born || (m.restored && m.line_06_needed.is_none()) {
        return Ok(());
    }
    update_marker(root, |m| {
        m.restored = true;
        m.line_06_needed = None;
    })?;
    flowsta_hc_lines::marker::update_marker(root, &MARKER_SPEC, |m| {
        m.listening_since_ms = Some(now_ms());
        m.reachable_rounds = 0;
    })
}

/// Whether this identity was born on 1.7.0 (no 0.6 line, ever).
pub fn born_on_07(root: &Path) -> bool {
    marker(root).map(|m| m.born).unwrap_or(false)
}

/// Write the marker for an identity created here on 1.7.0 or later, before
/// its first start: its writes go to 0.7 from the first one and no 0.6
/// line is ever started for it.
pub fn mark_born(root: &Path) -> Result<(), String> {
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let marker = Marker {
        v: 1,
        moved_at_ms: now_ms(),
        vault_version: env!("CARGO_PKG_VERSION").to_string(),
        private_records: 0,
        signatures: 0,
        revocations: 0,
        thumbnails: 0,
        born: true,
        web_era_carried: true,
        web_era_signatures: 0,
        restored: false,
        line_06_needed: Some(false),
    };
    write_marker(root, &marker, true)
}

/// Write the marker for an identity restored, joined or brought over from
/// the web on this version, before its first start: 0.7 is its primary
/// line from the first write; the 0.6 line is attached when wanted
/// (`line_06_wanted`, `line_06_wanted_now`). `web_key_present` = a migrated
/// account whose web-era signatures still have to be carried from 0.6.
pub fn mark_restored(root: &Path, web_key_present: bool) -> Result<(), String> {
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let marker = Marker {
        v: 1,
        moved_at_ms: now_ms(),
        vault_version: env!("CARGO_PKG_VERSION").to_string(),
        private_records: 0,
        signatures: 0,
        revocations: 0,
        thumbnails: 0,
        born: false,
        web_era_carried: !web_key_present,
        web_era_signatures: 0,
        restored: true,
        line_06_needed: None,
    };
    write_marker(root, &marker, true)?;
    // Its listen window starts now (`retirement`).
    flowsta_hc_lines::marker::update_marker(root, &MARKER_SPEC, |m| {
        m.listening_since_ms = Some(now_ms());
        m.reachable_rounds = 0;
    })
}

/// The identity's web key became known after its marker was written (an
/// account brought over on this version through an existing vault, or a
/// restored identity whose web key the auto-link found later): the web-era
/// carry is owed now. Nothing when the marker already carried signatures,
/// is born, or is absent. Returns whether the marker changed.
pub fn owe_web_era_carry(root: &Path) -> bool {
    let Some(m) = marker(root) else { return false };
    if m.born || !m.web_era_carried || m.web_era_signatures > 0 {
        return false;
    }
    match update_marker(root, |m| m.web_era_carried = false) {
        Ok(()) => {
            log::info!("[move] the identity's web key is known now - its web-era signatures will be carried from 0.6");
            true
        }
        Err(e) => {
            log::warn!("[move] the web-era carry was not recorded as owed: {}", e);
            false
        }
    }
}

/// What a start decided about the 0.6 line, kept in the marker.
pub fn record_line_06_decision(root: &Path, wanted: bool) {
    if let Err(e) = update_marker(root, |m| m.line_06_needed = Some(wanted)) {
        log::debug!("[move] the 0.6 decision was not recorded: {}", e);
    }
}

/// From the live records (a devices round just ran), whether the 0.6 line
/// is wanted now for an identity that runs on 0.7 without it: a device
/// record that names 0.6, the web-era carry still owed, or a restored
/// identity that has heard from no other device yet (its others may all be
/// on 1.6.1) while its listen window is open (`retirement`). `None` = no
/// marker or born: not this function's call.
pub async fn line_06_wanted_now(state: &Arc<AppState>) -> Option<bool> {
    line_06_decision_now(state).await.map(|d| d.wanted())
}

/// [`line_06_wanted_now`] with its reason (`why_06` says it in words).
pub async fn line_06_decision_now(state: &Arc<AppState>) -> Option<flowsta_hc_lines::policy::Decision> {
    use flowsta_hc_lines::policy::{old_line_wanted, Decision, Siblings, Why};
    let root = state.identity_root();
    let m = marker(&root)?;
    if m.born {
        return None;
    }
    let me = crate::paths::install_id(&state.data_dir).unwrap_or_default();
    let siblings = match crate::sealed::sealed_list_inner(state).await {
        Ok(records) => {
            let others = siblings_of(&crate::devices::devices_in(&records), Some(&me));
            let siblings = if others.is_empty() { Siblings::NoneHeardYet } else { Siblings::Heard(others) };
            remember_siblings(&root, &siblings);
            siblings
        }
        // An owed carry decides it without the records.
        Err(_) if !m.web_era_carried => Siblings::Heard(Vec::new()),
        Err(_) => return None,
    };
    let facts = line_facts(&root, Some(&me), siblings);
    let policy = retirement();
    let decision = old_line_wanted(&facts, &policy, &MARKER_SPEC);
    // Listening: this round's reachable 0.6 rounds count toward the window.
    if decision == Decision::Wanted(Why::Listening) {
        let rounds = crate::conductor::supervisor().reachable_rounds(Line::V06);
        if let Err(e) = LISTEN.note(&root, &MARKER_SPEC, rounds, policy.alone_rounds, now_ms()) {
            log::debug!("[move] the listen window was not updated: {}", e);
        }
    }
    Some(decision)
}

/// Why the 0.6 line is or is not wanted, in the words the log uses when it
/// attaches, skips or retires the line.
pub fn why_06(decision: &flowsta_hc_lines::policy::Decision) -> String {
    use flowsta_hc_lines::policy::{Decision, Why};
    let (Decision::Wanted(why) | Decision::NotWanted(why)) = decision;
    match why {
        Why::NotMoved => "this identity's records have not moved to 0.7 yet".into(),
        Why::Owed(kind) if kind == "web_era" => "the signatures of the web account this identity came from are not carried to 0.7 yet".into(),
        Why::Owed(kind) => format!("{} is still to be carried to 0.7", kind),
        Why::SiblingOnOld(device) => format!("another device of this identity ({}) is still on 0.6", device.chars().take(8).collect::<String>()),
        Why::Listening => "restored, and no other device of this identity heard from yet".into(),
        Why::NotCarried => "the one-time check that everything on 0.6 was carried to 0.7 has not run yet".into(),
        Why::Born => "this identity was born on 0.7".into(),
        Why::Alone => "restored, and no other device heard from while the listen window was open".into(),
        Why::NeverShared => "this identity never had another device, and nothing is left on 0.6".into(),
        Why::NothingLeft => "nothing of this identity is left on the 0.6 line and no device reads it there".into(),
        Why::Fresh => "a new identity, nothing on 0.6".into(),
    }
}

/// The listen window (decided 10-30): a restored identity that hears from
/// no other device keeps its 0.6 line for 14 days AND 30 rounds in which a
/// 0.6 rendezvous answered, then calls itself alone (Vault 1.7.0 listened
/// forever). A debug build takes `VAULT_TEST_ALONE_WINDOW=<secs>,<rounds>`
/// (the harness's short window); a release build never reads it.
pub(crate) fn retirement() -> flowsta_hc_lines::policy::RetirementPolicy {
    #[cfg(debug_assertions)]
    if let Some(p) = test_alone_window(std::env::var("VAULT_TEST_ALONE_WINDOW").ok().as_deref()) {
        return p;
    }
    flowsta_hc_lines::policy::RetirementPolicy { alone_after: Some(std::time::Duration::from_secs(14 * 24 * 60 * 60)), alone_rounds: 30 }
}

#[cfg(debug_assertions)]
fn test_alone_window(v: Option<&str>) -> Option<flowsta_hc_lines::policy::RetirementPolicy> {
    let (secs, rounds) = v?.split_once(',')?;
    Some(flowsta_hc_lines::policy::RetirementPolicy { alone_after: Some(std::time::Duration::from_secs(secs.trim().parse().ok()?)), alone_rounds: rounds.trim().parse().ok()? })
}

/// The reachable rounds a listening identity has spent alone, counted into
/// its marker each devices round.
static LISTEN: flowsta_hc_lines::marker::ListenTally = flowsta_hc_lines::marker::ListenTally::new();

/// Stop the 0.6 line in-session once nothing wants it (the devices round
/// decided so): between passes, cleanly, the decision kept in the marker.
/// Returns whether it stopped it.
pub async fn retire_06_now(state: &Arc<AppState>) -> bool {
    PASSES.retire_previous(state, &state.identity_root(), crate::conductor::supervisor()).await
}

/// The other devices as the last start or devices round read them, for
/// the identity they were read for: what a write asks, so that no write
/// reads the device records.
static HEARD: Mutex<Option<(PathBuf, flowsta_hc_lines::policy::Siblings)>> = Mutex::new(None);

pub(crate) fn remember_siblings(root: &Path, siblings: &flowsta_hc_lines::policy::Siblings) {
    *HEARD.lock().unwrap() = Some((root.to_path_buf(), siblings.clone()));
}

/// Whether the last start or devices round heard from another device of
/// this identity.
pub(crate) fn heard_another_device(root: &Path) -> bool {
    use flowsta_hc_lines::policy::Siblings;
    matches!(HEARD.lock().unwrap().as_ref(), Some((r, Siblings::Heard(others))) if r == root && !others.is_empty())
}

/// How long after an unlock a wanted 0.6 line waits for this device's
/// records to arrive on 0.7 (decided 11-02).
pub(crate) const ARRIVAL_HOLD: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// Whether the devices round holds a wanted 0.6 line back: in the first
/// minutes of an unlock, while this device has heard from no other device
/// or its records are still arriving (more than the last round saw). A 0.6
/// start during that arrival starved the rounds that bring the records: a
/// device re-added by phrase waited ~4 and ~8 minutes in the runs whose 0.6
/// line started first, ~90 s in the one whose records came first.
pub(crate) fn hold_06_for_arrival(heard_another: bool, held_now: usize, held_last: Option<usize>, since_unlock: std::time::Duration) -> bool {
    since_unlock < ARRIVAL_HOLD && (!heard_another || held_last.map_or(true, |last| held_now > last))
}

/// Whether a write on 0.7 goes to the running 0.6 line too: only while
/// another device is on 0.6 or a restored identity is still listening for
/// one (`write_targets`). Running for anything else (a carry owed, a pass
/// not yet complete), it gets no copies. Before this session has read the
/// device records: whenever the 0.6 line runs, as before.
pub(crate) fn mirror_to_06_now(state: &AppState) -> bool {
    use flowsta_hc_lines::policy::write_targets;
    let root = state.identity_root();
    let running = crate::hc::line_ports(state, Line::V06).is_ok();
    let heard = HEARD.lock().unwrap().as_ref().filter(|(r, _)| r == &root).map(|(_, s)| s.clone());
    let Some(siblings) = heard else { return running };
    let me = crate::paths::install_id(&state.data_dir);
    let facts = line_facts(&root, me.as_deref(), siblings);
    write_targets(&facts, &retirement(), running, &MARKER_SPEC).mirror == Some(Line::V06)
}

/// The other devices the 0.6 decision weighs: unremoved, not this one, each
/// on 0.7 or, whatever else its record says (as 1.7.0 read it), on 0.6.
pub(crate) fn siblings_of<'a>(devices: impl IntoIterator<Item = &'a crate::devices::DeviceRecord>, me: Option<&str>) -> Vec<flowsta_hc_lines::policy::Sibling> {
    devices
        .into_iter()
        .filter(|d| d.removed_at.is_none() && me.map(|me| d.install_id != me).unwrap_or(true))
        .map(|d| flowsta_hc_lines::policy::Sibling {
            device_id: d.install_id.clone(),
            generation: if d.generation == Line::V07.generation() { Line::V07 } else { Line::V06 }.generation().to_string(),
            removed: false,
        })
        .collect()
}

/// The facts flowsta-hc-lines decides the 0.6 line from. A marker the
/// library reads but this version cannot (no Vault fields) counts as
/// unreadable, so the 0.6 line stays wanted, as before; the web-era carry
/// is the one kind that can be owed. The 0.6 line holds data when its
/// conductor folder is there (a restored identity that never attached it
/// has none, so it has nothing to carry).
pub(crate) fn line_facts(root: &Path, own_install_id: Option<&str>, siblings: flowsta_hc_lines::policy::Siblings) -> flowsta_hc_lines::policy::Facts {
    use flowsta_hc_lines::marker::{Marker as LineMarker, MarkerRead};
    let typed = marker(root);
    let read = match LineMarker::load(root, &MARKER_SPEC) {
        MarkerRead::Present(_) if typed.is_none() => MarkerRead::Unreadable("not a Vault marker".into()),
        other => other,
    };
    let owed = match &typed {
        Some(m) if !m.web_era_carried => vec!["web_era".to_string()],
        _ => Vec::new(),
    };
    flowsta_hc_lines::policy::Facts {
        marker: read,
        old_line_data_present: crate::paths::conductor_dir(root).exists(),
        own_device_id: own_install_id.map(str::to_string),
        siblings,
        owed,
        now_ms: now_ms(),
    }
}

/// What one pass did (what `move_status` and `/status` show), from the
/// library's per-kind outcome.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct PassOutcome {
    pub reason: String,
    pub started_ms: u64,
    pub took_ms: u64,
    /// Newest versions per logical id on the 0.6 cell.
    pub private_06: usize,
    /// ...that the 0.7 cell already held at that version or newer.
    pub private_present: usize,
    /// ...written to the 0.7 cell this pass.
    pub private_written: usize,
    /// Every 0.6 version is on 0.7 (checked after the writes).
    pub private_complete: bool,
    /// Own signature records on the 0.6 cell.
    pub signatures_06: usize,
    pub signatures_carried: usize,
    pub revocations_carried: usize,
    pub thumbnails_carried: usize,
    pub signing_complete: bool,
    /// Records the web key this identity came from signed on 0.6 (a
    /// migrated account), and how many are on 0.7 after this pass.
    pub web_era_06: usize,
    pub web_era_carried: usize,
    pub web_era_complete: bool,
    /// This pass wrote the marker.
    pub flipped: bool,
    pub error: Option<String>,
    /// The pass did not run, and why.
    pub skipped: Option<String>,
}

/// The kinds the pass moves, by the names its errors use.
const PRIVATE: &str = "private records";
const SIGNATURES: &str = "signatures";
const WEB_ERA: &str = "web-era signatures";
const REVOCATIONS: &str = "revocations";
const THUMBNAILS: &str = "thumbnails";

impl From<&lines_pass::PassOutcome> for PassOutcome {
    fn from(o: &lines_pass::PassOutcome) -> Self {
        let kind = |name: &str| o.kind(name).cloned().unwrap_or_default();
        let (private, signing, web_era) = (kind(PRIVATE), kind(SIGNATURES), kind(WEB_ERA));
        PassOutcome {
            reason: o.reason.clone(),
            started_ms: o.started_ms,
            took_ms: o.took_ms,
            private_06: private.total,
            private_present: private.present,
            private_written: private.written,
            private_complete: private.complete,
            signatures_06: signing.total,
            signatures_carried: signing.written,
            revocations_carried: signing.detail(REVOCATIONS),
            thumbnails_carried: signing.detail(THUMBNAILS),
            signing_complete: signing.complete,
            web_era_06: web_era.total,
            web_era_carried: web_era.written,
            web_era_complete: web_era.complete,
            flipped: o.flipped,
            error: o.error.clone(),
            skipped: o.skipped.clone(),
        }
    }
}

/// The pass: flowsta-hc-lines' runner with the Vault's kinds. One private
/// unit (the private records, when this identity has a private cell); the
/// own signatures carried before the flip and holding it; the web key's
/// signatures carried until done, never holding it.
static PASSES: std::sync::LazyLock<PassRunner<AppState>> = std::sync::LazyLock::new(|| {
    PassRunner::new(
        MARKER_SPEC,
        Arc::new(PrivateUnit),
        vec![OwnKind::Versioned(Arc::new(SealedRecords))],
        vec![Arc::new(OwnSignatures), Arc::new(WebEra)],
        Arc::new(VaultFlip),
    )
});

/// What the Identity page and `/status` say about the move.
#[derive(Serialize, Clone, Debug)]
pub struct MoveStatus {
    pub moved: bool,
    pub marker: Option<Marker>,
    pub running: bool,
    pub last_pass: Option<PassOutcome>,
    pub line: Line,
}

pub fn status(state: &AppState) -> MoveStatus {
    let root = state.identity_root();
    let pass = PASSES.status(&root);
    MoveStatus {
        moved: moved(&root),
        marker: marker(&root),
        running: pass.running,
        last_pass: pass.last.as_ref().map(PassOutcome::from),
        line: crate::hc::active_line(state),
    }
}

#[tauri::command]
pub fn move_status(state: tauri::State<'_, Arc<AppState>>) -> MoveStatus {
    status(&state)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Run a pass in the background unless one is running or a line is not up.
/// Called when a line comes up and from every devices round.
pub fn schedule_pass(state: Arc<AppState>, reason: &'static str) {
    let root = state.identity_root();
    let Some(claim) = PASSES.claim(&state, &root) else { return };
    tauri::async_runtime::spawn(async move {
        let outcome = pass(&state, &root, reason).await;
        claim.finished(outcome);
    });
}

/// The pass itself; see the module doc. Never fails the caller: the
/// outcome carries the error.
pub async fn run_pass(state: &Arc<AppState>, reason: &str) -> PassOutcome {
    PassOutcome::from(&pass(state, &state.identity_root(), reason).await)
}

async fn pass(state: &Arc<AppState>, root: &Path, reason: &str) -> lines_pass::PassOutcome {
    let outcome = PASSES.run(state, root, reason).await;
    if outcome.skipped.is_none() {
        if let Some(e) = outcome.kind(WEB_ERA).and_then(|k| k.error.as_deref()) {
            // Not fatal to the pass: the own records and the flip stand.
            log::info!("[move] web-era signatures not carried this pass ({}): {}", reason, e.chars().take(160).collect::<String>());
        }
        finish(root, &PassOutcome::from(&outcome));
    }
    outcome
}

#[async_trait::async_trait]
impl PassApp for AppState {
    fn line_up(&self, line: Line) -> bool {
        crate::hc::line_ports(self, line).is_ok()
    }
    fn blocked(&self) -> Option<String> {
        self.vault_config.lock().unwrap().is_none().then(|| "the Vault is locked".to_string())
    }
    /// The other devices from the device records this device holds. An
    /// identity without a private cell has none (device records live there).
    async fn siblings(state: &Arc<AppState>, _root: &Path) -> Option<flowsta_hc_lines::policy::Siblings> {
        if !has_private_cell(state) {
            return Some(flowsta_hc_lines::policy::Siblings::Heard(Vec::new()));
        }
        let me = crate::paths::install_id(&state.data_dir).unwrap_or_default();
        let records = crate::sealed::sealed_list_inner(state).await.ok()?;
        Some(flowsta_hc_lines::policy::Siblings::Heard(siblings_of(&crate::devices::devices_in(&records), Some(&me))))
    }
}

/// A private cell on both lines exists only for a device-hosted identity
/// that holds its private-network seed and data key.
fn has_private_cell(state: &AppState) -> bool {
    state
        .vault_config
        .lock()
        .unwrap()
        .as_ref()
        .map(|c| c.hosting_model.as_deref() == Some("device-hosted") && c.private_network_seed.is_some() && c.data_key.is_some())
        .unwrap_or(false)
}

/// The private records move as one unit, when the identity has a private
/// cell (`has_private_cell`). An identity from before 1.6.0 whose owner
/// never re-entered the phrase has none, on either line, and a
/// custodial-linked vault's records cross with the account: nothing private
/// to move; the signatures still are.
struct PrivateUnit;

#[async_trait::async_trait]
impl CopyUnits<AppState> for PrivateUnit {
    async fn units(&self, cx: &PassCx<'_, AppState>) -> Result<Vec<CopyUnit>, HookError> {
        Ok(if has_private_cell(cx.app) { vec![CopyUnit { id: "private".into() }] } else { vec![] })
    }
}

/// The private records, by logical id and version time.
struct SealedRecords;

fn version_of(v: &StoredVersion) -> Result<Version, HookError> {
    use flowsta_hc_lines::Versioned;
    Ok(Version {
        logical_id: v.logical_id(),
        version_time: v.version_time(),
        created_at: v.created_at(),
        deleted: v.deleted(),
        action_hash: v.action_hash.clone(),
        body: rmp_serde::to_vec_named(&v.payload)?,
    })
}

#[async_trait::async_trait]
impl VersionedKind<AppState> for SealedRecords {
    fn name(&self) -> &'static str {
        PRIVATE
    }
    async fn versions(&self, cx: &PassCx<'_, AppState>, line: Line, _unit: &CopyUnit) -> Result<Vec<Version>, HookError> {
        crate::sealed::sealed_versions_on(cx.app, line).await?.iter().map(version_of).collect()
    }
    async fn write(&self, cx: &PassCx<'_, AppState>, line: Line, _unit: &CopyUnit, v: &Version, supersedes: Option<&[u8]>) -> Result<Vec<u8>, HookError> {
        let stored = StoredVersion { action_hash: v.action_hash.clone(), payload: rmp_serde::from_slice(&v.body)? };
        let _one_write_at_a_time = cx.app.commit_serial.lock().await;
        let hash = crate::sealed::sealed_store_spec_as(
            cx.app,
            line,
            spec_of(&stored),
            supersedes.filter(|h| h.len() == 39).map(|h| holochain_types::prelude::ActionHash::from_raw_39(h.to_vec())),
            stored.payload.device.clone(),
        )
        .await?;
        Ok(hex::decode(&hash).unwrap_or_default())
    }
    fn forget_cache(&self, _cx: &PassCx<'_, AppState>) {
        crate::sealed::forget_recent_versions();
    }
}

/// The person's own signatures, with their revocations and thumbnails, by
/// `carry_*` (idempotent by the old action hash). Once: nothing new lands
/// on this device's 0.6 cell after the flip, its writes go to 0.7.
struct OwnSignatures;

#[async_trait::async_trait]
impl CarriedRecords<AppState> for OwnSignatures {
    fn name(&self) -> &'static str {
        SIGNATURES
    }
    fn blocks_flip(&self) -> bool {
        true
    }
    fn only_before_flip(&self) -> bool {
        true
    }
    async fn carry(&self, cx: &PassCx<'_, AppState>, report: &mut CarryReport) -> Result<Carried, HookError> {
        let (c06, r06) = match crate::signing_07::signing_client(cx.app, Line::V06).await {
            Ok(c) => c,
            Err(e) if e.contains("not installed") => return Ok(Carried::Nothing),
            Err(e) => return Err(e.into()),
        };
        let (c07, r07) = crate::signing_07::signing_client(cx.app, Line::V07).await?;
        let own = crate::signing_07::own_records_06(&c06, &r06).await?;
        report.total = own.len();
        for (record, _entry) in &own {
            let on_07 = crate::signing_07::carry_signature(&c07, &r07, record).await?;
            report.carried += 1;
            let signer = [record.author.as_slice()];
            for rev in crate::signing_07::revocations_06(&c06, &r06, &record.action_hash).await? {
                if !crate::signing_07::written_by(&rev.record, &signer) {
                    continue;
                }
                crate::signing_07::carry_revocation(&c07, &r07, &on_07, &rev).await?;
                report.add(REVOCATIONS, 1);
            }
            let thumb = crate::signing_07::thumbnail_06(&c06, &r06, &record.action_hash).await?;
            if let Some(thumb) = thumb.filter(|t| crate::signing_07::written_by(&t.record, &signer)) {
                crate::signing_07::carry_thumbnail(&c07, &r07, &on_07, &thumb).await?;
                report.add(THUMBNAILS, 1);
            }
        }
        Ok(Carried::Ran)
    }
}

/// The records the web key this identity came from signed on the 0.6
/// network (a migrated account), carried to 0.7 with their revocations and
/// thumbnails, this device as witness; the originals stay where they are.
/// Idempotent per witness (the DNA); two devices carrying the same record
/// are one record at read time (`signing_07::merge_own`, the API's dedupe).
/// Does not hold up the flip: the 0.6 line keeps running until this is
/// done, and it runs again every pass until then.
struct WebEra;

#[async_trait::async_trait]
impl CarriedRecords<AppState> for WebEra {
    fn name(&self) -> &'static str {
        WEB_ERA
    }
    fn blocks_flip(&self) -> bool {
        false
    }
    async fn carry(&self, cx: &PassCx<'_, AppState>, report: &mut CarryReport) -> Result<Carried, HookError> {
        let web_key = cx.app.linked_web_agent_key.lock().unwrap().clone();
        let done_before = marker(cx.root).map(|m| m.web_era_carried).unwrap_or(false);
        let Some(web_key_b64) = web_key.filter(|_| !done_before) else { return Ok(Carried::Nothing) };
        let raw = crate::commands::base64_standard_decode(&web_key_b64).map_err(|_| "the cached web key does not decode".to_string())?;
        if raw.len() != 39 {
            return Err(format!("the cached web key is {} bytes, expected 39", raw.len()).into());
        }
        let web_key = holochain_types::prelude::AgentPubKey::from_raw_39(raw);
        // No 0.6 signing cell here: nothing to read the web key's records from.
        let (c06, r06) = crate::signing_07::signing_client(cx.app, Line::V06).await?;
        let (c07, r07) = crate::signing_07::signing_client(cx.app, Line::V07).await?;
        let theirs = crate::signing_07::records_for_agent_06(&c06, &r06, &web_key).await?;
        let this_device = crate::signing_07::signing_agent_06(cx.app).await?;
        report.total = theirs.len();
        for (record, _entry) in &theirs {
            let on_07 = crate::signing_07::carry_signature(&c07, &r07, record).await?;
            report.carried += 1;
            for rev in crate::signing_07::revocations_network_06(&c06, &r06, &record.action_hash).await? {
                if !crate::signing_07::written_by(&rev.record, &[record.author.as_slice()]) {
                    continue;
                }
                crate::signing_07::carry_revocation(&c07, &r07, &on_07, &rev).await?;
            }
            let thumb = crate::signing_07::thumbnail_06(&c06, &r06, &record.action_hash).await?;
            if let Some(thumb) = thumb.filter(|t| crate::signing_07::written_by(&t.record, &[record.author.as_slice(), this_device.as_slice()])) {
                crate::signing_07::carry_thumbnail(&c07, &r07, &on_07, &thumb).await?;
            }
        }
        Ok(Carried::Ran)
    }
    fn mark_complete(&self, m: &mut flowsta_hc_lines::marker::Marker, report: &CarryReport) -> bool {
        m.app.insert("web_era_carried".into(), serde_json::Value::from(true));
        m.app.insert("web_era_signatures".into(), serde_json::Value::from(report.carried));
        true
    }
}

/// The flip: the marker carries the counts Vault 1.7.0 requires, then this
/// device says it moved.
struct VaultFlip;

/// The Vault's own keys in a new marker (the counts, for the words; 1.7.0
/// requires them). The line fields are the library's.
fn flip_fields(out: &PassOutcome) -> serde_json::Map<String, serde_json::Value> {
    let serde_json::Value::Object(map) = serde_json::json!({
        "vault_version": env!("CARGO_PKG_VERSION"),
        "private_records": out.private_06,
        "signatures": out.signatures_06,
        "revocations": out.revocations_carried,
        "thumbnails": out.thumbnails_carried,
        "web_era_carried": out.web_era_complete,
        "web_era_signatures": out.web_era_carried,
    }) else {
        unreachable!("an object")
    };
    map
}

#[async_trait::async_trait]
impl FlipHook<AppState> for VaultFlip {
    fn marker_fields(&self, outcome: &lines_pass::PassOutcome) -> serde_json::Map<String, serde_json::Value> {
        flip_fields(&PassOutcome::from(outcome))
    }
    async fn flipped(&self, cx: &PassCx<'_, AppState>, _marker: &flowsta_hc_lines::marker::Marker, outcome: &lines_pass::PassOutcome) {
        let out = PassOutcome::from(outcome);
        crate::sealed::forget_recent_versions();
        crate::devices::announce_again();
        crate::commands::own_record_due();
        // One entry per device, since every device does its own move and
        // the feed is shared: the device that wrote records says what it
        // synced; one that found them there says so, without counts that
        // read as "this device lost six".
        let detail = if out.private_written > 0 || out.signatures_carried > 0 {
            format!(
                "{} record{} and {} signature{} synced",
                out.private_06, if out.private_06 == 1 { "" } else { "s" },
                out.signatures_carried, if out.signatures_carried == 1 { "" } else { "s" }
            )
        } else {
            "Everything was already synced".to_string()
        };
        cx.app.activity.record("records_moved", "Your Vault synced to the new network", Some(detail), None, None);
    }
}

fn finish(root: &Path, out: &PassOutcome) {
    let id: String = root.file_name().and_then(|n| n.to_str()).unwrap_or("?").chars().take(8).collect();
    match (&out.error, out.flipped) {
        (Some(e), _) => log::warn!(
            "[move] identity {}: pass stopped after {} s ({}): private {}/{} ({} written), signatures {}/{} - {}",
            id, out.took_ms / 1000, out.reason, out.private_present + out.private_written, out.private_06, out.private_written,
            out.signatures_carried, out.signatures_06, e
        ),
        (None, true) => log::info!(
            "[move] identity {}: MOVED to the 0.7 line in {} s - private {}/{} ({} written this pass), signatures {}/{}, revocations {}, thumbnails {}, web-era {}/{}{}",
            id, out.took_ms / 1000, out.private_present + out.private_written, out.private_06, out.private_written,
            out.signatures_carried, out.signatures_06, out.revocations_carried, out.thumbnails_carried,
            out.web_era_carried, out.web_era_06, if out.web_era_complete { "" } else { " (not complete yet)" }
        ),
        (None, false) if out.private_written > 0 || out.signatures_carried > 0 || out.web_era_carried > 0 => log::info!(
            "[move] identity {}: pass ({}) in {} s - private {}/{} ({} written), signatures {}/{}, web-era {}/{}{}",
            id, out.reason, out.took_ms / 1000, out.private_present + out.private_written, out.private_06, out.private_written,
            out.signatures_carried, out.signatures_06, out.web_era_carried, out.web_era_06,
            if out.private_complete && out.signing_complete && out.web_era_complete { "" } else { " - not complete yet" }
        ),
        _ => log::debug!("[move] identity {}: pass ({}) found nothing to carry", id, out.reason),
    }
}

/// One stored version as a write to the other line: the same logical id,
/// times, body, refs, device and deletion flag.
fn spec_of(v: &StoredVersion) -> StoreSpec {
    let p = &v.payload;
    StoreSpec {
        entry_type: p.entry_type.clone(),
        body: if p.deleted { serde_json::Value::Null } else { rmp_serde::from_slice(&p.body).unwrap_or(serde_json::Value::Null) },
        refs: p.refs.clone(),
        created_at: p.created_at,
        id: Some(p.logical_id()),
        updated_at: Some(p.version_time()),
        deleted: p.deleted,
    }
}

/// Which 0.6 winners the 0.7 cell lacks (no version, or an older one), in
/// creation order, each with the 0.7 version it supersedes.
pub(crate) fn missing_on_07<'a>(
    winners_06: &'a [StoredVersion],
    held_07: &std::collections::HashMap<String, StoredVersion>,
) -> Vec<(&'a StoredVersion, Option<Vec<u8>>)> {
    flowsta_hc_lines::missing_on(winners_06, held_07)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sealed::{latest_versions, SealedPayload, SEALED_PAYLOAD_V2};

    /// The 0.6 line waits while a device's records arrive, at most 5 minutes.
    #[test]
    fn a_wanted_06_line_waits_for_the_records_to_land() {
        let s = std::time::Duration::from_secs;
        // Nobody heard yet (a re-added device's first rounds): held back.
        assert!(hold_06_for_arrival(false, 0, None, s(30)));
        assert!(hold_06_for_arrival(false, 1, Some(1), s(150)));
        // Heard, and the records still coming in: held back one more round.
        assert!(hold_06_for_arrival(true, 0, None, s(30)));
        assert!(hold_06_for_arrival(true, 23, Some(4), s(90)));
        // Heard, and nothing new since the last round: attached.
        assert!(!hold_06_for_arrival(true, 23, Some(23), s(150)));
        // Five minutes on, whatever has arrived (a household all on 1.6.1).
        assert!(!hold_06_for_arrival(false, 1, Some(1), s(300)));
        assert!(!hold_06_for_arrival(true, 30, Some(12), s(301)));
    }

    fn version(id: &str, time: u64, hash: u8) -> StoredVersion {
        StoredVersion {
            action_hash: vec![hash; 39],
            payload: SealedPayload {
                v: SEALED_PAYLOAD_V2,
                entry_type: "login_activity".into(),
                created_at: time,
                body: rmp_serde::to_vec_named(&serde_json::json!({ "n": 1 })).unwrap(),
                refs: vec![],
                id: Some(id.into()),
                updated_at: Some(time),
                device: Some("dev-a".into()),
                deleted: false,
            },
        }
    }

    #[test]
    fn only_what_the_destination_lacks_is_written_oldest_first() {
        let winners_06 = vec![version("c", 3000, 3), version("a", 1000, 1), version("b", 2000, 2)];
        let mut held_07 = std::collections::HashMap::new();
        held_07.insert("b".to_string(), version("b", 2000, 22)); // same version: present
        held_07.insert("c".to_string(), version("c", 2500, 33)); // older: superseded
        let missing = missing_on_07(&winners_06, &held_07);
        let ids: Vec<&str> = missing.iter().map(|(v, _)| v.payload.id.as_deref().unwrap()).collect();
        assert_eq!(ids, vec!["a", "c"]);
        assert_eq!(missing[0].1, None);
        assert_eq!(missing[1].1, Some(vec![33u8; 39]));
        // Nothing missing = complete.
        held_07.insert("a".to_string(), version("a", 1000, 11));
        held_07.insert("c".to_string(), version("c", 3000, 34));
        assert!(missing_on_07(&winners_06, &held_07).is_empty());
    }

    #[test]
    fn a_newer_version_on_the_destination_is_never_overwritten() {
        let winners_06 = vec![version("a", 1000, 1)];
        let mut held_07 = std::collections::HashMap::new();
        held_07.insert("a".to_string(), version("a", 5000, 11));
        assert!(missing_on_07(&winners_06, &held_07).is_empty());
    }

    #[test]
    fn the_flip_marker_reads_as_the_vaults_own() {
        // The library writes the line fields; the Vault's keys come from
        // `flip_fields`. Together they are the marker 1.7.0 reads.
        let dir = tempfile::tempdir().unwrap();
        let out = PassOutcome {
            private_06: 4,
            signatures_06: 2,
            signatures_carried: 2,
            revocations_carried: 1,
            thumbnails_carried: 1,
            web_era_complete: true,
            web_era_carried: 3,
            ..Default::default()
        };
        let mut m = flowsta_hc_lines::marker::Marker::new(&MARKER_SPEC, 7);
        m.old_line_needed = Some(true);
        m.app.extend(flip_fields(&out));
        m.save(dir.path(), &MARKER_SPEC).unwrap();
        let read = marker(dir.path()).expect("every field 1.7.0 requires");
        assert_eq!(
            (read.private_records, read.signatures, read.revocations, read.thumbnails, read.web_era_carried, read.web_era_signatures),
            (4, 2, 1, 1, true, 3)
        );
        assert_eq!((read.moved_at_ms, read.born, read.restored, read.line_06_needed), (7, false, false, Some(true)));
        assert!(moved(dir.path()));
    }

    #[test]
    fn the_outcome_reads_the_kinds_by_name() {
        use lines_pass::KindOutcome;
        let lib = lines_pass::PassOutcome {
            reason: "devices round".into(),
            kinds: vec![
                KindOutcome { name: PRIVATE, total: 5, present: 3, written: 2, complete: true, ..Default::default() },
                KindOutcome { name: SIGNATURES, total: 2, written: 1, details: vec![(REVOCATIONS, 1)], ..Default::default() },
            ],
            error: Some("signatures: gone".into()),
            ..Default::default()
        };
        let out = PassOutcome::from(&lib);
        assert_eq!((out.private_06, out.private_present, out.private_written, out.private_complete), (5, 3, 2, true));
        assert_eq!((out.signatures_06, out.signatures_carried, out.revocations_carried, out.thumbnails_carried, out.signing_complete), (2, 1, 1, 0, false));
        // The pass stopped before the web era: not complete, nothing counted.
        assert_eq!((out.web_era_06, out.web_era_complete), (0, false));
        assert_eq!(out.error.as_deref(), Some("signatures: gone"));
    }

    #[test]
    fn the_spec_keeps_the_record_as_it_was() {
        let mut v = version("a", 1000, 1);
        v.payload.deleted = true;
        let spec = spec_of(&v);
        assert_eq!(spec.id.as_deref(), Some("a"));
        assert_eq!(spec.created_at, 1000);
        assert_eq!(spec.updated_at, Some(1000));
        assert!(spec.deleted);
        assert!(spec.body.is_null());
        let live = spec_of(&version("b", 2000, 2));
        assert_eq!(live.body, serde_json::json!({ "n": 1 }));
    }

    // ── Live: a 0.6 conductor and a 0.7 conductor, the bundled binaries ──
    //
    // cargo test --lib move_07::tests::live -- --ignored --nocapture --test-threads=1

    struct LivePair {
        state: Arc<AppState>,
        children: Vec<std::process::Child>,
        lairs: Vec<crate::process_ext::SidecarChild>,
        dir: PathBuf,
    }
    impl Drop for LivePair {
        fn drop(&mut self) {
            for c in &mut self.children {
                let _ = c.kill();
                let _ = c.wait();
            }
            for l in &mut self.lairs {
                let _ = l.kill();
                let _ = l.wait();
            }
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn manifest_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    fn start_conductor(dir: &Path, binary: &str, config: &str) -> std::process::Child {
        use std::io::Write;
        let binary = manifest_dir().join("binaries").join(binary);
        assert!(binary.exists(), "the bundled conductor binary {} is needed for this test", binary.display());
        std::fs::create_dir_all(dir.join("data")).unwrap();
        std::fs::create_dir_all(dir.join("ks")).unwrap();
        let config_path = dir.join("conductor-config.yaml");
        std::fs::write(&config_path, config).unwrap();
        let mut child = std::process::Command::new(&binary)
            .arg("--piped")
            .arg("-c")
            .arg(&config_path)
            .stdin(std::process::Stdio::piped())
            .stdout(std::fs::File::create(dir.join("holochain.log")).unwrap())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("start the conductor");
        child.stdin.take().unwrap().write_all(b"live-test\n").unwrap();
        child
    }

    /// One identity's two lines on this machine, as the Vault runs them:
    /// the real lair sidecars with ONE seed imported into both (the same
    /// agent key on both lines), the 0.6 conductor with private v2.0 +
    /// signing v1.4, the 0.7 conductor with private v2.1 + signing v1.5.
    async fn live_pair(name: &str, admin_06: u16, admin_07: u16, seed: &str, conductor_seed: &[u8; 32], config: &crate::vault::VaultConfig) -> LivePair {
        let auth = std::fs::read_to_string(manifest_dir().join("../scripts/run-test-instance.sh"))
            .ok()
            .and_then(|t| t.split("FLOWSTA_AUTH_MATERIAL=").nth(1).map(|r| r.split_whitespace().next().unwrap_or("").to_string()))
            .unwrap_or_default();
        // Short paths: the key stores' socket paths have a length limit.
        let dir = PathBuf::from(format!("/tmp/fvmv-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pass = "live-test";
        let origin = crate::conductor::node_origin_for_tests();
        let resources = manifest_dir().join("resources");
        let tag = "live-device-key";

        // The 0.6 key store, the seed imported.
        let lair_06 = dir.join("l6");
        let (mut lair_child_06, url_06) = crate::lair::start_lair_process_with(&lair_06, pass, "vault-lair-keystore").expect("start lair 0.6");
        crate::lair::wait_for_lair_socket(&url_06, 15, &mut lair_child_06, &lair_06).await.expect("lair 0.6 socket");
        let key_06 = {
            let client = crate::lair::connect_to_lair(&url_06, pass).await.expect("connect lair 0.6");
            crate::lair::import_seed_to_lair(&client, conductor_seed, tag).await.expect("import seed 0.6")
        };
        // The 0.7 key store, the same seed: the same key.
        let lair_07 = dir.join("l7");
        let (mut lair_child_07, url_07) = crate::lair::start_lair_process_with(&lair_07, pass, "vault-lair-keystore-07").expect("start lair 0.7");
        crate::lair::wait_for_lair_socket(&url_07, 15, &mut lair_child_07, &lair_07).await.expect("lair 0.7 socket");
        let key_07 = {
            let client = crate::lair::connect_to_lair_07(&url_07, pass).await.expect("connect lair 0.7");
            crate::lair::import_seed_to_lair_07(&client, conductor_seed, tag).await.expect("import seed 0.7")
        };
        assert_eq!(key_06, key_07, "one seed, one key on both lines");

        let d06 = dir.join("06");
        let d07 = dir.join("07");
        let c06 = start_conductor(
            &d06,
            "vault-holochain-x86_64-unknown-linux-gnu",
            &format!(
                "data_root_path: '{d}/data'\nkeystore:\n  type: lair_server\n  connection_url: '{u}'\nadmin_interfaces:\n- driver:\n    type: websocket\n    port: {p}\n    allowed_origins: '{o}'\nnetwork:\n  bootstrap_url: https://bootstrap-staging.flowsta.com\n  signal_url: wss://bootstrap-staging.flowsta.com\n  relay_url: https://bootstrap-staging.flowsta.com./\n  base64_auth_material_bootstrap: \"{a}\"\n  base64_auth_material_relay: \"{a}\"\n  request_timeout_s: 240\n",
                d = d06.display(), u = url_06.replace('\'', "''"), p = admin_06, o = origin, a = auth,
            ),
        );
        let c07 = start_conductor(
            &d07,
            "vault-holochain-07-x86_64-unknown-linux-gnu",
            &format!(
                "data_root_path: '{d}/data'\nkeystore:\n  type: lair_server\n  connection_url: '{u}'\nadmin_interfaces:\n- driver:\n    type: websocket\n    port: {p}\n    allowed_origins: '{o}'\nnetwork:\n  bootstrap_url: https://bootstrap-staging-7.flowsta.com\n  relay_url: https://bootstrap-staging-7.flowsta.com./\n  base64_auth_material_bootstrap: \"{a}\"\n  base64_auth_material_relay: \"{a}\"\n  request_timeout_s: 240\ndb_sync_level: Normal\n",
                d = d07.display(), u = url_07.replace('\'', "''"), p = admin_07, o = origin, a = auth,
            ),
        );

        // 0.6: private v2.0 + signing v1.4 under the key.
        let app_06 = {
            use holochain_client::{AdminWebsocket, InstallAppPayload};
            let mut admin = None;
            for _ in 0..60 {
                if let Ok(ws) = AdminWebsocket::connect(format!("localhost:{}", admin_06), Some(crate::conductor::node_origin())).await {
                    admin = Some(ws);
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
            let admin = admin.expect("the 0.6 admin interface");
            let key = holochain_types::prelude::AgentPubKey::from_raw_32(key_06.to_vec());
            for (app_id, file, seed) in [
                (crate::dna::private_v2_app_id(), "flowsta_private_v2_0_happ.happ", Some(seed.to_string())),
                (crate::signing_07::signing_app_id(Line::V06), "flowsta_signing_v1_4_happ.happ", None),
            ] {
                admin
                    .install_app(InstallAppPayload {
                        source: holochain_types::prelude::AppBundleSource::Path(resources.join(file)),
                        agent_key: Some(key.clone()),
                        installed_app_id: Some(app_id.clone()),
                        network_seed: seed,
                        roles_settings: None,
                        ignore_genesis_failure: false,
                    })
                    .await
                    .unwrap_or_else(|e| panic!("install {} on 0.6: {}", app_id, e));
                admin.enable_app(app_id).await.expect("enable (0.6)");
            }
            crate::dna::ensure_private_v2_coordinators(admin_06, &resources).await.expect("private coordinator rev");
            crate::dna::ensure_signing_coordinators(admin_06, &resources, &dir).await.expect("signing coordinator rev");
            crate::dna::setup_app_interface(admin_06).await.expect("0.6 app interface")
        };

        // 0.7: private v2.1 + signing v1.5 under the same key, the way the
        // Vault installs them.
        let app_07 = {
            use holochain_client_07::AdminWebsocket;
            let mut up = false;
            for _ in 0..60 {
                if AdminWebsocket::connect(format!("localhost:{}", admin_07), Some(crate::conductor::node_origin())).await.is_ok() {
                    up = true;
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
            assert!(up, "the 0.7 admin interface");
            let apps = crate::dna::install_dnas_07(admin_07, &resources, &key_07[..], Some(seed), true, false).await.expect("install the 0.7 apps");
            assert_eq!((apps.ids.len(), apps.new), (6, 6), "identity 1.5 and 1.6, signing 1.5, 1.6 and 1.7, private 2.1, all new");
            crate::dna::ensure_signing_coordinators_07(admin_07, &resources).await.expect("signing 1.5 coordinator rev");
            crate::dna::setup_app_interface_07(admin_07).await.expect("0.7 app interface")
        };

        let state = Arc::new(AppState::new(dir.join("vault")));
        std::fs::create_dir_all(state.identity_root()).unwrap();
        *state.vault_config.lock().unwrap() = Some(config.clone());
        *state.test_conductor_ports.lock().unwrap() = Some((admin_06, app_06));
        *state.test_conductor_ports_07.lock().unwrap() = Some((admin_07, app_07));
        // Calls are signed through each line's key store, as an unlocked Vault's are.
        crate::commands::note_key_store(&state, crate::hc::Line::V06, &url_06);
        crate::commands::note_key_store(&state, crate::hc::Line::V07, &url_07);
        *state.unlock_passphrase.lock().unwrap() = Some(lair_keystore_api::dependencies::sodoken::LockedArray::from(pass.as_bytes().to_vec()));
        LivePair { state, children: vec![c06, c07], lairs: vec![lair_child_06, lair_child_07], dir }
    }

    #[derive(Serialize)]
    struct RevokeInput {
        signature_action: holochain_types::prelude::ActionHash,
        reason: Option<String>,
    }

    #[derive(Serialize)]
    struct SignAndCreate {
        file_hash: Vec<u8>,
        signed_at: i64,
        intent: Option<String>,
        ai_generation: Option<String>,
        content_rights: Option<()>,
        integrity_report: Option<()>,
        perceptual_hash: Option<()>,
        supersedes: Option<holochain_types::prelude::ActionHash>,
        expires_at: Option<i64>,
        tags: Option<Vec<String>>,
        comment: Option<String>,
    }

    async fn sign_on_06(client: &crate::hc::AppClient, role: &str, byte: u8, signed_at: i64, supersedes: Option<Vec<u8>>) -> Vec<u8> {
        let input = rmp_serde::to_vec_named(&SignAndCreate {
            file_hash: vec![byte; 32],
            signed_at,
            intent: Some("Authorship".into()),
            ai_generation: None,
            content_rights: None,
            integrity_report: None,
            perceptual_hash: None,
            supersedes: supersedes.map(holochain_types::prelude::ActionHash::from_raw_39),
            expires_at: None,
            tags: None,
            comment: Some(format!("file {}", byte)),
        })
        .unwrap();
        let out = client.call(role, "signing", "sign_and_create", input).await.expect("sign_and_create");
        let h: holochain_types::prelude::ActionHash = rmp_serde::from_slice(&out).unwrap();
        h.get_raw_39().to_vec()
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "starts a real 0.6 conductor and a real 0.7 conductor"]
    async fn live_the_move_carries_records_and_signatures_and_flips_once() {
        let seed = format!("move-{}", hex::encode(crate::key_derivation::new_conductor_seed())[..16].to_string());
        let identity_public = crate::key_derivation::public_key_of_seed(&[27u8; 32]);
        let mut config: crate::vault::VaultConfig = serde_json::from_str(
            r#"{"agent_pub_key":"uhCAkTest","did":"did:flowsta:uhCAkTest","installed_app_ids":[],"created_at":1}"#,
        )
        .unwrap();
        config.data_key = Some(vec![35u8; 32]);
        config.hosting_model = Some("device-hosted".into());
        config.private_network_seed = Some(seed.clone());
        config.agent_pub_key_raw_b64 = Some(crate::key_derivation::base64_standard_encode(
            &crate::key_derivation::construct_agent_pub_key_bytes(&identity_public),
        ));
        // This device's conductor key: the seed both key stores hold. A fresh
        // key every run: the signing networks are the shared staging ones,
        // and a key reused across runs gets its earlier records gossiped back.
        let conductor_seed = crate::key_derivation::new_conductor_seed();
        config.conductor_seed = Some(conductor_seed.to_vec());
        let pair = live_pair("a", 46061, 46062, &seed, &conductor_seed, &config).await;
        let state = &pair.state;
        let root = state.identity_root();
        assert_eq!(crate::hc::active_line(state), Line::V06);

        // ── Before: the identity's life on 0.6 ──
        // Private records: a profile, forty log entries, an edit, a deletion,
        // and a record another device wrote (kept as that device's).
        let profile = crate::sealed::sealed_store_inner(state, "user_profile".into(), serde_json::json!({ "name": "first" }), vec![], 1_000).await.unwrap();
        for i in 0..40u64 {
            crate::sealed::sealed_store_inner(state, "login_activity".into(), serde_json::json!({ "n": i }), vec![], 2_000 + i).await.unwrap();
        }
        crate::sealed::sealed_replace_inner(state, &profile, "user_profile".into(), serde_json::json!({ "name": "edited" }), vec![], 1_000).await.unwrap();
        let gone = crate::sealed::sealed_store_inner(state, "dashboard_activity".into(), serde_json::json!({ "x": 1 }), vec![], 3_000).await.unwrap();
        crate::sealed::sealed_delete_inner(state, &gone).await.unwrap();
        crate::sealed::sealed_store_spec_as(
            state,
            Line::V06,
            StoreSpec { entry_type: "login_activity".into(), body: serde_json::json!({ "from": "b" }), refs: vec![], created_at: 4_000, id: None, updated_at: None, deleted: false },
            None,
            Some("device-b".into()),
        )
        .await
        .unwrap();
        crate::sealed::forget_recent_versions();
        let (winners_06, _) = latest_versions(crate::sealed::sealed_versions_on(state, Line::V06).await.unwrap());
        assert_eq!(winners_06.len(), 43, "profile, 40 logs, the deleted record (one logical id), device b's record");

        // Signatures: three, one superseding another, one revoked, one with a thumbnail.
        let (c06, r06) = crate::signing_07::signing_client(state, Line::V06).await.unwrap();
        let s1 = sign_on_06(&c06, &r06, 1, 10_000, None).await;
        let s2 = sign_on_06(&c06, &r06, 2, 20_000, Some(s1.clone())).await;
        let s3 = sign_on_06(&c06, &r06, 3, 30_000, None).await;
        c06.call(&r06, "signing", "revoke_signature", rmp_serde::to_vec_named(&RevokeInput { signature_action: holochain_types::prelude::ActionHash::from_raw_39(s3.clone()), reason: Some("wrong file".into()) }).unwrap())
            .await
            .expect("revoke on 0.6");
        #[derive(Serialize)]
        struct SetThumbnailInput {
            signature_action: holochain_types::prelude::ActionHash,
            thumbnail: String,
        }
        c06.call(&r06, "signing", "set_thumbnail", rmp_serde::to_vec_named(&SetThumbnailInput { signature_action: holochain_types::prelude::ActionHash::from_raw_39(s2.clone()), thumbnail: "data:image/png;base64,AAAA".into() }).unwrap())
            .await
            .expect("thumbnail on 0.6");

        // The web key this identity "migrated from": another agent on the
        // same 0.6 conductor, with its own signing v1.4 cell, two records
        // and a revocation - cached the way a migrated Vault caches it.
        let (web_key_b64, w1, w2) = {
            use holochain_client::{AdminWebsocket, InstallAppPayload};
            let (admin_06, app_06) = crate::hc::line_ports(state, Line::V06).unwrap();
            let admin = AdminWebsocket::connect(format!("localhost:{}", admin_06), Some(crate::conductor::node_origin())).await.unwrap();
            let web_key = admin.generate_agent_pub_key().await.unwrap();
            let app_id = "flowsta_signing_v1_4_web".to_string();
            admin
                .install_app(InstallAppPayload {
                    source: holochain_types::prelude::AppBundleSource::Path(manifest_dir().join("resources").join("flowsta_signing_v1_4_happ.happ")),
                    agent_key: Some(web_key.clone()),
                    installed_app_id: Some(app_id.clone()),
                    network_seed: None,
                    roles_settings: None,
                    ignore_genesis_failure: false,
                })
                .await
                .expect("the web key's signing cell");
            admin.enable_app(app_id.clone()).await.unwrap();
            let apps = admin.list_apps(None).await.unwrap();
            let app = apps.iter().find(|a| a.installed_app_id == app_id).unwrap();
            let (ws, role) = crate::commands::connect_signing_app_ws(state, &admin, app_06, app).await.expect("the web cell's client");
            let web = crate::hc::AppClient::V06(ws);
            let w1 = sign_on_06(&web, &role, 21, 50_000, None).await;
            let w2 = sign_on_06(&web, &role, 22, 60_000, None).await;
            web.call(&role, "signing", "revoke_signature", rmp_serde::to_vec_named(&RevokeInput { signature_action: holochain_types::prelude::ActionHash::from_raw_39(w2.clone()), reason: Some("web-era revocation".into()) }).unwrap())
                .await
                .expect("revoke on the web cell");
            (crate::key_derivation::base64_standard_encode(web_key.get_raw_39()), w1, w2)
        };
        *state.linked_web_agent_key.lock().unwrap() = Some(web_key_b64.clone());

        // ── The pass ──
        let started = std::time::Instant::now();
        let out = run_pass(state, "test").await;
        println!("first pass in {:?}: {:#?}", started.elapsed(), out);
        assert_eq!(out.error, None);
        assert_eq!(out.private_06, 43);
        assert_eq!(out.private_written, 43);
        assert!(out.private_complete);
        assert_eq!(out.signatures_06, 3);
        assert_eq!(out.signatures_carried, 3);
        assert_eq!(out.revocations_carried, 1);
        assert_eq!(out.thumbnails_carried, 1);
        assert!(out.signing_complete);
        assert!(out.flipped);
        assert!(moved(&root));
        // The web key's records are a network read on 0.6: a cold
        // conductor's first ones can take minutes, and the web era does not
        // hold up the flip. The devices round passes again each minute; so
        // does this.
        let mut web = out.clone();
        let web_started = std::time::Instant::now();
        while !web.web_era_complete {
            assert!(web_started.elapsed().as_secs() < 300, "the web key's records were not carried within 300 s: {:?}", web);
            println!("  the web-era carry not done yet ({} of {}), passing again", web.web_era_carried, web.web_era_06);
            web = run_pass(state, "devices round").await;
            assert_eq!(web.error, None);
        }
        assert_eq!((web.web_era_06, web.web_era_carried), (2, 2), "the web key's two records carried by this device");
        let m = marker(&root).unwrap();
        assert_eq!((m.private_records, m.signatures, m.revocations, m.thumbnails), (43, 3, 1, 1));
        assert!(m.web_era_carried && m.web_era_signatures == 2, "the marker records the web-era carry");
        let web_key = holochain_types::prelude::AgentPubKey::from_raw_39(crate::commands::base64_standard_decode(&web_key_b64).unwrap());
        // A network read with the 15 s budget the app gives it; the app's
        // signatures page retries, so does this.
        let mut web_on_07 = Vec::new();
        let read_started = std::time::Instant::now();
        loop {
            match crate::signing_07::linked_signatures(state, &[web_key.clone()]).await {
                Ok(list) if list.len() == 2 => { web_on_07 = list; break; }
                Ok(list) => println!("  the web key's records on 0.7: {} so far", list.len()),
                Err(e) => println!("  the web key's records on 0.7 not read yet: {}", e),
            }
            assert!(read_started.elapsed().as_secs() < 240, "the web key's two records did not read from 0.7 within 240 s");
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        }
        println!("  the web key's records read from 0.7 after {}s", read_started.elapsed().as_secs());
        let originals: std::collections::HashSet<String> = web_on_07.iter().map(|s| s["original_action_hash"].as_str().unwrap().to_string()).collect();
        assert_eq!(originals, [hex::encode(&w1), hex::encode(&w2)].into_iter().collect());
        // The web-era revocation travelled with it (read with the enrichment the own view uses).
        let (c07w, r07w) = crate::signing_07::signing_client(state, Line::V07).await.unwrap();
        let w2_on_07 = web_on_07.iter().find(|s| s["original_action_hash"] == hex::encode(&w2)).unwrap()["action_hash"].as_str().unwrap().to_string();
        let revs = c07w.call(&r07w, "signing", "get_revocations_for_signature", rmp_serde::to_vec_named(&holochain_types::prelude::ActionHash::from_raw_39(hex::decode(&w2_on_07).unwrap())).unwrap()).await.unwrap();
        assert_eq!(crate::hc::records(Line::V07, &revs).unwrap().len(), 1, "the carried revocation hangs off the carried signature");
        assert_eq!(crate::hc::active_line(state), Line::V07);

        // What 0.7 holds is what 0.6 held: same ids, same versions, same devices.
        let held_07 = crate::sealed::sealed_held_on(state, Line::V07).await.unwrap();
        assert_eq!(held_07.len(), 43);
        for v in &winners_06 {
            let on_07 = held_07.get(&v.payload.logical_id()).expect("every 0.6 record is on 0.7");
            assert_eq!(on_07.payload.version_time(), v.payload.version_time());
            assert_eq!(on_07.payload.deleted, v.payload.deleted);
            assert_eq!(on_07.payload.device, v.payload.device, "the writing device is kept");
            assert_ne!(on_07.action_hash, v.action_hash, "a new action on the new network");
        }
        assert_eq!(held_07.get("user_profile").unwrap().payload.deleted, false);
        let edited: serde_json::Value = rmp_serde::from_slice(&held_07.get("user_profile").unwrap().payload.body).unwrap();
        assert_eq!(edited["name"], "edited");
        let from_b = held_07.values().find(|v| v.payload.device.as_deref() == Some("device-b")).expect("device b's record");
        assert_eq!(from_b.payload.created_at, 4_000);

        // The signatures on 0.7: three carried records, the chain whole, the
        // revocation and the thumbnail with them.
        let own_07 = crate::signing_07::own_signatures(state).await.unwrap();
        assert_eq!(own_07.len(), 3);
        let by_original = |h: &[u8]| own_07.iter().find(|s| s["original_action_hash"] == hex::encode(h)).expect("carried");
        assert_eq!(by_original(&s3)["revoked"], true);
        assert_eq!(by_original(&s3)["revocation_reason"], "wrong file");
        assert_eq!(by_original(&s2)["thumbnail"], "data:image/png;base64,AAAA");
        assert_eq!(by_original(&s1)["thumbnail"], serde_json::Value::Null);
        assert_eq!(by_original(&s2)["supersedes"], hex::encode(&s1), "the record is byte-identical: its supersedes names the 0.6 hash");
        let merged = crate::signing_07::merge_own(Vec::new(), own_07.clone());
        let s2_merged = merged.iter().find(|s| s["original_action_hash"] == hex::encode(&s2)).unwrap();
        assert_eq!(s2_merged["supersedes"], by_original(&s1)["action_hash"], "the view re-points the chain at the carried copy");

        // ── A second pass carries nothing and flips nothing ──
        let again = run_pass(state, "test again").await;
        assert_eq!(again.error, None);
        assert_eq!(again.private_written, 0);
        assert_eq!(again.private_present, 43);
        assert!(again.private_complete && again.signing_complete && !again.flipped);
        assert_eq!(again.web_era_06, 0, "the web-era step does not run again once the marker says it is done");
        assert_eq!(marker(&root), Some(m.clone()), "the marker is written once");
        assert_eq!(crate::signing_07::linked_signatures(state, &[web_key.clone()]).await.unwrap().len(), 2, "carrying the web key's records again adds nothing");
        assert_eq!(crate::signing_07::own_signatures(state).await.unwrap().len(), 3, "carries are idempotent");

        // ── After the flip: writes go to 0.7 and, while the 0.6 line still
        // runs (a sibling on 1.6.1), the same version is mirrored to 0.6 so
        // that sibling holds it; the next pass finds it present, not new ──
        crate::sealed::sealed_store_inner(state, "login_activity".into(), serde_json::json!({ "after": true }), vec![], 5_000).await.unwrap();
        crate::sealed::forget_recent_versions();
        assert_eq!(crate::sealed::sealed_held_on(state, Line::V07).await.unwrap().len(), 44);
        let (winners_06_after, _) = latest_versions(crate::sealed::sealed_versions_on(state, Line::V06).await.unwrap());
        assert_eq!(winners_06_after.len(), 44, "the write after the flip is mirrored to 0.6");
        let mirrored = winners_06_after.iter().find(|v| v.payload.created_at == 5_000).expect("the mirrored version on 0.6");
        assert_eq!(mirrored.payload.logical_id(), "login_activity:5000");
        assert_eq!(mirrored.payload.version_time(), 5_000);
        let after_mirror = run_pass(state, "after the mirror").await;
        assert_eq!((after_mirror.private_written, after_mirror.private_present), (0, 44), "the mirrored version counts as present, nothing is carried back");
        // An edit of the mirrored record supersedes the 0.6 copy too: still one winner per logical id.
        let edited = crate::sealed::sealed_store_spec(state, StoreSpec { entry_type: "login_activity".into(), body: serde_json::json!({ "after": "edited" }), refs: vec![], created_at: 5_000, id: Some("login_activity:5000".into()), updated_at: Some(5_500), deleted: false }, None).await.unwrap();
        let _ = edited;
        crate::sealed::forget_recent_versions();
        let (winners_06_edit, _) = latest_versions(crate::sealed::sealed_versions_on(state, Line::V06).await.unwrap());
        assert_eq!(winners_06_edit.len(), 44, "the edit replaced the mirrored version on 0.6");
        assert_eq!(winners_06_edit.iter().find(|v| v.payload.logical_id() == "login_activity:5000").unwrap().payload.version_time(), 5_500);
        let (admin_06, app_06) = crate::hc::line_ports(state, Line::V06).unwrap();
        let s4 = crate::commands::commit_signature_to_dht(state, admin_06, app_06, &[4u8; 32], 40_000, Some("authorship"), None, None, None, None, Some("after the move"), None)
            .await
            .expect("the Vault's Sign It write after the flip");
        let own_after = crate::signing_07::own_signatures(state).await.unwrap();
        assert_eq!(own_after.len(), 4);
        assert!(own_after.iter().any(|s| s["action_hash"] == s4 && s.get("original_action_hash").is_none()), "a native 0.7 record, written by the Vault's own path");
        let (c06b, r06b) = crate::signing_07::signing_client(state, Line::V06).await.unwrap();
        assert_eq!(crate::signing_07::own_records_06(&c06b, &r06b).await.unwrap().len(), 3, "nothing new on the 0.6 signing cell");

        // ── Nothing left to carry: the passes since the flip were complete
        // with no other device on 0.6, so the marker says so ──
        let carried_all = || match flowsta_hc_lines::marker::Marker::load(&root, &MARKER_SPEC) {
            flowsta_hc_lines::marker::MarkerRead::Present(m) => m.carried_all_ms,
            _ => None,
        };
        assert!(carried_all().is_some(), "recorded by a complete pass");
        // As a 1.7.0 marker reads (no such field), with the 0.6 line's data
        // on disk: the 0.6 line is kept until a pass carries everything.
        flowsta_hc_lines::marker::update_marker(&root, &MARKER_SPEC, |m| m.carried_all_ms = None).unwrap();
        std::fs::create_dir_all(crate::paths::conductor_dir(&root)).unwrap();
        let decide = || {
            use flowsta_hc_lines::policy::{old_line_wanted, RetirementPolicy, Siblings};
            old_line_wanted(&line_facts(&root, None, Siblings::Heard(Vec::new())), &RetirementPolicy::NEVER_ALONE, &MARKER_SPEC)
        };
        assert_eq!(decide(), flowsta_hc_lines::policy::Decision::Wanted(flowsta_hc_lines::policy::Why::NotCarried));

        // ── A device that has not updated writes on 0.6: the next pass carries it ──
        crate::sealed::sealed_store_spec_as(
            state,
            Line::V06,
            StoreSpec { entry_type: "login_activity".into(), body: serde_json::json!({ "late": true }), refs: vec![], created_at: 6_000, id: None, updated_at: None, deleted: false },
            None,
            Some("device-b".into()),
        )
        .await
        .unwrap();
        crate::sealed::forget_recent_versions();
        let late = run_pass(state, "catch-up").await;
        assert_eq!(late.error, None);
        assert_eq!(late.private_written, 1);
        assert!(late.private_complete && !late.flipped);
        let held = crate::sealed::sealed_held_on(state, Line::V07).await.unwrap();
        assert!(held.values().any(|v| v.payload.created_at == 6_000 && v.payload.device.as_deref() == Some("device-b")));
        assert_eq!(held.len(), 45);
        assert!(carried_all().is_some(), "carried, so recorded again");
        assert_eq!(decide(), flowsta_hc_lines::policy::Decision::NotWanted(flowsta_hc_lines::policy::Why::NothingLeft));

        // ── A device record naming 0.6 clears it; that device removed, the next pass records it again ──
        let old_device = |removed_at: Option<u64>| crate::devices::DeviceRecord {
            install_id: "old-1-6-1-device".into(),
            conductor_key: crate::key_derivation::base64_standard_encode(&crate::key_derivation::construct_agent_pub_key_bytes(&[41u8; 32])),
            name: "Old laptop".into(),
            platform: "linux".into(),
            vault_version: "1.6.1".into(),
            generation: "holochain-0.6".into(),
            added_at: 1_000,
            seen_at: 2_000,
            latest_change: 0,
            removed_at,
            removed_by: None,
            setting_up: false,
            newest_bundles: false,
        };
        for (removed_at, version) in [(None, 2_000), (Some(3_000), 3_000)] {
            crate::sealed::sealed_store_spec_as(
                state,
                Line::V07,
                StoreSpec { entry_type: crate::devices::DEVICE_ENTRY_TYPE.into(), body: serde_json::to_value(&old_device(removed_at)).unwrap(), refs: vec![], created_at: 1_000, id: Some(crate::devices::device_logical_id("old-1-6-1-device")), updated_at: Some(version), deleted: false },
                None,
                Some("old-1-6-1-device".into()),
            )
            .await
            .unwrap();
            crate::sealed::forget_recent_versions();
            let pass = run_pass(state, "devices round").await;
            assert_eq!(pass.error, None);
            assert_eq!(carried_all().is_some(), removed_at.is_some(), "a device on 0.6 clears it; once removed, recorded again");
        }

        // ── The 0.6 copies follow who is on 0.6 (the 0.6 line still runs) ──
        use flowsta_hc_lines::policy::{Sibling, Siblings};
        crate::sealed::forget_recent_versions();
        let before = latest_versions(crate::sealed::sealed_versions_on(state, Line::V06).await.unwrap()).0.len();
        remember_siblings(&root, &Siblings::Heard(Vec::new()));
        assert!(!mirror_to_06_now(state));
        crate::sealed::sealed_store_inner(state, "login_activity".into(), serde_json::json!({ "nobody on 0.6": true }), vec![], 7_000).await.unwrap();
        crate::sealed::forget_recent_versions();
        assert_eq!(latest_versions(crate::sealed::sealed_versions_on(state, Line::V06).await.unwrap()).0.len(), before, "nobody reads the 0.6 line: no copy");
        remember_siblings(&root, &Siblings::Heard(vec![Sibling { device_id: "laptop".into(), generation: "holochain-0.6".into(), removed: false }]));
        assert!(mirror_to_06_now(state));
        crate::sealed::sealed_store_inner(state, "login_activity".into(), serde_json::json!({ "a device on 0.6": true }), vec![], 8_000).await.unwrap();
        crate::sealed::forget_recent_versions();
        assert_eq!(latest_versions(crate::sealed::sealed_versions_on(state, Line::V06).await.unwrap()).0.len(), before + 1, "a device on 0.6 gets the copy");
        println!("the move: first pass {:?}, {} s total", out.took_ms, started.elapsed().as_secs());
    }

    /// One device of an identity born on 1.7.0: a real 0.7 lair and
    /// conductor only, the 0.7 cells installed the way the Vault does it,
    /// the born marker written before anything else.
    async fn live_device_07(name: &str, admin_07: u16, seed: &str, conductor_seed: &[u8; 32], config: &crate::vault::VaultConfig) -> LivePair {
        let auth = std::fs::read_to_string(manifest_dir().join("../scripts/run-test-instance.sh"))
            .ok()
            .and_then(|t| t.split("FLOWSTA_AUTH_MATERIAL=").nth(1).map(|r| r.split_whitespace().next().unwrap_or("").to_string()))
            .unwrap_or_default();
        let dir = PathBuf::from(format!("/tmp/fvb7-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pass = "live-test";
        let origin = crate::conductor::node_origin_for_tests();
        let resources = manifest_dir().join("resources");
        let lair_07 = dir.join("l7");
        let (mut lair_child_07, url_07) = crate::lair::start_lair_process_with(&lair_07, pass, "vault-lair-keystore-07").expect("start lair 0.7");
        crate::lair::wait_for_lair_socket(&url_07, 15, &mut lair_child_07, &lair_07).await.expect("lair 0.7 socket");
        let key_07 = {
            let client = crate::lair::connect_to_lair_07(&url_07, pass).await.expect("connect lair 0.7");
            crate::lair::import_seed_to_lair_07(&client, conductor_seed, "live-device-key").await.expect("import seed 0.7")
        };
        let d07 = dir.join("07");
        let c07 = start_conductor(
            &d07,
            "vault-holochain-07-x86_64-unknown-linux-gnu",
            &format!(
                "data_root_path: '{d}/data'\nkeystore:\n  type: lair_server\n  connection_url: '{u}'\nadmin_interfaces:\n- driver:\n    type: websocket\n    port: {p}\n    allowed_origins: '{o}'\nnetwork:\n  bootstrap_url: https://bootstrap-staging-7.flowsta.com\n  relay_url: https://bootstrap-staging-7.flowsta.com./\n  base64_auth_material_bootstrap: \"{a}\"\n  base64_auth_material_relay: \"{a}\"\n  request_timeout_s: 240\ndb_sync_level: Normal\n",
                d = d07.display(), u = url_07.replace('\'', "''"), p = admin_07, o = origin, a = auth,
            ),
        );
        let app_07 = {
            use holochain_client_07::AdminWebsocket;
            let mut up = false;
            for _ in 0..60 {
                if AdminWebsocket::connect(format!("localhost:{}", admin_07), Some(crate::conductor::node_origin())).await.is_ok() {
                    up = true;
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
            assert!(up, "the 0.7 admin interface");
            crate::dna::install_dnas_07(admin_07, &resources, &key_07[..], Some(seed), true, false).await.expect("install the 0.7 apps");
            crate::dna::ensure_signing_coordinators_07(admin_07, &resources).await.expect("signing 1.5 coordinator rev");
            crate::dna::setup_app_interface_07(admin_07).await.expect("0.7 app interface")
        };
        let state = Arc::new(AppState::new(dir.join("vault")));
        std::fs::create_dir_all(state.identity_root()).unwrap();
        mark_born(&state.identity_root()).expect("the born marker");
        *state.vault_config.lock().unwrap() = Some(config.clone());
        *state.test_conductor_ports_07.lock().unwrap() = Some((admin_07, app_07));
        crate::commands::note_key_store(&state, crate::hc::Line::V07, &url_07);
        *state.unlock_passphrase.lock().unwrap() = Some(lair_keystore_api::dependencies::sodoken::LockedArray::from(pass.as_bytes().to_vec()));
        LivePair { state, children: vec![c07], lairs: vec![lair_child_07], dir }
    }

    #[derive(Serialize)]
    struct SetThumb {
        signature_action: holochain_types::prelude::ActionHash,
        thumbnail: String,
    }

    async fn revoke_on(client: &crate::hc::AppClient, role: &str, signature: &[u8], reason: &str) {
        let input = RevokeInput { signature_action: holochain_types::prelude::ActionHash::from_raw_39(signature.to_vec()), reason: Some(reason.into()) };
        client.call(role, "signing", "revoke_signature", rmp_serde::to_vec_named(&input).unwrap()).await.expect("revoke_signature");
    }

    async fn thumbnail_on(client: &crate::hc::AppClient, role: &str, signature: &[u8], thumbnail: &str) {
        let input = SetThumb { signature_action: holochain_types::prelude::ActionHash::from_raw_39(signature.to_vec()), thumbnail: thumbnail.into() };
        client.call(role, "signing", "set_thumbnail", rmp_serde::to_vec_named(&input).unwrap()).await.expect("set_thumbnail");
    }

    fn live_config(seed: &str, identity: u8, conductor_seed: &[u8; 32]) -> crate::vault::VaultConfig {
        let mut config: crate::vault::VaultConfig = serde_json::from_str(
            r#"{"agent_pub_key":"uhCAkTest","did":"did:flowsta:uhCAkTest","installed_app_ids":[],"created_at":1}"#,
        )
        .unwrap();
        config.data_key = Some(vec![identity; 32]);
        config.hosting_model = Some("device-hosted".into());
        config.private_network_seed = Some(seed.to_string());
        config.agent_pub_key_raw_b64 = Some(crate::key_derivation::base64_standard_encode(
            &crate::key_derivation::construct_agent_pub_key_bytes(&crate::key_derivation::public_key_of_seed(&[identity; 32])),
        ));
        config.conductor_seed = Some(conductor_seed.to_vec());
        config
    }

    /// Passes to signing v1.7 until this device's writes switch there (a
    /// cold conductor's network reads can make a carry wait a round).
    /// Returns what the passes carried in all.
    async fn to_v17(state: &Arc<AppState>) -> usize {
        let started = std::time::Instant::now();
        let mut carried = 0;
        loop {
            let r = crate::signing_v17::pass(state).await.expect("the pass to signing 1.7");
            println!("  to 1.7 after {}s: {:?}", started.elapsed().as_secs(), r);
            assert_eq!(r.failed, 0, "nothing fails to carry");
            carried += r.carried;
            if r.switched {
                return carried;
            }
            assert!(started.elapsed().as_secs() < 300, "writes did not switch to signing 1.7 within 300 s");
            tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        }
    }

    fn row<'a>(rows: &'a [serde_json::Value], field: &str, hash: &[u8]) -> &'a serde_json::Value {
        rows.iter().find(|s| s[field] == hex::encode(hash)).unwrap_or_else(|| panic!("no row whose {} is {}", field, hex::encode(hash)))
    }

    /// The move to signing v1.7 from v1.5 with no stop at v1.6, and from
    /// v1.6: two devices born on 0.7, each a real conductor.
    ///
    /// `cargo test --lib move_07::tests::live_signing_moves_to_v1_7_from_v1_5 -- --ignored --nocapture --test-threads=1`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "starts two real 0.7 conductors, one after the other, on the staging rendezvous"]
    async fn live_signing_moves_to_v1_7_from_v1_5_and_from_v1_6() {
        let v17 = crate::signing_v17::label();

        // ── From v1.5, never on v1.6 ──
        {
            let seed = format!("v17a-{}", hex::encode(crate::key_derivation::new_conductor_seed())[..16].to_string());
            let conductor_seed = crate::key_derivation::new_conductor_seed();
            let device = live_device_07("v17a", 46071, &seed, &conductor_seed, &live_config(&seed, 51, &conductor_seed)).await;
            let state = &device.state;
            let root = state.identity_root();
            let (c15, r15) = crate::signing_07::signing_client(state, Line::V07).await.unwrap();
            let a1 = sign_on_06(&c15, &r15, 1, 10_000, None).await;
            let a2 = sign_on_06(&c15, &r15, 2, 20_000, Some(a1.clone())).await;
            let a3 = sign_on_06(&c15, &r15, 3, 30_000, None).await;
            thumbnail_on(&c15, &r15, &a2, "data:image/png;base64,AAAA").await;
            revoke_on(&c15, &r15, &a3, "wrong file").await;
            assert_eq!(crate::signing_07::own_signatures(state).await.unwrap().len(), 3);
            assert_eq!(crate::signing_v17::source(&root), "1.5");

            assert_eq!(to_v17(state).await, 5, "three signatures, a revocation and a thumbnail");
            assert!(crate::signing_v17::switched(&root) && !crate::signing_v16::switched(&root), "writes on 1.7, with no stop at 1.6");
            let own = crate::signing_07::own_signatures(state).await.unwrap();
            assert_eq!(own.len(), 3, "each record once, as its copy on 1.7: {:#?}", own);
            for s in &own {
                assert_eq!(s["signing_app_id"], v17);
            }
            assert_eq!(row(&own, "original_action_hash", &a3)["revoked"], true);
            assert_eq!(row(&own, "original_action_hash", &a3)["revocation_reason"], "wrong file");
            assert_eq!(row(&own, "original_action_hash", &a2)["thumbnail"], "data:image/png;base64,AAAA");
            assert_eq!(row(&own, "original_action_hash", &a2)["supersedes"], row(&own, "original_action_hash", &a1)["action_hash"], "the chain reads whole on 1.7");

            // Writes go to 1.7 from now: a revocation of a copy there, and a new signature.
            let a1_on_17 = hex::decode(row(&own, "original_action_hash", &a1)["action_hash"].as_str().unwrap()).unwrap();
            crate::signing_07::revoke_signature(state, a1_on_17, Some("after the move".into())).await.expect("a revocation written on 1.7");
            let (c17, r17) = crate::signing_v17::client(state).await.unwrap();
            let a4 = sign_on_06(&c17, &r17, 4, 40_000, None).await;
            let own = crate::signing_07::own_signatures(state).await.unwrap();
            assert_eq!(own.len(), 4);
            assert_eq!(row(&own, "original_action_hash", &a1)["revocation_reason"], "after the move");
            assert!(row(&own, "action_hash", &a4).get("original_action_hash").is_none(), "a native record on 1.7");
            assert_eq!(c15.call(&r15, "signing", "get_my_signatures", rmp_serde::to_vec_named(&()).unwrap()).await.map(|b| crate::hc::records(Line::V07, &b).unwrap().len()).unwrap(), 3, "nothing new on 1.5");

            // A pass again carries nothing.
            let again = crate::signing_v17::pass(state).await.unwrap();
            assert_eq!((again.carried, again.failed, again.waiting), (0, 0, 0), "{:?}", again);
            assert_eq!(crate::signing_07::own_signatures(state).await.unwrap().len(), 4);
        }

        // ── From v1.6: copies from v1.5 and records written on v1.6 ──
        {
            let seed = format!("v17b-{}", hex::encode(crate::key_derivation::new_conductor_seed())[..16].to_string());
            let conductor_seed = crate::key_derivation::new_conductor_seed();
            let device = live_device_07("v17b", 46072, &seed, &conductor_seed, &live_config(&seed, 52, &conductor_seed)).await;
            let state = &device.state;
            let root = state.identity_root();
            let (c15, r15) = crate::signing_07::signing_client(state, Line::V07).await.unwrap();
            let b1 = sign_on_06(&c15, &r15, 11, 10_000, None).await;
            let b2 = sign_on_06(&c15, &r15, 12, 20_000, None).await;
            revoke_on(&c15, &r15, &b2, "on 1.5").await;
            let started = std::time::Instant::now();
            loop {
                let r = crate::signing_v16::pass(state).await.expect("the pass to signing 1.6");
                println!("  to 1.6 after {}s: {:?}", started.elapsed().as_secs(), r);
                assert_eq!(r.failed, 0);
                if r.switched {
                    break;
                }
                assert!(started.elapsed().as_secs() < 300, "writes did not switch to signing 1.6 within 300 s");
                tokio::time::sleep(std::time::Duration::from_secs(10)).await;
            }
            assert_eq!(crate::signing_v17::source(&root), "1.6");
            // Its life on 1.6: a new signature with a thumbnail, and a
            // revocation of a copy from 1.5.
            let (c16, r16) = crate::signing_v16::client(state).await.unwrap();
            let b3 = sign_on_06(&c16, &r16, 13, 30_000, None).await;
            thumbnail_on(&c16, &r16, &b3, "data:image/png;base64,BBBB").await;
            let on_16 = crate::signing_07::own_signatures(state).await.unwrap();
            assert_eq!(on_16.len(), 3);
            let b1_on_16 = hex::decode(row(&on_16, "original_action_hash", &b1)["action_hash"].as_str().unwrap()).unwrap();
            let b2_on_16 = hex::decode(row(&on_16, "original_action_hash", &b2)["action_hash"].as_str().unwrap()).unwrap();
            crate::signing_07::revoke_signature(state, b1_on_16.clone(), Some("on 1.6".into())).await.expect("a revocation written on 1.6");

            assert_eq!(to_v17(state).await, 6, "three signatures, two revocations and a thumbnail");
            let own = crate::signing_07::own_signatures(state).await.unwrap();
            assert_eq!(own.len(), 3, "each record once, as its copy on 1.7: {:#?}", own);
            for s in &own {
                assert_eq!(s["signing_app_id"], v17);
            }
            // A record carried from 1.6 names the 1.6 record it is a copy of.
            assert_eq!(row(&own, "original_action_hash", &b1_on_16)["revocation_reason"], "on 1.6");
            assert_eq!(row(&own, "original_action_hash", &b2_on_16)["revocation_reason"], "on 1.5");
            assert_eq!(row(&own, "original_action_hash", &b3)["thumbnail"], "data:image/png;base64,BBBB");
            assert_eq!(row(&own, "original_action_hash", &b1_on_16)["file_hash"], hex::encode([11u8; 32]));
            let again = crate::signing_v17::pass(state).await.unwrap();
            assert_eq!((again.carried, again.failed, again.waiting), (0, 0, 0), "{:?}", again);
        }
    }

    /// The move to signing v1.7 for a device whose v1.5 records are copies
    /// from v1.4 on the 0.6 line: each goes to v1.7 with the v1.4 record it
    /// holds as its original.
    ///
    /// `cargo test --lib move_07::tests::live_signing_moves_to_v1_7_from_copies -- --ignored --nocapture --test-threads=1`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "starts a real 0.6 conductor and a real 0.7 conductor"]
    async fn live_signing_moves_to_v1_7_from_copies_of_v1_4_records() {
        let seed = format!("v17c-{}", hex::encode(crate::key_derivation::new_conductor_seed())[..16].to_string());
        let conductor_seed = crate::key_derivation::new_conductor_seed();
        let pair = live_pair("v17c", 46073, 46074, &seed, &conductor_seed, &live_config(&seed, 53, &conductor_seed)).await;
        let state = &pair.state;
        let root = state.identity_root();
        let (c06, r06) = crate::signing_07::signing_client(state, Line::V06).await.unwrap();
        let s1 = sign_on_06(&c06, &r06, 1, 10_000, None).await;
        let s2 = sign_on_06(&c06, &r06, 2, 20_000, Some(s1.clone())).await;
        let s3 = sign_on_06(&c06, &r06, 3, 30_000, None).await;
        thumbnail_on(&c06, &r06, &s2, "data:image/png;base64,AAAA").await;
        revoke_on(&c06, &r06, &s3, "wrong file").await;

        // Before the move to 0.7 a pass carries nothing and switches nothing.
        let early = crate::signing_v17::pass(state).await.unwrap();
        assert_eq!((early.carried, early.switched), (0, false), "{:?}", early);

        let out = run_pass(state, "test").await;
        assert_eq!(out.error, None);
        assert!(out.flipped && moved(&root), "{:?}", out);
        assert_eq!((out.signatures_carried, out.revocations_carried, out.thumbnails_carried), (3, 1, 1));

        assert_eq!(to_v17(state).await, 5, "three signatures, a revocation and a thumbnail");
        assert!(!crate::signing_v16::switched(&root));
        let own = crate::signing_07::own_signatures(state).await.unwrap();
        assert_eq!(own.len(), 3, "each record once, as its copy on 1.7: {:#?}", own);
        for s in &own {
            assert_eq!(s["signing_app_id"], crate::signing_v17::label());
        }
        // The copies on 1.7 name the v1.4 records, as the copies on 1.5 did.
        assert_eq!(row(&own, "original_action_hash", &s3)["revocation_reason"], "wrong file");
        assert_eq!(row(&own, "original_action_hash", &s2)["thumbnail"], "data:image/png;base64,AAAA");
        assert_eq!(row(&own, "original_action_hash", &s2)["supersedes"], row(&own, "original_action_hash", &s1)["action_hash"], "the chain reads whole on 1.7");
        // With the 0.6 view beside it, as the app lists them: still three.
        let listed = crate::signing_07::merge_own(Vec::new(), own.clone());
        assert_eq!(listed.len(), 3);
        let again = crate::signing_v17::pass(state).await.unwrap();
        assert_eq!((again.carried, again.failed, again.waiting), (0, 0, 0), "{:?}", again);
    }

    /// A seal on the public signing network: written by a device with its
    /// certificate once the device writes on v1.7, found again by its root,
    /// and checked the way anyone checks it; then a whole round, from a
    /// thing waiting to its proof in the private records.
    ///
    /// `cargo test --lib move_07::tests::live_a_seal -- --ignored --nocapture --test-threads=1`
    /// The identity's device statements on identity 1.5 and 1.6, on one
    /// device: a removal goes to both, what 1.5 holds is copied to 1.6 as it
    /// was signed, and a removal a Vault from before 1.6 wrote counts at
    /// once and is on 1.6 after the next copy.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "starts a real 0.7 conductor on the staging rendezvous"]
    async fn live_device_statements_are_on_identity_1_6_and_copied_from_1_5() {
        use crate::identity_07 as id;
        let seed = format!("id16-{}", hex::encode(crate::key_derivation::new_conductor_seed())[..16].to_string());
        let conductor_seed = crate::key_derivation::new_conductor_seed();
        // An identity of this run's own: the network is the shared one.
        let identity_seed = crate::key_derivation::new_conductor_seed();
        let mut config = live_config(&seed, 57, &conductor_seed);
        config.device_seed = Some(identity_seed.to_vec());
        config.did = crate::names::did_of(&crate::key_derivation::public_key_of_seed(&identity_seed));
        let device = live_device_07("id16", 46079, &seed, &conductor_seed, &config).await;
        let state = &device.state;
        let other = crate::key_derivation::public_key_of_seed(&crate::key_derivation::new_conductor_seed());
        let older = crate::key_derivation::public_key_of_seed(&crate::key_derivation::new_conductor_seed());
        let enrollment_public = crate::key_derivation::public_key_of_seed(&crate::key_derivation::new_conductor_seed());
        let now = crate::agreements::now_ms() as i64;

        // The enrollment key is written on 1.5, where every version reads it.
        assert!(id::publish_enrollment_key(state, &identity_seed, &enrollment_public, now - 3000).await.expect("enrollment key published"));
        eventually("the networks answer that the other device is not removed", 360, || async { id::removed_on_07(state, &other).await == Some(false) }).await;
        assert_eq!(id::enrollment_keys_on_v16(state).await, Some(0), "on 1.5 only until it is copied");

        // A removal goes to both networks, once each.
        id::publish_removal(state, &identity_seed, &other, now - 2000).await.expect("removal published");
        eventually("both networks hold the removal", 360, || async { id::removal_published(state, &other).await }).await;
        assert_eq!(id::removed_on_07(state, &other).await, Some(true));
        id::publish_removal(state, &identity_seed, &other, now - 2000).await.expect("asked again: nothing new to write");

        // A removal a Vault from before 1.6 wrote counts at once, from 1.5.
        id::publish_removal_on_v15_alone(state, &identity_seed, &older, now - 1000).await.expect("removal on 1.5");
        eventually("the removal on 1.5 alone counts", 360, || async { id::removed_on_07(state, &older).await == Some(true) }).await;
        assert!(!id::removal_published(state, &older).await, "1.6 does not hold it yet");

        // The copy: the key and both removals, as they were signed.
        assert_eq!(id::carry_to_v16(state).await.expect("copied to 1.6"), (3, 0), "the enrollment key and two removals");
        assert_eq!(id::enrollment_keys_on_v16(state).await, Some(1));
        eventually("1.6 holds the older Vault's removal", 360, || async { id::removal_published(state, &older).await }).await;
        assert_eq!(id::carry_to_v16(state).await.expect("copied again"), (3, 0));
        assert_eq!(id::enrollment_keys_on_v16(state).await, Some(1), "a second copy writes nothing");
        // Somebody else's device is not removed by any of it.
        assert_eq!(id::removed_on_07(state, &enrollment_public).await, Some(false));
        let peak = std::fs::read_to_string(format!("/proc/{}/status", device.children[0].id())).ok().and_then(|t| t.lines().find(|l| l.starts_with("VmHWM")).map(str::to_string));
        println!("  the conductor with six apps: {}", peak.unwrap_or_default());
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "starts a real 0.7 conductor on the staging rendezvous"]
    async fn live_a_seal_is_written_on_v1_7_with_the_devices_certificate_and_read_back() {
        use crate::seals;
        let seed = format!("seal-{}", hex::encode(crate::key_derivation::new_conductor_seed())[..16].to_string());
        let conductor_seed = crate::key_derivation::new_conductor_seed();
        let mut config = live_config(&seed, 54, &conductor_seed);
        config.device_seed = Some(vec![54u8; 32]);
        let device = live_device_07("seal", 46075, &seed, &conductor_seed, &config).await;
        let state = &device.state;
        let identity = crate::key_derivation::public_key_of_seed(&[54u8; 32]);
        let writer = crate::key_derivation::public_key_of_seed(&conductor_seed);
        // A root of this run's own: the network is the shared staging one.
        let root = crate::key_derivation::new_conductor_seed();
        let now = crate::agreements::now_ms();

        // Until this device writes on v1.7 a seal waits.
        assert!(seals::publish(state, &root, now).await.unwrap_err().contains("does not take seals yet"));
        assert_eq!(to_v17(state).await, 0, "nothing to carry on a new device");
        // A device with no certificate of its own cannot write one.
        assert!(seals::publish(state, &root, now).await.unwrap_err().contains("no certificate"));
        let certificate = crate::certificate::issue(&[54u8; 32], &conductor_seed, "install-live", now - 1000, None);
        crate::certificate::keep(state, &certificate);

        let (record, at) = seals::publish(state, &root, now).await.expect("the seal is written");
        assert_eq!(at, now);
        assert_eq!(seals::publish(state, &root, now + 5).await.unwrap(), (record.clone(), now), "a root is sealed once");

        // Found by its root (a network read), and it checks out away from the network.
        let read = |root: [u8; 32]| async move {
            let started = std::time::Instant::now();
            loop {
                match seals::from_network(state, &root).await {
                    Ok(found) if !found.is_empty() => return found,
                    Ok(_) => println!("  the seal is not read back yet"),
                    Err(e) => println!("  the seal is not read back yet: {}", e),
                }
                assert!(started.elapsed().as_secs() < 180, "the seal did not read back within 180 s");
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            }
        };
        let found = read(root).await;
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].root, found[0].identity, found[0].writer, found[0].sealed_at), (root, identity, writer, now));
        assert_eq!(found[0].certificate.as_ref(), Some(&certificate), "the device's certificate, whole again");
        flowsta_agreements::check_seal(&found[0], &flowsta_certificates::NoRecords).expect("the seal checks out");
        // The same seal said to be another identity's does not.
        let mut forged = found[0].clone();
        forged.identity = [9u8; 32];
        assert!(flowsta_agreements::check_seal(&forged, &flowsta_certificates::NoRecords).is_err());

        // A round: a thing asked for at once is sealed, and its proof kept.
        let sealed = crate::key_derivation::new_conductor_seed();
        let waiting = seals::Pending { sealed: hex::encode(sealed), kind: "agreement".into(), about: "agreement-live".into(), asked_at: now, at_once: true };
        seals::store(state, seals::PENDING_TYPE, format!("seal-pending:{}", waiting.sealed), &waiting).await.expect("the waiting record");
        crate::sealed::forget_recent_versions();
        assert!(seals::round(state).await.expect("the round"), "the round sealed it");
        crate::sealed::forget_recent_versions();
        let row = seals::seal_of(state, "agreement-live").await.expect("where the seal stands");
        assert_eq!(row.state, "sealed");
        let me = crate::agreements::me(state).unwrap();
        let shown = seals::shown_seal(state, "agreement-live", &me).await.expect("the proof to show");
        assert_eq!(shown.proof.root(&sealed), shown.root, "the proof leads from the thing to the root");
        assert_eq!(shown.sealed_at, row.at);
        let found = read(shown.root).await;
        assert_eq!((found.len(), found[0].sealed_at), (1, shown.sealed_at));
        flowsta_agreements::check_seal(&found[0], &flowsta_certificates::NoRecords).expect("the round's seal checks out");
        // Nothing waits, and another round writes nothing.
        assert!(!seals::round(state).await.unwrap());
        assert_eq!(seals::seal_of(state, "agreement-live").await.unwrap().state, "sealed");
    }

    /// What a conductor process holds and has used: resident memory in MB,
    /// and CPU time in seconds (user and system).
    fn process_cost(pid: u32) -> (u64, f64) {
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        let rss_kb: u64 = status.lines().find(|l| l.starts_with("VmRSS:")).and_then(|l| l.split_whitespace().nth(1)).and_then(|n| n.parse().ok()).unwrap_or(0);
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        let after = stat.rsplit(')').next().unwrap_or("");
        let fields: Vec<&str> = after.split_whitespace().collect();
        let ticks: u64 = fields.get(11).and_then(|n| n.parse().ok()).unwrap_or(0) + fields.get(12).and_then(|n| n.parse().ok()).unwrap_or(0);
        (rss_kb / 1024, ticks as f64 / 100.0)
    }

    /// A measurement, not a check (plan row 8): what twenty idle team homes
    /// cost on one conductor, and what installing one more home does. A
    /// home here is a private network of its own (the private-data bundle
    /// under a fresh network seed), which is the nearest thing there is
    /// until a team's own DNA exists. Prints its numbers.
    ///
    /// `cargo test --lib move_07::tests::live_measure -- --ignored --nocapture --test-threads=1`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "a measurement: one real 0.7 conductor on the staging rendezvous, about 25 minutes"]
    async fn live_measure_twenty_idle_team_homes_and_one_more() {
        use flowsta_hc_lines::admin::{AdminClient, InstallRequest};
        let run = hex::encode(crate::key_derivation::new_conductor_seed())[..12].to_string();
        let seed = format!("measure-{run}");
        let identity_public = crate::key_derivation::public_key_of_seed(&[31u8; 32]);
        let mut config: crate::vault::VaultConfig = serde_json::from_str(r#"{"agent_pub_key":"uhCAkTest","did":"did:flowsta:uhCAkTest","installed_app_ids":[],"created_at":1}"#).unwrap();
        config.data_key = Some(vec![36u8; 32]);
        config.hosting_model = Some("device-hosted".into());
        config.private_network_seed = Some(seed.clone());
        config.agent_pub_key_raw_b64 = Some(crate::key_derivation::base64_standard_encode(&crate::key_derivation::construct_agent_pub_key_bytes(&identity_public)));
        let conductor_seed = crate::key_derivation::new_conductor_seed();
        config.conductor_seed = Some(conductor_seed.to_vec());
        const ADMIN: u16 = 46065;
        let mut device = live_device_07("m", ADMIN, &seed, &conductor_seed, &config).await;
        // The conductor's own key, as the key store derived it from the seed.
        let agent: Vec<u8> = AdminClient::connect(Line::V07, ADMIN, &crate::conductor::node_origin()).await.expect("admin").list_apps().await.expect("apps")[0].agent_key.clone();
        let d07 = device.dir.join("07");
        let conductor_config = std::fs::read_to_string(d07.join("conductor-config.yaml")).unwrap();
        let bundle = manifest_dir().join("resources").join("flowsta_private_v2_1_happ.happ");

        // A read on the person's own private cell: what every app using the
        // Vault waits on.
        async fn probe(state: &Arc<AppState>) -> Option<u128> {
            let started = std::time::Instant::now();
            crate::sealed::sealed_held_on(state, Line::V07).await.ok().map(|_| started.elapsed().as_millis())
        }
        // Idle for a while: memory at the end, CPU as a share of one core.
        async fn idle(label: &str, pid: u32, seconds: u64) {
            let (_, cpu_before) = process_cost(pid);
            let mut peak = 0;
            for _ in 0..seconds / 5 {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                peak = peak.max(process_cost(pid).0);
            }
            let (rss, cpu_after) = process_cost(pid);
            println!("MEASURE idle | {label} | {seconds} s | memory {rss} MB (peak {peak} MB) | CPU {:.2} % of one core", (cpu_after - cpu_before) / seconds as f64 * 100.0);
        }
        // Stop the conductor as a restart does and start it again; how long
        // until the admin interface is up and until the private cell answers.
        async fn restart(label: &str, device: &mut LivePair, d07: &Path, config: &str) {
            let started = std::time::Instant::now();
            let mut old = device.children.remove(0);
            let _ = old.kill();
            let _ = old.wait();
            device.children.push(start_conductor(d07, "vault-holochain-07-x86_64-unknown-linux-gnu", config));
            let mut admin_up = None;
            for _ in 0..1200 {
                if holochain_client_07::AdminWebsocket::connect(format!("localhost:{ADMIN}"), Some(crate::conductor::node_origin())).await.is_ok() {
                    admin_up = Some(started.elapsed().as_secs_f32());
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            }
            let app = crate::dna::setup_app_interface_07(ADMIN).await.expect("0.7 app interface after a restart");
            *device.state.test_conductor_ports_07.lock().unwrap() = Some((ADMIN, app));
            let mut answered = None;
            for _ in 0..2400 {
                if probe(&device.state).await.is_some() {
                    answered = Some(started.elapsed().as_secs_f32());
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            }
            println!("MEASURE restart | {label} | admin up after {:?} s | the private cell answers after {:?} s | memory {} MB", admin_up, answered, process_cost(device.children[0].id()).0);
        }
        // Install and enable one home while a read is tried twice a second.
        async fn install(label: &str, device: &LivePair, bundle: &Path, agent: &[u8], app_id: &str, seed: &str) {
            let pid = device.children[0].id();
            let before = process_cost(pid).0;
            let state = device.state.clone();
            let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let stopped = stop.clone();
            let watcher = tokio::spawn(async move {
                let (mut slowest, mut failed) = (0u128, 0u32);
                while !stopped.load(std::sync::atomic::Ordering::SeqCst) {
                    match probe(&state).await {
                        Some(ms) => slowest = slowest.max(ms),
                        None => failed += 1,
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                }
                (slowest, failed)
            });
            let started = std::time::Instant::now();
            let admin = AdminClient::connect(Line::V07, ADMIN, &crate::conductor::node_origin()).await.expect("admin");
            admin.install(&InstallRequest { app_id, bundle, agent_key: agent, network_seed: Some(seed) }).await.expect("install a home");
            let installed = started.elapsed().as_secs_f32();
            admin.enable(app_id).await.expect("enable a home");
            let enabled = started.elapsed().as_secs_f32();
            stop.store(true, std::sync::atomic::Ordering::SeqCst);
            let (slowest, failed) = watcher.await.unwrap();
            println!("MEASURE install | {label} | installed in {installed:.1} s, enabled by {enabled:.1} s | slowest read meanwhile {slowest} ms, {failed} failed | memory {before} -> {} MB", process_cost(pid).0);
        }

        println!("MEASURE start | memory right after a new identity's installs: {} MB", process_cost(device.children[0].id()).0);
        restart("no homes", &mut device, &d07, &conductor_config).await;
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        idle("no homes", device.children[0].id(), 240).await;

        for i in 1..=20 {
            install(&format!("home {i}"), &device, &bundle, &agent, &format!("team-home-{i}"), &format!("home-{run}-{i}")).await;
        }
        idle("20 homes, before any restart", device.children[0].id(), 60).await;
        restart("20 homes", &mut device, &d07, &conductor_config).await;
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        idle("20 homes", device.children[0].id(), 480).await;
        println!("MEASURE read | with 20 idle homes a read takes {:?} ms", probe(&device.state).await);

        install("home 21, with 20 running", &device, &bundle, &agent, "team-home-21", &format!("home-{run}-21")).await;
        restart("21 homes", &mut device, &d07, &conductor_config).await;
        println!("MEASURE done");
    }

    async fn eventually<F, Fut>(what: &str, seconds: u64, mut check: F)
    where
        F: FnMut() -> Fut,
        Fut: std::future::Future<Output = bool>,
    {
        let started = std::time::Instant::now();
        loop {
            if check().await {
                println!("  {} after {}s", what, started.elapsed().as_secs());
                return;
            }
            assert!(started.elapsed().as_secs() < seconds, "not within {}s: {}", seconds, what);
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "starts two real 0.7 conductors and uses the staging rendezvous"]
    async fn live_two_devices_born_on_0_7_share_records_and_pieces_with_no_0_6_line() {
        let seed = format!("born-{}", hex::encode(crate::key_derivation::new_conductor_seed())[..16].to_string());
        let identity_public = crate::key_derivation::public_key_of_seed(&[29u8; 32]);
        let mut config: crate::vault::VaultConfig = serde_json::from_str(
            r#"{"agent_pub_key":"uhCAkTest","did":"did:flowsta:uhCAkTest","installed_app_ids":[],"created_at":1}"#,
        )
        .unwrap();
        config.data_key = Some(vec![36u8; 32]);
        config.hosting_model = Some("device-hosted".into());
        config.private_network_seed = Some(seed.clone());
        config.agent_pub_key_raw_b64 = Some(crate::key_derivation::base64_standard_encode(
            &crate::key_derivation::construct_agent_pub_key_bytes(&identity_public),
        ));
        // Two devices of one identity, each with its own conductor key, fresh
        // every run (the signing network is the shared staging one).
        let seed_a = crate::key_derivation::new_conductor_seed();
        let seed_b = crate::key_derivation::new_conductor_seed();
        // The identity is known by its address, as in a real Vault: a
        // removal is read only as this identity's own word.
        let mut config = config;
        config.did = crate::names::did_of(&crate::key_derivation::public_key_of_seed(&[29u8; 32]));
        let mut config_a = config.clone();
        config_a.conductor_seed = Some(seed_a.to_vec());
        let mut config_b = config.clone();
        config_b.conductor_seed = Some(seed_b.to_vec());
        config_b.joined_existing = true;
        let a = live_device_07("a", 46063, &seed, &seed_a, &config_a).await;
        let b = live_device_07("b", 46064, &seed, &seed_b, &config_b).await;

        // No 0.6 line, by the identity's own marker; writes go to 0.7 from the first.
        for d in [&a, &b] {
            assert!(!crate::conductor::line_06_wanted(&d.state.identity_root(), Some(&[36u8; 32]), None));
            assert_eq!(crate::hc::active_line(&d.state), Line::V07);
            assert!(crate::hc::line_ports(&d.state, Line::V06).is_err());
            let out = run_pass(&d.state, "born").await;
            assert_eq!(out.skipped.as_deref(), Some("the 0.6 line is not running (nothing to carry from)"));
        }
        let status = status(&a.state);
        assert!(status.moved && status.marker.as_ref().map(|m| m.born).unwrap_or(false));

        // Records on 0.7 only, from both devices, reaching each other.
        crate::sealed::sealed_store_inner(&a.state, "user_profile".into(), serde_json::json!({ "name": "born here" }), vec![], 1_000).await.unwrap();
        assert!(crate::devices::publish_own(&a.state).await.unwrap());
        assert!(crate::devices::publish_own(&b.state).await.unwrap());
        let install_a = crate::paths::install_id(&a.state.data_dir).unwrap();
        let held_a = crate::sealed::sealed_held_on(&a.state, Line::V07).await.unwrap();
        assert!(held_a.contains_key("user_profile") && held_a.contains_key(&crate::devices::device_logical_id(&install_a)), "the profile and a's device record (b's may have arrived already)");
        let install_b = crate::paths::install_id(&b.state.data_dir).unwrap();
        let own_a = crate::devices::list(&a.state).await.unwrap();
        assert_eq!(own_a[0].generation, "holochain-0.7", "a device record names the line it writes on");

        // The lane opens on the one line there is, and the two devices tell
        // each other directly over it.
        let lane_a = crate::backup_lane::Lane::open(&a.state).await.expect("a's lane");
        let lane_b = crate::backup_lane::Lane::open(&b.state).await.expect("b's lane");
        assert!(lane_a.alive().await && lane_b.alive().await);
        assert_eq!(lane_a.line_for("holochain-0.7"), Line::V07);
        assert_eq!(lane_a.line_for("holochain-0.6"), Line::V07, "no 0.6 end: whatever end there is");
        let started = std::time::Instant::now();
        loop {
            crate::devices::announce_to(&a.state, &lane_a, &lane_b.me, Line::V07).await;
            crate::sealed::forget_recent_versions();
            let b_lists_a = crate::devices::list(&b.state).await.map(|l| l.iter().any(|d| d.install_id == install_a)).unwrap_or(false);
            if b_lists_a {
                println!("  b heard a directly over the 0.7 lane after {}s", started.elapsed().as_secs());
                break;
            }
            assert!(started.elapsed().as_secs() < 300, "b did not hear a over the 0.7 lane within 300 s");
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        }
        // And the private network itself carries a's profile to b.
        eventually("b holds a's profile through the 0.7 private network", 300, || async {
            crate::sealed::forget_recent_versions();
            crate::sealed::sealed_list_inner(&b.state).await.map(|l| l.iter().any(|r| r.entry_type == "user_profile")).unwrap_or(false)
        })
        .await;
        let _ = install_b;

        // Sign It on a born identity: the 0.7 cell, read through the path the
        // app uses when there is no 0.6 line.
        assert!(crate::commands::get_my_own_signatures_inner(&a.state).await.unwrap().is_empty());
        let (c07, r07) = crate::signing_07::signing_client(&a.state, Line::V07).await.unwrap();
        let s1 = sign_on_06(&c07, &r07, 7, 70_000, None).await;
        let own = crate::commands::get_my_own_signatures_inner(&a.state).await.unwrap();
        assert_eq!(own.len(), 1);
        assert_eq!(own[0]["action_hash"], hex::encode(&s1));
        assert_eq!(own[0]["signing_app_id"], "flowsta_signing_v1_5@holochain-0.7");

        // ── The identity's device statements on identity 1.5 ──
        let enrollment_public = crate::key_derivation::public_key_of_seed(&crate::key_derivation::new_conductor_seed());
        // A registration that ran before the 0.7 line was up left a pending
        // note; the devices round publishes it (beta8, a born identity).
        crate::device_registry::hold_pending_enrollment(&a.state, &enrollment_public, 1_790_000_000_000);
        assert!(a.state.identity_root().join("enrollment-pending-07").exists());
        crate::device_registry::publish_pending_enrollment_with(&a.state, &[29u8; 32]).await;
        assert!(a.state.identity_root().join("enrollment-published-07").exists(), "pending enrollment key published");
        assert!(!a.state.identity_root().join("enrollment-pending-07").exists(), "pending note removed once published");
        assert!(!crate::identity_07::publish_enrollment_key(&a.state, &[29u8; 32], &enrollment_public, 1_790_000_000_000).await.unwrap(), "published once");
        let key_b = crate::key_derivation::public_key_of_seed(&seed_b);
        // A network read on identity 1.5; a cold conductor answers late (51 s
        // to more than 4 minutes over seven runs), the device's round asks
        // again each minute.
        eventually("identity 1.5 answers that b is not removed", 360, || async { crate::identity_07::removed_on_07(&a.state, &key_b).await == Some(false) }).await;
        crate::identity_07::publish_removal(&a.state, &[29u8; 32], &key_b, 1_790_000_001_000).await.expect("removal published");
        eventually("b reads its own removal from identity 1.5", 360, || async { crate::identity_07::removed_on_07(&b.state, &key_b).await == Some(true) }).await;
        assert!(crate::devices::removed_here_now(&b.state).await.unwrap(), "and stands down on it");


        // ── The restore rule, from the same records ──
        // A device restored on this version shares the identity's 0.7 cell:
        // it sees a's and b's records, both on 0.7, so it wants no 0.6 line.
        let restored = Arc::new(AppState::new(a.dir.join("restored-vault")));
        std::fs::create_dir_all(restored.identity_root()).unwrap();
        mark_restored(&restored.identity_root(), false).unwrap();
        *restored.vault_config.lock().unwrap() = Some(config_a.clone());
        *restored.test_conductor_ports_07.lock().unwrap() = *a.state.test_conductor_ports_07.lock().unwrap();
        *restored.key_store_urls.lock().unwrap() = a.state.key_store_urls.lock().unwrap().clone();
        *restored.unlock_passphrase.lock().unwrap() = Some(lair_keystore_api::dependencies::sodoken::LockedArray::from(b"live-test".to_vec()));
        assert_eq!(crate::hc::active_line(&restored), Line::V07);
        assert!(!crate::conductor::line_06_wanted(&restored.identity_root(), Some(&[36u8; 32]), None), "nothing owed, nothing held: 0.7 first");
        crate::sealed::forget_recent_versions();
        assert_eq!(line_06_wanted_now(&restored).await, Some(false), "every other device it sees is on 0.7");
        // A record of a device still on 1.6.1 (as the catch-up would carry it) changes the answer.
        let old_device = crate::devices::DeviceRecord {
            install_id: "old-1-6-1-device".into(),
            conductor_key: crate::key_derivation::base64_standard_encode(&crate::key_derivation::construct_agent_pub_key_bytes(&[41u8; 32])),
            name: "Old laptop".into(),
            platform: "linux".into(),
            vault_version: "1.6.1".into(),
            generation: "holochain-0.6".into(),
            added_at: 1_000,
            seen_at: 2_000,
            latest_change: 0,
            removed_at: None,
            removed_by: None,
            setting_up: false,
            newest_bundles: false,
        };
        crate::sealed::sealed_store_spec_as(
            &a.state,
            Line::V07,
            StoreSpec { entry_type: crate::devices::DEVICE_ENTRY_TYPE.into(), body: serde_json::to_value(&old_device).unwrap(), refs: vec![], created_at: 1_000, id: Some(crate::devices::device_logical_id("old-1-6-1-device")), updated_at: Some(2_000), deleted: false },
            None,
            Some("old-1-6-1-device".into()),
        )
        .await
        .unwrap();
        crate::sealed::forget_recent_versions();
        assert_eq!(line_06_wanted_now(&restored).await, Some(true), "a device record naming 0.6 wants the 0.6 line");
        // And a restored identity that has heard from nobody wants it too (its others may all be on 1.6.1).
        let alone = Arc::new(AppState::new(a.dir.join("alone-vault")));
        std::fs::create_dir_all(alone.identity_root()).unwrap();
        mark_restored(&alone.identity_root(), false).unwrap();
        assert_eq!(super::status(&alone).line, Line::V07);
        println!("born on 0.7: both devices, {} s total", started.elapsed().as_secs());
    }

    #[test]
    fn an_update_keeps_what_a_later_version_wrote_and_a_new_marker_names_its_line() {
        let dir = std::env::temp_dir().join(format!("fv-move-marker-later-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            crate::paths::moved_07_path(&dir),
            br#"{"v":1,"moved_at_ms":1,"vault_version":"1.9.0","private_records":0,"signatures":0,"revocations":0,"thumbnails":0,"writes_to":"holochain-0.7","listening_since_ms":5,"later":{"x":1},"line_06_needed":null}"#,
        )
        .unwrap();
        record_line_06_decision(&dir, false);
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(crate::paths::moved_07_path(&dir)).unwrap()).unwrap();
        assert_eq!(v["line_06_needed"], serde_json::Value::from(false));
        assert_eq!((v["listening_since_ms"].clone(), v["later"]["x"].clone(), v["writes_to"].clone()), (5.into(), 1.into(), "holochain-0.7".into()), "a later version's keys survive");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        mark_born(&dir).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(crate::paths::moved_07_path(&dir)).unwrap()).unwrap();
        assert_eq!(v["writes_to"], serde_json::Value::from("holochain-0.7"), "a new marker says where the writes go");
        assert!(moved(&dir) && born_on_07(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_marker_round_trips() {
        let dir = std::env::temp_dir().join(format!("fv-move-marker-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!moved(&dir));
        let m = Marker { v: 1, moved_at_ms: 5, vault_version: "1.7.0".into(), private_records: 3, signatures: 2, revocations: 1, thumbnails: 0, born: false, web_era_carried: false, web_era_signatures: 0, restored: false, line_06_needed: None };
        crate::vault::write_atomic(&crate::paths::moved_07_path(&dir), &serde_json::to_vec(&m).unwrap()).unwrap();
        assert!(moved(&dir));
        assert_eq!(marker(&dir), Some(m));
        assert!(!born_on_07(&dir), "a moved identity had a 0.6 line");
        update_marker(&dir, |m| { m.web_era_carried = true; m.web_era_signatures = 4; }).unwrap();
        let m2 = marker(&dir).unwrap();
        assert!(m2.web_era_carried && m2.web_era_signatures == 4 && m2.private_records == 3, "a later fact lands beside the others");
        // A pre-1.7.0 marker shape (no `born`) reads as not born.
        std::fs::write(crate::paths::moved_07_path(&dir), br#"{"v":1,"moved_at_ms":1,"vault_version":"1.7.0","private_records":0,"signatures":0,"revocations":0,"thumbnails":0}"#).unwrap();
        assert!(!born_on_07(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_web_key_learned_after_the_marker_owes_the_web_era_carry() {
        let dir = std::env::temp_dir().join(format!("fv-move-owe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!owe_web_era_carry(&dir), "no marker: nothing to change");
        mark_born(&dir).unwrap();
        assert!(!owe_web_era_carry(&dir), "born: never");
        mark_restored(&dir, false).unwrap();
        assert!(marker(&dir).unwrap().web_era_carried);
        assert!(owe_web_era_carry(&dir), "restored without a web key, then the key is known: owed");
        assert!(!marker(&dir).unwrap().web_era_carried);
        assert!(!owe_web_era_carry(&dir), "already owed: no change");
        update_marker(&dir, |m| { m.web_era_carried = true; m.web_era_signatures = 3; }).unwrap();
        assert!(!owe_web_era_carry(&dir), "already carried signatures: left alone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_0_6_line_is_wanted_from_the_marker_and_the_held_device_records() {
        let dir = std::env::temp_dir().join(format!("fv-move-born-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let key = [40u8; 32];
        // No marker: an identity from before 1.7.0 that has not moved, its
        // 0.6 conductor folder there - 0.6 is its primary.
        std::fs::create_dir_all(crate::paths::conductor_dir(&dir)).unwrap();
        assert!(crate::conductor::line_06_wanted(&dir, Some(&key), None));
        // Moved (a 1.7.0 marker): kept until a pass has carried everything,
        // then not.
        write_marker(&dir, &Marker { v: 1, moved_at_ms: 1, vault_version: "1.7.0".into(), private_records: 0, signatures: 0, revocations: 0, thumbnails: 0, born: false, web_era_carried: true, web_era_signatures: 0, restored: false, line_06_needed: Some(false) }, true).unwrap();
        assert!(crate::conductor::line_06_wanted(&dir, Some(&key), None), "nothing says the 0.6 line was carried");
        flowsta_hc_lines::marker::update_marker(&dir, &MARKER_SPEC, |m| m.carried_all_ms = Some(2)).unwrap();
        assert!(!crate::conductor::line_06_wanted(&dir, Some(&key), None));
        // Born: never.
        mark_born(&dir).unwrap();
        assert!(born_on_07(&dir) && moved(&dir));
        assert!(!crate::conductor::line_06_wanted(&dir, Some(&key), None));
        // Restored identities below never attached 0.6: no 0.6 folder.
        std::fs::remove_dir_all(crate::paths::conductor_dir(&dir)).unwrap();
        // Restored from a web account: the web-era carry is owed → wanted.
        mark_restored(&dir, true).unwrap();
        assert!(marker(&dir).unwrap().restored && !marker(&dir).unwrap().web_era_carried);
        assert!(crate::conductor::line_06_wanted(&dir, Some(&key), None));
        // Restored, nothing owed, nothing held yet: 0.7 first; the first round decides.
        mark_restored(&dir, false).unwrap();
        assert!(!crate::conductor::line_06_wanted(&dir, Some(&key), None));
        record_line_06_decision(&dir, false);
        assert_eq!(marker(&dir).unwrap().line_06_needed, Some(false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_restored_identity_listens_until_its_window_closes() {
        use flowsta_hc_lines::policy::{old_line_wanted, Decision, RetirementPolicy, Siblings, Why};
        if std::env::var("VAULT_TEST_ALONE_WINDOW").is_err() {
            let p = retirement();
            assert_eq!((p.alone_after, p.alone_rounds), (Some(std::time::Duration::from_secs(14 * 24 * 60 * 60)), 30), "14 days and 30 reachable rounds");
        }
        let short = test_alone_window(Some("120, 2")).unwrap();
        assert_eq!((short.alone_after, short.alone_rounds), (Some(std::time::Duration::from_secs(120)), 2));
        assert!(test_alone_window(Some("soon")).is_none() && test_alone_window(None).is_none());

        let dir = std::env::temp_dir().join(format!("fv-move-alone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let window = || match flowsta_hc_lines::marker::Marker::load(&dir, &MARKER_SPEC) {
            flowsta_hc_lines::marker::MarkerRead::Present(m) => (m.listening_since_ms, m.reachable_rounds),
            other => panic!("{other:?}"),
        };
        mark_restored(&dir, false).unwrap();
        assert!(matches!(window(), (Some(_), 0)), "a restore starts its window");
        let p = RetirementPolicy { alone_after: Some(std::time::Duration::ZERO), alone_rounds: 2 };
        let decide = || old_line_wanted(&line_facts(&dir, None, Siblings::NoneHeardYet), &p, &MARKER_SPEC);
        assert_eq!(decide(), Decision::Wanted(Why::Listening), "no reachable round yet");
        let tally = flowsta_hc_lines::marker::ListenTally::new();
        for rounds in [10, 11, 12] {
            tally.note(&dir, &MARKER_SPEC, rounds, p.alone_rounds, now_ms()).unwrap();
        }
        assert_eq!(window().1, 2);
        assert_eq!(decide(), Decision::NotWanted(Why::Alone));
        // Restored under 1.7.0 (no start): listening until a round starts the window.
        flowsta_hc_lines::marker::update_marker(&dir, &MARKER_SPEC, |m| m.listening_since_ms = None).unwrap();
        assert_eq!(decide(), Decision::Wanted(Why::Listening));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
