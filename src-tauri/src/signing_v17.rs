//! Signing v1.7 on the 0.7 line: the move to it from whichever signing DNA
//! this device writes on, in one step. A device whose writes are on v1.6
//! carries its v1.6 records (each as v1.6 holds it, a carried copy with the
//! proof inside it); a device still on v1.5, whose records may themselves
//! be copies from v1.4 on the 0.6 line, carries those straight to v1.7 with
//! no stop at v1.6. Its writes go to v1.7 once a pass leaves nothing.
//!
//! The carry calls, the originals and the chain reading are `signing_v16`'s:
//! v1.7 takes the same inputs, and adds "1.6" to where an original may
//! come from.

use crate::commands::AppState;
use crate::hc::{AppClient, Line};
use crate::signing_v16::{self as v16, ChainRecord, Mine, PassReport, REVOCATION_ENTRY, SIGNATURE_ENTRY, THUMBNAIL_ENTRY};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The signing v1.7 app on the 0.7 conductor.
pub(crate) fn app_id() -> String {
    crate::dna::make_app_id("signing", crate::dna::BUNDLED_SIGNING_VERSION_V17)
}

/// In the identity root once a pass has carried everything this device
/// wrote before v1.7: from then on its writes go to v1.7.
const SWITCHED: &str = "signing-v17";

/// Whether this device's writes go to v1.7: once a pass has carried what
/// it wrote before, and from the first write for an identity that loads
/// no earlier signing bundle (`bundles`).
pub(crate) fn switched(root: &Path) -> bool {
    root.join(SWITCHED).exists() || crate::bundles::newest_only(root)
}

/// The v1.7 cell's app client, with its role.
pub(crate) async fn client(state: &Arc<AppState>) -> Result<(AppClient, String), String> {
    let (admin_port, app_port) = crate::hc::line_ports(state, Line::V07)?;
    let (ws, role) = crate::hc::connect_app_07(state, admin_port, app_port, &app_id(), "flowsta_signing").await?;
    Ok((AppClient::V07(ws), role))
}

/// The signing v1.7 app's label in the app's JSON.
pub(crate) fn label() -> String {
    format!("{}@{}", app_id(), Line::V07.generation())
}

static RUNNING: AtomicBool = AtomicBool::new(false);
/// A test lets go of the hold without restarting the instance.
static HOLD_RELEASED: AtomicBool = AtomicBool::new(false);
pub(crate) fn release_test_hold() {
    HOLD_RELEASED.store(true, Ordering::SeqCst);
}

/// A pass in the background unless one is running or the move is done.
pub(crate) fn schedule(state: Arc<AppState>) {
    // The matrix holds the pass to write on an earlier DNA first (debug
    // builds only): `VAULT_TEST_HOLD_V17`, and `VAULT_TEST_HOLD_V16`, whose
    // runs go to v1.6 by their own release and stay there until this one.
    let held = std::env::var_os("VAULT_TEST_HOLD_V17").is_some() || std::env::var_os("VAULT_TEST_HOLD_V16").is_some();
    if cfg!(debug_assertions) && held && !HOLD_RELEASED.load(Ordering::SeqCst) {
        return;
    }
    if switched(&state.identity_root()) || RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        match pass(&state).await {
            Ok(r) if r.carried + r.waiting + r.failed > 0 || r.switched => log::info!(
                "[signing 1.7] {} carried, {} already there, {}{} failed{}",
                r.carried,
                r.already,
                if r.waiting > 0 { format!("{} for the next round (the network did not answer in time), ", r.waiting) } else { String::new() },
                r.failed,
                if r.switched { "; writes go to 1.7 from now" } else { "" }
            ),
            Ok(_) => {}
            Err(e) => log::info!("[signing 1.7] not moved this round: {}", e),
        }
        RUNNING.store(false, Ordering::SeqCst);
    });
}

/// Where this device's records are carried from: "1.6" once its writes
/// went there (everything it wrote on v1.5 is on v1.6 as copies), "1.5"
/// until then (everything it has is there, copies from v1.4 included).
pub(crate) fn source(root: &Path) -> &'static str {
    if v16::switched(root) {
        "1.6"
    } else {
        "1.5"
    }
}

async fn chain(state: &Arc<AppState>, from: &str) -> Result<Vec<ChainRecord>, String> {
    match from {
        "1.6" => v16::chain_of(state, &v16::app_id(), "1.6").await,
        _ => v16::chain_of(state, &crate::signing_07::signing_app_id(Line::V07), "1.5").await,
    }
}

/// One pass: every record this device wrote on the DNA it writes on,
/// carried to v1.7 with its original (idempotent by the original's hash).
/// Writes switch to v1.7 once a pass leaves nothing and nothing was written
/// meanwhile; a device still on v1.5 also waits for the move to 0.7 and the
/// web-era carry, as the move to v1.6 did.
pub(crate) async fn pass(state: &Arc<AppState>) -> Result<PassReport, String> {
    let root = state.identity_root();
    let from = source(&root);
    let records = chain(state, from).await?;
    let (target, role) = client(state).await?;
    let mut report = carry(&target, &role, &v16::mine_of(&records)?, from).await?;
    let ready = from == "1.6" || (crate::move_07::moved(&root) && crate::move_07::marker(&root).map(|m| m.web_era_carried).unwrap_or(true));
    if report.failed == 0 && report.waiting == 0 && ready {
        // Something signed while the pass ran is carried by the next one.
        if chain(state, from).await?.len() == records.len() && source(&root) == from {
            std::fs::write(root.join(SWITCHED), b"").map_err(|e| format!("write {}: {}", SWITCHED, e))?;
            report.switched = true;
        }
    }
    Ok(report)
}

/// The original a record is carried with, and the hash its copy is found
/// under on v1.7. From v1.6 a record is its own original, copy or not.
/// From v1.5 a native record is its own, and a copy from v1.4 brings the
/// v1.4 record it holds.
fn original_of(m: &Mine, from: &str, v14_signature: Option<&[u8]>) -> Result<Option<v16::Original>, String> {
    if from == "1.5" && m.carried {
        v16::from_v15_copy(&m.entry, v14_signature)
    } else {
        Ok(Some(m.native.clone()))
    }
}

/// Carries chain records to the v1.7 cell, signatures first, then each
/// signature's revocations and its latest thumbnail.
pub(crate) async fn carry(target: &AppClient, role: &str, mine: &[Mine], from: &str) -> Result<PassReport, String> {
    let mut report = PassReport::default();
    // The source's signature hash -> the hash its copy is carried under.
    let mut key_of: std::collections::HashMap<Vec<u8>, Vec<u8>> = std::collections::HashMap::new();
    let mut waiting_sigs: std::collections::HashSet<Vec<u8>> = std::collections::HashSet::new();
    for m in mine.iter().filter(|m| m.kind == SIGNATURE_ENTRY) {
        let original = match original_of(m, from, None) {
            Ok(Some(o)) => o,
            Ok(None) => {
                report.failed += 1;
                continue;
            }
            Err(e) => {
                report.failed += 1;
                log::info!("[signing 1.7] a signature's original not rebuilt: {}", e);
                continue;
            }
        };
        let key = original.action_hash.get_raw_39().to_vec();
        if crate::signing_07::carried(target, role, &key).await?.is_some() {
            report.already += 1;
        } else {
            // What the copy says: the original's fields, without the proof a v1.6 copy holds.
            let done = match v16::fields_without_proof(&original.entry) {
                Ok(fields) => v16::carry_signature_as(target, role, &fields, &original).await,
                Err(e) => Err(e),
            };
            match done {
                Ok(_) => report.carried += 1,
                Err(e) if v16::network_wait(&e) => {
                    report.waiting += 1;
                    waiting_sigs.insert(m.hash.clone());
                    log::info!("[signing 1.7] a signature waits for the next round: {}", e);
                    continue;
                }
                Err(e) => {
                    report.failed += 1;
                    log::info!("[signing 1.7] a signature not carried: {}", e);
                    continue;
                }
            }
        }
        key_of.insert(m.hash.clone(), key);
    }
    let mut latest_thumb: std::collections::HashMap<Vec<u8>, &Mine> = std::collections::HashMap::new();
    for m in mine.iter().filter(|m| m.kind == THUMBNAIL_ENTRY) {
        let Some(sig) = v16::names(&m.entry) else { continue };
        if latest_thumb.get(&sig).map(|t| t.timestamp < m.timestamp).unwrap_or(true) {
            latest_thumb.insert(sig, m);
        }
    }
    let children = mine.iter().filter(|m| m.kind == REVOCATION_ENTRY).chain(latest_thumb.values().copied());
    for m in children {
        let Some(named) = v16::names(&m.entry) else {
            report.failed += 1;
            continue;
        };
        let Some(key) = key_of.get(&named).cloned() else {
            // The signature it names is not this device's own (another
            // device's, read from the network): found by its hash if it
            // has been carried, and left for a later round if not.
            match crate::signing_07::carried(target, role, &named).await? {
                Some(_) => key_of.insert(named.clone(), named.clone()),
                None => {
                    if waiting_sigs.contains(&named) { report.waiting += 1 } else { report.failed += 1 }
                    continue;
                }
            };
            carry_child(target, role, m, from, &named, &mut report).await?;
            continue;
        };
        carry_child(target, role, m, from, &key, &mut report).await?;
    }
    Ok(report)
}

async fn carry_child(target: &AppClient, role: &str, m: &Mine, from: &str, key: &[u8], report: &mut PassReport) -> Result<(), String> {
    let original = match original_of(m, from, Some(key)) {
        Ok(Some(o)) => o,
        Ok(None) => {
            report.failed += 1;
            return Ok(());
        }
        Err(e) => {
            report.failed += 1;
            log::info!("[signing 1.7] an original not rebuilt: {}", e);
            return Ok(());
        }
    };
    if crate::signing_07::carried(target, role, original.action_hash.get_raw_39()).await?.is_some() {
        report.already += 1;
        return Ok(());
    }
    let Some(here) = crate::signing_07::carried(target, role, key).await? else {
        report.failed += 1;
        return Ok(());
    };
    let done = if m.kind == REVOCATION_ENTRY { v16::carry_revocation(target, role, &here, &original).await } else { v16::carry_thumbnail(target, role, &here, &original).await };
    match done {
        Ok(_) => report.carried += 1,
        Err(e) if v16::network_wait(&e) => {
            report.waiting += 1;
            log::info!("[signing 1.7] a revocation or thumbnail waits for the next round: {}", e)
        }
        Err(e) => {
            report.failed += 1;
            log::info!("[signing 1.7] a revocation or thumbnail not carried: {}", e)
        }
    }
    Ok(())
}

/// The signing records an install kept of the cells it ran as the
/// identity's key (`own_key`), carried into this device's v1.7 cell under
/// its own key: the records of the DNA it wrote on before v1.7, as a pass
/// carries them; then what its v1.7 cell held, the copies by the original
/// each holds, and what was signed on v1.7 itself signed again by this
/// device (v1.7 takes no v1.7 original). Both always, whichever DNA this
/// device writes on by now: a record that went both ways names one
/// original, and is carried once. Idempotent by the original's hash.
pub(crate) async fn carry_kept(state: &Arc<AppState>, kept: &[ChainRecord]) -> Result<v16::KeptReport, String> {
    let from = source(&state.identity_root());
    let (target, role) = client(state).await?;
    let of: Vec<ChainRecord> = kept.iter().filter(|r| r.cell == from).cloned().collect();
    let r = carry(&target, &role, &v16::mine_of(&of)?, from).await?;
    let mut report = v16::KeptReport { carried: r.carried, already: r.already, waiting: r.waiting, failed: r.failed, ..Default::default() };
    v16::carry_kept_copies(&target, &role, "1.7", kept, &mut report).await?;
    v16::sign_kept_natives_again_on(state, &target, &role, &app_id(), "1.7", kept, &mut report).await?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_carries_from_the_dna_it_writes_on() {
        let dir = std::env::temp_dir().join(format!("flowsta-v17-source-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Never moved to v1.6: straight from v1.5, with no stop on the way.
        assert_eq!(source(&dir), "1.5");
        assert!(!switched(&dir));
        std::fs::write(dir.join("signing-v16"), b"").unwrap();
        assert_eq!(source(&dir), "1.6");
        std::fs::write(dir.join(SWITCHED), b"").unwrap();
        assert!(switched(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
