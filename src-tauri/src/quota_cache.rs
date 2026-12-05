//! Sign quota cache with HMAC-signed local persistence.
//!
//! Vault must enforce sign quotas locally for offline use. We can't
//! trust localStorage (trivially editable), so we persist quota state in
//! `data_dir/quota_cache.json` HMAC-signed with a device-local key.
//!
//! Threat model:
//!   - Defeats casual tampering (clearing localStorage, hand-editing the JSON)
//!   - A determined user with file system access + understanding of the format
//!     can still tamper. That's accepted - they own the device.
//!   - Future hardening: source chain query (signing DNA v1.5+) which is
//!     append-only and cryptographically signed by the agent.
//!
//! HMAC key is generated once on first use and stored in `data_dir/.quota.key`.
//! If the key file is missing, a new one is generated (any old cache becomes
//! invalid, treated as exhausted = safest).

use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::fs;
use std::path::PathBuf;

type HmacSha256 = Hmac<Sha256>;

/// Persisted quota cache shape. Mirrors the JSON returned by the API's
/// `/api/v1/sign-it/quota/by-agent` endpoint, plus a write counter for replay
/// resistance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuotaCache {
    pub tier: String,
    pub used: u32,
    pub limit: u32,
    pub period_end: Option<String>,   // ISO timestamp
    pub last_synced_at: i64,           // ms epoch
    pub write_counter: u64,            // monotonic per-write
}

#[derive(Serialize, Deserialize)]
struct SignedCache {
    payload: QuotaCache,
    hmac_hex: String,
}

fn key_path(data_dir: &PathBuf) -> PathBuf {
    crate::paths::quota_key_path(data_dir)
}

fn cache_path(data_dir: &PathBuf) -> PathBuf {
    crate::paths::quota_cache_path(data_dir)
}

/// Get or create the HMAC key. Stored as 32 random bytes hex-encoded.
fn load_or_create_key(data_dir: &PathBuf) -> Result<[u8; 32], String> {
    let path = key_path(data_dir);

    if path.exists() {
        let hex_str = fs::read_to_string(&path)
            .map_err(|e| format!("Failed to read quota key: {}", e))?;
        match hex::decode(hex_str.trim()) {
            Ok(bytes) if bytes.len() == 32 => {
                let mut key = [0u8; 32];
                key.copy_from_slice(&bytes);
                return Ok(key);
            }
            _ => {
                // A truncated key file used to fail every quota read forever.
                // The cache it signs is advisory - set the key aside and mint
                // a new one (the cache then reads as absent until online).
                crate::vault::quarantine_file(&path, "quota key unreadable");
            }
        }
    }

    let mut key = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut key);
    fs::create_dir_all(data_dir).map_err(|e| format!("Failed to create data dir: {}", e))?;
    crate::vault::write_atomic(&path, hex::encode(&key).as_bytes())
        .map_err(|e| format!("Failed to write quota key: {}", e))?;
    Ok(key)
}

fn compute_hmac(key: &[u8; 32], payload: &QuotaCache) -> Result<String, String> {
    let json = serde_json::to_string(payload)
        .map_err(|e| format!("Failed to serialize quota payload: {}", e))?;
    let mut mac = HmacSha256::new_from_slice(key)
        .map_err(|e| format!("HMAC init failed: {}", e))?;
    mac.update(json.as_bytes());
    Ok(hex::encode(mac.finalize().into_bytes()))
}

/// Read and verify the cached quota state.
/// Returns Ok(None) if no cache exists or the HMAC is invalid (treat as no cache).
pub fn read(data_dir: &PathBuf) -> Result<Option<QuotaCache>, String> {
    let path = cache_path(data_dir);
    if !path.exists() {
        return Ok(None);
    }

    let raw = fs::read_to_string(&path)
        .map_err(|e| format!("Failed to read quota cache: {}", e))?;
    let signed: SignedCache = match serde_json::from_str(&raw) {
        Ok(s) => s,
        Err(_) => return Ok(None),
    };

    let key = load_or_create_key(data_dir)?;
    let expected = compute_hmac(&key, &signed.payload)?;
    if expected != signed.hmac_hex {
        // Tampered - treat as no cache. Caller falls back to API or refuses to sign.
        log::warn!("⚠️ Quota cache HMAC mismatch - discarding (possible tampering)");
        return Ok(None);
    }

    Ok(Some(signed.payload))
}

/// Write a new quota cache state, HMAC-signed with the device key.
/// Increments write_counter for replay-detection.
pub fn write(data_dir: &PathBuf, mut payload: QuotaCache) -> Result<QuotaCache, String> {
    // Bump write counter past whatever was last persisted, to thwart simple replay.
    if let Ok(Some(existing)) = read(data_dir) {
        payload.write_counter = existing.write_counter.saturating_add(1);
    } else {
        payload.write_counter = payload.write_counter.max(1);
    }

    let key = load_or_create_key(data_dir)?;
    let hmac_hex = compute_hmac(&key, &payload)?;
    let signed = SignedCache { payload: payload.clone(), hmac_hex };
    let json = serde_json::to_string(&signed)
        .map_err(|e| format!("Failed to serialize signed cache: {}", e))?;

    fs::create_dir_all(data_dir).map_err(|e| format!("Failed to create data dir: {}", e))?;
    crate::vault::write_atomic(&cache_path(data_dir), json.as_bytes())
        .map_err(|e| format!("Failed to write quota cache: {}", e))?;
    Ok(payload)
}

/// Increment the cached `used` count by 1. Returns the new state.
/// Used after a successful local sign so the cache stays accurate offline.
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn write_read_increment_roundtrip_under_a_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        assert!(read(&root).unwrap().is_none(), "no cache yet");
        let written = write(&root, QuotaCache { tier: "free".into(), used: 3, limit: 10, period_end: None, last_synced_at: 0, write_counter: 0 }).unwrap();
        assert_eq!(written.used, 3);
        assert!(crate::paths::quota_cache_path(&root).exists() && crate::paths::quota_key_path(&root).exists());
        let back = read(&root).unwrap().expect("cache present");
        assert_eq!(back.used, 3);
        let bumped = increment_used(&root).unwrap().expect("cache present");
        assert_eq!(bumped.used, 4);
        // a cache moved without its key must not read as valid
        std::fs::remove_file(crate::paths::quota_key_path(&root)).unwrap();
        assert!(read(&root).is_err() || read(&root).unwrap().is_none());
    }
}

/// Not enough signatures left for what was asked.
#[derive(Debug, Clone, PartialEq)]
pub struct Short {
    pub wanted: u32,
    pub left: u32,
    pub limit: u32,
    pub tier: String,
}

impl Short {
    /// The words the person reads.
    pub fn message(&self) -> String {
        if self.left == 0 {
            format!(
                "You've used all {} signature{} for this period ({}). Upgrade at flowsta.com/dashboard/premium to keep signing.",
                self.limit,
                if self.limit == 1 { "" } else { "s" },
                self.tier
            )
        } else {
            format!(
                "Batch of {} exceeds your remaining quota ({} of {} on {}). Upgrade or sign fewer files.",
                self.wanted, self.left, self.limit, self.tier
            )
        }
    }
}

/// How many signatures are left this period. `None` when the plan has no
/// limit (the API sends none, kept here as 0).
pub fn left(cache: &QuotaCache) -> Option<u32> {
    (cache.limit >= 1).then(|| cache.limit.saturating_sub(cache.used))
}

/// Whether `wanted` more signatures fit in what is left. This is the one
/// place the rule lives: the window asks it before a batch, and the
/// signing command asks it again for each signature, so the window cannot
/// sign past the allowance by skipping its own check.
pub fn room(cache: &QuotaCache, wanted: u32) -> Result<(), Short> {
    match left(cache) {
        Some(left) if wanted > left => Err(Short {
            wanted,
            left,
            limit: cache.limit,
            tier: cache.tier.clone(),
        }),
        _ => Ok(()),
    }
}

pub fn increment_used(data_dir: &PathBuf) -> Result<Option<QuotaCache>, String> {
    let Some(mut cache) = read(data_dir)? else { return Ok(None); };
    cache.used = cache.used.saturating_add(1);
    Ok(Some(write(data_dir, cache)?))
}

#[cfg(test)]
mod allowance_tests {
    use super::*;

    fn cache(used: u32, limit: u32) -> QuotaCache {
        QuotaCache {
            tier: "free".into(),
            used,
            limit,
            period_end: None,
            last_synced_at: 0,
            write_counter: 0,
        }
    }

    #[test]
    fn a_signature_fits_while_any_are_left() {
        assert_eq!(room(&cache(1, 2), 1), Ok(()));
        assert_eq!(left(&cache(1, 2)), Some(1));
    }

    #[test]
    fn none_left_is_refused_in_the_words_the_person_reads() {
        let short = room(&cache(2, 2), 1).unwrap_err();
        assert_eq!(short.left, 0);
        assert_eq!(
            short.message(),
            "You've used all 2 signatures for this period (free). Upgrade at flowsta.com/dashboard/premium to keep signing."
        );
        assert!(room(&cache(1, 1), 1).unwrap_err().message().starts_with("You've used all 1 signature for"));
    }

    #[test]
    fn a_batch_larger_than_what_is_left_is_refused_whole() {
        let short = room(&cache(97, 100), 5).unwrap_err();
        assert_eq!((short.wanted, short.left), (5, 3));
        assert_eq!(
            short.message(),
            "Batch of 5 exceeds your remaining quota (3 of 100 on free). Upgrade or sign fewer files."
        );
        assert_eq!(room(&cache(97, 100), 3), Ok(()));
    }

    #[test]
    fn a_plan_with_no_limit_always_fits() {
        assert_eq!(left(&cache(5_000, 0)), None);
        assert_eq!(room(&cache(5_000, 0), 10_000), Ok(()));
    }

    #[test]
    fn more_used_than_the_limit_reads_as_none_left() {
        assert_eq!(left(&cache(7, 2)), Some(0));
        assert!(room(&cache(7, 2), 1).is_err());
    }

    #[test]
    fn asking_for_none_always_fits() {
        assert_eq!(room(&cache(2, 2), 0), Ok(()));
    }
}
