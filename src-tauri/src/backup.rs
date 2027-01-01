//! App data backup storage for third-party Holochain apps.
//!
//! Apps can store encrypted data blobs in the vault via the IPC `/backup` endpoint.
//! Each app's data is encrypted with a key derived from the vault's device seed,
//! stored in `data_dir/backups/<sanitized_client_id>/`. Apps can store multiple
//! versioned snapshots or overwrite a single latest backup.
//!
//! Users own their data - they can view, export, or delete any app's backup
//! from the Your Data page in the vault UI.

use crate::commands::AppState;
use crate::key_derivation::base64_standard_encode;
use aes_gcm::{aead::Aead, Aes256Gcm, Nonce};
use hmac::{Hmac, Mac};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const BACKUP_STORAGE_CONSTANT: &str = "flowsta-backup-storage";

/// Maximum size of ONE backup object (transfer/memory guard, not a storage
/// ceiling - apps store as many named objects as they need and split
/// oversized payloads into parts). Advertised to apps via GET /backup/limits
/// so they never hardcode a twin of this number.
pub const MAX_BACKUP_SIZE: usize = 50 * 1024 * 1024;

/// Maximum number of AUTO-TIMESTAMPED snapshots per app ("backup-<ts>"
/// labels only). Named labels are app-managed state and are never rotated.
pub const MAX_BACKUPS_PER_APP: usize = 10;

/// Decompression guard for gzipped backups: readable-export/summary
/// decompression refuses to inflate past this (zip-bomb hygiene). The raw
/// bytes themselves always round-trip verbatim regardless.
const MAX_GUNZIP_BYTES: usize = 512 * 1024 * 1024;

/// Gunzip a gzipped backup payload (for the readable export view and the
/// Your Data summary). Fails soft - callers fall back to the raw bytes.
pub fn gunzip_backup(data: &[u8]) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut decoder = flate2::read::GzDecoder::new(data);
    let mut out = Vec::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = decoder
            .read(&mut buf)
            .map_err(|e| format!("gunzip failed: {}", e))?;
        if n == 0 {
            break;
        }
        if out.len() + n > MAX_GUNZIP_BYTES {
            return Err("gunzip refused: decompressed size over guard".into());
        }
        out.extend_from_slice(&buf[..n]);
    }
    Ok(out)
}

/// The decompressed-if-gzipped view of a payload, by content type.
pub(crate) fn plain_view<'a>(data: &'a [u8], content_type: &str) -> std::borrow::Cow<'a, [u8]> {
    if content_type.contains("gzip") {
        match gunzip_backup(data) {
            Ok(v) => std::borrow::Cow::Owned(v),
            Err(e) => {
                log::warn!("Backup marked gzip but did not decompress: {}", e);
                std::borrow::Cow::Borrowed(data)
            }
        }
    } else {
        std::borrow::Cow::Borrowed(data)
    }
}

// ── Helpers ─────────────────────────────────────────────────────────

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub fn iso_now() -> String {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = dur.as_secs();
    // Simple UTC ISO-8601 timestamp
    let days = secs / 86400;
    let time_secs = secs % 86400;
    let hours = time_secs / 3600;
    let minutes = (time_secs % 3600) / 60;
    let seconds = time_secs % 60;
    // Approximate date calculation (good enough for export timestamps)
    let (year, month, day) = days_to_ymd(days);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year, month, day, hours, minutes, seconds,
    )
}

fn days_to_ymd(mut days: u64) -> (u64, u64, u64) {
    // Days since 1970-01-01
    let mut year = 1970;
    loop {
        let year_days = if is_leap(year) { 366 } else { 365 };
        if days < year_days {
            break;
        }
        days -= year_days;
        year += 1;
    }
    let leap = is_leap(year);
    let month_days = [
        31,
        if leap { 29 } else { 28 },
        31, 30, 31, 30, 31, 31, 30, 31, 30, 31,
    ];
    let mut month = 1;
    for &md in &month_days {
        if days < md {
            break;
        }
        days -= md;
        month += 1;
    }
    (year, month, days + 1)
}

fn is_leap(y: u64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

// ── Types ──────────────────────────────────────────────────────────

/// Metadata for a single backup snapshot.
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct BackupMeta {
    /// Developer client_id.
    pub client_id: String,
    /// Human-readable app name.
    pub app_name: String,
    /// Optional label for this backup (e.g. "v2", "before-migration").
    pub label: Option<String>,
    /// Unix timestamp when backup was created.
    pub created_at: i64,
    /// Size of the unencrypted data in bytes.
    pub data_size: usize,
    /// MIME type hint for the data (default: application/json).
    pub content_type: String,
    /// Agent key of the identity this backup was written for (since Phase 2);
    /// `None` on older files. Lets a foreign identity's leftovers be told
    /// apart from the current identity's without decrypting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<String>,
    /// Per-entry-type counts extracted from canonical-shape payloads at save
    /// time. None for legacy / non-canonical backups. Lets the Your Data UI
    /// show "12 polls, 38 votes" without decrypting the payload.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<BackupRecordSummary>,
    /// The team all of it is of, where the app said so. It goes when the
    /// person is no longer in that team and the agreement leaves them nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
}

/// Per-entry-type record counts. Pulled from a canonical-shape payload's
/// top-level `_summary` field at save time and persisted with the backup
/// metadata so the Your Data UI can render counts without decryption.
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct BackupRecordSummary {
    /// Counts keyed by entry type name (e.g. "Poll": 12, "Vote": 38).
    pub counts_by_entry_type: std::collections::BTreeMap<String, usize>,
    /// Total record count across all entry types.
    pub total_records: usize,
}

/// Summary of all backups for one app.
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct AppBackupSummary {
    pub client_id: String,
    pub app_name: String,
    pub backup_count: usize,
    pub total_size: usize,
    pub last_backup_at: i64,
    /// Per-entry-type counts from the most recent canonical-shape backup,
    /// or None for legacy backups / when no backup metadata has a summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_summary: Option<BackupRecordSummary>,
    /// True when the app stores per-object backups indexed by a "manifest"
    /// label - the UI presents these as one summarized backup, not a pile
    /// of snapshots.
    #[serde(default)]
    pub has_manifest: bool,
    /// Distinct conversations among per-object backups ("conv-*" labels,
    /// multi-part ".pN" objects counted once).
    #[serde(default)]
    pub conversation_count: usize,
    /// Every label this app has stored (unlabelled snapshots are not
    /// listed). Lets an app reconcile its own index against what the
    /// Vault actually holds in one call instead of retrieving per label.
    /// Omitted when empty, so older readers see the same shape as before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// Set on a copy this device keeps of backups made on another of the
    /// person's devices (that device's install id); the backups made here
    /// leave it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_device: Option<String>,
}

/// Overall backup stats for the vault.
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct BackupStats {
    pub app_count: usize,
    pub total_backups: usize,
    pub total_size: usize,
    pub apps: Vec<AppBackupSummary>,
}

/// Encrypted backup file on disk.
#[derive(Serialize, Deserialize)]
struct EncryptedBackup {
    nonce: String,
    ciphertext: String,
    meta: BackupMeta,
}

// ── Key derivation ─────────────────────────────────────────────────

/// Derive the backup encryption key from a device seed.
/// Exposed so AppState can cache it across lock/unlock.
/// The two keys a backup may be under. `legacy` always exists once the vault
/// has been unlocked in this process; `identity` exists on vaults created or
/// restored since the identity-level key was introduced (D1).
pub(crate) struct BackupKeys {
    pub identity: Option<[u8; 32]>,
    pub legacy: [u8; 32],
}

impl BackupKeys {
    /// New backups are written with the identity key when the vault has one.
    pub fn write_key(&self) -> [u8; 32] {
        self.identity.unwrap_or(self.legacy)
    }
}

/// Resolve the backup keys: from the decrypted config when unlocked, else
/// from the caches set by the last unlock (locked-state writes are a feature).
pub(crate) fn backup_keys(app_state: &AppState) -> Result<BackupKeys, String> {
    if app_state.relocating.load(std::sync::atomic::Ordering::SeqCst) {
        return Err("vault_relocating: the Vault is moving its files, retry in a moment".to_string());
    }
    let config = app_state.vault_config.lock().unwrap();
    let (legacy, identity) = if let Some(ref cfg) = *config {
        let legacy = match cfg.device_seed {
            Some(ref seed) if seed.len() == 32 => {
                let mut arr = [0u8; 32];
                arr.copy_from_slice(seed);
                derive_backup_key(&arr)
            }
            _ => *app_state.backup_key.lock().unwrap().as_ref().ok_or("Vault has never been unlocked")?,
        };
        let identity = match cfg.backup_key {
            Some(ref k) if k.len() == 32 => {
                let mut arr = [0u8; 32];
                arr.copy_from_slice(k);
                Some(arr)
            }
            _ => *app_state.backup_key_identity.lock().unwrap(),
        };
        (legacy, identity)
    } else {
        (
            *app_state.backup_key.lock().unwrap().as_ref().ok_or("Vault has never been unlocked")?,
            *app_state.backup_key_identity.lock().unwrap(),
        )
    };
    Ok(BackupKeys { identity, legacy })
}

pub fn derive_backup_key_from_seed(device_seed: &[u8; 32]) -> [u8; 32] {
    derive_backup_key(device_seed)
}

fn derive_backup_key(device_seed: &[u8; 32]) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(BACKUP_STORAGE_CONSTANT.as_bytes())
        .expect("HMAC can take key of any size");
    mac.update(device_seed);
    let result = mac.finalize();
    let mut key = [0u8; 32];
    key.copy_from_slice(&result.into_bytes());
    key
}

// ── Path helpers ───────────────────────────────────────────────────

/// Sanitize client_id for use as a directory name.
pub(crate) fn sanitize_id(client_id: &str) -> String {
    client_id
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

pub(crate) fn backups_dir(data_dir: &Path) -> PathBuf {
    crate::paths::backups_dir(data_dir)
}

/// Where a backup of this app with this label is written, under one
/// device's backups (this one's own, or the copies of another's). The names
/// say nothing of the app.
pub(crate) fn place_in(root: &Path, device_dir: &Path, client_id: &str, label: &str) -> PathBuf {
    let name = |text: &str| crate::at_rest::name_in(root, text).unwrap_or_else(|| sanitize_id(text));
    device_dir.join(name(client_id)).join(format!("{}.enc", name(label)))
}

/// The folders an app's backups may be in: by today's name, and by the
/// app's own id where a backup from before is not put away yet.
pub(crate) fn app_dirs_in(root: &Path, device_dir: &Path, client_id: &str) -> Vec<PathBuf> {
    let mut dirs = vec![device_dir.join(sanitize_id(client_id))];
    dirs.extend(crate::at_rest::name_in(root, client_id).map(|name| device_dir.join(name)));
    dirs.dedup();
    dirs
}

/// Where that backup is now, if it is here.
pub(crate) fn find_in(root: &Path, device_dir: &Path, client_id: &str, label: &str) -> Option<PathBuf> {
    let before = device_dir.join(sanitize_id(client_id)).join(format!("{}.enc", sanitize_id(label)));
    let place = place_in(root, device_dir, client_id, label);
    // Its place twice: it may be put away between the first look and the second.
    [place.clone(), before, place].into_iter().find(|path| path.exists())
}

/// One backup file written or moved at a time: putting the ones from before
/// away must not cover one an app saves in the same moment.
static ONE_FILE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Write a backup in its place, and remove the same one from where it was
/// before its name said nothing.
pub(crate) fn write_in(root: &Path, device_dir: &Path, client_id: &str, label: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let _one = ONE_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let path = place_in(root, device_dir, client_id, label);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Failed to create backup dir: {}", e))?;
    }
    crate::at_rest::write_backup(&path, bytes).map_err(|e| format!("Backup write failed: {}", e))?;
    let before = device_dir.join(sanitize_id(client_id)).join(format!("{}.enc", sanitize_id(label)));
    if before != path && std::fs::remove_file(&before).is_ok() {
        let _ = before.parent().map(std::fs::remove_dir); // only if empty
    }
    Ok(path)
}

/// Every folder that holds one device's backups: this one's, and one for
/// each other device copies are kept of.
fn device_dirs(root: &Path) -> Vec<PathBuf> {
    let copies = std::fs::read_dir(crate::paths::backup_copies_dir(root)).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    [vec![backups_dir(root)], copies].concat().into_iter().filter(|dir| dir.is_dir() && !dir.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))).collect()
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|files| files.flatten().map(|f| f.path()).filter(|p| p.extension().and_then(|x| x.to_str()) == Some("enc")).collect()).unwrap_or_default()
}

fn folders_in(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|all| all.flatten().map(|f| f.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default()
}

/// Backups from before their files said nothing: written again in their
/// place. Runs after an unlock, beside everything else; each one is found
/// where it is until then. A file that does not read stays where it is.
pub(crate) fn put_away_from_before(root: &Path) -> usize {
    let mut moved = 0;
    for device_dir in device_dirs(root) {
        for path in folders_in(&device_dir).iter().flat_map(|app| files_in(app)) {
            // Identity closed (erased, switched away for good): nothing to name it by.
            if crate::at_rest::name_in(root, "").is_none() {
                return moved;
            }
            if crate::at_rest::is_backup_encrypted(&path) {
                continue;
            }
            let Some(meta) = read_backup_meta(&path) else { continue };
            let place = place_in(root, &device_dir, &meta.client_id, meta.label.as_deref().unwrap_or("latest"));
            let _one = ONE_FILE.lock().unwrap_or_else(|e| e.into_inner());
            if crate::at_rest::name_in(root, "").is_none() {
                return moved;
            }
            // Deleted meanwhile: it stays deleted.
            let Ok(bytes) = crate::at_rest::read_backup(&path) else { continue };
            // Saved again meanwhile: the newer one is in its place.
            if !place.exists() {
                let written = place.parent().map_or(Ok(()), std::fs::create_dir_all).map_err(|e| e.to_string()).and_then(|()| crate::at_rest::write_backup(&place, &bytes));
                if let Err(e) = written {
                    log::warn!("a backup from before was not put away: {e}");
                    continue;
                }
            }
            if place != path && std::fs::remove_file(&path).is_ok() {
                let _ = path.parent().map(std::fs::remove_dir); // only if empty
            }
            moved += 1;
        }
    }
    moved
}

// ── Encrypt / Decrypt ──────────────────────────────────────────────

fn encrypt_with_key(data: &[u8], key: &[u8; 32]) -> Result<(Vec<u8>, [u8; 12]), String> {
    let mut nonce_bytes = [0u8; 12];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let cipher = <Aes256Gcm as aes_gcm::KeyInit>::new_from_slice(key)
        .map_err(|e| format!("Backup cipher init failed: {}", e))?;
    let ciphertext = cipher
        .encrypt(nonce, data)
        .map_err(|_| "Backup encryption failed".to_string())?;

    Ok((ciphertext, nonce_bytes))
}

fn decrypt_with_key(ciphertext: &[u8], nonce_bytes: &[u8], key: &[u8; 32]) -> Result<Vec<u8>, String> {
    if nonce_bytes.len() != 12 {
        return Err("Backup nonce has the wrong length (damaged file)".into());
    }
    let nonce = Nonce::from_slice(nonce_bytes);

    let cipher = <Aes256Gcm as aes_gcm::KeyInit>::new_from_slice(key)
        .map_err(|e| format!("Backup cipher init failed: {}", e))?;
    cipher
        .decrypt(nonce, ciphertext)
        .map_err(|_| "Backup decryption failed (corrupted or tampered)".to_string())
}

// ── Public API ─────────────────────────────────────────────────────

/// Save a backup for an app. Encrypts the data and writes to disk.
/// When no label is provided, auto-generates a timestamped label so each
/// backup is a separate snapshot. Apps can pass an explicit label to
/// overwrite a specific named backup (e.g. "latest" or "pre-migration").
pub fn save_backup(
    app_state: &AppState,
    client_id: &str,
    app_name: &str,
    label: Option<&str>,
    data: &[u8],
    content_type: Option<&str>,
) -> Result<BackupMeta, String> {
    save_team_backup(app_state, client_id, app_name, label, data, content_type, None)
}

/// The same, where the app says which team all of it is of.
pub fn save_team_backup(
    app_state: &AppState,
    client_id: &str,
    app_name: &str,
    label: Option<&str>,
    data: &[u8],
    content_type: Option<&str>,
    team: Option<&str>,
) -> Result<BackupMeta, String> {
    save_backup_with_time(app_state, client_id, app_name, label, data, content_type, None, team)
}

/// A save brought back from a file. Nothing here makes room for it: an
/// import adds what is missing and takes nothing away, so an app can hold
/// more than its newest ten until it next saves.
pub fn restore_backup(
    app_state: &AppState,
    client_id: &str,
    app_name: &str,
    label: Option<&str>,
    data: &[u8],
    content_type: Option<&str>,
    saved_at: Option<i64>,
    team: Option<&str>,
) -> Result<BackupMeta, String> {
    save_backup_with_time(app_state, client_id, app_name, label, data, content_type, Some(saved_at.unwrap_or_else(unix_now)), team)
}

/// `save_backup` with an explicit original timestamp - for the import path,
/// which restores snapshots that already have a `saved_at`. Stamping import
/// time instead would give every restored snapshot the same "age", making
/// rotation's delete-the-oldest pick effectively arbitrary. A given time
/// means an import, which removes nothing (`restore_backup`).
fn save_backup_with_time(
    app_state: &AppState,
    client_id: &str,
    app_name: &str,
    label: Option<&str>,
    data: &[u8],
    content_type: Option<&str>,
    created_at: Option<i64>,
    team: Option<&str>,
) -> Result<BackupMeta, String> {
    if data.len() > MAX_BACKUP_SIZE {
        return Err(format!(
            "Backup too large: {} bytes (max {} bytes)",
            data.len(),
            MAX_BACKUP_SIZE
        ));
    }

    let keys = backup_keys(app_state)?;
    let backup_key = keys.write_key();

    // Auto-generate a timestamped label when none is provided, so each
    // backup is a separate snapshot rather than overwriting "latest".
    let auto_label = format!("backup-{}", unix_now());
    let label_str = label.unwrap_or(&auto_label);
    let root = app_state.identity_root();
    let own = backups_dir(&root);
    {
        let is_overwrite = find_in(&root, &own, client_id, label_str).is_some();

        if !is_overwrite {
            // Rotation applies ONLY to auto-timestamped snapshots
            // ("backup-<ts>") - versioned copies of the same thing, where
            // keeping the newest N is the point. Named labels are
            // app-managed STATE, not snapshots: "recovery" holds an escrowed
            // key, and apps store per-object data (e.g. one backup per
            // conversation) under stable labels. Counting them toward a cap
            // would make saving one object silently delete another - so
            // named labels are never rotated, only overwritten or deleted
            // by their app (or the user, from Your Data).
            let mut auto_snapshots: Vec<(std::path::PathBuf, i64)> = app_dirs_in(&root, &own, client_id)
                .iter()
                .flat_map(|dir| files_in(dir))
                .filter_map(|path| {
                    let meta = read_backup_meta(&path)?;
                    meta.label.as_deref().map_or(true, |l| l.starts_with("backup-")).then_some((path, meta.created_at))
                })
                .collect();

            let saving_auto = label_str.starts_with("backup-") && created_at.is_none();
            while saving_auto && auto_snapshots.len() >= MAX_BACKUPS_PER_APP {
                if let Some(idx) = auto_snapshots
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, (_, ts))| *ts)
                    .map(|(i, _)| i)
                {
                    let (oldest_path, _) = auto_snapshots.remove(idx);
                    log::info!("Auto-rotating: deleting the oldest snapshot");
                    let _ = std::fs::remove_file(oldest_path);
                } else {
                    break;
                }
            }
        }
    }

    // Encrypt
    let (ciphertext, nonce_bytes) = encrypt_with_key(data, &backup_key)?;

    // Extract the canonical-shape summary if present, so the Your Data UI can
    // render per-entry-type counts without decrypting the backup. Gzipped
    // payloads are inflated just for this read.
    let summary = extract_summary_if_canonical(&plain_view(
        data,
        content_type.unwrap_or("application/json"),
    ));

    let meta = BackupMeta {
        client_id: client_id.to_string(),
        app_name: app_name.to_string(),
        label: Some(label_str.to_string()),
        created_at: created_at.unwrap_or_else(unix_now),
        data_size: data.len(),
        content_type: content_type.unwrap_or("application/json").to_string(),
        identity: app_state
            .vault_config
            .lock()
            .unwrap()
            .as_ref()
            .map(|c| c.agent_pub_key.clone())
            .or_else(|| crate::paths::read_active_identity(&app_state.data_dir)),
        summary,
        team: team.map(String::from),
    };

    let encrypted = EncryptedBackup {
        nonce: hex::encode(nonce_bytes),
        ciphertext: hex::encode(ciphertext),
        meta: meta.clone(),
    };

    // Write to disk
    let json = serde_json::to_string(&encrypted)
        .map_err(|e| format!("Backup serialize failed: {}", e))?;
    write_in(&root, &own, client_id, label_str, json.as_bytes())?;

    log::info!(
        "Saved a backup for {} - {} bytes, label: {}",
        crate::logged::mark(client_id),
        data.len(),
        crate::logged::mark(label_str),
    );
    crate::backup_sync::note_saved();

    Ok(meta)
}

/// Write one backup among the copies of another device's (`device_dir`),
/// restored from an export. No rotation, no label rules:
/// the file is what that device held.
pub(crate) fn write_backup_file(
    app_state: &AppState,
    device_dir: &Path,
    client_id: &str,
    app_name: &str,
    label: &str,
    data: &[u8],
    content_type: Option<&str>,
    created_at: Option<i64>,
    team: Option<&str>,
) -> Result<(), String> {
    if data.len() > MAX_BACKUP_SIZE {
        return Err(format!("Backup too large: {} bytes (max {} bytes)", data.len(), MAX_BACKUP_SIZE));
    }
    let key = backup_keys(app_state)?.write_key();
    let (ciphertext, nonce_bytes) = encrypt_with_key(data, &key)?;
    let content_type = content_type.unwrap_or("application/json");
    let encrypted = EncryptedBackup {
        nonce: hex::encode(nonce_bytes),
        ciphertext: hex::encode(ciphertext),
        meta: BackupMeta {
            client_id: client_id.to_string(),
            app_name: app_name.to_string(),
            label: Some(label.to_string()),
            created_at: created_at.unwrap_or_else(unix_now),
            data_size: data.len(),
            content_type: content_type.to_string(),
            identity: app_state.vault_config.lock().unwrap().as_ref().map(|c| c.agent_pub_key.clone()),
            summary: extract_summary_if_canonical(&plain_view(data, content_type)),
            team: team.map(String::from),
        },
    };
    let json = serde_json::to_string(&encrypted).map_err(|e| format!("Backup serialize failed: {}", e))?;
    write_in(&app_state.identity_root(), device_dir, client_id, label, json.as_bytes()).map(|_| ())
}

/// Retrieve and decrypt a backup for an app.
pub fn retrieve_backup(
    app_state: &AppState,
    client_id: &str,
    label: Option<&str>,
) -> Result<(Vec<u8>, BackupMeta), String> {
    let keys = backup_keys(app_state)?;

    let root = app_state.identity_root();
    // Not moved between being found and being read.
    let _one = ONE_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let find = |label: &str| find_in(&root, &backups_dir(&root), client_id, label);

    // If no label given, find the most recent backup for this app
    let path = if let Some(l) = label {
        find(l).ok_or_else(|| format!("No backup found for label '{}'", l))?
    } else {
        // Try "latest" first for backwards compat, then fall back to newest
        match find("latest") {
            Some(path) => path,
            None => {
                let metas = list_app_backups(&root, client_id)?;
                // Not a copy of what the person added to a team: an app asks for that by its label.
                let newest = metas.iter().find(|meta| !meta.label.as_deref().unwrap_or_default().starts_with(crate::team_apps::COPY_LABEL)).ok_or("No backups found for this app")?;
                find(newest.label.as_deref().unwrap_or("latest")).ok_or("No backups found for this app")?
            }
        }
    };

    let (data, meta) = open_backup_file(&path, &keys)?;
    // A file says itself which app it is of: one put in another's place is
    // not given to that one.
    if meta.client_id != client_id {
        return Err("No backups found for this app".into());
    }
    Ok((data, meta))
}

/// The label, time and app name stored beside an encrypted backup file.
pub(crate) fn read_backup_meta(path: &Path) -> Option<BackupMeta> {
    serde_json::from_slice::<EncryptedBackup>(&crate::at_rest::read_backup(path).ok()?).ok().map(|e| e.meta)
}

/// Decrypt one backup file (this device's, or a copy of another device's).
pub(crate) fn open_backup_file(path: &Path, keys: &BackupKeys) -> Result<(Vec<u8>, BackupMeta), String> {
    let json = crate::at_rest::read_backup(path).map_err(|e| format!("Backup read failed: {}", e))?;
    let encrypted: EncryptedBackup = serde_json::from_slice(&json)
        .map_err(|e| format!("Backup parse failed: {}", e))?;

    let nonce_bytes = hex::decode(&encrypted.nonce)
        .map_err(|_| "Backup bad nonce hex".to_string())?;
    let ciphertext = hex::decode(&encrypted.ciphertext)
        .map_err(|_| "Backup bad ciphertext hex".to_string())?;

    // Dual read: the identity-level key first, then the legacy device-seed
    // key that backups written before it still use. A legacy hit is fine -
    // the next write of that slot re-encrypts under the identity key.
    let plaintext = match keys.identity {
        Some(ref idk) => match decrypt_with_key(&ciphertext, &nonce_bytes, idk) {
            Ok(p) => p,
            Err(_) => {
                decrypt_with_key(&ciphertext, &nonce_bytes, &keys.legacy)?
            }
        },
        None => decrypt_with_key(&ciphertext, &nonce_bytes, &keys.legacy)?,
    };

    Ok((plaintext, encrypted.meta))
}

/// List all backups for a specific app.
pub fn list_app_backups(data_dir: &Path, client_id: &str) -> Result<Vec<BackupMeta>, String> {
    let mut metas: Vec<BackupMeta> = app_dirs_in(data_dir, &backups_dir(data_dir), client_id)
        .iter()
        .flat_map(|dir| files_in(dir))
        .filter_map(|path| read_backup_meta(&path))
        .collect();

    metas.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(metas)
}

/// What is kept of every backup in one device's folder, by app.
fn metas_by_app(device_dir: &Path) -> std::collections::BTreeMap<String, Vec<BackupMeta>> {
    let mut by_app: std::collections::BTreeMap<String, Vec<BackupMeta>> = Default::default();
    for meta in folders_in(device_dir).iter().flat_map(|app| files_in(app)).filter_map(|path| read_backup_meta(&path)) {
        by_app.entry(meta.client_id.clone()).or_default().push(meta);
    }
    by_app
}

/// One app's backups, summarized.
fn summarize(client_id: String, metas: Vec<BackupMeta>) -> AppBackupSummary {
    let mut app_backups = 0;
    let mut app_size = 0;
    let mut last_at = 0i64;
    let mut app_name = client_id.clone();
    let mut latest_summary: Option<BackupRecordSummary> = None;
    let mut has_manifest = false;
    let mut manifest_summary: Option<BackupRecordSummary> = None;
    let mut conv_bases: std::collections::HashSet<String> =
        std::collections::HashSet::new();
    let mut labels: Vec<String> = Vec::new();

    for meta in metas {
        app_backups += 1;
        app_size += meta.data_size;
        if let Some(label) = meta.label.as_deref() {
            labels.push(label.to_string());
            if label == "manifest" {
                has_manifest = true;
            } else if let Some(rest) = label.strip_prefix("conv-") {
                // Multi-part objects ("....pN") are one
                // conversation.
                let base = rest
                    .rsplit_once(".p")
                    .filter(|(_, n)| n.chars().all(|c| c.is_ascii_digit()))
                    .map(|(b, _)| b)
                    .unwrap_or(rest);
                conv_bases.insert(base.to_string());
            }
        }
        // The manifest's summary describes the WHOLE per-object backup - it
        // wins over whichever object happens to be newest.
        if meta.label.as_deref() == Some("manifest") && meta.summary.is_some() {
            manifest_summary = meta.summary.clone();
        }
        if meta.created_at > last_at {
            last_at = meta.created_at;
            app_name = meta.app_name;
            latest_summary = meta.summary;
        }
    }

    AppBackupSummary {
        client_id,
        app_name,
        backup_count: app_backups,
        total_size: app_size,
        last_backup_at: last_at,
        latest_summary: manifest_summary.or(latest_summary),
        has_manifest,
        conversation_count: conv_bases.len(),
        labels: {
            labels.sort();
            labels
        },
        from_device: None,
    }
}

pub fn get_backup_stats(data_dir: &Path) -> BackupStats {
    let base = backups_dir(data_dir);

    let mut apps = Vec::new();
    let mut total_backups = 0;
    let mut total_size = 0;

    for (client_id, metas) in metas_by_app(&base) {
        let summary = summarize(client_id, metas);
        total_backups += summary.backup_count;
        total_size += summary.total_size;
        apps.push(summary);
    }

    // The copies kept of the other devices' backups, one row per app per
    // device. They count in the apps and the bytes held here (a header read
    // "3 apps · 0 B" on a device holding only copies), not in the backups
    // made on this device (`total_backups`).
    if let Ok(devices) = std::fs::read_dir(crate::paths::backup_copies_dir(data_dir)) {
        for device in devices.filter_map(|d| d.ok()).filter(|d| d.path().is_dir()) {
            let install_id = device.file_name().to_string_lossy().to_string();
            if install_id.starts_with('.') {
                continue;
            }
            for (client_id, metas) in metas_by_app(&device.path()) {
                let mut summary = summarize(client_id, metas);
                summary.from_device = Some(install_id.clone());
                total_size += summary.total_size;
                apps.push(summary);
            }
        }
    }

    apps.sort_by(|a, b| b.last_backup_at.cmp(&a.last_backup_at));

    BackupStats {
        app_count: apps.len(),
        total_backups,
        total_size,
        apps,
    }
}

/// Delete all backups for a specific app.
pub fn delete_app_backups(data_dir: &Path, client_id: &str) -> Result<usize, String> {
    delete_app_backups_but(data_dir, client_id, &|_| false)
}

/// The same, as the app asks for it: not the copies of what its person
/// added to a team they are no longer in, nor a save that does not say what
/// it is, which could be one. Those are theirs to delete.
pub fn delete_an_apps_own(data_dir: &Path, client_id: &str) -> Result<usize, String> {
    delete_app_backups_but(data_dir, client_id, &|label| label.is_none_or(|label| label.starts_with(crate::team_apps::COPY_LABEL)))
}

fn delete_app_backups_but(data_dir: &Path, client_id: &str, stays: &dyn Fn(Option<&str>) -> bool) -> Result<usize, String> {
    // Not while one is being put away: it would be written again after.
    let _one = ONE_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let (mut deleted, mut stayed) = (0, 0);
    for app_dir in app_dirs_in(data_dir, &backups_dir(data_dir), client_id) {
        for file in files_in(&app_dir) {
            if stays(read_backup_meta(&file).and_then(|meta| meta.label).as_deref()) {
                continue;
            }
            match std::fs::remove_file(file) {
                Ok(()) => deleted += 1,
                Err(e) => {
                    log::warn!("A save could not be deleted: {}", e);
                    stayed += 1;
                }
            }
        }
        // Remove the directory if empty
        let _ = std::fs::remove_dir(&app_dir);
    }

    log::info!("Deleted {} backups of one app", deleted);
    if deleted > 0 {
        // A removal reaches the other devices the way a save does: the
        // devices loop wakes and says so, instead of waiting for its next
        // pass (up to a minute).
        crate::backup_sync::note_saved();
    }
    if stayed > 0 {
        return Err(format!("{} of {} saves could not be deleted", stayed, stayed + deleted));
    }
    Ok(deleted)
}

/// Removes the saves that name this team from this device, its own and the
/// copies of other devices', of each app `may` says yes for. Never a copy
/// of what the person added there. How many went, and how many `may` held back.
pub(crate) fn delete_a_teams(root: &Path, team: &str, may: &dyn Fn(&str) -> bool) -> Result<(usize, usize), String> {
    use sha2::{Digest, Sha256};
    let own = backups_dir(root);
    let of_the_team = |file: &PathBuf| {
        let bytes = crate::at_rest::read_backup(file).ok()?;
        let meta = serde_json::from_slice::<EncryptedBackup>(&bytes).ok()?.meta;
        let label = meta.label.as_deref()?;
        (meta.team.as_deref() == Some(team) && !label.starts_with(crate::team_apps::COPY_LABEL)).then(|| (may(&meta.client_id), hex::encode(Sha256::digest(&bytes))))
    };
    // Looked through while apps go on saving: there can be many, and large ones.
    let (mut found, mut held_back) = (Vec::new(), 0);
    for device in device_dirs(root) {
        for file in folders_in(&device).iter().flat_map(|app| files_in(app)) {
            match of_the_team(&file) {
                Some((true, sha256)) => found.push((file, device != own, sha256)),
                Some((false, _)) => held_back += 1,
                None => {}
            }
        }
    }
    // First, so that a copy is not fetched again in between.
    let copies: Vec<String> = found.iter().filter(|(_, copy, _)| *copy).map(|(_, _, sha256)| sha256.clone()).collect();
    if !copies.is_empty() {
        crate::backup_sync::copies_let_go(root, team, &copies)?;
    }
    let (mut deleted, mut stayed) = (0, 0);
    for (file, _, sha256) in found {
        let _one = ONE_FILE.lock().unwrap_or_else(|e| e.into_inner());
        // Written anew since: what it is of is looked at next time.
        if of_the_team(&file).is_none_or(|(_, now)| now != sha256) {
            continue;
        }
        match std::fs::remove_file(&file) {
            Ok(()) => deleted += 1,
            Err(e) => {
                log::warn!("A save could not be deleted: {}", e);
                stayed += 1;
            }
        }
        let _ = file.parent().map(std::fs::remove_dir); // only if empty
    }
    if deleted > 0 {
        log::info!("Deleted {} saves of a team this person is no longer in", deleted);
        crate::backup_sync::note_saved();
    }
    if stayed > 0 {
        return Err(format!("{} of {} saves could not be deleted", stayed, stayed + deleted));
    }
    Ok((deleted, held_back))
}

/// Delete a specific backup by label.
pub fn delete_backup(data_dir: &Path, client_id: &str, label: Option<&str>) -> Result<(), String> {
    let label_str = label.unwrap_or("latest");
    let _one = ONE_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let path = find_in(data_dir, &backups_dir(data_dir), client_id, label_str).ok_or_else(|| format!("No backup found for label '{}'", label_str))?;
    std::fs::remove_file(&path).map_err(|e| format!("Failed to delete backup: {}", e))?;
    // Said to the other devices at once, as a save is (see `delete_app_backups`).
    crate::backup_sync::note_saved();

    let _ = path.parent().map(std::fs::remove_dir); // only if empty

    Ok(())
}

/// Extract `_summary.counts_by_entry_type` from a canonical-shape JSON payload.
/// Returns None for non-JSON, non-canonical, or missing-summary cases.
fn extract_summary_if_canonical(data: &[u8]) -> Option<BackupRecordSummary> {
    let payload: serde_json::Value = serde_json::from_slice(data).ok()?;
    // Canonical monoliths (v1 + cells) and per-object manifests (v2 +
    // conversations index) both carry a top-level _summary.
    let is_manifest = payload.get("version").and_then(|v| v.as_u64()) == Some(2)
        && payload.get("conversations").and_then(|c| c.as_array()).is_some();
    if !is_canonical_backup(&payload) && !is_manifest {
        return None;
    }
    let summary_obj = payload.get("_summary")?.as_object()?;
    let total_records = summary_obj.get("totalRecords")?.as_u64()? as usize;
    let counts_obj = summary_obj.get("countsByEntryType")?.as_object()?;
    let mut counts = std::collections::BTreeMap::new();
    for (k, v) in counts_obj {
        if let Some(n) = v.as_u64() {
            counts.insert(k.clone(), n as usize);
        }
    }
    Some(BackupRecordSummary {
        counts_by_entry_type: counts,
        total_records,
    })
}

/// Detect a canonical-shape backup (v1 + `cells[].records[]` per GENERIC_BACKUP_PLAN.md).
pub fn is_canonical_backup(payload: &serde_json::Value) -> bool {
    payload
        .get("version")
        .and_then(|v| v.as_u64())
        == Some(1)
        && payload.get("cells").and_then(|c| c.as_array()).is_some()
}

/// Reshape a canonical-shape backup so the user's CAL §4.2.1 export contains
/// the human_readable view of each record (plain English) rather than the
/// signed raw_record bytes.
///
/// Preserves every top-level field present in the input payload so apps can
/// include extension blocks (e.g. an `app_keys` slot for app-specific seeds
/// the CAL obliges them to expose) and have those blocks survive the export.
pub fn canonicalize_for_export(payload: &serde_json::Value) -> serde_json::Value {
    let mut result = payload.clone();

    // Only rewrite `cells[].records[]` - every other top-level key passes
    // through untouched.
    if let Some(cells) = result.get_mut("cells").and_then(|v| v.as_array_mut()) {
        for cell in cells.iter_mut() {
            if let Some(records) = cell.get_mut("records").and_then(|v| v.as_array_mut()) {
                for record in records.iter_mut() {
                    let entry_type = record.get("entryType").cloned().unwrap_or(serde_json::Value::Null);
                    let action_hash = record.get("actionHash").cloned().unwrap_or(serde_json::Value::Null);
                    let created_at_ms = record.get("createdAtMs").cloned().unwrap_or(serde_json::Value::Null);
                    let human = record.get("human_readable").cloned().unwrap_or(serde_json::Value::Null);
                    *record = serde_json::json!({
                        "entry_type": entry_type,
                        "action_hash": action_hash,
                        "created_at_ms": created_at_ms,
                        "human_readable": human,
                    });
                }
            }
        }
    }

    result
}

/// Export all vault data (identity + keys + backups) as a single JSON blob.
/// Includes cryptographic key material for CAL (Cryptographic Autonomy License)
/// compliance - users must be able to independently recreate their identity
/// and use their data without depending on Flowsta.
pub fn export_all_data(
    app_state: &AppState,
    signatures: Option<Vec<serde_json::Value>>,
    sealed_records: Option<Vec<serde_json::Value>>,
) -> Result<serde_json::Value, String> {
    export_all_data_with_progress(app_state, signatures, sealed_records, |_, _, _| {}).map(|(export, _)| export)
}

/// `export_all_data` with a per-app progress callback `(current, total,
/// app_name)` - decrypting every app's snapshots is the slow part of a
/// large export, and the Your Data page narrates it to the user. With the
/// file comes how many saves could not be opened and are not in it.
pub fn export_all_data_with_progress(
    app_state: &AppState,
    signatures: Option<Vec<serde_json::Value>>,
    sealed_records: Option<Vec<serde_json::Value>>,
    mut progress: impl FnMut(usize, usize, &str),
) -> Result<(serde_json::Value, usize), String> {
    let mut left_out = 0usize;
    let config = {
        let config = app_state.vault_config.lock().unwrap();
        config.as_ref().ok_or("Vault is locked")?.clone()
    };

    // This device's own backups here; the copies of the other devices'
    // backups go in `other_devices` below, by device.
    let mut stats = get_backup_stats(&app_state.identity_root());
    stats.apps.retain(|a| a.from_device.is_none());
    stats.app_count = stats.apps.len();
    stats.total_size = stats.apps.iter().map(|a| a.total_size).sum();

    // Collect decrypted backup data for each app
    let total_apps = stats.apps.len();
    let mut app_data = Vec::new();
    for (app_index, app_summary) in stats.apps.iter().enumerate() {
        progress(app_index + 1, total_apps, &app_summary.app_name);
        let metas = list_app_backups(&app_state.identity_root(), &app_summary.client_id)?;
        let mut snapshots = Vec::new();

        for meta in &metas {
            let label = meta.label.as_deref().unwrap_or("latest");
            match retrieve_backup(app_state, &app_summary.client_id, Some(label)) {
                Ok((data, backup_meta)) => {
                    // Parse the payload to JSON for the readable view -
                    // gunzipping first when the app stored it compressed.
                    // Hex-fallback for non-JSON content. The verbatim bytes
                    // ride in restore_base64 below either way.
                    let parsed_data = if backup_meta.content_type.contains("json") {
                        serde_json::from_slice::<serde_json::Value>(&plain_view(
                            &data,
                            &backup_meta.content_type,
                        ))
                        .ok()
                    } else {
                        None
                    };

                    // For canonical-shape backups (version: 1 + cells[].records[]),
                    // pull each record's human_readable view into the export. This
                    // is what the CAL §4.2.1 user-data-export users actually read.
                    // For legacy/non-canonical payloads, inline as-is (existing
                    // behaviour) so backwards compat is preserved.
                    let data_value = match parsed_data {
                        Some(json) if is_canonical_backup(&json) => {
                            canonicalize_for_export(&json)
                        }
                        Some(json) => json,
                        None => serde_json::Value::String(hex::encode(&data)),
                    };

                    snapshots.push(serde_json::json!({
                        "label": meta.label,
                        "saved_at": meta.created_at,
                        "size_bytes": meta.data_size,
                        "content_type": meta.content_type,
                        "team": meta.team,
                        "data": data_value,
                        // Raw bytes (base64) for lossless re-import - the
                        // human-readable `data` above is for the user; this
                        // is what import_vault_export re-stores verbatim.
                        "restore_base64": base64_standard_encode(&data),
                    }));
                }
                Err(e) => {
                    log::warn!("Failed to decrypt a backup of {}: {}", crate::logged::mark(&app_summary.client_id), e);
                    left_out += 1;
                }
            }
        }

        app_data.push(serde_json::json!({
            "app_name": app_summary.app_name,
            "client_id": app_summary.client_id,
            "snapshot_count": snapshots.len(),
            "snapshots": snapshots,
        }));
    }

    // The copies this device keeps of the backups made on the identity's
    // other devices, by device. Raw bytes only (base64): they restore
    // verbatim, and the readable view is in that device's own export.
    let other_devices = {
        let keys = backup_keys(app_state)?;
        let mut by_device: std::collections::BTreeMap<String, Vec<serde_json::Value>> = std::collections::BTreeMap::new();
        if let Ok(devices) = std::fs::read_dir(crate::paths::backup_copies_dir(&app_state.identity_root())) {
            for device in devices.flatten().filter(|d| d.path().is_dir()) {
                let install_id = device.file_name().to_string_lossy().to_string();
                let Ok(apps) = std::fs::read_dir(device.path()) else { continue };
                for app in apps.flatten().filter(|a| a.path().is_dir()) {
                    let Ok(files) = std::fs::read_dir(app.path()) else { continue };
                    for file in files.flatten().map(|f| f.path()).filter(|p| p.extension().and_then(|x| x.to_str()) == Some("enc")) {
                        match open_backup_file(&file, &keys) {
                            Ok((data, meta)) => by_device.entry(install_id.clone()).or_default().push(serde_json::json!({
                                "app_name": meta.app_name,
                                "client_id": meta.client_id,
                                "label": meta.label,
                                "saved_at": meta.created_at,
                                "size_bytes": meta.data_size,
                                "content_type": meta.content_type,
                                "team": meta.team,
                                "restore_base64": base64_standard_encode(&data),
                            })),
                            Err(e) => {
                                log::warn!("A copy of another device's backup did not open ({}): {}", crate::logged::mark(&file.to_string_lossy()), e);
                                left_out += 1;
                            }
                        }
                    }
                }
            }
        }
        by_device
            .into_iter()
            .map(|(device, snapshots)| serde_json::json!({ "device": device, "snapshot_count": snapshots.len(), "snapshots": snapshots }))
            .collect::<Vec<_>>()
    };

    // Build the linked apps list
    let linked_apps = app_state.linked_third_party_apps.lock().unwrap().clone();

    // Format the device seed as hex (if present)
    let device_seed_hex = config.device_seed.as_ref().map(|s| hex::encode(s));

    let export = serde_json::json!({
        "_readme": concat!(
            "This file contains your complete Flowsta Vault export. ",
            "It includes your cryptographic keys and all app data - ",
            "everything you need to recreate your identity independently. ",
            "KEEP THIS FILE SAFE. Anyone with your device_seed can sign ",
            "as you on the Holochain network.",
        ),

        "format": {
            "version": "3.0",
            "exported_at": iso_now(),
            "license": "Cryptographic Autonomy License v1.0 (CAL-1.0)",
        },

        // ── Who you are ───────────────────────────────────────────
        "you": {
            "_readme": concat!(
                "Your Flowsta identity. The DID is your decentralized ",
                "identifier. The agent_pub_key is your Holochain network ",
                "address.",
            ),
            "display_name": config.display_name,
            "email": config.web_email,
            "did": config.did,
            "agent_pub_key": config.agent_pub_key,
            "vault_created_at": config.created_at,
        },

        // ── Your cryptographic keys ───────────────────────────────
        "keys": {
            "_readme": concat!(
                "These are the private cryptographic keys that prove you ",
                "are you on the Holochain network. Your device_seed is used ",
                "to derive your Ed25519 signing keypair. With this seed you ",
                "can recreate your identity on any Holochain conductor. ",
                "NEVER share these with anyone.",
            ),
            "device_seed_hex": device_seed_hex,
            "agent_pub_key_full_b64": config.agent_pub_key_raw_b64,
            "recovery_lookup_hash": config.recovery_lookup_hash,
            // Every other key this device holds for the identity.
            "conductor_seed_hex": config.conductor_seed.as_ref().map(hex::encode),
            "data_key_hex": config.data_key.as_ref().map(hex::encode),
            "backup_key_hex": config.backup_key.as_ref().map(hex::encode),
            "private_network_seed": config.private_network_seed,
            "_other_keys": concat!(
                "conductor_seed_hex is the key THIS device runs on the network ",
                "(made on this device and never needed to restore: the ",
                "recovery phrase alone sets up any device; absent on a device ",
                "set up by an earlier Vault, which runs device_seed). ",
                "data_key_hex encrypts your private records, backup_key_hex ",
                "your app backups, and private_network_seed names the private ",
                "network your own devices share.",
            ),
        },

        // ── This device ───────────────────────────────────────────
        "device": {
            "_readme": concat!(
                "The device this export was made on. Your identity can live ",
                "on several devices; each keeps the same private records and ",
                "its own app backups, plus a copy of the other devices' app ",
                "backups (app_data.other_devices).",
            ),
            "install_id": crate::paths::install_id(&app_state.data_dir),
            "platform": std::env::consts::OS,
            "vault_version": env!("CARGO_PKG_VERSION"),
            "runs_its_own_network_key": config.conductor_seed.is_some(),
        },

        // ── Web account link ──────────────────────────────────────
        "web_account": {
            "_readme": "Your linked Flowsta web account, if any.",
            "linked": config.web_agent_pub_key.is_some(),
            "web_agent_pub_key": config.web_agent_pub_key,
            "username": config.web_username,
        },

        // ── Holochain setup ──────────────────────────────────────
        "holochain": {
            "_readme": concat!(
                "The DNA versions and app IDs installed on your local ",
                "Holochain conductor. You need these to recreate your ",
                "conductor setup.",
            ),
            "conductor_version": config.conductor_version,
            "installed_app_ids": config.installed_app_ids,
            "private_dna_version": config.private_dna_version,
            "identity_dna_version": config.identity_dna_version,
        },

        // ── Connected third-party apps ────────────────────────────
        "connected_apps": {
            "_readme": concat!(
                "Apps that have linked their Holochain identity to your ",
                "vault. Each app has its own agent key on the network.",
            ),
            "count": linked_apps.len(),
            "apps": linked_apps.iter().map(|app| {
                serde_json::json!({
                    "app_name": app.app_name,
                    "client_id": app.client_id,
                    "app_agent_pub_key": app.app_agent_pub_key,
                    "linked_at": app.linked_at,
                })
            }).collect::<Vec<_>>(),
        },

        // ── App data backups ──────────────────────────────────────
        "app_data": {
            "_readme": concat!(
                "Decrypted data backups stored by connected Holochain apps. ",
                "Each app can store multiple snapshots. The Cryptographic ",
                "Autonomy License (§4.2.1 - \"No Withholding User Data\") ",
                "guarantees you full ownership of this data: you can take ",
                "this export to any compatible Holochain app and use it ",
                "independently of Flowsta or the app's original developer.",
            ),
            "total_apps": stats.app_count,
            "total_snapshots": stats.total_backups,
            "total_size_bytes": stats.total_size,
            "apps": app_data,
            "other_devices": other_devices,
        },

        // ── Sign It signatures ──────────────────────────────────────
        "sign_it": {
            "_readme": concat!(
                "Every cryptographic signature you've made on a file, ",
                "across every installed signing DNA version. Each signature ",
                "includes the file hash, your Ed25519 signature (base64), the ",
                "signing intent, content rights, AI disclosure, perceptual ",
                "hash bands (for fuzzy matching), any thumbnail, and ",
                "revocation status. Anyone with the file and your agent ",
                "public key can verify these signatures independently.",
            ),
            "count": signatures.as_ref().map(|s| s.len()).unwrap_or(0),
            "signatures": signatures.unwrap_or_default(),
        },

        // ── Sealed private records ──────────────────────────────────
        // The canonical private data post-R2 (profile, activity, app
        // records in the encrypted v2 cell). Body is the DECRYPTED JSON
        // - CAL-readable AND what import_vault_export re-stores.
        "sealed_records": {
            "_readme": concat!(
                "Your private records, decrypted. They are kept on your own ",
                "devices only, encrypted, and never reach Flowsta or anyone ",
                "else. Each record has an id and the time it was last ",
                "changed; a record you deleted is listed with deleted: true ",
                "so it stays deleted wherever this file is imported.",
            ),
            "count": sealed_records.as_ref().map(|r| r.len()).unwrap_or(0),
            "records": sealed_records.unwrap_or_default(),
        },
    });

    Ok((export, left_out))
}

#[cfg(test)]
mod rotation_tests {
    use super::*;
    use crate::commands::AppState;

    fn state_with_key(dir: &Path) -> AppState {
        let state = AppState::new(dir.to_path_buf());
        *state.backup_key.lock().unwrap() = Some([7u8; 32]);
        state
    }

    /// D1 dual read: a backup written under the legacy device-seed key still
    /// reads once the identity-level key exists, and the next write of that
    /// slot is under the identity key.
    #[test]
    fn legacy_backup_reads_and_migrates_under_identity_key() {
        let dir = tempfile::tempdir().unwrap();
        let state = state_with_key(dir.path());
        save_backup(&state, "app-a", "App A", Some("slot"), b"hello legacy", None).unwrap();
        // The identity key appears (as it would on a restore of this identity).
        *state.backup_key_identity.lock().unwrap() = Some([9u8; 32]);
        let (plain, _) = retrieve_backup(&state, "app-a", Some("slot")).unwrap();
        assert_eq!(plain, b"hello legacy");
        // A write now uses the identity key: the file no longer decrypts with legacy.
        save_backup(&state, "app-a", "App A", Some("slot"), b"hello identity", None).unwrap();
        let raw: EncryptedBackup = serde_json::from_slice(&crate::at_rest::read_backup(&place_in(dir.path(), &backups_dir(dir.path()), "app-a", "slot")).unwrap()).unwrap();
        let ct = hex::decode(&raw.ciphertext).unwrap();
        let nonce = hex::decode(&raw.nonce).unwrap();
        assert!(decrypt_with_key(&ct, &nonce, &[7u8; 32]).is_err(), "must be under the identity key now");
        assert_eq!(decrypt_with_key(&ct, &nonce, &[9u8; 32]).unwrap(), b"hello identity");
        let (plain2, _) = retrieve_backup(&state, "app-a", Some("slot")).unwrap();
        assert_eq!(plain2, b"hello identity");
    }

    /// Nothing under the backups says which app one is of. One from before
    /// is found where it is, and then put away under its new name.
    #[test]
    fn a_backup_says_nothing_of_its_app_on_the_disk_and_one_from_before_is_put_away() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let state = state_with_key(root);
        save_backup(&state, "openboard_app", "Openboard", Some("conv-1"), b"one", None).unwrap();
        save_backup(&state, "openboard_app", "Openboard", Some("conv-2"), b"two", None).unwrap();
        assert!(backups_dir(root).join("openboard_app/conv-1.enc").exists(), "no key: as before");

        crate::at_rest::open_for_test(root);
        let read = |label: &str| retrieve_backup(&state, "openboard_app", Some(label)).unwrap().0;
        assert_eq!(read("conv-1"), b"one");
        // Saved again before its turn: the new one is the one that stays.
        save_backup(&state, "openboard_app", "Openboard", Some("conv-2"), b"two, newer", None).unwrap();
        assert_eq!(list_app_backups(root, "openboard_app").unwrap().len(), 2);
        assert_eq!(get_backup_stats(root).app_count, 1, "one app, in two folders for a moment");
        assert_eq!(put_away_from_before(root), 1);
        assert_eq!(put_away_from_before(root), 0);
        assert_eq!((read("conv-1"), read("conv-2")), (b"one".to_vec(), b"two, newer".to_vec()));
        assert_eq!(get_backup_stats(root).total_backups, 2);

        let mut everything = Vec::new();
        for path in folders_in(&backups_dir(root)).iter().flat_map(|app| files_in(app)) {
            everything.extend(path.to_string_lossy().trim_start_matches(&*root.to_string_lossy()).as_bytes().to_vec());
            everything.extend(std::fs::read(&path).unwrap());
        }
        for word in ["penboard", "conv-", "client_id"] {
            assert!(!everything.windows(word.len()).any(|w| w == word.as_bytes()), "{word}");
        }
        // A file in another app's place is not given to that app.
        let taken = place_in(root, &backups_dir(root), "another_app", "conv-1");
        std::fs::create_dir_all(taken.parent().unwrap()).unwrap();
        std::fs::copy(place_in(root, &backups_dir(root), "openboard_app", "conv-1"), &taken).unwrap();
        assert!(retrieve_backup(&state, "another_app", Some("conv-1")).is_err());
        std::fs::remove_dir_all(taken.parent().unwrap()).unwrap();
        assert_eq!(delete_app_backups(root, "openboard_app"), Ok(2));
        assert!(folders_in(&backups_dir(root)).is_empty());
    }

    #[test]
    fn named_labels_never_rotate() {
        let tmp = tempfile::tempdir().unwrap();
        let state = state_with_key(tmp.path());
        for i in 0..(MAX_BACKUPS_PER_APP + 5) {
            save_backup(
                &state,
                "app.test",
                "Test App",
                Some(&format!("conv-{}", i)),
                b"{\"v\":1}",
                None,
            )
            .unwrap();
        }
        let metas = list_app_backups(tmp.path(), "app.test").unwrap();
        assert_eq!(metas.len(), MAX_BACKUPS_PER_APP + 5);
    }

    /// An import adds and takes nothing away, however many saves are here;
    /// the app's own next save then keeps the newest ten again.
    #[test]
    fn a_save_brought_back_from_a_file_removes_none_here() {
        let dir = tempfile::tempdir().unwrap();
        let state = state_with_key(dir.path());
        let labels = || list_app_backups(&state.identity_root(), "app").unwrap().into_iter().filter_map(|m| m.label).collect::<Vec<_>>();
        for i in 0..MAX_BACKUPS_PER_APP {
            restore_backup(&state, "app", "App", Some(&format!("backup-{}", 1_000 + i)), b"{}", None, Some(1_000 + i as i64), None).unwrap();
        }
        restore_backup(&state, "app", "App", Some("backup-500"), b"{}", None, Some(500), None).unwrap();
        restore_backup(&state, "app", "App", Some("backup-501"), b"{}", None, None, None).unwrap();
        // A save says its team where the app did, and keeps it through a file.
        let team_of = |label: &str| retrieve_backup(&state, "app-t", Some(label)).unwrap().1.team;
        save_team_backup(&state, "app-t", "App", Some("one"), b"{}", None, Some("team")).unwrap();
        save_backup(&state, "app-t", "App", Some("two"), b"{}", None).unwrap();
        restore_backup(&state, "app-t", "App", Some("three"), b"{}", None, None, Some("team")).unwrap();
        assert_eq!((team_of("one").as_deref(), team_of("two"), team_of("three").as_deref()), (Some("team"), None, Some("team")));
        assert_eq!(labels().len(), MAX_BACKUPS_PER_APP + 2);
        assert!(labels().contains(&"backup-1000".to_string()), "the oldest one here is still here");
        save_backup(&state, "app", "App", None, b"{}", None).unwrap();
        assert_eq!(labels().len(), MAX_BACKUPS_PER_APP);
        // Every save goes when asked, and the count says so.
        assert_eq!(delete_app_backups(&state.identity_root(), "app"), Ok(MAX_BACKUPS_PER_APP));
    }

    #[test]
    fn auto_snapshots_rotate_and_spare_named() {
        let tmp = tempfile::tempdir().unwrap();
        let state = state_with_key(tmp.path());
        for i in 0..3 {
            save_backup(
                &state,
                "app.test",
                "Test App",
                Some(&format!("conv-{}", i)),
                b"{}",
                None,
            )
            .unwrap();
        }
        // Auto labels carry a unix-second timestamp; make them distinct.
        for i in 0..(MAX_BACKUPS_PER_APP + 4) {
            save_backup(
                &state,
                "app.test",
                "Test App",
                Some(&format!("backup-{}", 1000 + i)),
                b"{}",
                None,
            )
            .unwrap();
        }
        let metas = list_app_backups(tmp.path(), "app.test").unwrap();
        let named = metas
            .iter()
            .filter(|m| m.label.as_deref().map(|l| l.starts_with("conv-")).unwrap_or(false))
            .count();
        let autos = metas
            .iter()
            .filter(|m| m.label.as_deref().map(|l| l.starts_with("backup-")).unwrap_or(false))
            .count();
        assert_eq!(named, 3);
        assert_eq!(autos, MAX_BACKUPS_PER_APP);
    }

    #[test]
    fn gzip_summary_and_roundtrip() {
        use std::io::Write;
        let tmp = tempfile::tempdir().unwrap();
        let state = state_with_key(tmp.path());
        let canonical = br#"{"version":1,"cells":[{"records":[]}],"_summary":{"countsByEntryType":{"Message":2},"totalRecords":2}}"#;
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(canonical).unwrap();
        let gz = enc.finish().unwrap();
        let meta = save_backup(
            &state,
            "app.test",
            "Test App",
            Some("conv-a"),
            &gz,
            Some("application/json+gzip"),
        )
        .unwrap();
        // Summary extracted through the gunzip path.
        assert_eq!(meta.summary.as_ref().unwrap().total_records, 2);
        // Raw bytes round-trip verbatim.
        let (data, _) = retrieve_backup(&state, "app.test", Some("conv-a")).unwrap();
        assert_eq!(data, gz);
        assert_eq!(gunzip_backup(&data).unwrap(), canonical.to_vec());
    }
}
