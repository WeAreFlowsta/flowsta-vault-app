//! Master password vault encryption.
//!
//! Encrypts the vault config file (`vault.enc`) with the user's master password.
//! Uses Argon2id for key derivation and AES-256-GCM for encryption.
//!
//! The vault config stores:
//! - Agent pub key (derived from seed phrase)
//! - DID
//! - Installed hApp IDs
//! - Created timestamp
//!
//! The seed phrase itself is NEVER stored - only the lair-encrypted derived key persists.

use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use argon2::{Argon2, Params};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Vault configuration stored encrypted on disk.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct VaultConfig {
    /// Agent public key in Holochain format (uhCAk...)
    pub agent_pub_key: String,
    /// W3C DID (did:flowsta:uhCAk...)
    pub did: String,
    /// Installed hApp IDs on the local conductor
    pub installed_app_ids: Vec<String>,
    /// Unix timestamp of vault creation
    pub created_at: i64,

    /// 32-byte HMAC-derived device seed (encrypted at rest).
    /// Used for Ed25519 signing during agent linking.
    /// The mnemonic is never stored - only this derived seed persists.
    #[serde(default)]
    pub device_seed: Option<Vec<u8>>,

    /// 32-byte seed of this DEVICE's own conductor agent (encrypted at rest).
    /// Random, made on this device, never derived from the phrase. `None` on
    /// an install made before devices had their own: there the conductor
    /// runs the identity seed (`device_seed`), as it always has.
    #[serde(default)]
    pub conductor_seed: Option<Vec<u8>>,

    /// A key this install made for itself and told the account of, in a try
    /// to move to it that did not go through: the next try uses it again,
    /// so the account keeps one device for this install and never one per
    /// try. Gone once it is `conductor_seed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_conductor_seed: Option<Vec<u8>>,

    /// The identity's own files that were encrypted (`at_rest`): from then
    /// on a plain one in the place of any of them is not believed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub encrypted_files: Vec<String>,

    /// True on a device that was ADDED to an identity that already existed
    /// (by recovery phrase or from another device). Such a device fills in
    /// a once-per-identity record only until the real one arrives from the
    /// identity's other devices.
    #[serde(default)]
    pub joined_existing: bool,

    /// The person's answer to "is this identity on another device you still
    /// have?", asked once at a phrase restore. `Some(true)` also for a device
    /// added by code (the other device just approved it). `None` on an
    /// install that joined before the question existed: its Overview asks.
    /// Nothing on the network can answer this: the list of an identity's
    /// devices lives only on those devices.
    #[serde(default)]
    pub has_other_device: Option<bool>,

    /// The person chose "Continue without it" while another device had not
    /// been heard. This device stopped waiting; nothing was removed, and
    /// what that device holds still arrives when it is next on.
    #[serde(default)]
    pub continued_without: bool,

    /// The update time of the newest profile version from ANOTHER device
    /// that has been copied into this config (ms).
    #[serde(default)]
    pub profile_applied_at: Option<u64>,

    /// Recovery lookup hash (hex string) for agent key discovery via API.
    /// Derived from HMAC-SHA256(mnemonic, "flowsta-recovery-lookup").
    #[serde(default)]
    pub recovery_lookup_hash: Option<String>,

    /// Full 39-byte Holochain AgentPubKey (base64, standard encoding).
    /// Includes prefix + ed25519 key + DHT location bytes.
    /// Used for zome call serialization during agent linking.
    #[serde(default)]
    pub agent_pub_key_raw_b64: Option<String>,

    /// Web account agent pub key (uhCAk... format).
    /// Stored to show linked web identity on dashboard.
    #[serde(default)]
    pub web_agent_pub_key: Option<String>,

    /// Web account email address.
    #[serde(default)]
    pub web_email: Option<String>,

    /// An email change requested from this Vault that the server has not
    /// confirmed yet (the user still has to click the link). The change is
    /// applied to `web_email` only once /auth/pending-email-change reports
    /// it verified - never optimistically.
    #[serde(default)]
    pub pending_email: Option<String>,

    /// Server-asserted verification state of `web_email`, cached from the
    /// last vault-grant. Only a verified email is offered to apps.
    #[serde(default)]
    pub email_verified: Option<bool>,

    /// Web account username.
    #[serde(default)]
    pub web_username: Option<String>,

    /// User's display name from Flowsta profile.
    #[serde(default)]
    pub display_name: Option<String>,

    /// Profile picture URL or base64 data URI.
    #[serde(default)]
    pub profile_picture: Option<String>,

    /// Currently installed private DNA version (e.g. "1.10").
    /// Used by the DNA updater to detect when the server has a newer version.
    /// Defaults to None for vaults created before the update system existed -
    /// the updater treats None as the version bundled with this app build.
    #[serde(default)]
    pub private_dna_version: Option<String>,

    /// Currently installed identity DNA version (e.g. "1.3").
    #[serde(default)]
    pub identity_dna_version: Option<String>,

    /// Holochain conductor version this vault was last run with (e.g. "0.6.0").
    /// Stored for future conductor upgrade detection.
    #[serde(default)]
    pub conductor_version: Option<String>,

    /// Hosting model: `Some("device-hosted")` for identities created in Vault
    /// (no web password, no API cells; auth via Vault-grant).
    /// `None` = legacy restore-from-web vault (custodial web account).
    #[serde(default)]
    pub hosting_model: Option<String>,

    /// 32-byte symmetric data-encryption key for private DNA v2 Sealed
    /// records (encrypted at rest like device_seed). Derived from the
    /// mnemonic (`flowsta-data-encryption-v1`) - identical on every one of
    /// the user's devices, so gossiped records decrypt everywhere.
    #[serde(default)]
    pub data_key: Option<Vec<u8>>,

    /// Identity-level backup key for third-party app backups (encrypted at
    /// rest). Derived from the mnemonic (`flowsta-backup-key-v2`) at create /
    /// restore; vaults created before it exists carry `None` and keep using
    /// the legacy device-seed key until a restore. Dual-read in backup.rs.
    #[serde(default)]
    pub backup_key: Option<Vec<u8>>,

    /// Per-user private-DHT network seed (hex) for DNA v2 installs.
    /// Derived from the mnemonic (`flowsta-private-network-v2`) - every
    /// device lands in the same per-user network with zero coordination.
    #[serde(default)]
    pub private_network_seed: Option<String>,

    /// TOTP secret carried over from a migrated web account (base32 string,
    /// plaintext here - the whole vault file is encrypted at rest). Root
    /// secrets never go into gossiped records; they live vault-local only.
    #[serde(default)]
    pub totp_secret: Option<String>,

    /// Remaining one-time backup codes from the migrated 2FA setup.
    #[serde(default)]
    pub totp_backup_codes: Option<Vec<String>>,

    /// Whether 2FA was enabled on the web account at migration time.
    #[serde(default)]
    pub totp_enabled: Option<bool>,

    /// True when this vault was restored OFFLINE (Flowsta's API unreachable):
    /// the identity is fully functional - keys derived locally, network via
    /// community bootstrap - but the account-layer fields (username, display
    /// name, picture, legacy web key) haven't been fetched yet. The reconcile
    /// task clears this after one successful A4 grant. Missing on legacy
    /// vaults → false.
    #[serde(default)]
    pub pending_reconcile: bool,

    /// True when this identity was CREATED offline (Flowsta unreachable):
    /// the phrase ceremony and keys are fully local, and the A3
    /// registration (using web_email, if there is one, + display_name from this config) is
    /// deferred to the reconcile task. Identity-first, account-later.
    #[serde(default)]
    pub pending_registration: bool,
}

/// The key-store tag of an install whose conductor runs the identity seed.
pub const IDENTITY_CONDUCTOR_TAG: &str = "flowsta-device-1";

impl VaultConfig {
    /// The seed this device's conductor runs as: its own when it has one,
    /// else the identity seed. `None` when the config holds neither.
    pub fn conductor_seed_bytes(&self) -> Option<[u8; 32]> {
        let seed = self.conductor_seed.as_ref().or(self.device_seed.as_ref())?;
        <[u8; 32]>::try_from(seed.as_slice()).ok()
    }

    /// What the unlock screen can call this identity when it has no label:
    /// outside the encryption, so the email only where there is no username.
    pub fn name_at_the_door(&self) -> Option<String> {
        self.web_username.clone().or(self.web_email.clone())
    }

    /// Whether this device's conductor has a key of its own.
    pub fn has_own_conductor_key(&self) -> bool {
        self.conductor_seed.is_some()
    }
}

/// The key-store tag for a conductor seed. An install running the identity
/// seed keeps the tag it always had; a device with its own key gets a tag
/// named after that key, so one tag can never stand for two keys.
pub fn conductor_lair_tag(conductor_seed: &[u8; 32], identity_seed: Option<&[u8]>) -> String {
    if identity_seed == Some(&conductor_seed[..]) {
        return IDENTITY_CONDUCTOR_TAG.to_string();
    }
    let public = crate::key_derivation::public_key_of_seed(conductor_seed);
    format!("flowsta-conductor-{}", hex::encode(&public[..6]))
}

/// Encrypted vault on disk (serialized as JSON).
#[derive(Serialize, Deserialize)]
pub struct EncryptedVault {
    /// Argon2id salt (base64)
    pub salt: String,
    /// AES-256-GCM nonce (base64, 12 bytes)
    pub nonce: String,
    /// Encrypted VaultConfig (base64)
    pub ciphertext: String,
    /// Format version for future migration
    pub version: u32,
    /// Unencrypted display email (shown on unlock screen without decrypting).
    #[serde(default)]
    pub display_email: Option<String>,
}

#[derive(Error, Debug)]
pub enum VaultError {
    #[error("Encryption error: {0}")]
    Encryption(String),

    #[error("Decryption error: wrong password or corrupted vault")]
    Decryption,

    #[error("Serialization error: {0}")]
    Serialization(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

/// Derive a 32-byte AES key from a master password using Argon2id.
fn derive_key(password: &str, salt: &[u8]) -> Result<[u8; 32], VaultError> {
    let params = Params::new(
        65536,  // 64 MB memory
        3,      // 3 iterations
        1,      // 1 degree of parallelism
        Some(32),
    )
    .map_err(|e| VaultError::Encryption(e.to_string()))?;

    let argon2 = Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);

    let mut key = [0u8; 32];
    argon2
        .hash_password_into(password.as_bytes(), salt, &mut key)
        .map_err(|e| VaultError::Encryption(e.to_string()))?;

    Ok(key)
}

/// Encrypt a VaultConfig with the user's master password.
pub fn encrypt_vault(config: &VaultConfig, password: &str) -> Result<EncryptedVault, VaultError> {
    // Serialize config to JSON
    let plaintext = serde_json::to_vec(config)
        .map_err(|e| VaultError::Serialization(e.to_string()))?;

    // Generate random salt (16 bytes)
    let mut salt_bytes = [0u8; 16];
    OsRng.fill_bytes(&mut salt_bytes);

    // Derive AES key from password
    let key = derive_key(password, &salt_bytes)?;

    // Generate random nonce (12 bytes for AES-256-GCM)
    let mut nonce_bytes = [0u8; 12];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    // Encrypt
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|e| VaultError::Encryption(e.to_string()))?;
    let ciphertext = cipher
        .encrypt(nonce, plaintext.as_ref())
        .map_err(|_| VaultError::Encryption("AES-GCM encryption failed".into()))?;

    Ok(EncryptedVault {
        salt: base64_encode(&salt_bytes),
        nonce: base64_encode(&nonce_bytes),
        ciphertext: base64_encode(&ciphertext),
        version: 1,
        display_email: None,
    })
}

/// Decrypt a VaultConfig with the user's master password.
pub fn decrypt_vault(encrypted: &EncryptedVault, password: &str) -> Result<VaultConfig, VaultError> {
    let salt_bytes = base64_decode(&encrypted.salt).map_err(|_| VaultError::Decryption)?;
    let nonce_bytes = base64_decode(&encrypted.nonce).map_err(|_| VaultError::Decryption)?;
    let ciphertext = base64_decode(&encrypted.ciphertext).map_err(|_| VaultError::Decryption)?;

    // A damaged nonce field must read as a decryption failure, not a panic
    // (GenericArray::from_slice asserts the length).
    if nonce_bytes.len() != 12 {
        return Err(VaultError::Decryption);
    }

    // Derive AES key from password
    let key = derive_key(password, &salt_bytes)?;

    // Decrypt
    let nonce = Nonce::from_slice(&nonce_bytes);
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|e| VaultError::Encryption(e.to_string()))?;
    let plaintext = cipher
        .decrypt(nonce, ciphertext.as_ref())
        .map_err(|_| VaultError::Decryption)?;

    // Deserialize
    let config: VaultConfig = serde_json::from_slice(&plaintext)
        .map_err(|e| VaultError::Serialization(e.to_string()))?;

    Ok(config)
}

/// Write a file so a crash can never leave it half-written: temp file in
/// the same directory, fsync, atomic rename over the target. Every file the
/// Vault reads back at launch goes through here - a truncated vault.enc or
/// linked-apps.json is a lost identity or a lost consent list.
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    flowsta_hc_lines::files::write_atomic(path, bytes)
}

/// Move a file that failed to parse aside as `<name>.corrupt-<ts>` so the
/// next save cannot overwrite the evidence, and log it. Returns the new path.
pub fn quarantine_file(path: &std::path::Path, why: &str) -> Option<std::path::PathBuf> {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(format!(".corrupt-{}", ts));
    let target = path.with_file_name(name);
    match std::fs::rename(path, &target) {
        Ok(()) => {
            log::error!("{:?} could not be read ({}) - moved aside to {:?}", path, why, target);
            Some(target)
        }
        Err(e) => {
            log::error!("{:?} could not be read ({}) and could not be moved aside: {}", path, why, e);
            None
        }
    }
}

/// Save encrypted vault to disk - atomically, keeping the previous good
/// file as `vault.enc.bak` so a damaged primary still has a way back.
pub fn save_vault(path: &std::path::Path, encrypted: &EncryptedVault) -> Result<(), VaultError> {
    let json = serde_json::to_string_pretty(encrypted)
        .map_err(|e| VaultError::Serialization(e.to_string()))?;
    if let Ok(before) = std::fs::read_to_string(path) {
        // The name shown at the unlock is readable in both: the one from
        // before (an email address, say) does not stay in the copy.
        let kept = match serde_json::from_str::<EncryptedVault>(&before) {
            Ok(mut before) => {
                before.display_email = encrypted.display_email.clone();
                serde_json::to_string_pretty(&before).ok()
            }
            Err(_) => None,
        };
        let _ = write_atomic(&backup_path(path), kept.unwrap_or(before).as_bytes());
    }
    write_atomic(path, json.as_bytes())?;
    Ok(())
}

fn backup_path(path: &std::path::Path) -> std::path::PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".bak");
    path.with_file_name(name)
}

/// Load encrypted vault from disk. If the primary does not parse, fall back
/// to the previous good copy and say so - a truncated write must not read
/// as "no identity".
pub fn load_vault(path: &std::path::Path) -> Result<EncryptedVault, VaultError> {
    let json = std::fs::read_to_string(path)?;
    match serde_json::from_str::<EncryptedVault>(&json) {
        Ok(v) => Ok(v),
        Err(e) => {
            let bak = backup_path(path);
            if let Ok(bjson) = std::fs::read_to_string(&bak) {
                if let Ok(v) = serde_json::from_str::<EncryptedVault>(&bjson) {
                    log::error!("vault file did not parse ({}) - using the previous good copy", e);
                    quarantine_file(path, &e.to_string());
                    let _ = write_atomic(path, bjson.as_bytes());
                    return Ok(v);
                }
            }
            Err(VaultError::Serialization(e.to_string()))
        }
    }
}

/// Check if a vault file exists at the given path.
pub fn vault_exists(path: &std::path::Path) -> bool {
    path.exists()
}

fn base64_encode(data: &[u8]) -> String {
    use std::io::Write;
    let mut buf = Vec::new();
    {
        let mut encoder = base64_writer(&mut buf);
        encoder.write_all(data).unwrap();
    }
    String::from_utf8(buf).unwrap()
}

// Simple base64 encode/decode without pulling in another crate.
// We already have serde_json - using a manual implementation.
fn base64_writer(writer: &mut Vec<u8>) -> impl std::io::Write + '_ {
    struct B64Writer<'a>(&'a mut Vec<u8>);
    impl<'a> std::io::Write for B64Writer<'a> {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            for chunk in buf.chunks(3) {
                let b0 = chunk[0] as u32;
                let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
                let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
                let n = (b0 << 16) | (b1 << 8) | b2;
                self.0.push(CHARS[((n >> 18) & 0x3F) as usize]);
                self.0.push(CHARS[((n >> 12) & 0x3F) as usize]);
                if chunk.len() > 1 {
                    self.0.push(CHARS[((n >> 6) & 0x3F) as usize]);
                } else {
                    self.0.push(b'=');
                }
                if chunk.len() > 2 {
                    self.0.push(CHARS[(n & 0x3F) as usize]);
                } else {
                    self.0.push(b'=');
                }
            }
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }
    B64Writer(writer)
}

fn base64_decode(input: &str) -> Result<Vec<u8>, ()> {
    fn val(c: u8) -> Result<u32, ()> {
        match c {
            b'A'..=b'Z' => Ok((c - b'A') as u32),
            b'a'..=b'z' => Ok((c - b'a' + 26) as u32),
            b'0'..=b'9' => Ok((c - b'0' + 52) as u32),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(()),
        }
    }
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        if chunk.len() < 2 { break; }
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push(((a << 2) | (b >> 4)) as u8);
        if chunk.len() > 2 && chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((((b & 0xF) << 4) | (c >> 2)) as u8);
            if chunk.len() > 3 && chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((((c & 0x3) << 6) | d) as u8);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    fn config_with(device_seed: Option<Vec<u8>>, conductor_seed: Option<Vec<u8>>) -> super::VaultConfig {
        let mut config: super::VaultConfig = serde_json::from_str(
            r#"{"agent_pub_key":"uhCAkTest","did":"did:flowsta:uhCAkTest","installed_app_ids":[],"created_at":1}"#,
        )
        .expect("a config written before devices had their own key still reads");
        assert!(config.conductor_seed.is_none());
        config.device_seed = device_seed;
        config.conductor_seed = conductor_seed;
        config
    }

    #[test]
    fn an_install_without_its_own_key_runs_the_identity_seed_under_the_old_tag() {
        let config = config_with(Some(vec![5u8; 32]), None);
        let seed = config.conductor_seed_bytes().expect("a seed");
        assert_eq!(seed, [5u8; 32]);
        assert!(!config.has_own_conductor_key());
        assert_eq!(super::conductor_lair_tag(&seed, config.device_seed.as_deref()), super::IDENTITY_CONDUCTOR_TAG);
    }

    #[test]
    fn a_device_with_its_own_key_runs_it_under_a_tag_named_after_that_key() {
        let config = config_with(Some(vec![5u8; 32]), Some(vec![6u8; 32]));
        let seed = config.conductor_seed_bytes().expect("a seed");
        assert_eq!(seed, [6u8; 32]);
        assert!(config.has_own_conductor_key());
        let tag = super::conductor_lair_tag(&seed, config.device_seed.as_deref());
        assert_ne!(tag, super::IDENTITY_CONDUCTOR_TAG);
        assert!(tag.starts_with("flowsta-conductor-"));
        assert_eq!(tag, super::conductor_lair_tag(&seed, config.device_seed.as_deref()));
        let other = super::conductor_lair_tag(&[7u8; 32], config.device_seed.as_deref());
        assert_ne!(tag, other);
    }

    #[test]
    fn a_seed_of_the_wrong_length_is_no_seed() {
        assert!(config_with(Some(vec![5u8; 31]), None).conductor_seed_bytes().is_none());
        assert!(config_with(None, None).conductor_seed_bytes().is_none());
    }

    use super::*;

    #[test]
    fn the_copy_kept_of_the_file_before_shows_the_name_of_today() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.enc");
        let named = |name: &str| {
            let mut encrypted = encrypt_vault(&config_with(Some(vec![5u8; 32]), None), "a password").unwrap();
            encrypted.display_email = Some(name.into());
            encrypted
        };
        save_vault(&path, &named("kim@mail.example")).unwrap();
        save_vault(&path, &named("kim")).unwrap();
        for file in std::fs::read_dir(dir.path()).unwrap().flatten() {
            assert!(!std::fs::read_to_string(file.path()).unwrap().contains("mail.example"), "{:?}", file.path());
        }
        let before: EncryptedVault = serde_json::from_str(&std::fs::read_to_string(backup_path(&path)).unwrap()).unwrap();
        assert!(decrypt_vault(&before, "a password").is_ok(), "it still opens");
    }

    #[test]
    fn test_encrypt_decrypt_roundtrip() {
        let config = VaultConfig {
            agent_pub_key: "uhCAkTestKey123".to_string(),
            did: "did:flowsta:uhCAkTestKey123".to_string(),
            installed_app_ids: vec!["flowsta_identity_v1_3".to_string()],
            created_at: 1708905600,
            device_seed: Some(vec![1u8; 32]),
            conductor_seed: None,
            pending_conductor_seed: None,
            encrypted_files: Vec::new(),
            joined_existing: false,
            has_other_device: None,
            continued_without: false,
            profile_applied_at: None,
            recovery_lookup_hash: Some("abcd1234".repeat(8)),
            agent_pub_key_raw_b64: Some("dGVzdA==".to_string()),
            web_agent_pub_key: Some("uhCAkWebKey456".to_string()),
            web_email: Some("test@example.com".to_string()),
            pending_email: None,
            email_verified: None,
            web_username: Some("testuser".to_string()),
            display_name: Some("Test User".to_string()),
            profile_picture: Some("https://example.com/pic.jpg".to_string()),
            private_dna_version: Some("1.10".to_string()),
            identity_dna_version: Some("1.3".to_string()),
            conductor_version: Some("0.6.0".to_string()),
            hosting_model: None,
            data_key: None,
            backup_key: None,
            private_network_seed: None,
            totp_secret: None,
            totp_backup_codes: None,
            totp_enabled: None,
            pending_reconcile: false,
            pending_registration: false,
        };

        let encrypted = encrypt_vault(&config, "test-password-123").unwrap();
        let decrypted = decrypt_vault(&encrypted, "test-password-123").unwrap();

        assert_eq!(config.agent_pub_key, decrypted.agent_pub_key);
        assert_eq!(config.did, decrypted.did);
        assert_eq!(config.installed_app_ids, decrypted.installed_app_ids);
        assert_eq!(config.created_at, decrypted.created_at);
        assert_eq!(config.device_seed, decrypted.device_seed);
        assert_eq!(config.recovery_lookup_hash, decrypted.recovery_lookup_hash);
        assert_eq!(config.agent_pub_key_raw_b64, decrypted.agent_pub_key_raw_b64);
        assert_eq!(config.web_agent_pub_key, decrypted.web_agent_pub_key);
        assert_eq!(config.web_email, decrypted.web_email);
        assert_eq!(config.web_username, decrypted.web_username);
        assert_eq!(config.display_name, decrypted.display_name);
        assert_eq!(config.profile_picture, decrypted.profile_picture);
        assert_eq!(config.private_dna_version, decrypted.private_dna_version);
        assert_eq!(config.identity_dna_version, decrypted.identity_dna_version);
        assert_eq!(config.conductor_version, decrypted.conductor_version);
    }

    #[test]
    fn test_wrong_password_fails() {
        let config = VaultConfig {
            agent_pub_key: "uhCAkTestKey123".to_string(),
            did: "did:flowsta:uhCAkTestKey123".to_string(),
            installed_app_ids: vec![],
            created_at: 1708905600,
            device_seed: None,
            conductor_seed: None,
            pending_conductor_seed: None,
            encrypted_files: Vec::new(),
            joined_existing: false,
            has_other_device: None,
            continued_without: false,
            profile_applied_at: None,
            recovery_lookup_hash: None,
            agent_pub_key_raw_b64: None,
            web_agent_pub_key: None,
            web_email: None,
            pending_email: None,
            email_verified: None,
            web_username: None,
            display_name: None,
            profile_picture: None,
            private_dna_version: None,
            identity_dna_version: None,
            conductor_version: None,
            hosting_model: None,
            data_key: None,
            backup_key: None,
            private_network_seed: None,
            totp_secret: None,
            totp_backup_codes: None,
            totp_enabled: None,
            pending_reconcile: false,
            pending_registration: false,
        };

        let encrypted = encrypt_vault(&config, "correct-password").unwrap();
        let result = decrypt_vault(&encrypted, "wrong-password");

        assert!(result.is_err());
    }

    #[test]
    fn test_base64_roundtrip() {
        let data = b"Hello, Flowsta Vault!";
        let encoded = base64_encode(data);
        let decoded = base64_decode(&encoded).unwrap();
        assert_eq!(data.to_vec(), decoded);
    }
}
