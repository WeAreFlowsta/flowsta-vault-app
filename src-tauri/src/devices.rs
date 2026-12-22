//! The devices of one identity, as each of them knows them.
//!
//! Every device keeps one record about itself in the identity's private
//! network: what it is called, which conductor key it runs, which version
//! it is on and how recent the records it holds are. The records are
//! ordinary sealed records (type `device`, one logical id per install), so
//! they reach every other device with everything else and the newest
//! version of each wins.
//!
//! This is what a device knows about its siblings without any server. It
//! decides nothing about who may sign in.

use crate::commands::AppState;
use crate::sealed::{SealedListItem, StoreSpec};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::path::Path;

/// Devices on different network generations cannot sync with each other.
/// Bumped with a breaking conductor upgrade.
/// The generation a device record names before the move (see `hc::Line`).
pub const NETWORK_GENERATION: &str = "holochain-0.6";

pub const DEVICE_ENTRY_TYPE: &str = "device";
/// A removal is its own record, so that a removed device's routine refresh
/// of its record (written before it heard) can never overwrite it.
pub const REMOVAL_ENTRY_TYPE: &str = "device_removed";

/// A device refreshes its own record at most this often when nothing about
/// it changed: each refresh is a new entry every device keeps.
const REFRESH_AFTER_MS: u64 = 24 * 60 * 60 * 1000;

/// A device whose records changed says so again no sooner than this (the
/// other devices read "up to date" from it).
const REFRESH_AFTER_CHANGE_MS: u64 = 4 * 60 * 1000;

/// A device that has not refreshed its record for this long is "not seen".
const NOT_SEEN_AFTER_MS: u64 = 3 * REFRESH_AFTER_MS;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DeviceRecord {
    pub install_id: String,
    /// The conductor agent key this device runs (standard base64 of the 39
    /// bytes, network form).
    pub conductor_key: String,
    pub name: String,
    /// "linux", "macos" or "windows".
    pub platform: String,
    pub vault_version: String,
    pub generation: String,
    pub added_at: u64,
    /// When this device last wrote this record (ms).
    pub seen_at: u64,
    /// The newest version time among the records this device held then
    /// (device records left out).
    pub latest_change: u64,
    #[serde(default)]
    pub removed_at: Option<u64>,
    /// The install that removed it.
    #[serde(default)]
    pub removed_by: Option<String>,
    /// This device joined the identity and is still receiving what the
    /// others hold (its first complete round has not finished). Its newest
    /// record says nothing about the older ones, so the other devices show
    /// it as receiving instead of comparing times. Absent on older records.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub setting_up: bool,
    /// This device loads the newest identity and signing bundles alone
    /// (`bundles`): the identity has no records on the older ones. A device
    /// that set the identity up from its recovery phrase learns it from
    /// here. Absent on older records.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub newest_bundles: bool,
}

pub fn device_logical_id(install_id: &str) -> String {
    format!("{}:{}", DEVICE_ENTRY_TYPE, install_id)
}

/// A device (this install running this key) was removed from the identity.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DeviceRemoval {
    pub install_id: String,
    pub conductor_key: String,
    pub removed_at: u64,
    pub removed_by: String,
}

pub fn removal_logical_id(install_id: &str, conductor_key: &str) -> String {
    format!("{}:{}:{}", REMOVAL_ENTRY_TYPE, install_id, conductor_key)
}

/// How one device stands, seen from another. The page turns each into one
/// short line.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum DeviceState {
    ThisDevice,
    /// This device, before its first record is written (a device that just
    /// joined, until its first round).
    ThisDeviceSettingUp,
    /// Holds everything; last heard from at this time (ms).
    UpToDate { at: u64 },
    /// Joined the identity and is still receiving what the others hold;
    /// last heard from at this time (ms).
    SettingUp { at: u64 },
    /// Holds less than this device; last heard from at this time (ms).
    LastSynced { at: u64 },
    NotSeenSince { at: u64 },
    /// On another network generation: it syncs again once it is updated.
    NeedsUpdate,
    Removed,
}

/// The state of `device` as the device `viewer_install_id` sees it now.
/// `viewer_latest_change` is the newest version time the viewer holds.
/// `last_heard_ms` is when the viewer last heard the device directly (its
/// announcement arrived), which can be much later than the time inside the
/// device's own record: a record is rewritten on a change, a version change
/// or once a day, an announcement comes every minute or two. The state's
/// `at` is the later of the two (10-26: Linux said "last heard from Oct 25"
/// of a Windows it had heard a minute earlier).
pub fn device_state(device: &DeviceRecord, viewer_install_id: &str, viewer_generation: &str, viewer_latest_change: u64, now_ms: u64, last_heard_ms: Option<u64>) -> DeviceState {
    if device.removed_at.is_some() {
        return DeviceState::Removed;
    }
    if device.install_id == viewer_install_id {
        return DeviceState::ThisDevice;
    }
    // A device on the other network generation syncs with this one again
    // once it has moved too (its record says which line it writes on).
    if device.generation != viewer_generation {
        return DeviceState::NeedsUpdate;
    }
    let at = last_heard_ms.map(|h| h.max(device.seen_at)).unwrap_or(device.seen_at);
    if now_ms.saturating_sub(at) > NOT_SEEN_AFTER_MS {
        return DeviceState::NotSeenSince { at };
    }
    if device.setting_up {
        return DeviceState::SettingUp { at };
    }
    if device.latest_change >= viewer_latest_change {
        DeviceState::UpToDate { at }
    } else {
        DeviceState::LastSynced { at }
    }
}

/// Which side runs the older Vault when two devices are on different
/// network generations: "it" (the other device) or "this" (this one). The
/// row then names the device that needs the update, never the wrong one.
pub fn older_side(device_generation: &str, viewer_generation: &str) -> Option<&'static str> {
    match device_generation.cmp(viewer_generation) {
        std::cmp::Ordering::Less => Some("it"),
        std::cmp::Ordering::Greater => Some("this"),
        std::cmp::Ordering::Equal => None,
    }
}

/// Whether a device should write its record again: when something about it
/// changed, or when the last one is a day old.
pub fn needs_refresh(existing: Option<&DeviceRecord>, current: &DeviceRecord) -> bool {
    let Some(existing) = existing else {
        return true;
    };
    if existing.removed_at.is_some() {
        // A removed device does not write itself back in. The same install
        // added again runs a new key: that is a new device.
        return existing.conductor_key != current.conductor_key;
    }
    existing.conductor_key != current.conductor_key
        || existing.name != current.name
        || existing.platform != current.platform
        || existing.vault_version != current.vault_version
        || existing.generation != current.generation
        || existing.setting_up != current.setting_up
        || existing.newest_bundles != current.newest_bundles
        || current.seen_at.saturating_sub(existing.seen_at) >= REFRESH_AFTER_MS
        || (current.latest_change > existing.latest_change
            && current.seen_at.saturating_sub(existing.seen_at) >= REFRESH_AFTER_CHANGE_MS)
}

/// Whether the records say this device (this install, running this key)
/// was removed from the identity.
pub fn removed_here(devices: &[DeviceRecord], install_id: &str, conductor_key: &str) -> bool {
    devices
        .iter()
        .any(|d| d.install_id == install_id && d.conductor_key == conductor_key && d.removed_at.is_some())
}

/// The newest version time among records that are not device records.
pub fn latest_change(records: &[SealedListItem]) -> u64 {
    records
        .iter()
        .filter(|r| r.entry_type != DEVICE_ENTRY_TYPE)
        .map(|r| r.updated_at)
        .max()
        .unwrap_or(0)
}

fn parse(item: &SealedListItem) -> Option<DeviceRecord> {
    if item.entry_type != DEVICE_ENTRY_TYPE {
        return None;
    }
    serde_json::from_value(item.body.clone()).ok()
}

/// Every device record in a listing, newest-added first, with removals
/// applied: a device whose key has a removal record reads as removed
/// whatever its own record says.
pub fn devices_in(records: &[SealedListItem]) -> Vec<DeviceRecord> {
    let removals: Vec<DeviceRemoval> = records
        .iter()
        .filter(|r| r.entry_type == REMOVAL_ENTRY_TYPE)
        .filter_map(|r| serde_json::from_value(r.body.clone()).ok())
        .collect();
    let mut devices: Vec<DeviceRecord> = records.iter().filter_map(parse).collect();
    for device in &mut devices {
        if device.removed_at.is_some() {
            continue;
        }
        if let Some(removal) = removals.iter().find(|x| x.install_id == device.install_id && x.conductor_key == device.conductor_key) {
            device.removed_at = Some(removal.removed_at);
            device.removed_by = Some(removal.removed_by.clone());
        }
    }
    devices.sort_by(|a, b| b.added_at.cmp(&a.added_at).then_with(|| a.install_id.cmp(&b.install_id)));
    devices
}

/// The conductor key of every device the identity has or had, as written
/// in its own records (removed devices and earlier keys of a device added
/// again included: what they signed is still this person's).
pub fn conductor_keys_ever(records: &[SealedListItem]) -> Vec<String> {
    let mut keys: Vec<String> = devices_in(records).into_iter().map(|d| d.conductor_key).collect();
    keys.extend(
        records
            .iter()
            .filter(|r| r.entry_type == REMOVAL_ENTRY_TYPE)
            .filter_map(|r| serde_json::from_value::<DeviceRemoval>(r.body.clone()).ok())
            .map(|x| x.conductor_key),
    );
    keys.sort();
    keys.dedup();
    keys
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The name the person gave this device, if any (Settings → Devices).
pub fn given_device_name(device_root: &Path) -> Option<String> {
    std::fs::read_to_string(crate::paths::device_name_path(device_root))
        .ok()
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
}

/// What this device is called to the identity's other devices: the name the
/// person gave it, else the computer's hostname. Hostnames name the machine
/// ("WhitedoveDM", "DESKTOP-7F3K2") and two accounts on one PC share one,
/// so a rename exists (10-21).
pub fn this_device_name(device_root: &Path) -> String {
    given_device_name(device_root).unwrap_or_else(|| {
        sysinfo::System::host_name()
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "This device".to_string())
    })
}

/// Name this device. The record carries the new name to the other devices
/// at once (its name changed, so it is written again), and they hear it
/// directly; apps read it through `GET /devices` and `other_devices`.
#[tauri::command]
pub async fn rename_this_device(state: tauri::State<'_, Arc<AppState>>, name: String) -> Result<String, String> {
    let name = name.trim().to_string();
    if name.is_empty() || name.chars().count() > 40 {
        return Err("A device name is 1 to 40 characters.".into());
    }
    crate::vault::write_atomic(&crate::paths::device_name_path(&state.data_dir), name.as_bytes()).map_err(|e| e.to_string())?;
    if state.vault_config.lock().unwrap().is_some() {
        match publish_own(state.inner()).await {
            Ok(_) => announce_again(),
            Err(e) => log::info!("Device renamed to {:?}; its record follows at the next round: {}", name, e),
        }
    }
    Ok(name)
}

/// This device's record as it stands now, keeping what an earlier record of
/// it fixed (when it was added, a name the person gave it).
fn own_record(state: &AppState, existing: Option<&DeviceRecord>, latest_change: u64) -> Result<DeviceRecord, String> {
    let install_id = crate::paths::install_id(&state.data_dir).ok_or("no install id")?;
    let conductor_key = {
        let config = state.vault_config.lock().unwrap();
        let seed = config
            .as_ref()
            .ok_or("vault_locked")?
            .conductor_seed_bytes()
            .ok_or("no conductor seed")?;
        crate::key_derivation::base64_standard_encode(&crate::key_derivation::holo_agent_pub_key_bytes(
            &crate::key_derivation::public_key_of_seed(&seed),
        ))
    };
    let now = now_ms();
    Ok(DeviceRecord {
        install_id,
        conductor_key,
        name: given_device_name(&state.data_dir).or_else(|| existing.map(|e| e.name.clone())).unwrap_or_else(|| this_device_name(&state.data_dir)),
        platform: std::env::consts::OS.to_string(),
        vault_version: env!("CARGO_PKG_VERSION").to_string(),
        generation: crate::hc::active_line(state).generation().to_string(),
        added_at: existing.map(|e| e.added_at).unwrap_or(now),
        seen_at: now,
        latest_change,
        removed_at: None,
        removed_by: None,
        setting_up: setting_up_here(state),
        newest_bundles: crate::bundles::newest_only(&state.identity_root()),
    })
}

/// Joined an existing identity and has not yet finished its first complete
/// round (the setup-done marker is not written).
pub(crate) fn setting_up_here(state: &AppState) -> bool {
    let joined = state.vault_config.lock().unwrap().as_ref().map(|c| c.joined_existing).unwrap_or(false);
    joined && !crate::paths::setup_done_path(&state.identity_root()).exists()
}

/// A device as this one last saw it. Kept on this device only.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct KnownDevice {
    pub install_id: String,
    pub conductor_key: String,
    pub removed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DeviceChange {
    Added(DeviceRecord),
    Removed(DeviceRecord),
}

fn known(devices: &[DeviceRecord]) -> Vec<KnownDevice> {
    devices
        .iter()
        .map(|d| KnownDevice { install_id: d.install_id.clone(), conductor_key: d.conductor_key.clone(), removed: d.removed_at.is_some() })
        .collect()
}

/// What changed among the identity's OTHER devices since this one last
/// looked: a device added after this one that it had not seen, or one
/// removed by another device. Devices that were there before this one
/// joined are not news when their records arrive.
/// `before` is `None` the first time (nothing to compare with).
pub fn changes_since(before: Option<&[KnownDevice]>, devices: &[DeviceRecord], me: &str) -> Vec<DeviceChange> {
    let Some(before) = before else {
        return Vec::new();
    };
    // Until this device's own record is in its list it cannot tell which
    // devices were there first, so nothing is news yet: a device being set
    // up used to say a device that was there before it "was added".
    let Some(my_added_at) = devices.iter().find(|d| d.install_id == me).map(|d| d.added_at) else {
        return Vec::new();
    };
    let mut changes = Vec::new();
    for device in devices.iter().filter(|d| d.install_id != me) {
        let seen = before
            .iter()
            .find(|k| k.install_id == device.install_id && k.conductor_key == device.conductor_key);
        match (seen, device.removed_at.is_some()) {
            (None, false) if device.added_at > my_added_at => changes.push(DeviceChange::Added(device.clone())),
            (Some(k), true) if !k.removed && device.removed_by.as_deref() != Some(me) => {
                changes.push(DeviceChange::Removed(device.clone()))
            }
            _ => {}
        }
    }
    changes
}

/// This device just added another one: it is not news here.
pub fn remember_added(state: &AppState, install_id: &str, device_public: &[u8; 32]) {
    let path = crate::paths::known_devices_path(&state.identity_root());
    let mut list: Vec<KnownDevice> = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    list.push(KnownDevice {
        install_id: install_id.to_string(),
        conductor_key: crate::key_derivation::base64_standard_encode(&crate::key_derivation::holo_agent_pub_key_bytes(device_public)),
        removed: false,
    });
    if let Ok(bytes) = serde_json::to_vec(&list) {
        let _ = std::fs::write(&path, bytes);
    }
}

/// The 32-byte key of every device this device has known for the identity
/// (removed ones and earlier keys included), from the file it keeps. No
/// network and no cell is needed to answer.
pub fn known_device_keys(state: &AppState) -> Vec<[u8; 32]> {
    let path = crate::paths::known_devices_path(&state.identity_root());
    let list: Vec<KnownDevice> = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    list.iter()
        .filter_map(|k| crate::commands::base64_standard_decode(&k.conductor_key).ok())
        .filter(|raw| raw.len() == 39)
        .filter_map(|raw| raw[3..35].try_into().ok())
        .collect()
}

/// How many devices the identity had when this device last looked, from the
/// file it keeps: an answer before the network is up, so the count on screen
/// starts from what is already known.
#[tauri::command]
pub fn devices_known_count(state: tauri::State<'_, Arc<AppState>>) -> usize {
    known_device_count(&state.identity_root())
}

/// How many devices (this one included) this Vault knew of the last time
/// it read the identity's list - known before the network is up.
pub fn known_device_count(identity_root: &std::path::Path) -> usize {
    let path = crate::paths::known_devices_path(identity_root);
    let list: Vec<KnownDevice> = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mut installs: Vec<&str> = list.iter().filter(|k| !k.removed).map(|k| k.install_id.as_str()).collect();
    installs.sort();
    installs.dedup();
    installs.len().max(1)
}

/// Whether the agent key is a device of this identity that has not been
/// removed, by the list this device keeps of the devices it has seen (a
/// plain file, written each round while unlocked, so it answers on a locked
/// Vault too). No list yet: nobody is known.
pub fn is_current_device(identity_root: &std::path::Path, agent_39: &[u8]) -> bool {
    let wanted = crate::key_derivation::base64_standard_encode(agent_39);
    let known: Vec<KnownDevice> = std::fs::read(crate::paths::known_devices_path(identity_root)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    current_among(&known, &wanted)
}

fn current_among(known: &[KnownDevice], conductor_key: &str) -> bool {
    // A key that was removed stays refused even if another entry names it.
    known.iter().any(|k| k.conductor_key == conductor_key) && !known.iter().any(|k| k.conductor_key == conductor_key && k.removed)
}

/// What the identity's public record said of an asking device, and when.
static ASKER_REMOVED: std::sync::Mutex<Option<std::collections::HashMap<Vec<u8>, (bool, std::time::Instant)>>> = std::sync::Mutex::new(None);
const ASKER_REMOVED_KEPT: std::time::Duration = std::time::Duration::from_secs(600);

/// Whether a device that asks this one for a backup file may have it: one
/// of the identity's devices as this device knows them, and not removed by
/// the identity's own public record (asked at most every ten minutes per
/// device; when that cannot be answered, this device's own list decides).
pub async fn may_be_served(state: &Arc<AppState>, agent_39: &[u8]) -> bool {
    if !is_current_device(&state.identity_root(), agent_39) {
        return false;
    }
    if agent_39.len() != 39 {
        return false;
    }
    let remembered = ASKER_REMOVED.lock().unwrap().as_ref().and_then(|m| m.get(agent_39).filter(|(_, at)| at.elapsed() < ASKER_REMOVED_KEPT).map(|(r, _)| *r));
    let removed = match remembered {
        Some(removed) => removed,
        None => {
            let key: [u8; 32] = agent_39[3..35].try_into().expect("32 of 39 bytes");
            match crate::identity_07::removed_on_07(state, &key).await {
                Some(removed) => {
                    ASKER_REMOVED.lock().unwrap().get_or_insert_with(Default::default).insert(agent_39.to_vec(), (removed, std::time::Instant::now()));
                    removed
                }
                None => false,
            }
        }
    };
    !removed
}

/// A removal whose public record is still to be published.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct OwedRemoval {
    /// Standard base64 of the removed device's 32-byte key.
    device_key: String,
    at_ms: i64,
}

/// Whether a removal made here still has its public record to publish.
pub(crate) fn removal_owed(root: &std::path::Path) -> bool {
    !owed_removals(root).is_empty()
}

fn owed_removals(root: &std::path::Path) -> Vec<OwedRemoval> {
    std::fs::read(crate::paths::removals_owed_path(root)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn write_owed_removals(root: &std::path::Path, owed: &[OwedRemoval]) {
    let path = crate::paths::removals_owed_path(root);
    if owed.is_empty() {
        let _ = std::fs::remove_file(path);
    } else if let Ok(bytes) = serde_json::to_vec(owed) {
        let _ = crate::vault::write_atomic(&path, &bytes);
    }
}

fn owe_removal(root: &std::path::Path, device_key_32: &[u8; 32], at_ms: i64) {
    let mut owed = owed_removals(root);
    let device_key = crate::key_derivation::base64_standard_encode(device_key_32);
    if !owed.iter().any(|o| o.device_key == device_key) {
        owed.push(OwedRemoval { device_key, at_ms });
        write_owed_removals(root, &owed);
    }
}

/// Publish the removals still owed to the identity's public record: each
/// unlocked round, until each one is there. Returns how many remain.
pub async fn publish_owed_removals(state: &Arc<AppState>) -> usize {
    let root = state.identity_root();
    let owed = owed_removals(&root);
    if owed.is_empty() {
        return 0;
    }
    let identity_seed: Option<[u8; 32]> = state.vault_config.lock().unwrap().as_ref().and_then(|c| c.device_seed.as_deref()).and_then(|s| s.try_into().ok());
    let Some(identity_seed) = identity_seed else {
        return owed.len();
    };
    let mut left = Vec::new();
    for o in owed {
        let key: Option<[u8; 32]> = crate::commands::base64_standard_decode(&o.device_key).ok().and_then(|b| b.try_into().ok());
        let Some(key) = key else { continue };
        // Already there (another device of the identity published it)?
        if crate::identity_07::removal_published(state, &key).await {
            continue;
        }
        match crate::identity_07::publish_removal(state, &identity_seed, &key, o.at_ms).await {
            Ok(()) => log::info!("[identity 1.5] a removal that was owed is published"),
            Err(_) => left.push(o),
        }
    }
    // The identity may have changed while this ran.
    if state.identity_root() == root {
        write_owed_removals(&root, &left);
    }
    left.len()
}

/// The identity's devices as the last unlocked round listed them, kept in
/// memory while the Vault is locked and still syncing, so a linked app can
/// still be told which devices there are (`GET /devices`). Never written to
/// disk; gone when syncing stops or the Vault closes.
static KEPT_LIST: std::sync::Mutex<Option<(std::path::PathBuf, Vec<DeviceRecord>, u64)>> = std::sync::Mutex::new(None);

fn keep_list(identity_root: &std::path::Path, devices: &[DeviceRecord]) {
    *KEPT_LIST.lock().unwrap() = Some((identity_root.to_path_buf(), devices.to_vec(), now_ms()));
}

pub fn forget_kept_list() {
    *KEPT_LIST.lock().unwrap() = None;
}

/// The kept list for this identity and when it was read (ms).
pub fn kept_list(identity_root: &std::path::Path) -> Option<(Vec<DeviceRecord>, u64)> {
    KEPT_LIST.lock().unwrap().as_ref().filter(|(root, _, _)| root == identity_root).map(|(_, devices, at)| (devices.clone(), *at))
}

/// Notice devices added or removed elsewhere: one Activity line each and a
/// `devices-changed` event for the page. Returns the changes.
pub async fn notice_changes(state: &Arc<AppState>) -> Result<Vec<DeviceChange>, String> {
    let devices = list(state).await?;
    keep_list(&state.identity_root(), &devices);
    let me = crate::paths::install_id(&state.data_dir).ok_or("no install id")?;
    let path = crate::paths::known_devices_path(&state.identity_root());
    let before: Option<Vec<KnownDevice>> = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let changes = changes_since(before.as_deref(), &devices, &me);
    for change in &changes {
        match change {
            DeviceChange::Added(d) => state.activity.record(
                "device_added_elsewhere",
                format!("{} was added to your identity", d.name),
                Some("Not you? Remove it in Settings, Devices.".into()),
                None,
                None,
            ),
            DeviceChange::Removed(d) => {
                state.activity.record("device_removed_elsewhere", format!("{} was removed from your devices", d.name), None, None, None)
            }
        }
    }
    let mut now = known(&devices);
    // A device this one added whose record has not arrived yet stays known.
    for earlier in before.as_deref().unwrap_or(&[]) {
        if !now.iter().any(|k| k.install_id == earlier.install_id && k.conductor_key == earlier.conductor_key) {
            now.push(earlier.clone());
        }
    }
    if before.as_deref() != Some(now.as_slice()) {
        if let Ok(bytes) = serde_json::to_vec(&now) {
            let _ = std::fs::write(&path, bytes);
        }
    }
    Ok(changes)
}

/// Whether this device reads itself as removed, from the records it holds now.
pub async fn removed_here_now(state: &Arc<AppState>) -> Result<bool, String> {
    let records = crate::sealed::sealed_list_inner(state).await?;
    let install_id = crate::paths::install_id(&state.data_dir).ok_or("no install id")?;
    let current = own_record(state, None, 0)?;
    if removed_here(&devices_in(&records), &install_id, &current.conductor_key) {
        return Ok(true);
    }
    // And the identity's public word on identity 1.5, when the 0.7 line is up.
    let own_key: Option<[u8; 32]> = state.vault_config.lock().unwrap().as_ref().and_then(|c| c.conductor_seed_bytes()).map(|s| crate::key_derivation::public_key_of_seed(&s));
    if let Some(key) = own_key {
        if crate::identity_07::removed_on_07(state, &key).await == Some(true) {
            log::info!("[identity 1.5] this device is removed, by the identity's own record");
            return Ok(true);
        }
    }
    Ok(false)
}

/// The identity's devices as this device knows them.
/// When the device records were last asked of the other devices: (first
/// ask this session, last ask).
static NETWORK_ASKED: std::sync::Mutex<Option<(std::time::Instant, std::time::Instant)>> = std::sync::Mutex::new(None);

/// Ask the other devices for the device records: each minute for the first
/// quarter hour (a device that just joined, or one back from a long time
/// off, learns its siblings at once), then every ten minutes. Failing is
/// fine - the records still arrive with the background sync.
pub async fn ask_network_for_devices(state: &Arc<AppState>) {
    let now = std::time::Instant::now();
    let due = match *NETWORK_ASKED.lock().unwrap() {
        None => true,
        Some((first, last)) => {
            let every = if now.duration_since(first) < std::time::Duration::from_secs(15 * 60) { 55 } else { 600 };
            now.duration_since(last) >= std::time::Duration::from_secs(every)
        }
    };
    if !due {
        return;
    }
    match crate::sealed::fetch_device_records(state).await {
        Ok(n) => log::info!("Device records from the other devices: {}", n),
        Err(e) => log::info!("Device records not asked of the other devices: {}", e.chars().take(120).collect::<String>()),
    }
    let mut asked = NETWORK_ASKED.lock().unwrap();
    let first = asked.map(|(f, _)| f).unwrap_or(now);
    *asked = Some((first, now));
}

/// The next unlock asks again, each minute at first.
pub fn forget_network_asked() {
    *NETWORK_ASKED.lock().unwrap() = None;
    *ANNOUNCED.lock().unwrap() = None;
    *HEARD.lock().unwrap() = None;
    *SIBLING_HOLDS.lock().unwrap() = None;
}

/// How long ago this session first asked the other devices (None = not yet).
fn session_age() -> Option<std::time::Duration> {
    NETWORK_ASKED.lock().unwrap().map(|(first, _)| first.elapsed())
}

/// Siblings this device has told about itself this session, and when.
static ANNOUNCED: std::sync::Mutex<Option<std::collections::HashMap<String, std::time::Instant>>> = std::sync::Mutex::new(None);
/// While unlocked, a device announces itself this often (after its first
/// quarter hour, when it announces each minute).
pub const ANNOUNCE_EVERY_SECS: u64 = 120;

/// When each device of the identity was last heard from directly (its
/// announcement arrived), by install id, seconds since the epoch.
static HEARD_AT: std::sync::Mutex<Option<std::collections::HashMap<String, u64>>> = std::sync::Mutex::new(None);

pub fn note_heard(install_id: &str) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    HEARD_AT.lock().unwrap().get_or_insert_with(Default::default).insert(install_id.to_string(), now);
    // Its record came with the message, which only an unlocked Vault sends.
    if let Some(locked) = HEARD_LOCKED.lock().unwrap().as_mut() {
        locked.remove(install_id);
    }
}

/// Devices whose latest message was the short "here" a Vault sends while it
/// is locked and still syncing (nothing sealed in it: a locked Vault cannot
/// seal). The row reads "Online (locked)".
static HEARD_LOCKED: std::sync::Mutex<Option<std::collections::HashSet<String>>> = std::sync::Mutex::new(None);

/// A "here" arrived from this agent key. Counted only when the key is a
/// current device of the identity, by the file this device keeps.
pub fn note_heard_here(identity_root: &std::path::Path, agent_39: &[u8]) -> bool {
    let wanted = crate::key_derivation::base64_standard_encode(agent_39);
    let known: Vec<KnownDevice> = std::fs::read(crate::paths::known_devices_path(identity_root)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let Some(install_id) = install_id_among(&known, &wanted) else { return false };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    HEARD_AT.lock().unwrap().get_or_insert_with(Default::default).insert(install_id.clone(), now);
    HEARD_LOCKED.lock().unwrap().get_or_insert_with(Default::default).insert(install_id);
    true
}

/// The install a conductor key belongs to, when it is a current device.
fn install_id_among(known: &[KnownDevice], conductor_key: &str) -> Option<String> {
    if !current_among(known, conductor_key) {
        return None;
    }
    known.iter().find(|k| k.conductor_key == conductor_key).map(|k| k.install_id.clone())
}

pub fn heard_locked(install_id: &str) -> bool {
    HEARD_LOCKED.lock().unwrap().as_ref().map(|m| m.contains(install_id)).unwrap_or(false)
}

pub fn heard_at(install_id: &str) -> Option<u64> {
    HEARD_AT.lock().unwrap().as_ref().and_then(|m| m.get(install_id).copied())
}

/// Siblings heard from directly this session (their conductor keys).
static HEARD: std::sync::Mutex<Option<std::collections::HashSet<String>>> = std::sync::Mutex::new(None);

fn key_text(agent: &holochain_types::prelude::AgentPubKey) -> String {
    crate::key_derivation::base64_standard_encode(agent.get_raw_39())
}

/// A sibling reached this device directly: it is reachable this session.
pub fn heard_from(agent: &holochain_types::prelude::AgentPubKey) {
    HEARD.lock().unwrap().get_or_insert_with(Default::default).insert(key_text(agent));
}

/// Whether a sibling has reached this device directly this session.
pub fn was_heard(agent: &holochain_types::prelude::AgentPubKey) -> bool {
    HEARD.lock().unwrap().as_ref().map(|h| h.contains(&key_text(agent))).unwrap_or(false)
}

/// What a device holds: its private records (stored versions, device
/// records left out) and the other devices' backups it should keep, with how
/// much of those is still to come. Sent with its record (sealed), so a
/// device being set up, and the devices it is catching up with, can show
/// how far it has got.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Holds {
    pub records: u64,
    pub backups_wanted: u64,
    pub backups_pending: u64,
    /// Still receiving what the others hold (its first complete round).
    #[serde(default)]
    pub setting_up: bool,
}

/// What each sibling said it holds, by install id, and when (ms).
static SIBLING_HOLDS: std::sync::Mutex<Option<std::collections::HashMap<String, (Holds, u64)>>> = std::sync::Mutex::new(None);

pub fn note_holds(install_id: &str, holds: Holds) {
    SIBLING_HOLDS.lock().unwrap().get_or_insert_with(Default::default).insert(install_id.to_string(), (holds, now_ms()));
}

pub async fn own_holds(state: &Arc<AppState>) -> Holds {
    let count = |v: &[crate::sealed::StoredVersion]| v.iter().filter(|x| x.payload.entry_type != DEVICE_ENTRY_TYPE && x.payload.entry_type != REMOVAL_ENTRY_TYPE).count() as u64;
    let active = crate::sealed::sealed_versions(state).await.map(|v| count(&v)).unwrap_or(0);
    // A sibling still on 0.6 counts what it holds there, superseded versions
    // included, and this device's attached 0.6 cell holds that same set
    // (dual write and gossip), while its 0.7 view is reduced to the newest
    // version of each record. Count what this device holds on both lines,
    // or a device beside a 1.6.1 sibling reads as behind for good and its
    // "on its way" card never leaves (mixed leg, 10-27).
    let attached_06 = if crate::hc::active_line(state) == crate::hc::Line::V07 {
        crate::sealed::sealed_versions_on(state, crate::hc::Line::V06).await.ok().map(|v| count(&v))
    } else {
        None
    };
    let records = records_held(active, attached_06);
    let (backups_wanted, backups_pending) = crate::backup_sync::copies_progress(&state.identity_root());
    Holds { records, backups_wanted, backups_pending, setting_up: setting_up_here(state) }
}

/// What this device holds, counted the way a sibling counts: the larger of
/// its active line's view and its attached 0.6 line's, when it has one.
pub fn records_held(active: u64, attached_06: Option<u64>) -> u64 {
    flowsta_hc_lines::records_held(active, attached_06)
}

/// Whether this device still has records to receive: the private network
/// says a sibling holds clearly more than here, or, where the conductor
/// does not say, a sibling said it holds more records. 10-17: a Mac called
/// itself done at 72% of the records, and its banner went.
pub async fn still_receiving_records(state: &Arc<AppState>) -> bool {
    if let Some(behind) = crate::sealed::private_ops_behind(state).await {
        return behind;
    }
    let mine = own_holds(state).await.records;
    SIBLING_HOLDS
        .lock()
        .unwrap()
        .as_ref()
        .map(|m| m.values().any(|(holds, _)| holds.records > mine))
        .unwrap_or(false)
}

/// Why a joined device's setup is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupDone {
    /// The person said this is the identity's only device.
    SaidOnlyDevice,
    /// Every device heard this session holds no more than this one.
    HasWhatHeardDevicesHold,
    /// The person chose to continue without a device that was not heard.
    ContinuedWithout,
}

/// What the rule reads. There is no clock here on purpose: until 1.8.0 a
/// device that heard nobody for ten minutes wrote its setup-done mark, said
/// "This device has everything from the other devices" and told them so.
#[derive(Debug, Clone, PartialEq)]
pub struct SetupFacts {
    pub has_other_device: Option<bool>,
    pub continued_without: bool,
    /// A full round finished with nothing failing.
    pub round_complete: bool,
    /// Records held here.
    pub mine: u64,
    /// What each device heard directly this session, and not itself being
    /// set up, said it holds (`None`: heard, and has not said).
    pub heard_settled: Vec<Option<u64>>,
    /// Records are still arriving from a device that was heard.
    pub still_arriving: bool,
}

/// Setup is done for one of three reasons, and for no other.
pub fn setup_done(f: &SetupFacts) -> Option<SetupDone> {
    if f.continued_without {
        return Some(SetupDone::ContinuedWithout);
    }
    if !f.round_complete {
        return None;
    }
    if f.has_other_device == Some(false) {
        return Some(SetupDone::SaidOnlyDevice);
    }
    if f.still_arriving || f.heard_settled.is_empty() {
        return None;
    }
    f.heard_settled
        .iter()
        .all(|h| matches!(h, Some(records) if *records <= f.mine))
        .then_some(SetupDone::HasWhatHeardDevicesHold)
}

/// Whether a device being set up runs this round in full (only a full round
/// ends setup): its first ten rounds, and every round once a device that is
/// not itself being set up has been heard this session.
pub fn setup_rounds_are_full(pass: u32, full_every: u32, heard_a_settled_device: bool) -> bool {
    pass < 2 * full_every || heard_a_settled_device
}

/// What the devices heard this session that are not being set up said they hold.
pub fn heard_settled_holds() -> Vec<Option<u64>> {
    SIBLING_HOLDS
        .lock()
        .unwrap()
        .as_ref()
        .map(|m| m.values().filter(|(h, _)| !h.setting_up).map(|(h, _)| Some(h.records)).collect())
        .unwrap_or_default()
}

/// Whether a settled sibling has said what it holds and this device holds
/// at least that many records. A sibling's count includes its profile
/// record if it has one, so matched counts mean nothing is left to wait
/// for: an identity without a profile record no longer keeps its "on its
/// way" card up for ten minutes after the bars are full (10-27, Linux).
pub fn siblings_matched_in(siblings: Option<&std::collections::HashMap<String, (Holds, u64)>>, mine: u64) -> bool {
    let Some(siblings) = siblings else { return false };
    let settled: Vec<&Holds> = siblings.values().map(|(h, _)| h).filter(|h| !h.setting_up).collect();
    !settled.is_empty() && settled.iter().all(|h| h.records <= mine)
}

#[derive(Serialize)]
pub struct SiblingProgress {
    pub install_id: String,
    pub holds: Holds,
    /// When it said so (ms).
    pub at: u64,
}

#[derive(Serialize)]
pub struct DevicesProgress {
    /// This device is still receiving what the others hold.
    pub setting_up: bool,
    pub mine: Holds,
    pub siblings: Vec<SiblingProgress>,
    /// Backups this device is still getting, by the device that holds them.
    pub fetching: Vec<crate::backup_sync::FetchingFrom>,
    /// Seconds since this session first asked for the other devices (None:
    /// not yet). The Overview says "connecting" in a session's first minutes.
    pub session_secs: Option<u64>,
}

/// How far each device has got, for the Overview's "on its way" card and the
/// Devices page: this device's counts and what each sibling last said.
#[tauri::command]
pub async fn devices_progress(state: tauri::State<'_, Arc<AppState>>) -> Result<DevicesProgress, String> {
    let state = state.inner();
    let mine = own_holds(state).await;
    let siblings = SIBLING_HOLDS
        .lock()
        .unwrap()
        .as_ref()
        .map(|m| m.iter().map(|(id, (h, at))| SiblingProgress { install_id: id.clone(), holds: h.clone(), at: *at }).collect())
        .unwrap_or_default();
    let fetching = crate::backup_sync::still_to_fetch(&state.identity_root());
    Ok(DevicesProgress { setting_up: mine.setting_up, mine, siblings, fetching, session_secs: session_age().map(|a| a.as_secs()) })
}

/// Say again soon: the next round tells every sibling about this device,
/// whatever the cadence (this device's record just changed).
pub fn announce_again() {
    *ANNOUNCED.lock().unwrap() = None;
}

/// Tell one sibling about this device: its own sealed record, straight over
/// the private network.
pub async fn announce_to(state: &Arc<AppState>, lane: &crate::backup_lane::Lane, to: &holochain_types::prelude::AgentPubKey, line: crate::hc::Line) {
    let holds = own_holds(state).await;
    match crate::sealed::own_device_piece(state, &holds).await {
        Ok(Some(piece)) => match lane.send_device(to, piece, line).await {
            Ok(()) => {
                ANNOUNCED.lock().unwrap().get_or_insert_with(Default::default).insert(key_text(to), std::time::Instant::now());
            }
            Err(e) => log::info!("[devices] not told a sibling about this device: {}", e.chars().take(120).collect::<String>()),
        },
        // Said once a session: until 11-19 a device with no record of its
        // own to send told nobody, and its log did not say so.
        Ok(None) => {
            static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if !SAID.swap(true, std::sync::atomic::Ordering::SeqCst) {
                log::info!("[devices] this device holds no record of its own yet: the other devices are not told about it until it does");
            }
        }
        Err(e) => log::info!("[devices] this device's record is not ready to send: {}", e.chars().take(120).collect::<String>()),
    }
}

/// Peers already logged this session as met before their record arrived.
static PEERS_SAID: std::sync::Mutex<Option<std::collections::HashSet<String>>> = std::sync::Mutex::new(None);

/// The agents named in a conductor's agent-info notes for one network
/// (`space`: the 32-byte core of its DNA hash), as 32-byte keys. Notes that
/// say an agent has left are skipped.
pub(crate) fn agents_in_space(notes: &[String], space: &[u8]) -> Vec<Vec<u8>> {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let wanted = b64.encode(space);
    let mut agents: Vec<Vec<u8>> = Vec::new();
    for raw in notes {
        let Some(inner) = serde_json::from_str::<serde_json::Value>(raw)
            .ok()
            .and_then(|outer| outer.get("agentInfo").and_then(|i| i.as_str()).map(str::to_string))
            .and_then(|i| serde_json::from_str::<serde_json::Value>(&i).ok())
        else {
            continue;
        };
        if inner.get("space").and_then(|v| v.as_str()) != Some(wanted.as_str()) || inner.get("isTombstone").and_then(|v| v.as_bool()).unwrap_or(false) {
            continue;
        }
        let Some(agent) = inner.get("agent").and_then(|v| v.as_str()).and_then(|a| b64.decode(a).ok()).filter(|a| a.len() == 32) else { continue };
        if !agents.contains(&agent) {
            agents.push(agent);
        }
    }
    agents
}

/// Of the agents met in the private network, the ones to tell about this
/// device though no record names them: not this device, not on the list
/// already, and never a key that was removed. Keys as device records carry
/// them (standard base64 of the 39 bytes).
pub(crate) fn not_listed(met: Vec<String>, me: &str, listed: &[String], known: &[KnownDevice]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in met {
        if key != me && !listed.contains(&key) && !known.iter().any(|k| k.conductor_key == key && k.removed) && !out.contains(&key) {
            out.push(key);
        }
    }
    out
}

/// The peers each running line's conductor has met in the private network
/// that are not among `siblings`, each with the generation of the line it
/// was met on. Empty when a conductor does not answer in ten seconds: the
/// next round asks again.
async fn peers_not_listed(state: &Arc<AppState>, me: &str, siblings: &[(String, String)]) -> Vec<(String, String)> {
    use flowsta_hc_lines::Line;
    let listed: Vec<String> = siblings.iter().map(|(k, _)| k.clone()).collect();
    let known: Vec<KnownDevice> =
        std::fs::read(crate::paths::known_devices_path(&state.identity_root())).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mut out: Vec<(String, String)> = Vec::new();
    for line in [Line::V07, Line::V06] {
        let Ok((admin_port, _)) = crate::hc::line_ports(state, line) else { continue };
        let app_id = if line == Line::V07 { crate::dna::private_v2_app_id_07() } else { crate::dna::private_v2_app_id() };
        let met = tokio::time::timeout(std::time::Duration::from_secs(10), async {
            let admin = flowsta_hc_lines::AdminClient::connect(line, admin_port, &crate::conductor::node_origin()).await.ok()?;
            let apps = admin.list_apps().await.ok()?;
            let dna = apps.iter().find(|a| a.app_id == app_id)?.first_cell()?.dna_hash.clone();
            let space = if dna.len() == 39 { dna[3..35].to_vec() } else { dna };
            Some(agents_in_space(&admin.agent_info().await.ok()?, &space))
        })
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
        let met: Vec<String> = met.into_iter().map(|core| key_text(&holochain_types::prelude::AgentPubKey::from_raw_32(core))).collect();
        for key in not_listed(met, me, &listed, &known) {
            if !out.iter().any(|(k, _)| *k == key) {
                out.push((key, line.generation().to_string()));
            }
        }
    }
    out
}

/// Tell the identity's other devices about this one, directly: each minute
/// for the first quarter hour of a session (a device that just joined, or
/// one back from a long time off, shows on the others the moment they can
/// be reached), then every ten minutes. A sibling that has not heard of this
/// device answers with its own record (backup_lane), so both lists fill in.
/// Before 10-17 a device learned of a new sibling only when the network
/// answered its next ask - minutes after the two were already syncing.
pub async fn announce_to_siblings(state: &Arc<AppState>) {
    let Ok(me) = own_conductor_key(state) else { return };
    let Ok(devices) = list(state).await else { return };
    // Each sibling with the line it listens on (its record's generation).
    let mut siblings: Vec<(String, String)> = devices
        .into_iter()
        .filter(|d| d.conductor_key != me && d.removed_at.is_none())
        .map(|d| (d.conductor_key, d.generation))
        .collect();
    // And every peer the conductor has met in the private network that is
    // not on the list yet. Only this identity's devices can join that
    // network (its seed comes from the recovery phrase), so such a peer is
    // a device whose record has not arrived: a device restored from the
    // phrase waited minutes for the network to answer its first read before
    // it knew of any sibling, though the conductors had met long before
    // (11-18: nine minutes without hearing a device that was on).
    for (key, generation) in peers_not_listed(state, &me, &siblings).await {
        if PEERS_SAID.lock().unwrap().get_or_insert_with(Default::default).insert(key.clone()) {
            log::info!("[devices] a peer in the private network is not on this device's list yet: telling it about this device ({}...)", key.chars().take(8).collect::<String>());
        }
        siblings.push((key, generation));
    }
    if siblings.is_empty() {
        return;
    }
    // Each minute while young or while this device is being set up (the
    // others show how far it has got), else every ten minutes.
    let young = session_age().map(|a| a < std::time::Duration::from_secs(15 * 60)).unwrap_or(true);
    // After that, every two minutes while unlocked: a device that has not
    // been heard for a few minutes is locked, asleep or off - the apps show
    // that (Your Own AI's Settings > Devices), so a change that waits for it
    // is explained by a dot, not a mystery (10-20).
    let every = std::time::Duration::from_secs(if young || setting_up_here(state) { 55 } else { ANNOUNCE_EVERY_SECS });
    let due: Vec<(String, String)> = {
        let announced = ANNOUNCED.lock().unwrap();
        siblings
            .into_iter()
            .filter(|(k, _)| announced.as_ref().and_then(|a| a.get(k)).map(|at| at.elapsed() >= every).unwrap_or(true))
            .collect()
    };
    if due.is_empty() {
        return;
    }
    let lane = match crate::backup_sync::lane(state).await {
        Ok(lane) => lane,
        Err(e) => {
            log::info!("[devices] siblings not told yet: {}", e.chars().take(120).collect::<String>());
            return;
        }
    };
    for (key, generation) in due {
        let Some(agent) = crate::commands::base64_standard_decode(&key)
            .ok()
            .filter(|raw| raw.len() == 39)
            .map(holochain_types::prelude::AgentPubKey::from_raw_39)
        else {
            continue;
        };
        announce_to(state, &lane, &agent, lane.line_for(&generation)).await;
    }
}

/// Within a session's first quarter hour, a device this one knows has not
/// been heard from yet: the Devices page says it is still checking instead
/// of showing a list it has not confirmed.
pub async fn still_checking(state: &Arc<AppState>) -> bool {
    if session_age().map(|a| a >= std::time::Duration::from_secs(15 * 60)).unwrap_or(false) {
        return false;
    }
    let Ok(me) = own_conductor_key(state) else { return false };
    let Ok(devices) = list(state).await else { return false };
    let heard = HEARD.lock().unwrap().clone().unwrap_or_default();
    devices.iter().any(|d| d.conductor_key != me && d.removed_at.is_none() && !heard.contains(&d.conductor_key))
}

#[tauri::command]
pub async fn devices_checking(state: tauri::State<'_, Arc<AppState>>) -> Result<bool, String> {
    Ok(still_checking(state.inner()).await)
}

/// This device's conductor key in the private network (standard base64 of
/// the 39 bytes, as device records carry it).
fn own_conductor_key(state: &AppState) -> Result<String, String> {
    let config = state.vault_config.lock().unwrap();
    let seed = config.as_ref().ok_or("vault_locked")?.conductor_seed_bytes().ok_or("no conductor seed")?;
    Ok(crate::key_derivation::base64_standard_encode(&crate::key_derivation::holo_agent_pub_key_bytes(
        &crate::key_derivation::public_key_of_seed(&seed),
    )))
}

pub async fn list(state: &Arc<AppState>) -> Result<Vec<DeviceRecord>, String> {
    Ok(devices_in(&crate::sealed::sealed_list_inner(state).await?))
}

/// Write this device's record when it is missing, changed or a day old.
/// Returns whether a record was written.
pub async fn publish_own(state: &Arc<AppState>) -> Result<bool, String> {
    let active = crate::hc::active_line(state);
    let written = publish_own_on(state, active).await?;
    // While a moved identity's 0.6 line runs, its device record goes there
    // too: a device still on 1.6.1 then lists this one as needing the
    // update to sync, instead of a record that goes stale. Checked against
    // the 0.6 cell on its own, every round: a 0.6 line attached after this
    // device wrote its 0.7 record (a sibling on 1.6.1 found a minute in)
    // holds no record of it yet (the beta9 mixed leg).
    if active == crate::hc::Line::V07 && crate::hc::line_ports(state, crate::hc::Line::V06).is_ok() {
        if let Err(e) = publish_own_on(state, crate::hc::Line::V06).await {
            log::info!("[devices] this device's record was not written on the 0.6 line too: {}", e.chars().take(120).collect::<String>());
        }
    }
    Ok(written)
}

/// Write this device's record on one line when it is missing, changed or
/// a day old there.
async fn publish_own_on(state: &Arc<AppState>, line: crate::hc::Line) -> Result<bool, String> {
    let records = crate::sealed::sealed_list_on(state, line).await?;
    let install_id = crate::paths::install_id(&state.data_dir).ok_or("no install id")?;
    let existing_item = records
        .iter()
        .find(|r| r.entry_type == DEVICE_ENTRY_TYPE && r.id == device_logical_id(&install_id));
    let existing = existing_item.and_then(parse);
    let current = own_record(state, existing.as_ref(), latest_change(&records))?;
    if !needs_refresh(existing.as_ref(), &current) {
        return Ok(false);
    }
    let supersedes = existing_item.and_then(|item| {
        hex::decode(&item.action_hash)
            .ok()
            .filter(|b| b.len() == 39)
            .map(holochain_types::prelude::ActionHash::from_raw_39)
    });
    crate::sealed::sealed_store_spec_on(
        state,
        line,
        StoreSpec {
            entry_type: DEVICE_ENTRY_TYPE.to_string(),
            body: serde_json::to_value(&current).map_err(|e| e.to_string())?,
            refs: Vec::new(),
            created_at: current.added_at,
            id: Some(device_logical_id(&current.install_id)),
            updated_at: Some(current.seen_at),
            deleted: false,
        },
        supersedes,
    )
    .await?;
    Ok(true)
}

/// What a device that joined an identity can say about the first minutes:
/// which other devices it knows of and whether their records have arrived.
#[derive(Serialize, Debug, PartialEq)]
pub struct SiblingSync {
    /// This device was added to an identity that already existed.
    pub joined: bool,
    /// Names of the other devices whose records are here (removed ones left out).
    pub other_devices: Vec<String>,
    /// Records written by another device have arrived (anything, not only device records).
    pub records_arrived: bool,
    /// How long this session has been asking the network (seconds), None
    /// before the first ask. The Overview changes its card after a long
    /// silence; a cold cell's empty first answer is not "no other device".
    pub asked_for_secs: Option<u64>,
}

pub fn sibling_sync_in(records: &[SealedListItem], me: &str, joined: bool) -> SiblingSync {
    let other_devices = devices_in(records)
        .into_iter()
        .filter(|d| d.install_id != me && d.removed_at.is_none())
        .map(|d| d.name)
        .collect();
    let records_arrived = records.iter().any(|r| r.device.as_deref().map(|d| d != me).unwrap_or(false));
    SiblingSync { joined, other_devices, records_arrived, asked_for_secs: None }
}

/// For the first minutes after a device joins: what has arrived.
#[tauri::command]
pub async fn sibling_sync(state: tauri::State<'_, Arc<AppState>>) -> Result<SiblingSync, String> {
    let joined = state.vault_config.lock().unwrap().as_ref().map(|c| c.joined_existing).unwrap_or(false);
    let me = crate::paths::install_id(&state.data_dir).ok_or("no install id")?;
    let records = crate::sealed::sealed_list_inner(&state).await?;
    let mut sync = sibling_sync_in(&records, &me, joined);
    sync.asked_for_secs = session_age().map(|d| d.as_secs());
    Ok(sync)
}

/// One row of Settings → Devices.
#[derive(Serialize)]
pub struct DeviceRow {
    pub install_id: String,
    pub name: String,
    pub platform: String,
    pub added_at: u64,
    /// When the device last wrote its own record (ms).
    pub record_at: u64,
    /// When this device last heard it directly this session (ms), if it has.
    pub heard_at: Option<u64>,
    #[serde(flatten)]
    pub state: DeviceState,
    /// Removed, and its removal is not yet on the identity's public record:
    /// the list says "Removing…" until a round has published it.
    #[serde(default)]
    pub removing: bool,
    /// With `needs_update`: which side runs the older Vault ("it" or "this").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needs_update_side: Option<&'static str>,
    /// The two exchange records on the older network until the update.
    #[serde(default)]
    pub syncing_on_older: bool,
    /// It was heard while locked and still syncing.
    #[serde(default)]
    pub locked: bool,
}

/// The identity's devices, this one first, as this device knows them.
#[tauri::command]
pub async fn devices_list(state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<DeviceRow>, String> {
    devices_list_inner(state.inner()).await
}

pub(crate) async fn devices_list_inner(state: &Arc<AppState>) -> Result<Vec<DeviceRow>, String> {
    let records = crate::sealed::sealed_list_inner(state).await?;
    let me = crate::paths::install_id(&state.data_dir).ok_or("no install id")?;
    let mine = latest_change(&records);
    let my_generation = crate::hc::active_line(state).generation();
    let now = now_ms();
    let owed = owed_removals(&state.identity_root());
    // This device, moved to the newer network, still holds and writes the
    // older one while a device of the identity is on it.
    // Asked only when a device of the identity is on the older network, and
    // never for long: the list must not wait on a line that is not there.
    let devices = devices_in(&records);
    let some_older = devices.iter().any(|d| d.removed_at.is_none() && d.install_id != me && older_side(&d.generation, my_generation) == Some("it"));
    let older_attached = some_older
        && crate::hc::active_line(state) == crate::hc::Line::V07
        && tokio::time::timeout(std::time::Duration::from_secs(3), crate::sealed::sealed_versions_on(state, crate::hc::Line::V06))
            .await
            .map(|r| r.is_ok())
            .unwrap_or(false);
    let mut rows: Vec<DeviceRow> = devices
        .into_iter()
        .map(|d| {
            let heard = heard_at(&d.install_id).map(|secs| secs * 1000);
            let side = if d.removed_at.is_some() || d.install_id == me { None } else { older_side(&d.generation, my_generation) };
            DeviceRow {
                needs_update_side: side,
                // The older device is reached on the older network when this
                // one still holds it; a newer device was heard there when it
                // was heard at all.
                syncing_on_older: match side {
                    Some("it") => older_attached,
                    Some(_) => heard.is_some(),
                    None => false,
                },
                locked: heard_locked(&d.install_id),
                removing: still_removing(&owed, d.removed_at.is_some(), &d.conductor_key),
                state: device_state(&d, &me, my_generation, mine, now, heard),
                install_id: d.install_id,
                name: d.name,
                platform: d.platform,
                added_at: d.added_at,
                record_at: d.seen_at,
                heard_at: heard,
            }
        })
        .collect();
    // A device that joined lists itself before its first record exists
    // (the other devices' records arrive first), so the list never reads
    // as "the other device only" on the device being set up.
    if !rows.iter().any(|r| r.install_id == me) {
        rows.push(DeviceRow {
            install_id: me.clone(),
            name: this_device_name(&state.data_dir),
            platform: std::env::consts::OS.to_string(),
            added_at: now,
            record_at: now,
            heard_at: None,
            state: DeviceState::ThisDeviceSettingUp,
            removing: false,
            needs_update_side: None,
            syncing_on_older: false,
            locked: false,
        });
    }
    rows.sort_by_key(|r| (!matches!(r.state, DeviceState::ThisDevice | DeviceState::ThisDeviceSettingUp), r.state == DeviceState::Removed));
    Ok(rows)
}

/// Whether a removed device's public removal is still to be published.
fn still_removing(owed: &[OwedRemoval], removed: bool, conductor_key: &str) -> bool {
    removed && key32_of(conductor_key).is_some_and(|k| owed.iter().any(|o| o.device_key == k))
}

/// The 32-byte key (standard base64) inside a device record's conductor key.
fn key32_of(conductor_key: &str) -> Option<String> {
    let raw = crate::commands::base64_standard_decode(conductor_key).ok()?;
    (raw.len() == 39).then(|| crate::key_derivation::base64_standard_encode(&raw[3..35]))
}

/// Remove a device of this identity: it can no longer sign in, and its
/// record says so to every device (itself included, which then stands down).
#[tauri::command]
pub async fn device_remove(api_url: String, install_id: String, state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    device_remove_inner(api_url, install_id, state.inner()).await
}

pub(crate) async fn device_remove_inner(api_url: String, install_id: String, state: &Arc<AppState>) -> Result<(), String> {
    let records = crate::sealed::sealed_list_inner(state).await?;
    let me = crate::paths::install_id(&state.data_dir).ok_or("no install id")?;
    let device = devices_in(&records)
        .into_iter()
        .find(|d| d.install_id == install_id)
        .ok_or("unknown_device")?;
    if device.removed_at.is_some() {
        return Ok(());
    }
    // Flowsta's servers first: without them the device could still sign in.
    let target = key32_of(&device.conductor_key).ok_or("unknown_device")?;
    match crate::device_registry::remove_device(state, &api_url, &target).await {
        Ok(()) => {}
        // A device that never reached the servers has nothing to remove there.
        Err(e) if e.starts_with("unknown_device") => {}
        Err(e) => return Err(e),
    }
    let now = now_ms();
    // The identity's own record of it on identity 1.5, where readers need
    // no API (best effort: the registry above is the enforcement in 1.7.0).
    {
        let identity_seed: Option<[u8; 32]> = state.vault_config.lock().unwrap().as_ref().and_then(|c| c.device_seed.as_deref()).and_then(|s| s.try_into().ok());
        let target_32: Option<[u8; 32]> = crate::commands::base64_standard_decode(&target).ok().and_then(|b| b.try_into().ok());
        if let (Some(identity_seed), Some(target_32)) = (identity_seed, target_32) {
            if let Err(e) = crate::identity_07::publish_removal(state, &identity_seed, &target_32, now as i64).await {
                // Owed: the devices round publishes it when it can. Other
                // devices read this record to refuse the removed one.
                log::info!("[identity 1.5] the removal was not published there yet (it is tried again each round): {}", e.chars().take(140).collect::<String>());
                owe_removal(&state.identity_root(), &target_32, now as i64);
            }
        }
    }
    // The removal is its own record (nothing the removed device writes can
    // overwrite it), and the device's record says so too.
    let removal = DeviceRemoval { install_id: device.install_id.clone(), conductor_key: device.conductor_key.clone(), removed_at: now, removed_by: me.clone() };
    let removed = DeviceRecord { removed_at: Some(now), removed_by: Some(me), seen_at: device.seen_at, ..device.clone() };
    let active = crate::hc::active_line(state);
    write_removal_on(state, active, &removal, &removed).await?;
    // On the 0.6 line too while it runs: a removed device still on 1.6.1
    // must hear that it was removed.
    if active == crate::hc::Line::V07 && crate::hc::line_ports(state, crate::hc::Line::V06).is_ok() {
        if let Err(e) = write_removal_on(state, crate::hc::Line::V06, &removal, &removed).await {
            log::warn!("[devices] the removal was not written on the 0.6 line too: {}", e.chars().take(120).collect::<String>());
        }
    }
    state.activity.record("device_removed", format!("Removed {} from your devices", device.name), None, None, None);
    Ok(())
}

async fn write_removal_on(state: &Arc<AppState>, line: crate::hc::Line, removal: &DeviceRemoval, removed: &DeviceRecord) -> Result<(), String> {
    let now = removal.removed_at;
    crate::sealed::sealed_store_spec_on(
        state,
        line,
        StoreSpec {
            entry_type: REMOVAL_ENTRY_TYPE.to_string(),
            body: serde_json::to_value(removal).map_err(|e| e.to_string())?,
            refs: Vec::new(),
            created_at: now,
            id: Some(removal_logical_id(&removal.install_id, &removal.conductor_key)),
            updated_at: Some(now),
            deleted: false,
        },
        None,
    )
    .await?;
    crate::sealed::sealed_store_spec_on(
        state,
        line,
        StoreSpec {
            entry_type: DEVICE_ENTRY_TYPE.to_string(),
            body: serde_json::to_value(removed).map_err(|e| e.to_string())?,
            refs: Vec::new(),
            created_at: removed.added_at,
            id: Some(device_logical_id(&removed.install_id)),
            updated_at: Some(now),
            deleted: false,
        },
        None,
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_device_in_setup_that_hears_a_settled_device_checks_in_full_every_round() {
        // Its first ten rounds, whoever is heard.
        assert!(setup_rounds_are_full(0, 5, false));
        assert!(setup_rounds_are_full(9, 5, false));
        // Then the usual pace while nobody settled is heard (a sibling off).
        assert!(!setup_rounds_are_full(10, 5, false));
        assert!(!setup_rounds_are_full(400, 5, false));
        // 11-19: heard at round 12 holding the same 431 records; setup
        // waited for round 15.
        assert!(setup_rounds_are_full(12, 5, true));
        assert!(setup_rounds_are_full(400, 5, true));
    }

    #[test]
    fn only_a_known_device_that_is_not_removed_is_current() {
        let known = vec![
            KnownDevice { install_id: "a".into(), conductor_key: "key-a".into(), removed: false },
            KnownDevice { install_id: "b".into(), conductor_key: "key-b".into(), removed: true },
            // The same key named twice, once removed: removed.
            KnownDevice { install_id: "c".into(), conductor_key: "key-c".into(), removed: false },
            KnownDevice { install_id: "c2".into(), conductor_key: "key-c".into(), removed: true },
        ];
        assert!(current_among(&known, "key-a"));
        assert!(!current_among(&known, "key-b"), "a removed device is not served");
        assert!(!current_among(&known, "key-c"), "removed once is removed");
        assert!(!current_among(&known, "key-x"), "an agent this device never saw among its devices");
        assert!(!current_among(&[], "key-a"), "no list yet: nobody is known");
    }

    #[test]
    fn a_removed_device_reads_as_removing_until_its_removal_is_published() {
        let dir = tempfile::tempdir().unwrap();
        let mut raw = vec![0x84, 0x20, 0x24];
        raw.extend_from_slice(&[5u8; 32]);
        raw.extend_from_slice(&[0u8; 4]);
        let conductor_key = crate::key_derivation::base64_standard_encode(&raw);
        assert!(!still_removing(&owed_removals(dir.path()), true, &conductor_key), "nothing owed: removed");
        owe_removal(dir.path(), &[5u8; 32], 100);
        let owed = owed_removals(dir.path());
        assert!(still_removing(&owed, true, &conductor_key));
        assert!(!still_removing(&owed, false, &conductor_key), "only a removed device");
        assert!(!still_removing(&owed, true, "not-a-key"));
    }

    #[test]
    fn a_removal_is_owed_once_and_the_file_goes_when_nothing_is_owed() {
        let dir = tempfile::tempdir().unwrap();
        owe_removal(dir.path(), &[5u8; 32], 100);
        owe_removal(dir.path(), &[5u8; 32], 200);
        owe_removal(dir.path(), &[6u8; 32], 300);
        let owed = owed_removals(dir.path());
        assert_eq!(owed.len(), 2, "one entry per device: {owed:?}");
        assert_eq!(owed[0].at_ms, 100, "the time of the removal itself is kept");
        write_owed_removals(dir.path(), &[]);
        assert!(!crate::paths::removals_owed_path(dir.path()).exists());
        assert!(owed_removals(dir.path()).is_empty());
    }

    use super::*;

    fn note(space: &[u8], agent: &[u8], tombstone: bool) -> String {
        use base64::Engine;
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let inner = serde_json::json!({ "space": b64.encode(space), "agent": b64.encode(agent), "createdAt": "1", "isTombstone": tombstone, "url": "wss://x" }).to_string();
        serde_json::json!({ "agentInfo": inner, "signature": "s" }).to_string()
    }

    #[test]
    fn the_agents_of_one_network_are_read_from_the_conductors_notes() {
        let (private, other) = ([7u8; 32], [8u8; 32]);
        let notes = vec![
            note(&private, &[1u8; 32], false),
            note(&private, &[1u8; 32], false),
            note(&other, &[2u8; 32], false),
            note(&private, &[3u8; 32], true),
            note(&private, &[4u8; 31], false),
            "not a note".to_string(),
        ];
        // Once each; not another network's agent, one that has left, or a key of the wrong length.
        assert_eq!(agents_in_space(&notes, &private), vec![vec![1u8; 32]]);
        assert!(agents_in_space(&notes, &[9u8; 32]).is_empty());
    }

    #[test]
    fn a_peer_met_before_its_record_is_told_unless_it_is_this_device_listed_or_removed() {
        let known = vec![
            KnownDevice { install_id: "b".into(), conductor_key: "listed".into(), removed: false },
            KnownDevice { install_id: "c".into(), conductor_key: "removed".into(), removed: true },
        ];
        let met = vec!["me".to_string(), "listed".to_string(), "removed".to_string(), "new".to_string(), "new".to_string()];
        assert_eq!(not_listed(met, "me", &["listed".to_string()], &known), vec!["new".to_string()]);
    }

    const DAY: u64 = REFRESH_AFTER_MS;

    fn device(install_id: &str) -> DeviceRecord {
        DeviceRecord {
            install_id: install_id.into(),
            conductor_key: "key".into(),
            name: "Office PC".into(),
            platform: "windows".into(),
            vault_version: "1.6.0".into(),
            generation: NETWORK_GENERATION.into(),
            added_at: 1_000,
            seen_at: 100 * DAY,
            latest_change: 500,
            removed_at: None,
            removed_by: None,
            setting_up: false,
            newest_bundles: false,
        }
    }

    #[test]
    fn a_device_being_set_up_reads_as_receiving_whatever_its_newest_record() {
        let now = 100 * DAY + 1000;
        let mut d = device("other");
        d.setting_up = true;
        // Its newest record is newer than anything here: still receiving.
        d.latest_change = 9_000;
        assert_eq!(device_state(&d, "me", NETWORK_GENERATION, 500, now, None), DeviceState::SettingUp { at: d.seen_at });
        // Once set up it compares like any device.
        d.setting_up = false;
        assert_eq!(device_state(&d, "me", NETWORK_GENERATION, 500, now, None), DeviceState::UpToDate { at: d.seen_at });
        // The flag changing is a reason to write the record again.
        let mut done = d.clone();
        d.setting_up = true;
        assert!(needs_refresh(Some(&d), &done));
        done.setting_up = true;
        assert!(!needs_refresh(Some(&d), &done));
        // So is learning that the identity is on the newest bundles alone:
        // the other devices read it from this record.
        done.newest_bundles = true;
        assert!(needs_refresh(Some(&d), &done));
    }

    #[test]
    fn an_older_record_without_the_flag_is_not_being_set_up() {
        let mut v = serde_json::to_value(device("other")).unwrap();
        assert!(v.get("setting_up").is_none(), "false is not written");
        v.as_object_mut().unwrap().remove("setting_up");
        let back: DeviceRecord = serde_json::from_value(v).unwrap();
        assert!(!back.setting_up);
    }

    #[test]
    fn each_device_reads_as_one_plain_state() {
        let now = 100 * DAY + 1000;
        let d = device("other");
        assert_eq!(device_state(&d, "other", NETWORK_GENERATION, 500, now, None), DeviceState::ThisDevice);
        assert_eq!(device_state(&d, "me", NETWORK_GENERATION, 500, now, None), DeviceState::UpToDate { at: d.seen_at });
        assert_eq!(device_state(&d, "me", NETWORK_GENERATION, 400, now, None), DeviceState::UpToDate { at: d.seen_at }, "it holds newer than I do");
        assert_eq!(device_state(&d, "me", NETWORK_GENERATION, 900, now, None), DeviceState::LastSynced { at: 100 * DAY });
        assert_eq!(device_state(&d, "me", NETWORK_GENERATION, 900, now + 4 * DAY, None), DeviceState::NotSeenSince { at: 100 * DAY });
    }

    #[test]
    fn a_device_heard_directly_reads_from_that_time_not_its_old_record() {
        // Its record is a day old (it writes one on a change or once a day),
        // but its announcement arrived a minute ago: it is here now.
        let d = device("other");
        let heard = 101 * DAY;
        let now = heard + 60_000;
        assert_eq!(device_state(&d, "me", NETWORK_GENERATION, 900, now, Some(heard)), DeviceState::LastSynced { at: heard });
        assert_eq!(device_state(&d, "me", NETWORK_GENERATION, 500, now, Some(heard)), DeviceState::UpToDate { at: heard });
        // Heard four days after its record: not "not seen since" the record.
        assert_eq!(device_state(&d, "me", NETWORK_GENERATION, 500, 104 * DAY + 1000, Some(104 * DAY)), DeviceState::UpToDate { at: 104 * DAY });
        // An old hello never makes a record look older than it is.
        assert_eq!(device_state(&d, "me", NETWORK_GENERATION, 500, 100 * DAY + 1000, Some(90 * DAY)), DeviceState::UpToDate { at: 100 * DAY });
    }

    #[test]
    fn a_device_on_another_generation_needs_the_update_whatever_else_is_true() {
        let mut d = device("other");
        d.generation = "holochain-0.7".into();
        assert_eq!(device_state(&d, "me", NETWORK_GENERATION, 0, 100 * DAY, None), DeviceState::NeedsUpdate);
        assert_eq!(device_state(&d, "me", NETWORK_GENERATION, 0, 200 * DAY, None), DeviceState::NeedsUpdate, "not 'not seen': it may be in use every day");
    }

    #[test]
    fn a_removed_device_reads_as_removed_even_to_itself() {
        let mut d = device("other");
        d.removed_at = Some(5);
        assert_eq!(device_state(&d, "me", NETWORK_GENERATION, 0, 100 * DAY, None), DeviceState::Removed);
        assert_eq!(device_state(&d, "other", NETWORK_GENERATION, 0, 100 * DAY, None), DeviceState::Removed);
    }

    #[test]
    fn a_device_writes_its_record_when_new_changed_or_a_day_old() {
        let existing = device("me");
        let mut current = existing.clone();
        assert!(needs_refresh(None, &current));
        assert!(!needs_refresh(Some(&existing), &current), "nothing changed, written just now");
        current.seen_at = existing.seen_at + DAY - 1;
        assert!(!needs_refresh(Some(&existing), &current));
        current.seen_at = existing.seen_at + DAY;
        assert!(needs_refresh(Some(&existing), &current));
        // It holds something newer: said again, but not more often than every few minutes.
        let mut holds_more = existing.clone();
        holds_more.latest_change = existing.latest_change + 1;
        holds_more.seen_at = existing.seen_at + REFRESH_AFTER_CHANGE_MS - 1;
        assert!(!needs_refresh(Some(&existing), &holds_more));
        holds_more.seen_at = existing.seen_at + REFRESH_AFTER_CHANGE_MS;
        assert!(needs_refresh(Some(&existing), &holds_more));
        let mut renamed = existing.clone();
        renamed.vault_version = "1.6.1".into();
        assert!(needs_refresh(Some(&existing), &renamed));
        let mut rekeyed = existing.clone();
        rekeyed.conductor_key = "other".into();
        assert!(needs_refresh(Some(&existing), &rekeyed));
    }

    #[test]
    fn a_removed_device_does_not_write_itself_back_in() {
        let mut existing = device("me");
        existing.removed_at = Some(9);
        let mut current = device("me");
        current.seen_at = existing.seen_at + 10 * DAY;
        current.vault_version = "9.9.9".into();
        assert!(!needs_refresh(Some(&existing), &current));
        // Added again, the same install runs a new key: a new device.
        current.conductor_key = "new key".into();
        assert!(needs_refresh(Some(&existing), &current));
    }

    #[test]
    fn a_device_notices_one_added_or_removed_elsewhere_once() {
        let mine = device("me");
        let mut other = device("other");
        other.conductor_key = "other key".into();
        other.added_at = mine.added_at + 1;
        // A device that was there before this one joined is not news.
        let mut older = device("older");
        older.added_at = mine.added_at - 1;
        assert!(changes_since(Some(&known(&[mine.clone()])), &[mine.clone(), older], "me").is_empty());
        // The first look has nothing to compare with.
        assert!(changes_since(None, &[mine.clone(), other.clone()], "me").is_empty());
        // A device this one had not seen.
        let before = known(&[mine.clone()]);
        assert_eq!(changes_since(Some(&before), &[mine.clone(), other.clone()], "me"), vec![DeviceChange::Added(other.clone())]);
        // Seen once, it is not news again.
        let before = known(&[mine.clone(), other.clone()]);
        assert!(changes_since(Some(&before), &[mine.clone(), other.clone()], "me").is_empty());
        // Removed by a third device: news. Removed by this one: not.
        let mut removed = other.clone();
        removed.removed_at = Some(5);
        removed.removed_by = Some("third".into());
        assert_eq!(changes_since(Some(&before), &[mine.clone(), removed.clone()], "me"), vec![DeviceChange::Removed(removed.clone())]);
        removed.removed_by = Some("me".into());
        assert!(changes_since(Some(&before), &[mine.clone(), removed.clone()], "me").is_empty());
        // Before this device's own record is in the list, nothing is news.
        assert!(changes_since(Some(&[]), &[other.clone()], "me").is_empty());
        // Its own record is never news; a device first seen already removed is not either.
        assert!(changes_since(Some(&[]), &[mine.clone(), removed], "me").is_empty());
    }

    #[test]
    fn a_device_reads_its_own_removal_and_nobody_elses() {
        let mut removed = device("me");
        removed.removed_at = Some(9);
        let other = device("other");
        assert!(removed_here(&[other.clone(), removed.clone()], "me", "key"));
        assert!(!removed_here(&[other.clone()], "me", "key"));
        assert!(!removed_here(&[removed.clone()], "other", "key"), "another install's removal");
        assert!(!removed_here(&[removed], "me", "new key"), "this install was added again with a new key");
        assert!(!removed_here(&[device("me")], "me", "key"));
    }

    #[test]
    fn the_key_to_remove_is_the_32_bytes_inside_the_devices_conductor_key() {
        let public = [9u8; 32];
        let conductor_key = crate::key_derivation::base64_standard_encode(&crate::key_derivation::holo_agent_pub_key_bytes(&public));
        assert_eq!(key32_of(&conductor_key), Some(crate::key_derivation::base64_standard_encode(&public)));
        assert_eq!(key32_of("AAAA"), None);
    }

    #[test]
    fn a_removal_holds_even_when_the_removed_device_writes_its_record_again() {
        let item = |entry_type: &str, body: serde_json::Value| SealedListItem {
            action_hash: String::new(),
            entry_type: entry_type.into(),
            created_at: 0,
            body,
            refs: vec![],
            id: String::new(),
            updated_at: 0,
            device: None,
        };
        // The removed device's record, refreshed AFTER the removal (its own
        // routine write before it heard): no removed_at on it.
        let fresh = device("other");
        let records = vec![
            item(DEVICE_ENTRY_TYPE, serde_json::to_value(&fresh).unwrap()),
            item(REMOVAL_ENTRY_TYPE, serde_json::json!({ "install_id": "other", "conductor_key": "key", "removed_at": 77, "removed_by": "me" })),
        ];
        let seen = devices_in(&records);
        assert_eq!(seen[0].removed_at, Some(77));
        assert_eq!(seen[0].removed_by.as_deref(), Some("me"));
        assert!(removed_here(&seen, "other", "key"));
        // The same install added again with a new key is not removed.
        let mut readded = device("other");
        readded.conductor_key = "new key".into();
        let records2 = vec![item(DEVICE_ENTRY_TYPE, serde_json::to_value(&readded).unwrap()), records[1].clone()];
        assert_eq!(devices_in(&records2)[0].removed_at, None);
    }

    #[test]
    fn a_joined_device_knows_when_its_siblings_records_have_arrived() {
        let item = |entry_type: &str, body: serde_json::Value, device: Option<&str>| SealedListItem {
            action_hash: String::new(),
            entry_type: entry_type.into(),
            created_at: 0,
            body,
            refs: vec![],
            id: String::new(),
            updated_at: 0,
            device: device.map(String::from),
        };
        let mine = item(DEVICE_ENTRY_TYPE, serde_json::to_value(device("me")).unwrap(), Some("me"));
        let early = sibling_sync_in(&[mine.clone()], "me", true);
        assert_eq!(early, SiblingSync { joined: true, other_devices: vec![], records_arrived: false, asked_for_secs: None });
        let mut other = device("other");
        other.name = "MacBook".into();
        let later = sibling_sync_in(&[mine, item(DEVICE_ENTRY_TYPE, serde_json::to_value(&other).unwrap(), Some("other")), item("user_profile", serde_json::json!({}), Some("other"))], "me", true);
        assert_eq!(later.other_devices, vec!["MacBook".to_string()]);
        assert!(later.records_arrived);
    }

    #[test]
    fn a_device_counts_what_its_attached_06_line_holds_too() {
        // 0.7 view reduced to 16; the 0.6 cell beside a 1.6.1 sibling holds the
        // sibling's 18 versions: the device holds 18, not "two behind" forever.
        assert_eq!(super::records_held(16, Some(18)), 18);
        assert_eq!(super::records_held(16, Some(9)), 16, "the 0.6 cell can lag the 0.7 one");
        assert_eq!(super::records_held(16, None), 16, "no 0.6 line: the active view");
    }

    fn facts() -> SetupFacts {
        SetupFacts { has_other_device: Some(true), continued_without: false, round_complete: true, mine: 40, heard_settled: vec![], still_arriving: false }
    }

    #[test]
    fn a_device_that_heard_nobody_keeps_waiting_whatever_the_time() {
        // The rule this replaces finished here ten minutes after the first
        // complete round. The facts hold no time, so no wait can end it.
        assert_eq!(setup_done(&facts()), None);
        assert_eq!(setup_done(&SetupFacts { has_other_device: None, ..facts() }), None);
    }

    #[test]
    fn the_person_saying_only_this_device_ends_setup_at_the_first_complete_round() {
        assert_eq!(setup_done(&SetupFacts { has_other_device: Some(false), ..facts() }), Some(SetupDone::SaidOnlyDevice));
        assert_eq!(setup_done(&SetupFacts { has_other_device: Some(false), round_complete: false, ..facts() }), None);
    }

    #[test]
    fn setup_ends_when_every_device_heard_holds_no_more_than_this_one() {
        assert_eq!(setup_done(&SetupFacts { heard_settled: vec![Some(40)], ..facts() }), Some(SetupDone::HasWhatHeardDevicesHold));
        assert_eq!(setup_done(&SetupFacts { heard_settled: vec![Some(12), Some(40)], ..facts() }), Some(SetupDone::HasWhatHeardDevicesHold));
        assert_eq!(setup_done(&SetupFacts { heard_settled: vec![Some(41)], ..facts() }), None, "one holds more");
        assert_eq!(setup_done(&SetupFacts { heard_settled: vec![Some(40), None], ..facts() }), None, "one was heard and has not said");
        assert_eq!(setup_done(&SetupFacts { heard_settled: vec![Some(40)], still_arriving: true, ..facts() }), None);
        assert_eq!(setup_done(&SetupFacts { heard_settled: vec![Some(40)], round_complete: false, ..facts() }), None);
    }

    #[test]
    fn a_here_message_counts_only_from_a_current_device() {
        let known = vec![
            KnownDevice { install_id: "mac".into(), conductor_key: "KEY-A".into(), removed: false },
            KnownDevice { install_id: "old".into(), conductor_key: "KEY-B".into(), removed: true },
        ];
        assert_eq!(install_id_among(&known, "KEY-A").as_deref(), Some("mac"));
        assert_eq!(install_id_among(&known, "KEY-B"), None, "a removed device");
        assert_eq!(install_id_among(&known, "KEY-C"), None, "a key this device does not know");
    }

    #[test]
    fn the_row_names_the_side_that_runs_the_older_vault() {
        assert_eq!(older_side("holochain-0.6", "holochain-0.7"), Some("it"));
        assert_eq!(older_side("holochain-0.7", "holochain-0.6"), Some("this"));
        assert_eq!(older_side("holochain-0.7", "holochain-0.7"), None);
    }

    #[test]
    fn continuing_without_a_device_ends_setup_at_once() {
        assert_eq!(setup_done(&SetupFacts { continued_without: true, ..facts() }), Some(SetupDone::ContinuedWithout));
        assert_eq!(setup_done(&SetupFacts { continued_without: true, round_complete: false, heard_settled: vec![Some(900)], ..facts() }), Some(SetupDone::ContinuedWithout));
    }

    #[test]
    fn setup_is_done_once_a_settled_sibling_holds_no_more_than_this_device() {
        let holds = |records: u64, setting_up: bool| Holds { records, backups_wanted: 0, backups_pending: 0, setting_up };
        let map = |entries: Vec<(&str, Holds)>| entries.into_iter().map(|(id, h)| (id.to_string(), (h, 0u64))).collect::<std::collections::HashMap<_, _>>();
        // Nobody has said what it holds: the ten-minute wait stays.
        assert!(!siblings_matched_in(None, 8));
        assert!(!siblings_matched_in(Some(&map(vec![])), 8));
        // The sibling holds more: still receiving.
        assert!(!siblings_matched_in(Some(&map(vec![("mac", holds(9, false))])), 8));
        // Matched: nothing left to wait for, profile record or not.
        assert!(siblings_matched_in(Some(&map(vec![("mac", holds(8, false))])), 8));
        assert!(siblings_matched_in(Some(&map(vec![("mac", holds(7, false))])), 8));
        // A sibling still being set up itself does not settle the question.
        assert!(!siblings_matched_in(Some(&map(vec![("mac", holds(8, true))])), 8));
        // Two siblings: every settled one must be matched.
        assert!(!siblings_matched_in(Some(&map(vec![("mac", holds(8, false)), ("win", holds(12, false))])), 8));
    }

    #[test]
    fn device_records_do_not_count_as_a_change_to_catch_up_on() {
        let item = |entry_type: &str, updated_at: u64| SealedListItem {
            action_hash: String::new(),
            entry_type: entry_type.into(),
            created_at: 0,
            body: serde_json::Value::Null,
            refs: vec![],
            id: String::new(),
            updated_at,
            device: None,
        };
        assert_eq!(latest_change(&[item("user_profile", 40), item(DEVICE_ENTRY_TYPE, 900), item("login_activity", 70)]), 70);
        assert_eq!(latest_change(&[item(DEVICE_ENTRY_TYPE, 900)]), 0);
    }
}
