//! The identity's own lists, encrypted on the disk: activity, connected
//! apps and sites, who gets the email address, devices. Any program on the
//! person's account can read the Vault's folder; what these files say is
//! for the person only.
//!
//! The key comes from the identity's own seed, which is only in the
//! encrypted vault file, so it is there from the first unlock after a
//! start. It stays in memory through a lock, as the backup key does: the
//! identity's devices keep syncing while the Vault is locked. Until that
//! first unlock the lists are not known, and nothing is written: an empty
//! list must never take the place of a real one.
//!
//! No other module reads or writes a file named in `FILES`.

use aes_gcm::{aead::Aead, aead::Payload, Aes256Gcm, KeyInit, Nonce};
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

const KEY_LABEL: &str = "flowsta-files-at-rest:v1";

/// Every file kept this way.
pub const FILES: &[&str] = &[
    crate::paths::ACTIVITY_FILE,
    crate::paths::LINKED_APPS,
    crate::paths::LINKED_APP_SCOPES,
    crate::paths::VERIFIED_APPS,
    crate::paths::APPROVED_SITES,
    crate::paths::EMAIL_GRANTS,
    crate::paths::EMAIL_STOPS_OWED,
    crate::paths::KNOWN_DEVICES,
    crate::paths::ACCOUNT_DEVICES,
    crate::paths::REMOVALS_OWED,
    crate::paths::SHARED_CONNECTIONS,
    crate::paths::ACTIVITY_SYNCED,
    crate::paths::SIGNATURE_LIST,
    crate::paths::PEOPLE_FOUND,
    crate::paths::PEOPLE_SHOWN,
];

/// An identity folder whose files can be read and written.
struct Opened {
    /// None for a vault from before identities had a seed: its files stay as they were.
    key: Option<[u8; 32]>,
    /// The files that were encrypted before: a plain one in their place was
    /// put there by someone else, and is not believed.
    only_encrypted: Vec<String>,
}

/// One write of a file at a time, each of what is so when its turn comes:
/// of two at once, the older must not land last.
static WRITING: LazyLock<HashMap<&'static str, Mutex<()>>> = LazyLock::new(|| FILES.iter().map(|name| (*name, Mutex::new(()))).collect());

fn my_turn(name: &str) -> Option<std::sync::MutexGuard<'static, ()>> {
    WRITING.get(name).map(|turn| turn.lock().unwrap_or_else(|e| e.into_inner()))
}

static OPENED: LazyLock<Mutex<HashMap<PathBuf, Opened>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// What an encrypted file starts with; the nonce (12 bytes) and the
/// encrypted bytes follow.
const MARK: &[u8] = b"flowsta-at-rest:1\n";

fn key_from_seed(seed: &[u8]) -> Option<[u8; 32]> {
    let seed: &[u8; 32] = seed.try_into().ok()?;
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(KEY_LABEL.as_bytes()).ok()?;
    mac.update(seed);
    Some(mac.finalize().into_bytes().into())
}

fn bound_to(name: &str) -> String {
    format!("{KEY_LABEL}|{name}")
}

fn encrypt(key: &[u8; 32], name: &str, plain: &[u8]) -> Result<Vec<u8>, String> {
    let mut nonce = [0u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| e.to_string())?;
    let data = cipher
        .encrypt(Nonce::from_slice(&nonce), Payload { msg: plain, aad: bound_to(name).as_bytes() })
        .map_err(|_| "could not be encrypted".to_string())?;
    Ok([MARK, &nonce, &data].concat())
}

fn is_encrypted(bytes: &[u8]) -> bool {
    bytes.starts_with(MARK)
}

fn decrypt(key: &[u8; 32], name: &str, bytes: &[u8]) -> Result<Vec<u8>, String> {
    let rest = bytes.strip_prefix(MARK).ok_or("not encrypted")?;
    if rest.len() < 12 {
        return Err("cut short".into());
    }
    let (nonce, data) = rest.split_at(12);
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| e.to_string())?;
    cipher
        .decrypt(Nonce::from_slice(nonce), Payload { msg: data, aad: bound_to(name).as_bytes() })
        .map_err(|_| "not written by this identity's Vault, or changed since".to_string())
}

/// Take up the key of the identity whose files are under `root`.
/// `only_encrypted`: the files its vault says were encrypted before.
pub fn open(root: &Path, seed: Option<&[u8]>, only_encrypted: &[String]) {
    OPENED.lock().unwrap().insert(root.to_path_buf(), Opened { key: seed.and_then(key_from_seed), only_encrypted: only_encrypted.to_vec() });
}

/// Forget the key (the identity was erased, or its folder moved).
pub fn close(root: &Path) {
    OPENED.lock().unwrap().remove(root);
}

/// Whether the identity under `root` was unlocked since the Vault started.
pub fn is_open(root: &Path) -> bool {
    OPENED.lock().unwrap().contains_key(root)
}

/// Encrypt what is still plain, the copies set aside as damaged with it.
/// Answers the files that are encrypted now, for the vault file to note;
/// one that could not be written is left out, and tried again next time.
pub fn encrypt_what_is_plain(root: &Path) -> Vec<String> {
    let (key, before) = match OPENED.lock().unwrap().get(root) {
        Some(Opened { key: Some(key), only_encrypted }) => (*key, only_encrypted.clone()),
        _ => return Vec::new(),
    };
    // What is there cannot be told: nothing more is called encrypted. A
    // plain file under a name that is would not be believed again.
    let here: Vec<String> = match std::fs::read_dir(root).and_then(|all| all.collect::<Result<Vec<_>, _>>()) {
        Ok(all) => all.into_iter().filter_map(|f| f.file_name().into_string().ok()).collect(),
        Err(e) => {
            log::warn!("the identity's folder could not be listed: {e}");
            return before;
        }
    };
    let mut done = before.clone();
    for name in FILES.iter().filter(|name| !before.iter().any(|b| b == *name)) {
        let _turn = my_turn(name);
        let aside = format!("{name}.corrupt-");
        // What a write that was cut off left behind.
        let cut_off = root.join(format!("{name}.tmp"));
        if std::fs::read(&cut_off).is_ok_and(|bytes| !is_encrypted(&bytes)) {
            let _ = std::fs::remove_file(&cut_off);
        }
        let all_written = here.iter().filter(|file| *file == name || file.starts_with(&aside)).all(|file| {
            let path = root.join(file);
            let result = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|bytes| {
                if is_encrypted(&bytes) {
                    return Ok(());
                }
                let bytes = encrypt(&key, name, &bytes)?;
                crate::vault::write_atomic(&path, &bytes).map_err(|e| e.to_string())
            });
            if let Err(e) = &result {
                log::warn!("{file} is still plain: {e}");
            }
            result.is_ok()
        });
        if all_written {
            done.push(name.to_string());
        }
    }
    if let Some(opened) = OPENED.lock().unwrap().get_mut(root) {
        opened.only_encrypted = done.clone();
    }
    done
}

/// One of the files, or its empty default: when there is none, and until
/// the identity is unlocked. A file that is not what this Vault wrote is
/// set aside, never silently taken as empty.
pub fn read<T: Default + DeserializeOwned>(root: &Path, name: &str) -> T {
    read_if_there(root, name).unwrap_or_default()
}

/// [`read`], with None for a file that is not there.
pub fn read_if_there<T: DeserializeOwned>(root: &Path, name: &str) -> Option<T> {
    let (key, only_encrypted) = {
        let opened = OPENED.lock().unwrap();
        let opened = opened.get(root)?;
        (opened.key, opened.only_encrypted.iter().any(|n| n == name))
    };
    let path = root.join(name);
    let bytes = std::fs::read(&path).ok()?;
    let plain = match (is_encrypted(&bytes), key) {
        (true, Some(key)) => decrypt(&key, name, &bytes),
        (true, None) => Err("encrypted, and this vault has no seed".into()),
        (false, _) if only_encrypted => Err("not encrypted, as it was before".into()),
        (false, _) => Ok(bytes),
    };
    match plain.and_then(|bytes| serde_json::from_slice(&bytes).map_err(|e| e.to_string())) {
        Ok(value) => Some(value),
        Err(why) => {
            crate::vault::quarantine_file(&path, &why);
            None
        }
    }
}

/// Write one of the files. Refused until the identity is unlocked.
pub fn write<T: Serialize + ?Sized>(root: &Path, name: &str, value: &T) -> Result<(), String> {
    write_as_it_is_now(root, name, || Ok(value))
}

/// [`write`], of a value taken once it is this write's turn.
pub fn write_as_it_is_now<T: Serialize>(root: &Path, name: &str, value: impl FnOnce() -> Result<T, String>) -> Result<(), String> {
    let key = match OPENED.lock().unwrap().get(root) {
        Some(opened) => opened.key,
        None => return Err("not unlocked since the Vault started".into()),
    };
    let _turn = my_turn(name);
    let bytes = serde_json::to_vec(&value()?).map_err(|e| e.to_string())?;
    let bytes = match key {
        Some(key) => encrypt(&key, name, &bytes)?,
        None => bytes,
    };
    crate::vault::write_atomic(&root.join(name), &bytes).map_err(|e| e.to_string())
}

/// A file that is no longer needed.
pub fn remove(root: &Path, name: &str) {
    let _ = std::fs::remove_file(root.join(name));
}

/// The file of an identity that has not been unlocked by a Vault that
/// encrypts, as it is on the disk. For telling identities on this device
/// apart, and an app that it is still connected; never for what a
/// connection may do.
pub fn still_plain<T: DeserializeOwned>(root: &Path, name: &str) -> Option<T> {
    serde_json::from_slice(&std::fs::read(root.join(name)).ok()?).ok()
}

// ---- app backups ------------------------------------------------------------

const BACKUP: &str = "app-backup";

/// The key of the identity whose folder this path is in, where it is open.
fn key_for(path: &Path) -> Option<[u8; 32]> {
    let opened = OPENED.lock().unwrap();
    let root = opened.keys().filter(|root| path.starts_with(root)).max_by_key(|root| root.components().count())?;
    opened[root].key
}

/// An app backup as the Vaults of an identity pass it between them: what it
/// holds is encrypted in itself, and what is encrypted around it here is
/// which app it is of, what it is called and how much is in it.
pub fn read_backup(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if !is_encrypted(&bytes) {
        return Ok(bytes);
    }
    decrypt(&key_for(path).ok_or("not unlocked since the Vault started")?, BACKUP, &bytes)
}

pub fn write_backup(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let bytes = match key_for(path) {
        Some(key) => encrypt(&key, BACKUP, bytes)?,
        None => bytes.to_vec(),
    };
    crate::vault::write_atomic(path, &bytes).map_err(|e| e.to_string())
}

pub fn is_backup_encrypted(path: &Path) -> bool {
    use std::io::Read;
    let mut start = vec![0u8; MARK.len()];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut start)).is_ok() && is_encrypted(&start)
}

/// The name of a file or folder that would say which app it is for: always
/// the same for the same text and identity, and not to be tried out.
pub fn name_in(root: &Path, text: &str) -> Option<String> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&key_for(root)?).ok()?;
    mac.update(b"name|");
    mac.update(text.as_bytes());
    Some(hex::encode(&mac.finalize().into_bytes()[..16]))
}

// ---- which connections an identity has, readable while locked ---------------

/// What can be told of an identity's connections before it is unlocked: a
/// fingerprint for each, of things nobody can guess or that are public
/// already. A link token is 32 random bytes; an app's key is public on that
/// app's own network. Never one of a site's or an app's name alone: there
/// are so few that all could be tried. It gives away how many there are, and
/// who can list an app's keys on that app's network can look for them here.
#[derive(Serialize, Deserialize, Default)]
pub struct KnownLinks {
    salt: String,
    /// Link token and the origin it was made from.
    tokens: Vec<String>,
    /// The app's key, as bytes.
    keys: Vec<String>,
    /// The app's key and its origin.
    links: Vec<String>,
}

impl KnownLinks {
    fn mark(&self, what: &str, parts: &[&[u8]]) -> String {
        let mut h = Sha256::new();
        for part in [self.salt.as_bytes(), what.as_bytes()].iter().chain(parts) {
            h.update((part.len() as u64).to_le_bytes());
            h.update(part);
        }
        hex::encode(h.finalize())
    }

    pub fn of(links: &[crate::commands::LinkedThirdPartyApp]) -> Self {
        let mut salt = [0u8; 16];
        rand::rngs::OsRng.fill_bytes(&mut salt);
        let mut known = KnownLinks { salt: hex::encode(salt), ..Default::default() };
        for link in links {
            let (key, origin) = (key_bytes(&link.app_agent_pub_key), link.origin.as_deref().unwrap_or_default());
            if let Some(hash) = &link.link_token_hash {
                known.tokens.push(known.mark("token", &[hash.as_bytes(), origin.as_bytes()]));
            }
            known.keys.push(known.mark("key", &[&key]));
            known.links.push(known.mark("link", &[&key, origin.as_bytes()]));
        }
        // Not the order they were made in.
        for list in [&mut known.tokens, &mut known.keys, &mut known.links] {
            list.sort();
        }
        known
    }

    pub fn has_token(&self, origin: &str, token_hash: &str) -> bool {
        self.tokens.contains(&self.mark("token", &[token_hash.as_bytes(), origin.as_bytes()]))
    }

    pub fn has_key(&self, app_key: &str) -> bool {
        self.keys.contains(&self.mark("key", &[&key_bytes(app_key)]))
    }

    pub fn has_link(&self, app_key: &str, origin: &str) -> bool {
        self.links.contains(&self.mark("link", &[&key_bytes(app_key), origin.as_bytes()]))
    }
}

/// Keys are compared by their raw bytes, whatever spelling came.
fn key_bytes(app_key: &str) -> Vec<u8> {
    crate::key_derivation::decode_agent_pub_key_string(app_key).map(|k| k.to_vec()).unwrap_or_else(|| app_key.as_bytes().to_vec())
}

pub fn known_links(root: &Path) -> Option<KnownLinks> {
    serde_json::from_slice(&std::fs::read(crate::paths::known_links_path(root)).ok()?).ok()
}

/// Written whenever the connections are.
pub fn write_known_links(root: &Path, links: &[crate::commands::LinkedThirdPartyApp]) {
    if !is_open(root) {
        return;
    }
    let written = serde_json::to_vec(&KnownLinks::of(links)).map_err(|e| e.to_string()).and_then(|bytes| crate::vault::write_atomic(&crate::paths::known_links_path(root), &bytes).map_err(|e| e.to_string()));
    if let Err(e) = written {
        log::warn!("which connections there are was not noted: {e}");
    }
}

/// For a test that works on an identity's files without a vault.
#[cfg(test)]
pub fn open_for_test(root: &Path) {
    open(root, Some(&[7; 32]), &[]);
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: [u8; 32] = [7; 32];
    const NAME: &str = crate::paths::APPROVED_SITES;

    fn sites(root: &Path) -> Vec<String> {
        read(root, NAME)
    }

    fn says(path: &Path, text: &str) -> bool {
        std::fs::read(path).unwrap().windows(text.len()).any(|w| w == text.as_bytes())
    }

    fn set_aside(root: &Path) -> usize {
        std::fs::read_dir(root).unwrap().flatten().filter(|f| f.file_name().to_string_lossy().contains(".corrupt-")).count()
    }

    #[test]
    fn what_is_written_is_read_back_and_says_nothing_on_the_disk() {
        let dir = tempfile::tempdir().unwrap();
        open(dir.path(), Some(&SEED), &[]);
        write(dir.path(), NAME, &["https://openboard.example"]).unwrap();
        assert!(!says(&dir.path().join(NAME), "openboard"));
        assert_eq!(sites(dir.path()), ["https://openboard.example"]);
    }

    #[test]
    fn until_the_unlock_nothing_is_read_and_nothing_is_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        open(dir.path(), Some(&SEED), &[]);
        write(dir.path(), NAME, &["https://a.example"]).unwrap();
        close(dir.path());
        assert!(sites(dir.path()).is_empty() && !is_open(dir.path()));
        assert!(write(dir.path(), NAME, &Vec::<String>::new()).is_err());
        open(dir.path(), Some(&SEED), &[]);
        assert_eq!(sites(dir.path()), ["https://a.example"]);
    }

    #[test]
    fn another_identitys_file_another_name_and_a_changed_byte_are_set_aside() {
        let other = tempfile::tempdir().unwrap();
        open(other.path(), Some(&[8; 32]), &[]);
        write(other.path(), NAME, &["https://theirs.example"]).unwrap();
        write(other.path(), crate::paths::ACTIVITY_SYNCED, &["https://theirs.example"]).unwrap();

        let dir = tempfile::tempdir().unwrap();
        open(dir.path(), Some(&SEED), &[]);
        std::fs::copy(other.path().join(NAME), dir.path().join(NAME)).unwrap();
        assert!(sites(dir.path()).is_empty());
        assert_eq!(set_aside(dir.path()), 1);

        // The same identity, one file in the place of another.
        open(other.path(), Some(&[8; 32]), &[]);
        std::fs::copy(other.path().join(crate::paths::ACTIVITY_SYNCED), other.path().join(NAME)).unwrap();
        assert!(sites(other.path()).is_empty());

        let dir = tempfile::tempdir().unwrap();
        open(dir.path(), Some(&SEED), &[]);
        write(dir.path(), NAME, &["https://a.example"]).unwrap();
        let mut bytes = std::fs::read(dir.path().join(NAME)).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        std::fs::write(dir.path().join(NAME), bytes).unwrap();
        assert!(sites(dir.path()).is_empty());
        assert_eq!(set_aside(dir.path()), 1);
    }

    #[test]
    fn plain_files_are_encrypted_once_and_not_believed_after_that() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(NAME), r#"["https://old.example"]"#).unwrap();
        std::fs::write(dir.path().join(format!("{NAME}.corrupt-12")), "https://damaged.example").unwrap();
        std::fs::write(dir.path().join("settings.json"), "{}").unwrap();
        open(dir.path(), Some(&SEED), &[]);
        let done = encrypt_what_is_plain(dir.path());
        assert_eq!(done.len(), FILES.len(), "the ones that are not there count as done");
        assert_eq!(sites(dir.path()), ["https://old.example"]);
        for file in [NAME.to_string(), format!("{NAME}.corrupt-12")] {
            assert!(!says(&dir.path().join(file), "example"));
        }
        assert_eq!(std::fs::read_to_string(dir.path().join("settings.json")).unwrap(), "{}");

        // Another program puts a plain one there, with the Vault running or not.
        for reopened in [false, true] {
            if reopened {
                close(dir.path());
                open(dir.path(), Some(&SEED), &done);
                assert_eq!(encrypt_what_is_plain(dir.path()).len(), FILES.len());
            }
            std::fs::write(dir.path().join(NAME), r#"["https://planted.example"]"#).unwrap();
            assert!(sites(dir.path()).is_empty());
        }
    }

    #[test]
    fn a_damaged_file_is_set_aside_and_reads_as_empty() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(NAME), b"{not json").unwrap();
        open(dir.path(), Some(&SEED), &[]);
        assert!(sites(dir.path()).is_empty());
        assert!(!dir.path().join(NAME).exists(), "moved aside");
        assert_eq!(set_aside(dir.path()), 1);
    }

    /// Everything an identity's Vault keeps, looked through for the names in it.
    #[test]
    fn no_file_in_an_identitys_folder_says_whom_or_what_it_is_about() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let state = crate::commands::AppState::new(root.to_path_buf());
        open_for_test(root);
        *state.backup_key.lock().unwrap() = Some([9; 32]);
        for name in FILES {
            write(root, name, &serde_json::json!(["Openboard", "https://openboard.example"])).unwrap();
        }
        state.linked_third_party_apps.lock().unwrap().push(serde_json::from_value(serde_json::json!({ "app_name": "Openboard", "app_agent_pub_key": "uhCAkApp", "linked_at": 1, "client_id": "openboard_app", "origin": "https://openboard.example", "link_token_hash": "aabb" })).unwrap());
        state.save_linked_apps();
        state.approved_apps.lock().unwrap().push("https://openboard.example".into());
        state.save_approved_sites();
        state.linked_app_scopes.lock().unwrap().insert("openboard_app".into(), vec!["username".into()]);
        state.save_linked_app_scopes();
        state.activity.record("sign_in", "Signed in to Openboard", None, Some("https://openboard.example".into()), Some("Openboard".into()));
        crate::delivery::remember_found(root, "did:flowsta:uhCAkAda", "ada_lovelace");
        crate::delivery::remember_shown(root, "did:flowsta:uhCAkAda", "Ada Lovelace");
        assert_eq!(crate::delivery::found_names(root)["did:flowsta:uhCAkAda"], "ada_lovelace");
        crate::backup::save_backup(&state, "openboard_app", "Openboard", Some("conv-1"), b"what was said", None).unwrap();
        crate::identities::write_label(root, &crate::identities::IdentityLabel { username: Some("me".into()), email: Some("me@openboard.example".into()), ..Default::default() });

        let (mut folders, mut files) = (vec![root.to_path_buf()], 0);
        while let Some(folder) = folders.pop() {
            for path in std::fs::read_dir(folder).unwrap().flatten().map(|entry| entry.path()) {
                let name = path.strip_prefix(root).unwrap().to_string_lossy().to_lowercase();
                let inside = if path.is_dir() { folders.push(path.clone()); Vec::new() } else { files += 1; std::fs::read(&path).unwrap() };
                let inside = String::from_utf8_lossy(&inside).to_lowercase();
                for word in ["openboard", "lovelace", "uhcakada", "conv-1", "signed in", "what was said"] {
                    assert!(!name.contains(word) && !inside.contains(word), "{name} says {word}");
                }
            }
        }
        assert!(files > FILES.len(), "{files} files were looked through");
    }

    #[test]
    fn stopped_half_way_the_next_unlock_goes_on() {
        let dir = tempfile::tempdir().unwrap();
        open(dir.path(), Some(&SEED), &[]);
        write(dir.path(), NAME, &["https://a.example"]).unwrap();
        std::fs::write(dir.path().join(crate::paths::ACTIVITY_SYNCED), "[1]").unwrap();
        // The vault file did not get to note the first one.
        open(dir.path(), Some(&SEED), &[]);
        assert_eq!(encrypt_what_is_plain(dir.path()).len(), FILES.len());
        assert_eq!(sites(dir.path()), ["https://a.example"]);
        assert_eq!(read::<Vec<u8>>(dir.path(), crate::paths::ACTIVITY_SYNCED), [1]);
    }

    #[test]
    fn a_vault_without_a_seed_keeps_its_files_as_they_were() {
        let dir = tempfile::tempdir().unwrap();
        open(dir.path(), None, &[]);
        assert!(encrypt_what_is_plain(dir.path()).is_empty());
        write(dir.path(), NAME, &["https://a.example"]).unwrap();
        assert_eq!(still_plain::<Vec<String>>(dir.path(), NAME).unwrap(), ["https://a.example"]);
        assert_eq!(sites(dir.path()), ["https://a.example"]);
    }

    #[test]
    fn the_known_links_answer_for_what_they_hold_and_name_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let link: crate::commands::LinkedThirdPartyApp = serde_json::from_value(serde_json::json!({
            "app_name": "Openboard", "app_agent_pub_key": "uhCAkApp", "linked_at": 1,
            "origin": "https://openboard.example", "link_token_hash": "the-hash-of-a-token",
        })).unwrap();
        write_known_links(dir.path(), std::slice::from_ref(&link));
        assert!(known_links(dir.path()).is_none(), "nothing is noted before the unlock");
        open(dir.path(), Some(&SEED), &[]);
        write_known_links(dir.path(), &[link]);
        let text = std::fs::read_to_string(crate::paths::known_links_path(dir.path())).unwrap();
        assert!(!text.contains("penboard") && !text.contains("uhCAkApp") && !text.contains("the-hash-of-a-token"));
        let known = known_links(dir.path()).unwrap();
        assert!(known.has_token("https://openboard.example", "the-hash-of-a-token") && known.has_key("uhCAkApp") && known.has_link("uhCAkApp", "https://openboard.example"));
        assert!(!known.has_token("https://other.example", "the-hash-of-a-token") && !known.has_token("https://openboard.example", "ccdd"));
        assert!(!known.has_key("uhCAkOther") && !known.has_link("uhCAkApp", "https://other.example"));
    }
}
