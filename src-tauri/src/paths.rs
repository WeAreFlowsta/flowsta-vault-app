//! Every file the Vault writes, named in one place.
//!
//! Two roots: the **device root** (Tauri's app data dir) holds device-level
//! files - the active-identity marker, settings, the autostart marker,
//! download caches. The **identity root** holds everything that belongs to
//! one identity: the vault file, the key store, the conductor, backups, the
//! app-link stores, activity, MAU and quota state.
//!
//! Today the identity root IS the device root. Phase 2 of the identity
//! switcher (the 1.4.0 phase 2 build notes) moves it to
//! `<device root>/identities/<partition key>/`; every caller already goes
//! through these helpers so that change lands here and nowhere else.
//!
//! No other module may spell one of these names.
use std::path::{Path, PathBuf};

// ---- identity-scoped -------------------------------------------------------
pub const VAULT_FILE: &str = "vault.enc";
pub const LAIR_DIR: &str = "lair";
/// Key store set aside by a password change; `sweep_old_lair_dirs` removes them.
pub const LAIR_OLD_PREFIX: &str = "lair.old-";
/// Key store quarantined after it failed to start.
pub const LAIR_BROKEN_PREFIX: &str = "lair.broken-";
pub const CONDUCTOR_DIR: &str = "conductor";
/// The Holochain 0.7 line's key store and conductor, beside the 0.6 ones,
/// for the 1.7.0 transition (one lair per line: a conductor accepts only a
/// lair of its own version).
pub const LAIR_DIR_07: &str = "lair-07";
pub const CONDUCTOR_DIR_07: &str = "conductor-07";
pub const BACKUPS_DIR: &str = "backups";
pub const LINKED_APPS: &str = "linked-apps.json";
pub const LINKED_APP_SCOPES: &str = "linked-app-scopes.json";
pub const VERIFIED_APPS: &str = "verified-apps.json";
pub const APPROVED_SITES: &str = "approved-sites.json";
pub const EMAIL_GRANTS: &str = "email-grants.json";
pub const MAU_EVENTS: &str = "mau-events.enc";
pub const QUOTA_CACHE: &str = "quota_cache.json";
pub const QUOTA_KEY: &str = ".quota.key";
pub const ACTIVITY_FILE: &str = "activity.json";
/// Set when a vault was created by restoring an identity; while present,
/// third-party `/backup` writes are refused. See commands.rs.
pub const RESTORE_CHOICE_MARKER: &str = "restore-choice-pending";
/// Present once this device has read that it was removed from the identity.
pub const REMOVED_MARKER: &str = "removed-from-identity";
/// The identity's devices as this device last saw them (to notice a new one).
pub const KNOWN_DEVICES: &str = "known-devices.json";
/// Connections and remembered sites as this device held them when it last
/// compared them with the identity's records.
pub const SHARED_CONNECTIONS: &str = "shared-connections.json";
/// Where this device's Activity log has been written to the identity's records up to.
pub const ACTIVITY_SYNCED: &str = "activity-synced.json";
/// Apps Flowsta is still to be told no longer get the email address.
pub const EMAIL_STOPS_OWED: &str = "email-stops-owed.json";
/// Device removals whose public record on identity 1.5 is still to be
/// published (see `devices::publish_owed_removals`).
pub const REMOVALS_OWED: &str = "removals-to-publish.json";
/// The usernames and the shown names of people this Vault looked up.
pub const PEOPLE_FOUND: &str = "people_found.json";
pub const PEOPLE_SHOWN: &str = "people_shown.json";
/// The signature list as the page last had it, to show at once.
pub const SIGNATURE_LIST: &str = "signature-list.json";
/// What can be told of the connections before the unlock (`at_rest`).
pub const KNOWN_LINKS: &str = "known-links.json";

// ---- device-level ----------------------------------------------------------
/// Plaintext marker with the active identity's agent key; selects the
/// identity root and answers locked-state identity checks.
pub const ACTIVE_IDENTITY_MARKER: &str = "active-identity";
/// Counter in the device root, bumped whenever the identity this device
/// holds changes (setup, restore, reset, relocation, switch). `/status`
/// reports it so a client polling every few seconds cannot miss A→B→A.
pub const IDENTITY_EPOCH_FILE: &str = "identity-epoch";
pub const SETTINGS_FILE: &str = "settings.json";
/// A random id for THIS install, made once and kept at the device root. It
/// lets the device registry tell "the same device again" from "another
/// device". It is not a secret and not an identity.
pub const INSTALL_ID_FILE: &str = "install-id";
#[allow(dead_code)] // used by the autostart setup, which is compiled only where Tauri autostart is enabled
pub const AUTOSTART_MARKER: &str = "autostart-initialized";
/// The kit cache (`kits.rs`): each Holochain line's conductor, key store
/// and bundles, compressed, one folder per line. Device-level: one kit
/// serves every identity on the device, and a relocation leaves it.
pub const KITS_DIR: &str = "kits";
/// The updater's choices and state (`updater.rs`): automatic or not, the
/// channel, the newest manifest sequence accepted, the rollout ticket.
pub const UPDATES_FILE: &str = "updates.json";
/// Written at "Restart to update", read and removed at the next start: the
/// restart shows the window even for a Vault started at login.
pub const SHOW_AFTER_RESTART_FILE: &str = "show-after-restart";

/// Every identity-scoped single file (not the directories). This is the
/// list a relocation moves and a full erase removes - one list, so the two
/// can never disagree. Directories: `LAIR_DIR`, `CONDUCTOR_DIR`, `BACKUPS_DIR`.
#[allow(dead_code)] // consumed by the Phase 2 relocation (step 5) and the widened erase (step 6)
/// This device's certificate for the identity.
pub const DEVICE_CERTIFICATE: &str = "device-certificate.json";
/// The public key from the identity's recovery phrase (`phrase_keys`).
pub const PHRASE_KEY: &str = "phrase-key";
/// There once this device has published something as the identity that
/// shows its own key (a seal, a public signature).
pub const DEVICE_SHOWN: &str = "device-shown-publicly";

/// There when this install could not be given a key of its own without
/// asking the person for something: it stays as it is, and is not tried again.
pub const OWN_KEY_NOT_QUIETLY: &str = "own-key-not-quietly";

/// The identity's other devices as its account named them, each with the
/// statement the identity's own key signed for it (so the file proves itself).
pub const ACCOUNT_DEVICES: &str = "account-devices.json";

pub const IDENTITY_STORE_FILES: &[&str] = &[
    ACCOUNT_DEVICES,
    VAULT_FILE,
    OWN_KEY_NOT_QUIETLY,
    LINKED_APPS,
    LINKED_APP_SCOPES,
    VERIFIED_APPS,
    APPROVED_SITES,
    EMAIL_GRANTS,
    MAU_EVENTS,
    QUOTA_CACHE,
    QUOTA_KEY,
    ACTIVITY_FILE,
    RESTORE_CHOICE_MARKER,
    REMOVED_MARKER,
    KNOWN_DEVICES,
    SHARED_CONNECTIONS,
    ACTIVITY_SYNCED,
    EMAIL_STOPS_OWED,
    REMOVALS_OWED,
    SIGNATURE_LIST,
    PEOPLE_FOUND,
    PEOPLE_SHOWN,
    KNOWN_LINKS,
    DEVICE_CERTIFICATE,
    PHRASE_KEY,
    DEVICE_SHOWN,
];

// ---- identity-root helpers -------------------------------------------------
pub fn vault_file(root: &Path) -> PathBuf { root.join(VAULT_FILE) }
pub fn lair_dir(root: &Path) -> PathBuf { root.join(LAIR_DIR) }
pub fn lair_dir_07(root: &Path) -> PathBuf { root.join(LAIR_DIR_07) }
pub fn conductor_dir_07(root: &Path) -> PathBuf { root.join(CONDUCTOR_DIR_07) }
pub fn db_key_path_07(root: &Path) -> PathBuf { conductor_dir_07(root).join("databases").join("db.key") }
pub fn lair_old_dir(root: &Path, unix_secs: u64) -> PathBuf { root.join(format!("{}{}", LAIR_OLD_PREFIX, unix_secs)) }
/// The 0.7 key store set aside: same prefix, so the sweep and the erase find it.
pub fn lair_old_dir_07(root: &Path, unix_secs: u64) -> PathBuf { root.join(format!("{}{}-07", LAIR_OLD_PREFIX, unix_secs)) }
pub fn lair_broken_dir(parent: &Path, unix_secs: u64) -> PathBuf { parent.join(format!("{}{}", LAIR_BROKEN_PREFIX, unix_secs)) }
pub fn is_lair_leftover_name(name: &str) -> bool { name.starts_with(LAIR_OLD_PREFIX) || name.starts_with(LAIR_BROKEN_PREFIX) }
pub fn conductor_dir(root: &Path) -> PathBuf { root.join(CONDUCTOR_DIR) }
pub fn db_key_path(root: &Path) -> PathBuf { conductor_dir(root).join("databases").join("db.key") }
pub fn backups_dir(root: &Path) -> PathBuf { root.join(BACKUPS_DIR) }
/// Copies of the app backups the identity's other devices hold, one folder per device.
pub fn backup_copies_dir(root: &Path) -> PathBuf { root.join("backups-from") }
/// One of the JSON/enc stores by its constant name.
pub fn store_path(root: &Path, name: &str) -> PathBuf { root.join(name) }
pub fn mau_store_path(root: &Path) -> PathBuf { root.join(MAU_EVENTS) }
pub fn quota_cache_path(root: &Path) -> PathBuf { root.join(QUOTA_CACHE) }
pub fn quota_key_path(root: &Path) -> PathBuf { root.join(QUOTA_KEY) }
pub fn known_links_path(root: &Path) -> PathBuf { root.join(KNOWN_LINKS) }
/// When everything was last exported from this device, in unix seconds.
pub fn last_export_path(root: &Path) -> PathBuf { root.join("last-export") }
pub fn restore_choice_path(root: &Path) -> PathBuf { root.join(RESTORE_CHOICE_MARKER) }
pub fn removed_marker_path(root: &Path) -> PathBuf { root.join(REMOVED_MARKER) }
/// Written on a device that joined an identity once its first full round
/// has applied the other devices' profile, connections and backups.
pub fn setup_done_path(root: &Path) -> PathBuf { root.join("setup-done") }
/// Written when an identity's records have moved to the 0.7 line and its
/// writes go there (see `move_07`). Absent = everything on 0.6, as before.
pub fn moved_07_path(root: &Path) -> PathBuf { root.join("moved-07") }

// ---- partitions ------------------------------------------------------------
/// Folder under the device root that holds one sub-folder per identity.
pub const IDENTITIES_DIR: &str = "identities";

/// Partition key for an identity: the first 16 lowercase hex characters (64
/// bits) of sha256 over the 39-byte agent key (decision D4). A hash, not the
/// key string: agent-key strings are case-sensitive base64url and would
/// collide on case-insensitive filesystems (macOS, Windows defaults). Short,
/// because the key store's Unix socket lives under this folder and socket
/// paths are limited to ~104 bytes (the 2026-09-16 drive hit that limit with
/// the full 64-character hash). 64 bits is ample for the handful of
/// identities one device holds. `None` when the string is not an agent key
/// in either known encoding.
pub const PARTITION_KEY_LEN: usize = 16;

pub fn partition_key(agent_pub_key: &str) -> Option<String> {
    use sha2::{Digest, Sha256};
    let bytes = crate::key_derivation::decode_agent_pub_key_flexible(agent_pub_key.trim())?;
    let full = hex::encode(Sha256::digest(bytes));
    Some(full[..PARTITION_KEY_LEN].to_string())
}

/// The Vault's key store socket rule (flowsta-hc-lines): short sockets in
/// `fv`, the first store (`lair/`) named after its identity root, which
/// every partitioned Mac already points at.
pub fn socket_plan() -> flowsta_hc_lines::keystore::SocketPlan {
    flowsta_hc_lines::keystore::SocketPlan::new("fv", LAIR_DIR)
}

/// Whether a socket path fits the Unix-socket budget (Linux 108, macOS
/// 104, minus a margin). Windows key stores use named pipes (no limit).
#[cfg(not(windows))]
pub fn socket_fits(path: &Path) -> bool { flowsta_hc_lines::keystore::socket_fits(path) }

/// Whether lair's default socket (inside its own directory under `root`)
/// fits. On macOS it does NOT for any partitioned Vault: `~/Library/
/// Application Support/<id>/identities/<key>/lair/socket` is ~103 bytes
/// against a 104 limit (found on the 2026-09-16 Mac drive).
pub fn in_root_socket_fits(root: &Path) -> bool {
    #[cfg(windows)]
    { let _ = root; true }
    #[cfg(not(windows))]
    { socket_fits(&lair_dir(root).join("socket")) }
}

/// The short socket path for the key store under `root`, in a short,
/// per-user, private folder (macOS `$TMPDIR/fv`, Linux
/// `$XDG_RUNTIME_DIR/fv`, else `/tmp/fv-<uid>`): one name per root (16 hex
/// of sha256 over the root path), so two instances never share a socket.
#[cfg(not(windows))]
pub fn short_socket_path(root: &Path) -> PathBuf { flowsta_hc_lines::keystore::short_socket_path(root, &socket_plan()) }

/// Whether a key store under `root` can be started at all: its default
/// socket fits, or the short runtime socket does. A root where neither
/// fits stays on the legacy layout rather than producing a key store that
/// cannot start ("path must be shorter than SUN_LEN").
pub fn lair_socket_path_fits(root: &Path) -> bool {
    #[cfg(windows)]
    { let _ = root; true }
    #[cfg(not(windows))]
    { in_root_socket_fits(root) || socket_fits(&short_socket_path(root)) }
}

pub fn identities_dir(device_root: &Path) -> PathBuf { device_root.join(IDENTITIES_DIR) }
pub fn identity_root_for(device_root: &Path, partition_key: &str) -> PathBuf { identities_dir(device_root).join(partition_key) }

/// The agent key in the active-identity marker, if the marker exists and
/// holds a decodable key. A missing, empty or garbled marker reads as `None`
/// so callers fall back to the legacy layout rather than fail.
pub fn read_active_identity(device_root: &Path) -> Option<String> {
    let s = std::fs::read_to_string(active_identity_path(device_root)).ok()?;
    let key = s.trim();
    if key.is_empty() || crate::key_derivation::decode_agent_pub_key_flexible(key).is_none() { return None; }
    Some(key.to_string())
}

/// Where this identity's files are, decided before unlock:
/// the marker names an identity AND its partition folder exists → that
/// folder; otherwise the device root itself (the single-identity legacy
/// layout, and every install until the relocation has run).
pub fn select_identity_root(device_root: &Path) -> PathBuf {
    if let Some(key) = read_active_identity(device_root) {
        if let Some(pk) = partition_key(&key) {
            let root = identity_root_for(device_root, &pk);
            if root.is_dir() { return root; }
        }
    }
    device_root.to_path_buf()
}

// ---- device-root helpers ---------------------------------------------------
pub fn active_identity_path(device_root: &Path) -> PathBuf { device_root.join(ACTIVE_IDENTITY_MARKER) }
pub fn identity_epoch_path(device_root: &Path) -> PathBuf { device_root.join(IDENTITY_EPOCH_FILE) }

/// The current identity epoch; 0 when no change has ever been recorded.
pub fn read_identity_epoch(device_root: &Path) -> u64 {
    std::fs::read_to_string(identity_epoch_path(device_root))
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

/// Record that the identity this device holds just changed. Returns the
/// new epoch. Written atomically; a failure is logged, never fatal.
pub fn bump_identity_epoch(device_root: &Path) -> u64 {
    let next = read_identity_epoch(device_root) + 1;
    if let Err(e) = crate::vault::write_atomic(&identity_epoch_path(device_root), next.to_string().as_bytes()) {
        log::warn!("could not write the identity epoch: {}", e);
    }
    next
}
pub fn settings_path(device_root: &Path) -> PathBuf { device_root.join(SETTINGS_FILE) }
pub fn updates_path(device_root: &Path) -> PathBuf { device_root.join(UPDATES_FILE) }
pub fn show_after_restart_path(device_root: &Path) -> PathBuf { device_root.join(SHOW_AFTER_RESTART_FILE) }
pub fn install_id_path(device_root: &Path) -> PathBuf { device_root.join(INSTALL_ID_FILE) }
/// Written once the logs from before they said no names are gone.
/// In the folder the logs are in, which every build of the Vault on the account shares.
pub fn logs_cleared_path(logs: &Path) -> PathBuf { logs.join("say-no-names") }
/// The name the person gave this device (Settings → Devices); absent, the
/// computer's hostname names it.
pub fn device_name_path(device_root: &Path) -> PathBuf { device_root.join("device-name") }
/// The port this install's IPC server bound and the id it minted, written
/// at bind so a second launch of the same install finds the first.
pub fn ipc_port_path(device_root: &Path) -> PathBuf { device_root.join("ipc-port") }
pub fn kits_dir(device_root: &Path) -> PathBuf { device_root.join(KITS_DIR) }

/// One minting at a time. On a fresh install the first callers arrive
/// together (the registration, the devices round, the backup lane) and
/// `write_atomic` shares one temp name per path, so two mints raced: one
/// rename failed ("no install id", the device registered a minute late)
/// and the winner could return an id other than the one on disk (10-27,
/// harness instance A). The read outside the lock keeps the steady state
/// lock-free.
static INSTALL_ID_MINT: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn install_id_on_disk(path: &Path) -> Option<String> {
    let existing = std::fs::read_to_string(path).ok()?;
    let id = existing.trim();
    (id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())).then(|| id.to_string())
}

/// This install's id (32 hex characters), created on first use.
pub fn install_id(device_root: &Path) -> Option<String> {
    let path = install_id_path(device_root);
    if let Some(id) = install_id_on_disk(&path) {
        return Some(id);
    }
    let _mint = INSTALL_ID_MINT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(id) = install_id_on_disk(&path) {
        return Some(id);
    }
    use rand::RngCore;
    let mut bytes = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    let id = hex::encode(bytes);
    let _ = std::fs::create_dir_all(device_root);
    crate::vault::write_atomic(&path, id.as_bytes()).ok()?;
    Some(id)
}
#[allow(dead_code)]
pub fn autostart_marker_path(device_root: &Path) -> PathBuf { device_root.join(AUTOSTART_MARKER) }

#[cfg(test)]
mod tests {
    #[test]
    fn the_install_id_is_made_once_and_kept() {
        let dir = std::env::temp_dir().join(format!("fv-install-id-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let first = super::install_id(&dir).expect("an id");
        assert_eq!(first.len(), 32);
        assert_eq!(super::install_id(&dir).as_deref(), Some(first.as_str()));
        // A damaged file is replaced, not trusted.
        std::fs::write(super::install_id_path(&dir), "not an id").unwrap();
        let replaced = super::install_id(&dir).expect("an id");
        assert_ne!(replaced, "not an id");
        assert_eq!(replaced.len(), 32);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn callers_arriving_together_on_a_fresh_install_all_get_the_one_id() {
        let dir = std::env::temp_dir().join(format!("fv-install-id-race-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ids: Vec<Option<String>> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..16).map(|_| s.spawn(|| super::install_id(&dir))).collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let on_disk = std::fs::read_to_string(super::install_id_path(&dir)).unwrap();
        for id in &ids {
            assert_eq!(id.as_deref(), Some(on_disk.trim()), "every caller returns the id on disk");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;
    #[test]
    fn identity_epoch_counts_up_from_zero_and_survives_a_garbled_file() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_identity_epoch(dir.path()), 0);
        assert_eq!(bump_identity_epoch(dir.path()), 1);
        assert_eq!(bump_identity_epoch(dir.path()), 2);
        assert_eq!(read_identity_epoch(dir.path()), 2);
        std::fs::write(identity_epoch_path(dir.path()), "not a number").unwrap();
        assert_eq!(read_identity_epoch(dir.path()), 0);
        assert_eq!(bump_identity_epoch(dir.path()), 1);
    }
    #[test]
    fn store_list_has_no_duplicates_and_no_directories() {
        let mut seen = std::collections::HashSet::new();
        for n in IDENTITY_STORE_FILES {
            assert!(seen.insert(*n), "duplicate {}", n);
            assert!(![LAIR_DIR, CONDUCTOR_DIR, BACKUPS_DIR].contains(n));
        }
        assert!(IDENTITY_STORE_FILES.contains(&VAULT_FILE));
        for n in crate::at_rest::FILES {
            assert!(IDENTITY_STORE_FILES.contains(n), "{n} moves and goes with its identity");
        }
        assert!(!IDENTITY_STORE_FILES.contains(&ACTIVE_IDENTITY_MARKER), "the marker selects the root; it cannot live in it");
        assert!(!IDENTITY_STORE_FILES.contains(&SETTINGS_FILE));
    }
    #[test]
    fn partition_selection_falls_back_to_the_legacy_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // no marker
        assert_eq!(select_identity_root(root), root);
        // garbled marker
        std::fs::write(active_identity_path(root), "not a key").unwrap();
        assert_eq!(read_active_identity(root), None);
        assert_eq!(select_identity_root(root), root);
        // valid marker, no partition folder yet
        let key = crate::key_derivation::construct_agent_pub_key_string(&[3u8; 32]);
        std::fs::write(active_identity_path(root), &key).unwrap();
        assert_eq!(read_active_identity(root).as_deref(), Some(key.as_str()));
        assert_eq!(select_identity_root(root), root);
        // partition folder present → selected
        let pk = partition_key(&key).unwrap();
        assert_eq!(pk.len(), PARTITION_KEY_LEN);
        assert_eq!(pk, pk.to_lowercase());
        assert_eq!(partition_key(&format!("  {}\n", key)), Some(pk.clone()), "whitespace-tolerant, deterministic");
        std::fs::create_dir_all(identity_root_for(root, &pk)).unwrap();
        assert_eq!(select_identity_root(root), identity_root_for(root, &pk));
        // a different key never maps to the same folder
        let other = crate::key_derivation::construct_agent_pub_key_string(&[4u8; 32]);
        assert_ne!(partition_key(&other).unwrap(), pk);
    }

    #[test]
    #[cfg(not(windows))]
    fn socket_budget_falls_back_to_the_short_runtime_socket() {
        let shallow = Path::new("/home/user/.local/share/com.flowsta.vault/identities/0123456789abcdef");
        assert!(in_root_socket_fits(shallow));
        // the macOS shape: ~/Library/Application Support/<id>/identities/<key>
        let mac = Path::new("/Users/zoe/Library/Application Support/com.flowsta.vault.staging/identities/0123456789abcdef");
        assert!(!socket_fits(&lair_dir(mac).join("socket").as_path().to_path_buf()) || cfg!(not(target_os = "macos")));
        let deep = format!("/{}", "x".repeat(120));
        assert!(!in_root_socket_fits(Path::new(&deep)));
        // the fallback keeps every such root startable
        assert!(lair_socket_path_fits(Path::new(&deep)));
        let s = short_socket_path(Path::new(&deep));
        assert!(socket_fits(&s), "{:?}", s);
        assert!(s.to_string_lossy().ends_with(".sock"));
        assert_ne!(s, short_socket_path(mac), "one socket per root");
        assert_eq!(s, short_socket_path(Path::new(&deep)), "deterministic");
    }

    /// The socket names existing Macs point at: fixed bytes, so a library
    /// change cannot rename them.
    #[test]
    #[cfg(not(windows))]
    fn socket_names_never_change() {
        let root = Path::new("/Users/someone/Library/Application Support/com.flowsta.vault/identities/0123456789abcdef");
        let plan = socket_plan();
        assert_eq!((plan.dir_name.as_str(), plan.legacy_store_dir.as_str()), ("fv", "lair"));
        let name = |p: PathBuf| p.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(name(flowsta_hc_lines::keystore::runtime_socket_path(&lair_dir(root), &plan)), "60cde251c026edfd.sock");
        assert_eq!(name(flowsta_hc_lines::keystore::runtime_socket_path(&lair_dir_07(root), &plan)), "401303a39ae5baaa.sock");
        assert_eq!(flowsta_hc_lines::keystore::short_socket_dir(&plan).file_name().unwrap().to_string_lossy().split('-').next(), Some("fv"));
    }

    #[test]
    fn helpers_compose_under_the_root() {
        let r = Path::new("/r");
        assert_eq!(db_key_path(r), Path::new("/r/conductor/databases/db.key"));
        assert_eq!(lair_old_dir(r, 7), Path::new("/r/lair.old-7"));
        assert_eq!(lair_old_dir_07(r, 7), Path::new("/r/lair.old-7-07"));
        assert!(is_lair_leftover_name("lair.old-7-07"));
        assert_eq!(conductor_dir_07(r), Path::new("/r/conductor-07"));
        assert_eq!(lair_dir_07(r), Path::new("/r/lair-07"));
        assert!(is_lair_leftover_name("lair.broken-1") && !is_lair_leftover_name("lair"));
    }
}
