//! What is new in a person's agreements since they last opened each one:
//! an agreement arrived, someone signed, declined, asked for a name or
//! commented. The window marks it, the tray counts it, and a system
//! notification says it once. Opening the agreement clears it.
//!
//! Kept in a small file in the identity's folder, sealed with the
//! identity's data key like the other records this device keeps of it, so
//! it reads only while the Vault is unlocked: which agreement, what kind
//! of thing, who, when. Never a title and never anyone's words. It is per
//! device: news seen on one device is still marked on another.

use crate::agreements::{self, Kept};
use lair_keystore_api::dependencies::sodoken;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

/// One thing that happened to an agreement.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct News {
    /// arrived, request, signed, declined, withdrawn, ended, in_force, asked_name or commented.
    pub kind: String,
    /// Whose doing it was; empty for `in_force`.
    pub who: String,
    /// When their record says it happened.
    pub at: u64,
}

/// As the page takes it: with the person named as this Vault names them.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct NewsOut {
    pub kind: String,
    pub who: String,
    pub who_name: Option<String>,
    pub at: u64,
}

/// The most kept for one agreement, and the most agreements with news.
const PER_AGREEMENT: usize = 30;
const AGREEMENTS: usize = 300;

/// How many agreements have something new: what the tray shows.
pub static NEW: AtomicUsize = AtomicUsize::new(0);

/// Where one identity's news is kept and the key it is sealed with.
#[derive(Clone)]
pub struct Place {
    pub root: std::path::PathBuf,
    key: [u8; 32],
}

impl Place {
    pub(crate) fn key(&self) -> &[u8; 32] {
        &self.key
    }

    pub fn new(root: &Path, key: [u8; 32]) -> Place {
        Place { root: root.to_path_buf(), key }
    }
}

/// The open identity's news, or `None` while the Vault is locked.
pub fn place(state: &crate::commands::AppState) -> Option<Place> {
    // The folder is read before and after the key: if another identity
    // was opened in between, the two do not belong together.
    let root = state.identity_root();
    let key = crate::sealed::vault_data_key(state).ok()?;
    (state.identity_root() == root).then(|| Place::new(&root, key))
}

impl Drop for Place {
    fn drop(&mut self) {
        self.key = [0; 32];
    }
}

fn path(root: &Path) -> std::path::PathBuf {
    root.join("agreements_news.bin")
}

pub(crate) fn sealed(plain: &[u8], key: &[u8; 32]) -> Option<Vec<u8>> {
    let mut nonce = [0u8; crate::sealed::NONCE_BYTES];
    sodoken::random::randombytes_buf(&mut nonce).ok()?;
    let mut cipher = vec![0u8; plain.len() + crate::sealed::MAC_BYTES];
    sodoken::secretbox::xsalsa_easy(&mut cipher, &nonce, plain, key).ok()?;
    let mut bytes = nonce.to_vec();
    bytes.extend_from_slice(&cipher);
    Some(bytes)
}

pub(crate) fn opened(bytes: &[u8], key: &[u8; 32]) -> Option<Vec<u8>> {
    if bytes.len() < crate::sealed::NONCE_BYTES + crate::sealed::MAC_BYTES {
        return None;
    }
    let (nonce, cipher) = bytes.split_at(crate::sealed::NONCE_BYTES);
    let mut nonce_arr = [0u8; crate::sealed::NONCE_BYTES];
    nonce_arr.copy_from_slice(nonce);
    let mut plain = vec![0u8; cipher.len() - crate::sealed::MAC_BYTES];
    sodoken::secretbox::xsalsa_open_easy(&mut plain, cipher, &nonce_arr, key).ok()?;
    Some(plain)
}

/// One change to the file at a time: delivery adds while the window takes.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn one() -> std::sync::MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A file that does not open (another key, damage) reads as no news, and
/// the next thing added writes over it: these are marks of what is unread
/// on this device, never the only copy of anything.
fn read_file(at: &Place) -> BTreeMap<String, Vec<News>> {
    // What an earlier build kept unsealed is not carried over.
    let _ = std::fs::remove_file(at.root.join("agreements_news.json"));
    let _ = std::fs::remove_file(at.root.join("agreements_news.json.part"));
    let found: BTreeMap<String, Vec<News>> = std::fs::read(path(&at.root)).ok().and_then(|bytes| opened(&bytes, &at.key)).and_then(|plain| serde_json::from_slice(&plain).ok()).unwrap_or_default();
    NEW.store(found.len(), Ordering::Relaxed);
    found
}

pub fn read(at: &Place) -> BTreeMap<String, Vec<News>> {
    let _one = one();
    read_file(at)
}

/// Writes `bytes` whole beside the file and moves it into place, so a
/// reader never finds half of it; readable by this person's account only.
pub(crate) fn put_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut part = path.as_os_str().to_os_string();
    part.push(".part");
    let part = std::path::PathBuf::from(part);
    std::fs::write(&part, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&part, path)
}

fn write(at: &Place, news: &BTreeMap<String, Vec<News>>) {
    if let Some(bytes) = serde_json::to_vec(news).ok().and_then(|plain| sealed(&plain, &at.key)) {
        let _ = put_whole(&path(&at.root), &bytes);
    }
    NEW.store(news.len(), Ordering::Relaxed);
}

/// Adds what happened to the agreement `key`.
pub fn add(at: &Place, key: &str, items: &[News]) {
    if items.is_empty() {
        return;
    }
    let _one = one();
    let mut news = read_file(at);
    if news.len() >= AGREEMENTS && !news.contains_key(key) {
        // Full: a stranger's request gives way before anything else is lost.
        let Some(request) = news.iter().find(|(_, held)| held.iter().all(|item| item.kind == "request")).map(|(key, _)| key.clone()) else { return };
        news.remove(&request);
    }
    let held = news.entry(key.to_string()).or_default();
    for item in items {
        if held.len() < PER_AGREEMENT && !held.contains(item) {
            held.push(item.clone());
        }
    }
    write(at, &news);
}

/// What is new for `key`, which is now seen: it is no longer kept.
pub fn take(at: &Place, key: &str) -> Vec<News> {
    let _one = one();
    let mut news = read_file(at);
    let taken = news.remove(key).unwrap_or_default();
    if !taken.is_empty() {
        write(at, &news);
    }
    taken
}

/// Forgets news of agreements that are no longer held.
pub fn keep_only(at: &Place, held: &dyn Fn(&str) -> bool) -> BTreeMap<String, Vec<News>> {
    let _one = one();
    let mut news = read_file(at);
    let before = news.len();
    news.retain(|key, _| held(key));
    if news.len() != before {
        write(at, &news);
    }
    news
}

/// No identity is open here: the tray counts nothing.
pub fn closed() {
    NEW.store(0, Ordering::Relaxed);
}

pub fn named(items: Vec<News>, labels: &std::collections::HashMap<String, String>) -> Vec<NewsOut> {
    items.into_iter().map(|item| NewsOut { who_name: labels.get(&item.who).cloned(), kind: item.kind, who: item.who, at: item.at }).collect()
}

/// What a delivery changed for `me`: `before` is the agreement as it was
/// held, `None` when it is new here. Only what other people did: my own
/// records, arriving from another device of mine, are no news to me.
pub fn of_delivery(before: Option<&Kept>, after: &Kept, me: &str, now: u64) -> Vec<News> {
    let text = |record: &Value, key: &str| record.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let at = |record: &Value| record.get("at").and_then(Value::as_u64).unwrap_or(now);
    let Some(before) = before else {
        let maker = after.document.get("made_by").and_then(Value::as_str).unwrap_or_default();
        if maker == me {
            // Mine, and new here: someone used an invite of mine to make it.
            // Who: the first other person with a record in it.
            let other = after.signed.iter().map(|record| text(record, "signer")).find(|signer| !signer.is_empty() && signer != me);
            return other.map(|who| vec![News { kind: "arrived".into(), who, at: now }]).unwrap_or_default();
        }
        return vec![News { kind: if after.request { "request" } else { "arrived" }.into(), who: maker.to_string(), at: now }];
    };
    let mut news: Vec<News> = after
        .signed
        .iter()
        .filter(|record| !before.signed.contains(record) && text(record, "signer") != me)
        .filter_map(|record| {
            let kind = match text(record, "act").as_str() {
                "sign" => "signed",
                "decline" => "declined",
                "withdraw" => "withdrawn",
                "end" => "ended",
                "comment" => "commented",
                "ask_name" if record.get("asks").and_then(|asks| asks.get("whom")).and_then(Value::as_str) == Some(me) => "asked_name",
                _ => return None,
            };
            Some(News { kind: kind.into(), who: text(record, "signer"), at: at(record) })
        })
        .collect();
    let state = |kept: &Kept| agreements::row(kept, 0, Some(me), now).state;
    if state(before) != "in_force" && state(after) == "in_force" {
        news.push(News { kind: "in_force".into(), who: String::new(), at: now });
    }
    news
}

/// The one line a system notification says for what happened to one
/// agreement, or `None` when it says nothing (a request from someone this
/// person never dealt with interrupts nobody). Never the agreement's title
/// and never anyone's words: it is read by whoever sees the screen.
pub fn says(items: &[News], labels: &std::collections::HashMap<String, String>) -> Option<String> {
    let has = |kind: &str| items.iter().find(|item| item.kind == kind);
    let name = |item: &News| labels.get(&item.who).cloned().unwrap_or_else(|| "Someone you have an agreement with".to_string());
    if has("request").is_some() {
        return None;
    }
    if has("in_force").is_some() {
        return Some("An agreement is now signed by everyone.".into());
    }
    if let Some(item) = has("arrived") {
        return Some(match labels.get(&item.who) {
            Some(name) => format!("{name} sent you an agreement."),
            None => "Someone you have agreed with before sent you an agreement.".into(),
        });
    }
    for (kind, did) in [("asked_name", "asked you to sign with a different name."), ("declined", "declined an agreement."), ("withdrawn", "withdrew an agreement."), ("ended", "ended an agreement."), ("signed", "signed an agreement."), ("commented", "commented on an agreement.")] {
        if let Some(item) = has(kind) {
            return Some(format!("{} {did}", name(item)));
        }
    }
    None
}

/// True when a system notification may be shown now: a few in ten
/// minutes at most, however many rounds bring something.
pub fn may_notify() -> bool {
    static SHOWN: std::sync::Mutex<Vec<std::time::Instant>> = std::sync::Mutex::new(Vec::new());
    let mut shown = SHOWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    shown.retain(|at| at.elapsed() < std::time::Duration::from_secs(600));
    if shown.len() >= 5 {
        return false;
    }
    shown.push(std::time::Instant::now());
    true
}

/// The tray's line for how many agreements have something new.
pub fn tray_line(count: usize) -> String {
    format!("{count} new in Agreements")
}

/// The tray's picture with a mark in its corner: something is new.
pub fn marked(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    let mut out = rgba.to_vec();
    let radius = (width.min(height) as f32 * 0.22).max(3.0);
    let (cx, cy) = (width as f32 - radius - 0.5, radius + 0.5);
    for y in 0..height {
        for x in 0..width {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let far = (dx * dx + dy * dy).sqrt();
            let at = ((y * width + x) * 4) as usize;
            if at + 3 >= out.len() {
                continue;
            }
            if far <= radius {
                // The mark, with a thin clear ring around it so it reads on any picture.
                out[at..at + 4].copy_from_slice(&[0xE5, 0x48, 0x4D, 0xFF]);
            } else if far <= radius + 1.5 {
                out[at + 3] = 0;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: &str, who: &str) -> News {
        News { kind: kind.into(), who: who.into(), at: 5 }
    }

    #[test]
    fn news_is_kept_until_the_agreement_is_opened() {
        let dir = tempfile::tempdir().unwrap();
        let root = &Place::new(dir.path(), [7; 32]);
        add(root, "a", &[item("signed", "did:x"), item("signed", "did:x"), item("commented", "did:x")]);
        add(root, "b", &[item("arrived", "did:y")]);
        add(root, "c", &[]);
        assert_eq!(read(root).len(), 2);
        assert_eq!(read(root)["a"].len(), 2, "the same thing twice is once");
        assert_eq!(take(root, "a").len(), 2);
        assert!(take(root, "a").is_empty());
        assert_eq!(keep_only(root, &|key| key != "b").len(), 0);
        // No more than a count for one agreement.
        let many: Vec<News> = (0..PER_AGREEMENT as u64 + 9).map(|n| News { kind: "commented".into(), who: "did:x".into(), at: n }).collect();
        add(root, "d", &many);
        assert_eq!(read(root)["d"].len(), PER_AGREEMENT);

        // On disk it is sealed: nothing of it reads without the identity's key.
        let bytes = std::fs::read(path(dir.path())).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        // Only words too long to come up by chance: sealed bytes read as anything, a few letters among them.
        for word in ["did:x", "commented", "\"kind\""] {
            assert!(!text.contains(word), "{word} reads in the sealed file");
        }
        assert!(read(&Place::new(dir.path(), [8; 32])).is_empty(), "another key opens nothing");
        assert_eq!(read(root)["d"].len(), PER_AGREEMENT, "and a failed read loses nothing");
        // A plain file from an earlier build is removed, not read.
        std::fs::write(dir.path().join("agreements_news.json"), "{\"z\":[]}").unwrap();
        assert!(!read(root).contains_key("z"));
        assert!(!dir.path().join("agreements_news.json").exists());
    }

    #[test]
    fn a_notification_says_who_and_what_and_never_more() {
        let labels: std::collections::HashMap<String, String> = [("did:x".to_string(), "Ana (@ana)".to_string())].into_iter().collect();
        assert_eq!(says(&[item("commented", "did:x")], &labels).unwrap(), "Ana (@ana) commented on an agreement.");
        assert_eq!(says(&[item("commented", "did:x"), item("signed", "did:x")], &labels).unwrap(), "Ana (@ana) signed an agreement.");
        assert_eq!(says(&[item("signed", "did:x"), item("in_force", "")], &labels).unwrap(), "An agreement is now signed by everyone.");
        assert_eq!(says(&[item("asked_name", "did:z")], &labels).unwrap(), "Someone you have an agreement with asked you to sign with a different name.");
        assert_eq!(says(&[item("arrived", "did:x")], &labels).unwrap(), "Ana (@ana) sent you an agreement.");
        assert_eq!(says(&[item("request", "did:z")], &labels), None, "a stranger interrupts nobody");
        assert_eq!(says(&[], &labels), None);
    }

    #[test]
    fn the_tray_picture_is_marked_in_its_corner_only() {
        let plain = vec![10u8; 32 * 32 * 4];
        let with = marked(&plain, 32, 32);
        assert_eq!(with.len(), plain.len());
        assert_eq!(&with[(8 * 32 + 24) * 4..(8 * 32 + 24) * 4 + 4], &[0xE5, 0x48, 0x4D, 0xFF]);
        assert_eq!(&with[(28 * 32 + 4) * 4..(28 * 32 + 4) * 4 + 4], &[10, 10, 10, 10]);
    }
}
