//! What the log says of a site, an app, a device or a person: a mark in
//! place of the name. The log is a plain file any program on the account
//! can read, and people send it with a report. Within one run of the Vault
//! the same name has the same mark, so what happened can still be followed;
//! the key behind it is made anew at each start and kept nowhere, so a mark
//! cannot be turned back by trying names.

use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::Sha256;
use std::path::Path;
use std::sync::LazyLock;

static KEY: LazyLock<[u8; 32]> = LazyLock::new(|| {
    let mut key = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut key);
    key
});

/// Eight letters and digits that stand for `text`. Flowsta's own pages and
/// the `flowsta` tool are named: everybody has those.
pub fn mark(text: &str) -> String {
    let flowsta = url::Url::parse(text).is_ok_and(|url| url.scheme() == "https" && url.host_str().is_some_and(|host| host == "flowsta.com" || host.ends_with(".flowsta.com")));
    if flowsta || text == crate::programs::TOOL_ORIGIN || text == "-" {
        return text.to_string();
    }
    let Ok(mut mac) = <Hmac<Sha256> as Mac>::new_from_slice(&KEY[..]) else { return "?".into() };
    mac.update(text.as_bytes());
    format!("#{}", hex::encode(&mac.finalize().into_bytes()[..4]))
}

/// The logs of the versions that still named them go, once: the finished
/// ones are removed, the one being written is emptied.
pub fn clear_from_before(logs: &Path, device_root: &Path) {
    let done = crate::paths::logs_cleared_path(device_root);
    if done.exists() {
        return;
    }
    for path in std::fs::read_dir(logs).into_iter().flatten().flatten().map(|file| file.path()).filter(|path| path.extension().is_some_and(|end| end == "log")) {
        // "Flowsta Vault_2026-10-12_23-47-52.log" is a finished one.
        let finished = path.file_stem().and_then(|name| name.to_str()).is_some_and(|name| name.contains("_20"));
        let gone = if finished { std::fs::remove_file(&path) } else { std::fs::OpenOptions::new().write(true).truncate(true).open(&path).map(|_| ()) };
        if gone.is_err() {
            // Tried again at the next start.
            return;
        }
    }
    let _ = std::fs::write(done, b"1");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_is_the_same_for_the_same_name_and_says_nothing_of_it() {
        let site = mark("https://polls.example");
        assert_eq!(site, mark("https://polls.example"));
        assert_ne!(site, mark("https://other.example"));
        assert!(site.len() == 9 && !site.contains("polls"));
        assert_eq!(mark("https://login.flowsta.com"), "https://login.flowsta.com");
        assert_ne!(mark("https://flowsta.com.evil.example"), "https://flowsta.com.evil.example");
    }

    #[test]
    fn the_logs_from_before_go_once() {
        let (logs, root) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (now, old) = (logs.path().join("Flowsta Vault.log"), logs.path().join("Flowsta Vault_2026-10-12_23-47-52.log"));
        std::fs::write(&now, "https://polls.example").unwrap();
        std::fs::write(&old, "https://polls.example").unwrap();
        std::fs::write(logs.path().join("other.txt"), "x").unwrap();
        clear_from_before(logs.path(), root.path());
        assert_eq!(std::fs::read(&now).unwrap(), b"");
        assert!(!old.exists() && logs.path().join("other.txt").exists());
        std::fs::write(&now, "kept").unwrap();
        clear_from_before(logs.path(), root.path());
        assert_eq!(std::fs::read(&now).unwrap(), b"kept");
    }
}
