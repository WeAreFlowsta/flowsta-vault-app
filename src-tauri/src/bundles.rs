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
//! Nothing here ever removes a bundle: an identity that loads the older
//! ones keeps them.

use std::path::Path;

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

#[cfg(test)]
mod tests {
    use super::*;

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
