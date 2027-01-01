//! The Vault's own activity log: what happened here, in the order it
//! happened, for the Overview and the Activity page. Kept as a small local
//! file, encrypted (`at_rest.rs`); `activity_sync.rs` carries the lines to the
//! identity's other devices and shows theirs here.
//!
//! Signatures, backups and app links are NOT logged: the feed already
//! derives them from their own records (the signing network, backup stats,
//! the linked-apps store), which predate this log. Everything that had no
//! record of its own goes here: sign-ins, email grants, remembered sites,
//! unlinks, the email and password changes, identity setup.

use serde::{Deserialize, Serialize};
use std::sync::Mutex;

#[allow(unused_imports)]
pub use crate::paths::ACTIVITY_FILE;
/// Newest entries kept; older ones fall off the end.
const CAP: usize = 500;

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct ActivityEvent {
    /// Unix seconds.
    pub at: i64,
    /// Machine kind: sign_in, relay_approved, email_shared, email_unshared,
    /// site_remembered, site_forgotten, app_unlinked, email_changed,
    /// password_changed, identity_created, identity_restored.
    pub kind: String,
    /// One line, past tense, as shown to the person.
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_name: Option<String>,
    /// The device it happened on, when it was not this one (name and install id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install: Option<String>,
}

pub struct ActivityLog {
    /// Identity root the log persists under; switched by a relocation.
    data_dir: Mutex<std::path::PathBuf>,
    events: Mutex<Vec<ActivityEvent>>,
    /// Lines the file does not have yet: recorded before the first unlock.
    unsaved: Mutex<Vec<ActivityEvent>>,
    /// Whether `events` holds the file's own lines. Until then nothing is
    /// written over them.
    file_read: Mutex<bool>,
    /// Set once the Tauri app exists, so a new entry can nudge open pages.
    app_handle: Mutex<Option<tauri::AppHandle>>,
}

impl ActivityLog {
    /// The log of the identity under this root; empty until it is unlocked.
    pub fn load(data_dir: &std::path::Path) -> Self {
        let log = Self { data_dir: Mutex::new(data_dir.to_path_buf()), events: Mutex::new(Vec::new()), unsaved: Mutex::new(Vec::new()), file_read: Mutex::new(false), app_handle: Mutex::new(None) };
        log.set_root(data_dir);
        log
    }

    /// Forget every entry (full erase); the file is removed by the caller.
    pub fn clear(&self) {
        self.unsaved.lock().unwrap().clear();
        self.events.lock().unwrap().clear();
    }

    /// The same identity's files are in another folder now: the lines not
    /// saved yet go along.
    pub fn folder_moved(&self, root: &std::path::Path) {
        *self.data_dir.lock().unwrap() = root.to_path_buf();
        self.set_root(root);
    }

    /// Point the log at a new identity root and take up THAT root's
    /// entries. The activity log is per identity: on a relocation the file
    /// moved with the identity, and on a switch (1.5.0) the other root has
    /// its own file. Keeping the old entries in memory wrote identity A's
    /// activity into identity B's file (seen 2026-09-29: both identities
    /// showed two "identity_created" lines after one switch).
    ///
    /// Called again for the same root once it is unlocked: lines recorded
    /// before that are added to the ones on the disk.
    pub fn set_root(&self, root: &std::path::Path) {
        let mut data_dir = self.data_dir.lock().unwrap();
        let mut unsaved = self.unsaved.lock().unwrap();
        if data_dir.as_path() != root {
            unsaved.clear();
            *data_dir = root.to_path_buf();
        }
        let open = crate::at_rest::is_open(root);
        let mut events: Vec<ActivityEvent> = crate::at_rest::read(root, ACTIVITY_FILE);
        *self.file_read.lock().unwrap() = open;
        events.extend(unsaved.iter().cloned());
        events.sort_by_key(|e| e.at);
        let too_many = events.len().saturating_sub(CAP);
        events.drain(..too_many);
        if !unsaved.is_empty() && crate::at_rest::write(root, ACTIVITY_FILE, &events).is_ok() {
            unsaved.clear();
        }
        *self.events.lock().unwrap() = events;
    }

    pub fn attach(&self, handle: tauri::AppHandle) {
        *self.app_handle.lock().unwrap() = Some(handle);
    }

    /// Append one entry (now), persist, and tell the UI.
    pub fn record(&self, kind: &str, label: impl Into<String>, detail: Option<String>, origin: Option<String>, app_name: Option<String>) {
        let event = ActivityEvent {
            at: crate::ipc_server::unix_now() as i64,
            kind: kind.to_string(),
            label: label.into(),
            detail,
            origin,
            app_name,
            device: None,
            install: None,
        };
        {
            let data_dir = self.data_dir.lock().unwrap();
            let mut unsaved = self.unsaved.lock().unwrap();
            let mut events = self.events.lock().unwrap();
            events.push(event.clone());
            let too_many = events.len().saturating_sub(CAP);
            events.drain(..too_many);
            let read = *self.file_read.lock().unwrap();
            let written = if read { crate::at_rest::write(&data_dir, ACTIVITY_FILE, &*events) } else { Err("not read since the Vault started".into()) };
            match written {
                Ok(()) => unsaved.clear(),
                Err(e) => {
                    log::info!("activity: a line waits to be saved ({})", e);
                    unsaved.push(event.clone());
                }
            }
        }
        if let Some(h) = self.app_handle.lock().unwrap().as_ref() {
            use tauri::Emitter;
            let _ = h.emit("activity-recorded", serde_json::json!({ "kind": event.kind }));
        }
    }

    /// Newest first.
    pub fn recent(&self, limit: usize) -> Vec<ActivityEvent> {
        let events = self.events.lock().unwrap();
        events.iter().rev().take(limit).cloned().collect()
    }

    pub fn kinds_newest_first(&self, limit: usize) -> Vec<String> {
        self.recent(limit).into_iter().map(|e| e.kind).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_root_takes_up_that_roots_entries_and_never_carries_the_old_ones() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        crate::at_rest::open_for_test(&a);
        crate::at_rest::open_for_test(&b);
        let log = ActivityLog::load(&a);
        log.record("identity_created", "A created", None, None, None);
        log.set_root(&b);
        assert!(log.recent(10).is_empty(), "B starts with its own (empty) log");
        log.record("identity_created", "B created", None, None, None);
        log.set_root(&a);
        let kinds_a = log.kinds_newest_first(10);
        assert_eq!(kinds_a, vec!["identity_created".to_string()], "A has exactly its one entry");
        assert_eq!(log.recent(1)[0].label, "A created");
        let on_disk_b: Vec<ActivityEvent> = crate::at_rest::read(&b, ACTIVITY_FILE);
        assert_eq!(on_disk_b.len(), 1);
        assert_eq!(on_disk_b[0].label, "B created", "B's file holds only B's entry");
    }

    #[test]
    fn keeps_newest_within_cap_and_survives_reload() {
        let dir = tempfile::tempdir().unwrap();
        crate::at_rest::open_for_test(dir.path());
        let log = ActivityLog::load(dir.path());
        for i in 0..(CAP + 20) {
            log.record("sign_in", format!("Signed in #{}", i), None, None, None);
        }
        let recent = log.recent(3);
        assert_eq!(recent.len(), 3);
        assert_eq!(recent[0].label, format!("Signed in #{}", CAP + 19));
        let reloaded = ActivityLog::load(dir.path());
        assert_eq!(reloaded.recent(1000).len(), CAP);
        assert_eq!(reloaded.recent(1)[0].label, format!("Signed in #{}", CAP + 19));
    }

    #[test]
    fn corrupt_file_starts_empty() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(ACTIVITY_FILE), b"{not json").unwrap();
        crate::at_rest::open_for_test(dir.path());
        let log = ActivityLog::load(dir.path());
        assert!(log.recent(10).is_empty());
    }

    #[test]
    fn lines_from_before_the_unlock_are_added_to_the_ones_on_the_disk() {
        let dir = tempfile::tempdir().unwrap();
        crate::at_rest::open_for_test(dir.path());
        ActivityLog::load(dir.path()).record("sign_in", "yesterday", None, None, None);
        crate::at_rest::close(dir.path());

        let log = ActivityLog::load(dir.path());
        assert!(log.recent(10).is_empty(), "not known while locked");
        log.record("sign_in", "before the unlock", None, None, None);
        crate::at_rest::open_for_test(dir.path());
        log.set_root(dir.path());
        log.record("sign_in", "after it", None, None, None);
        let labels = |log: &ActivityLog| log.recent(10).into_iter().map(|e| e.label).collect::<Vec<_>>();
        assert_eq!(labels(&log), ["after it", "before the unlock", "yesterday"]);
        assert_eq!(labels(&ActivityLog::load(dir.path())), labels(&log));

        // Between the key and the reading of the file, nothing is written over it.
        crate::at_rest::close(dir.path());
        let early = ActivityLog::load(dir.path());
        crate::at_rest::open_for_test(dir.path());
        early.record("sign_in", "in between", None, None, None);
        assert_eq!(labels(&ActivityLog::load(dir.path())).len(), 3);
        early.set_root(dir.path());
        assert_eq!(labels(&early), ["in between", "after it", "before the unlock", "yesterday"]);
        assert_eq!(labels(&ActivityLog::load(dir.path())).len(), 4);
        log.set_root(dir.path());

        // Its folder moves: what was not saved goes along.
        crate::at_rest::close(dir.path());
        let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let moving = ActivityLog::load(from.path());
        moving.record("sign_in", "before the move", None, None, None);
        moving.folder_moved(to.path());
        crate::at_rest::open_for_test(to.path());
        moving.set_root(to.path());
        assert_eq!(labels(&ActivityLog::load(to.path())), ["before the move"]);

        // Another identity's log never takes them over.
        crate::at_rest::close(dir.path());
        log.record("sign_in", "lost with the switch", None, None, None);
        let other = tempfile::tempdir().unwrap();
        crate::at_rest::open_for_test(other.path());
        log.set_root(other.path());
        assert!(log.recent(10).is_empty());
    }
}
