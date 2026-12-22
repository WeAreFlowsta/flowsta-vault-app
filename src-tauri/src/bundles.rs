//! Which of the 0.7 app bundles an identity loads.
//!
//! The conductor keeps the compiled code of every bundle it loads until it
//! restarts, so each one costs memory for as long as the Vault runs. An
//! identity that has records on the older identity and signing bundles
//! needs them to read those records. An identity created on this version
//! has none: it loads the newest identity bundle and the newest signing
//! bundle, writes there from its first record, and never loads the older
//! ones.
//!
//! That is a fact about the identity, not about one device, so it is kept
//! beside the identity's files and handed to each device added to it
//! (`pairing::Handover`). A device that restores the identity from its
//! recovery phrase alone cannot know it and loads every bundle, which is
//! always safe. A Vault from before this version reads only the older
//! bundles: added to such an identity it finds nothing until it updates.
//!
//! Such a device learns the fact from the identity's other devices: each
//! says in its device record whether it loads the newest bundles alone.
//! When every other device of the identity says so, and this device has
//! nothing of its own left on the older bundles, it writes the fact
//! ([`learn`]). Its next start sets the older apps aside (disabled, their
//! records left where they are) and gives back the memory they held.
//!
//! Nothing here ever removes a bundle: an identity that loads the older
//! ones keeps them.

use crate::commands::AppState;
use crate::devices::DeviceRecord;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// In the identity root when the identity has no records on the older
/// bundles and never will.
const NEWEST_ONLY: &str = "bundles-newest";

/// Whether this identity loads the newest identity and signing bundles
/// alone.
pub(crate) fn newest_only(root: &Path) -> bool {
    root.join(NEWEST_ONLY).exists()
}

/// Write the fact, before the identity's first start on this device.
pub(crate) fn mark_newest_only(root: &Path) -> Result<(), String> {
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    std::fs::write(root.join(NEWEST_ONLY), b"").map_err(|e| format!("write {}: {}", NEWEST_ONLY, e))
}

/// Whether an identity created here starts on the newest bundles alone.
/// The matrix holds a new identity on an earlier signing DNA to test the
/// moves between them (debug builds only): such an identity is born as an
/// older Vault would have made it.
pub(crate) fn born_newest_only() -> bool {
    let held = std::env::var_os("VAULT_TEST_HOLD_V17").is_some() || std::env::var_os("VAULT_TEST_HOLD_V16").is_some() || std::env::var_os("VAULT_TEST_ALL_BUNDLES").is_some();
    !(cfg!(debug_assertions) && held)
}

/// The identity whose device here learned the fact and still owes one more
/// copy of identity 1.5 to 1.6 (the copy right after it learned did not go
/// through). Its conductor runs 1.5 until its next start.
static COPY_OWED: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);
static LEARNING: AtomicBool = AtomicBool::new(false);

pub(crate) fn copy_owed(root: &Path) -> bool {
    COPY_OWED.lock().unwrap().as_deref() == Some(root)
}

/// A copy went through, or the older apps were set aside: nothing more can
/// be copied.
pub(crate) fn copied_after_learning() {
    *COPY_OWED.lock().unwrap() = None;
}

/// Whether the identity's other devices all say it is on the newest
/// bundles alone. One that does not say so may be a Vault that reads and
/// writes the older bundles, so a single one keeps every bundle loaded
/// here; so does having no other device to ask. A removed device is not
/// asked.
fn others_say_newest_only(own_install_id: &str, devices: &[DeviceRecord]) -> bool {
    let mut others = devices.iter().filter(|d| d.removed_at.is_none() && d.install_id != own_install_id).peekable();
    others.peek().is_some() && others.all(|d| d.newest_bundles)
}

/// After a devices round: look, in the background, unless a look is going
/// or there is nothing to learn.
pub(crate) fn schedule_learn(state: Arc<AppState>) {
    if newest_only(&state.identity_root()) || !born_newest_only() {
        return;
    }
    if LEARNING.swap(true, Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        match learn(&state).await {
            Ok(true) => log::info!("[bundles] every other device of this identity is on the newest bundles alone and this one has nothing on the older ones: they are set aside at the conductor's next start"),
            Ok(false) => {}
            Err(e) => log::info!("[bundles] not looked at this round: {}", e.chars().take(160).collect::<String>()),
        }
        LEARNING.store(false, Ordering::SeqCst);
    });
}

/// Write the fact when it holds. Every condition is read again each time,
/// and anything that cannot be read leaves every bundle loaded.
async fn learn(state: &Arc<AppState>) -> Result<bool, String> {
    use crate::hc::Line;
    let root = state.identity_root();
    // Its records are on the 0.7 line, its own first round of the
    // identity's records is complete, its signing writes already go to
    // v1.7, and no removal made here waits to be published on identity 1.5.
    let ready = |root: &Path| {
        crate::hc::active_line(state) == Line::V07
            && crate::move_07::settled(root)
            && !crate::devices::setting_up_here(state)
            && crate::signing_v17::switched(root)
            && !crate::devices::removal_owed(root)
            // An identity that began as a web account has signatures the
            // older signing bundle is still to receive.
            && state.linked_web_agent_key.lock().unwrap().is_none()
            // Still the identity this look began with.
            && state.identity_root() == root
    };
    if !ready(&root) {
        return Ok(false);
    }
    let own = crate::paths::install_id(&state.data_dir).ok_or("no install id")?;
    if !others_say_newest_only(&own, &crate::devices::list(state).await?) {
        return Ok(false);
    }
    // Nothing this device signed sits on an older signing bundle.
    let v15 = crate::signing_v16::chain_of(state, &crate::signing_07::signing_app_id(Line::V07), "1.5").await?;
    let v16 = crate::signing_v16::chain_of(state, &crate::signing_v16::app_id(), "1.6").await?;
    if !v15.is_empty() || !v16.is_empty() {
        return Ok(false);
    }
    // What identity 1.5 holds of this identity is on 1.6 as of now, all
    // of it: a statement the copy had to leave keeps 1.5 loaded.
    let (_, left) = crate::identity_07::carry_to_v16(state).await?;
    if left > 0 {
        return Ok(false);
    }
    // Everything read again after the waits above: a removal made
    // meanwhile is published on 1.5 first, and the Vault may have been
    // locked or turned to another identity.
    if !ready(&root) {
        return Ok(false);
    }
    mark_newest_only(&root)?;
    // Once more, for a statement written on 1.5 between the copy above and
    // the line before this. The conductor runs 1.5 until its next start;
    // a copy that does not go through now is tried each round until then.
    if !matches!(crate::identity_07::carry_to_v16(state).await, Ok((_, 0))) {
        *COPY_OWED.lock().unwrap() = Some(root);
        crate::identity_07::carry_again();
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(install_id: &str, newest_bundles: bool, removed: bool) -> DeviceRecord {
        DeviceRecord {
            install_id: install_id.into(),
            conductor_key: String::new(),
            name: String::new(),
            platform: "linux".into(),
            vault_version: "2.0.0".into(),
            generation: "0.7".into(),
            added_at: 0,
            seen_at: 0,
            latest_change: 0,
            removed_at: removed.then_some(1),
            removed_by: None,
            setting_up: false,
            newest_bundles,
        }
    }

    #[test]
    fn a_device_learns_only_when_every_other_device_says_so() {
        let me = device("me", false, false);
        // Nobody to ask.
        assert!(!others_say_newest_only("me", &[]));
        assert!(!others_say_newest_only("me", &[me.clone()]));
        // What this device says of itself is not an answer.
        assert!(!others_say_newest_only("me", &[device("me", true, false)]));
        assert!(others_say_newest_only("me", &[me.clone(), device("a", true, false)]));
        // One device that does not say so may be writing the older bundles.
        assert!(!others_say_newest_only("me", &[me.clone(), device("a", true, false), device("b", false, false)]));
        // A removed device is not asked, either way.
        assert!(others_say_newest_only("me", &[me.clone(), device("a", true, false), device("b", false, true)]));
        assert!(!others_say_newest_only("me", &[me, device("a", true, true)]));
    }

    #[test]
    fn a_record_without_the_fact_reads_as_every_bundle() {
        let mut plain = serde_json::to_value(device("a", true, false)).unwrap();
        assert_eq!(plain["newest_bundles"], true);
        plain.as_object_mut().unwrap().remove("newest_bundles");
        assert!(!serde_json::from_value::<DeviceRecord>(plain).unwrap().newest_bundles);
        // An older Vault's record is written as it always was.
        assert!(serde_json::to_value(device("a", false, false)).unwrap().get("newest_bundles").is_none());
    }

    #[test]
    fn an_identity_loads_every_bundle_until_the_fact_is_written() {
        let dir = std::env::temp_dir().join(format!("vault-bundles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!newest_only(&dir), "no folder yet: every bundle");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!newest_only(&dir), "restored by phrase, or made before this version: every bundle");
        mark_newest_only(&dir).unwrap();
        assert!(newest_only(&dir));
        // Its writes go to the newest signing DNA from the first one, and
        // a read never waits for a bundle it does not load.
        assert!(crate::signing_v17::switched(&dir));
        assert_eq!(crate::signing_07::versions_read(&dir), (false, true));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
