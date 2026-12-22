//! The signing cell on either line, and the signing side of the move.
//!
//! The 0.6 line's signing cell (v1.4) is written and read by the code in
//! `commands.rs` as it always was. This module adds the 0.7 line's cell
//! (v1.5): the same writes (`create_signature`, `revoke_signature`,
//! `set_thumbnail`) and reads (`get_my_signatures` with its revocation and
//! thumbnail enrichment), plus the carries that move a person's own
//! records from v1.4 to v1.5 (`carry_signature` / `carry_revocation` /
//! `carry_thumbnail`, idempotent by the old action hash - R1 in
//! `planning/HOLOCHAIN_0.7_UPGRADE.md`).
//!
//! A carried record is byte-identical to the v1.4 record (its `supersedes`
//! still names the v1.4 hash); the view the Vault shows re-points that
//! chain at read time (`merge_own`), so provenance stays exact on the
//! network and the history reads right in the app.

use crate::commands::AppState;
use crate::hc::{AppClient, Line, RecordView};
use holochain_types::prelude::{ActionHash, AgentPubKey};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The bundled signing app on each line.
pub fn signing_app_id(line: Line) -> String {
    match line {
        Line::V06 => crate::dna::make_app_id("signing", crate::dna::BUNDLED_SIGNING_VERSION),
        Line::V07 => crate::dna::make_app_id("signing", crate::dna::BUNDLED_SIGNING_VERSION_07),
    }
}

/// The `signing_app_id` a record carries in the app's JSON, naming the line.
pub fn signing_app_label(line: Line) -> String {
    match line {
        Line::V06 => signing_app_id(line),
        Line::V07 => format!("{}@{}", signing_app_id(line), line.generation()),
    }
}

/// The signing cell's app client on one line, with the role name.
pub(crate) async fn signing_client(state: &Arc<AppState>, line: Line) -> Result<(AppClient, String), String> {
    match line {
        Line::V06 => {
            use holochain_client::AdminWebsocket;
            let (admin_port, app_port) = crate::hc::line_ports(state, line)?;
            let admin_ws = AdminWebsocket::connect(format!("localhost:{}", admin_port), Some(crate::conductor::node_origin()))
                .await
                .map_err(|e| format!("Admin WS: {}", e))?;
            crate::dna::ensure_apps_enabled(&admin_ws, state).await;
            let apps = admin_ws.list_apps(None).await.map_err(|e| format!("list_apps: {}", e))?;
            let app_id = signing_app_id(line);
            let app = apps.iter().find(|a| a.installed_app_id == app_id).ok_or_else(|| format!("{} is not installed", app_id))?;
            let (ws, role) = crate::commands::connect_signing_app_ws(state, &admin_ws, app_port, app)
                .await
                .ok_or_else(|| format!("connect_signing_app_ws failed for {}", app.installed_app_id))?;
            Ok((AppClient::V06(ws), role))
        }
        Line::V07 => {
            let (admin_port, app_port) = crate::hc::line_ports(state, line)?;
            // Right after an unlock the 0.7 cells can still be starting:
            // `connect_app_07` waits for them with every other 0.7 caller.
            let (ws, role) = crate::hc::connect_app_07(state, admin_port, app_port, &signing_app_id(line), "flowsta_signing").await?;
            Ok((AppClient::V07(ws), role))
        }
    }
}

fn mp<T: Serialize>(v: &T) -> Result<Vec<u8>, String> {
    rmp_serde::to_vec_named(v).map_err(|e| format!("MessagePack: {}", e))
}

/// Retry a committing call on the failures that mean "not committed":
/// a moved chain head, a cell not running yet. Timeouts are not retried -
/// an ambiguous commit retried blindly could publish twice.
async fn committing<F, Fut>(what: &str, mut call: F) -> Result<Vec<u8>, String>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<Vec<u8>, crate::hc::ZomeCallError>>,
{
    use crate::hc::ZomeErrorKind as K;
    let mut last_err = None;
    for attempt in 1..=3u32 {
        match call().await {
            Ok(r) => return Ok(r),
            Err(e) => {
                log::warn!("{} attempt {}/3 failed (0.7): {}", what, attempt, e);
                let retriable = matches!(e.kind, K::ChainHeadMoved | K::CellNotRunning);
                let gap = if e.kind == K::CellNotRunning { 5 } else { 2 };
                last_err = Some(e);
                if !retriable || attempt == 3 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_secs(gap)).await;
            }
        }
    }
    Err(last_err.map(|e| e.to_string()).unwrap_or_default())
}

fn action_hash_hex(bytes: &[u8]) -> Result<String, String> {
    let h: ActionHash = rmp_serde::from_slice(bytes).map_err(|e| format!("Failed to decode ActionHash from zome result: {}", e))?;
    Ok(hex::encode(h.get_raw_39()))
}

// ── Writes on the 0.7 line ──────────────────────────────────────────────

/// Where this device's 0.7 signing writes go: v1.7 once what it wrote
/// before is carried there (`signing_v17`); until then v1.6 if it had moved
/// there (`signing_v16`), else v1.5.
async fn write_client(state: &Arc<AppState>) -> Result<(AppClient, String), String> {
    if crate::signing_v17::switched(&state.identity_root()) {
        crate::signing_v17::client(state).await
    } else if crate::signing_v16::switched(&state.identity_root()) {
        crate::signing_v16::client(state).await
    } else {
        signing_client(state, Line::V07).await
    }
}

/// `create_signature` on the 0.7 cell: `payload_mp` is the msgpack of the
/// same `SignatureRecord` shape the 0.6 write sends (v1.5 adds only the
/// optional `carried_from`, absent on a native record).
pub(crate) async fn create_signature(state: &Arc<AppState>, payload_mp: Vec<u8>) -> Result<String, String> {
    let (client, role) = write_client(state).await?;
    let result = committing("create_signature", || client.call(&role, "signing", "create_signature", payload_mp.clone())).await?;
    let hex = action_hash_hex(&result)?;
    log::info!("Signature committed on the 0.7 line, action_hash: {}", hex);
    crate::device_registry::shown_publicly(state);
    Ok(hex)
}

pub(crate) async fn revoke_signature(state: &Arc<AppState>, action_hash_39: Vec<u8>, reason: Option<String>) -> Result<String, String> {
    #[derive(Serialize)]
    struct RevokeInput {
        signature_action: ActionHash,
        reason: Option<String>,
    }
    let payload = mp(&RevokeInput { signature_action: ActionHash::from_raw_39(action_hash_39), reason })?;
    let (client, role) = write_client(state).await?;
    let result = committing("revoke_signature", || client.call(&role, "signing", "revoke_signature", payload.clone())).await?;
    let hex = hex::encode(&result);
    log::info!("Signature revoked on the 0.7 line, revocation_hash: {}", hex);
    Ok(hex)
}

pub(crate) async fn set_thumbnail(state: &Arc<AppState>, action_hash_39: Vec<u8>, thumbnail: String) -> Result<String, String> {
    #[derive(Serialize)]
    struct SetThumbnailInput {
        signature_action: ActionHash,
        thumbnail: String,
    }
    let payload = mp(&SetThumbnailInput { signature_action: ActionHash::from_raw_39(action_hash_39), thumbnail })?;
    let (client, role) = write_client(state).await?;
    let result = committing("set_thumbnail", || client.call(&role, "signing", "set_thumbnail", payload.clone())).await?;
    Ok(hex::encode(&result))
}

// ── Reads ───────────────────────────────────────────────────────────────

/// Whether 64 bytes are the named signer's signature over the file hash.
/// The network's rules check this when a signature record is written; a
/// record read from someone else's conductor is checked again here, so
/// that what is listed as signed by a key never rests on the rules alone.
pub(crate) fn signature_stands(file_hash: &[u8], signature: &[u8], signer: &AgentPubKey) -> bool {
    let Ok(key) = <[u8; 32]>::try_from(signer.get_raw_32()) else { return false };
    let (Ok(key), Ok(signature)) = (ed25519_dalek::VerifyingKey::from_bytes(&key), ed25519_dalek::Signature::from_slice(signature)) else { return false };
    file_hash.len() == 32 && key.verify_strict(file_hash, &signature).is_ok()
}

/// A signing record's entry as the Vault reads it, on either line.
#[derive(Deserialize, Debug)]
pub(crate) struct SignatureEntry {
    pub file_hash: Vec<u8>,
    pub signature: Vec<u8>,
    pub signer: AgentPubKey,
    pub signed_at: i64,
    pub intent: Option<String>,
    pub ai_generation: Option<String>,
    pub content_rights: Option<serde_json::Value>,
    pub integrity_report: Option<serde_json::Value>,
    pub perceptual_hash: Option<serde_json::Value>,
    #[serde(default)]
    pub supersedes: Option<Vec<u8>>,
    #[serde(default)]
    pub expires_at: Option<i64>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub comment: Option<String>,
    /// v1.5: set on a record carried from the previous network.
    #[serde(default)]
    pub carried_from: Option<CarriedFromEntry>,
}

#[derive(Deserialize, Debug)]
pub(crate) struct CarriedFromEntry {
    pub original_author: AgentPubKey,
    pub original_timestamp: i64,
    pub original_action_hash: Vec<u8>,
    #[serde(default)]
    pub original_signed_action: Option<Vec<u8>>,
    pub witness: AgentPubKey,
}

#[derive(Deserialize)]
struct RevocationEntry {
    revoked_at: i64,
    reason: Option<String>,
}

#[derive(Deserialize)]
struct ThumbnailEntry {
    thumbnail: String,
    #[serde(default)]
    updated_at: i64,
}

/// Enrichment calls are DHT-bound; a cold network must not hold the list.
const ENRICH_WAIT: std::time::Duration = std::time::Duration::from_secs(15);

async fn revocation_of(client: &AppClient, role: &str, hash: &ActionHash) -> (bool, Option<i64>, Option<String>) {
    let Ok(payload) = mp(hash) else { return (false, None, None) };
    let call = client.call(role, "signing", "get_own_revocations_for_signature", payload);
    let bytes = match tokio::time::timeout(ENRICH_WAIT, call).await {
        Ok(Ok(b)) => b,
        Ok(Err(e)) => {
            log::warn!("revocation lookup failed for {} ({}): {}", hash, client.line(), e);
            return (false, None, None);
        }
        Err(_) => return (false, None, None),
    };
    let records = match crate::hc::records(client.line(), &bytes) {
        Ok(r) => r,
        Err(e) => {
            log::warn!("revocation records decode failed for {}: {}", hash, e);
            return (false, None, None);
        }
    };
    let Some(first) = records.first() else { return (false, None, None) };
    match first.entry_as::<RevocationEntry>() {
        Ok(rev) => (true, Some(rev.revoked_at), rev.reason),
        Err(_) => (true, None, None),
    }
}

async fn thumbnail_of(client: &AppClient, role: &str, hash: &ActionHash) -> Option<String> {
    let payload = mp(hash).ok()?;
    let call = client.call(role, "signing", "get_thumbnail", payload);
    let bytes = match tokio::time::timeout(ENRICH_WAIT, call).await {
        Ok(Ok(b)) => b,
        Ok(Err(e)) => {
            log::warn!("thumbnail lookup failed for {} ({}): {}", hash, client.line(), e);
            return None;
        }
        Err(_) => return None,
    };
    crate::hc::record_opt(client.line(), &bytes).ok()??.entry_as::<ThumbnailEntry>().ok().map(|t| t.thumbnail)
}

/// The JSON the app shows for one record (the shape `build_own_signature_json`
/// in `commands.rs` makes), plus `original_action_hash` on a carried record.
fn signature_json(record: &RecordView, entry: &SignatureEntry, label: &str, revocation: (bool, Option<i64>, Option<String>), thumbnail: Option<String>) -> serde_json::Value {
    let raw_32 = entry.signer.get_raw_32();
    let pub_key_arr: [u8; 32] = raw_32.try_into().unwrap_or([0u8; 32]);
    let mut v = serde_json::json!({
        "file_hash": hex::encode(&entry.file_hash),
        "signature": crate::key_derivation::base64_standard_encode(&entry.signature),
        "agent_pub_key": crate::key_derivation::construct_agent_pub_key_string(&pub_key_arr),
        "signed_at": entry.signed_at,
        "action_hash": hex::encode(&record.action_hash),
        "signing_app_id": label,
        "intent": entry.intent,
        "ai_generation": entry.ai_generation,
        "content_rights": entry.content_rights,
        "integrity_report": entry.integrity_report,
        "perceptual_hash": entry.perceptual_hash,
        "supersedes": entry.supersedes.as_ref().map(hex::encode),
        "expires_at": entry.expires_at,
        "tags": entry.tags,
        "comment": entry.comment,
        "revoked": revocation.0,
        "revoked_at": revocation.1,
        "revocation_reason": revocation.2,
        "thumbnail": thumbnail,
    });
    if let Some(from) = &entry.carried_from {
        v["original_action_hash"] = serde_json::json!(hex::encode(&from.original_action_hash));
    }
    v
}

/// The person's own records on the 0.7 cell, enriched, as the app shows
/// them. `Err` when the cell cannot be reached (the caller keeps the 0.6
/// view rather than showing a partial count).
pub(crate) async fn own_signatures(state: &Arc<AppState>) -> Result<Vec<serde_json::Value>, String> {
    let (on_v16, on_v17) = versions_read(&state.identity_root());
    let mut all = Vec::new();
    // An identity that loads v1.7 alone has nothing on the earlier two.
    if !crate::bundles::newest_only(&state.identity_root()) {
        let (client, role) = signing_client(state, Line::V07).await?;
        all = own_on(&client, &role, &signing_app_label(Line::V07)).await?;
        let v16 = async {
            let (client16, role16) = crate::signing_v16::client(state).await?;
            own_on(&client16, &role16, &v16_label()).await
        };
        all = merge_versions(later_version(v16.await, on_v16, "1.6")?, all);
    }
    let v17 = async {
        let (client17, role17) = crate::signing_v17::client(state).await?;
        own_on(&client17, &role17, &crate::signing_v17::label()).await
    };
    all = merge_versions(later_version(v17.await, on_v17, "1.7")?, all);
    mark_kept_revoked(&mut all, &crate::own_key::kept_revoked(state));
    Ok(all)
}

/// A signature this person revoked on this device before it had a key of
/// its own, held here as a copy this device may not revoke again: its
/// revocation is kept sealed on the device, and the row says so.
fn mark_kept_revoked(rows: &mut [serde_json::Value], kept: &std::collections::HashMap<Vec<u8>, (Option<i64>, Option<String>)>) {
    if kept.is_empty() {
        return;
    }
    for row in rows.iter_mut().filter(|row| row["revoked"] != true) {
        let Some((at, reason)) = row["original_action_hash"].as_str().and_then(|hash| hex::decode(hash).ok()).and_then(|hash| kept.get(&hash)) else { continue };
        row["revoked"] = serde_json::json!(true);
        row["revoked_at"] = serde_json::json!(at);
        row["revocation_reason"] = serde_json::json!(reason);
    }
}

/// What a read of v1.6 or v1.7 gives the list. Both are read always:
/// another device of the identity may write on a later signing DNA than
/// this one does (it moved first), or on an earlier one. Where this device
/// has written (`must`), a failed read fails the list, so a count is never
/// shown short. Where it has not, the read is extra: a cell that does not
/// answer leaves its rows out until it does.
fn later_version(read: Result<Vec<serde_json::Value>, String>, must: bool, version: &str) -> Result<Vec<serde_json::Value>, String> {
    match read {
        Ok(rows) => Ok(rows),
        Err(why) if must => Err(why),
        Err(why) => {
            log::info!("signing v{} not read this time (this device has not written there): {}", version, why);
            Ok(Vec::new())
        }
    }
}

/// Which of v1.6 and v1.7 a read must answer for: the ones this device has
/// written on. v1.7 once this device writes there. v1.6 once it wrote
/// there, and also once it writes on v1.7 having never done so. The other
/// is read too, as an extra (`later_version`). An identity that loads
/// v1.7 alone (`bundles`) answers for that one only.
pub(crate) fn versions_read(root: &std::path::Path) -> (bool, bool) {
    if crate::bundles::newest_only(root) {
        return (false, true);
    }
    let on_v17 = crate::signing_v17::switched(root);
    (crate::signing_v16::switched(root) || on_v17, on_v17)
}

/// The signing v1.6 app's label in the app's JSON.
fn v16_label() -> String {
    format!("{}@{}", crate::signing_v16::app_id(), Line::V07.generation())
}

async fn own_on(client: &AppClient, role: &str, label: &str) -> Result<Vec<serde_json::Value>, String> {
    let bytes = client.call(role, "signing", "get_my_signatures", mp(&())?).await?;
    let records = crate::hc::records(Line::V07, &bytes)?;
    log::info!("Got {} signatures from {}", records.len(), label);
    let entries: Vec<(RecordView, SignatureEntry)> =
        records.into_iter().filter_map(|r| r.entry_as::<SignatureEntry>().ok().map(|e| (r, e))).collect();
    let futures = entries.iter().map(|(record, entry)| async {
        let hash = ActionHash::from_raw_39(record.action_hash.clone());
        let (revocation, thumbnail) = tokio::join!(revocation_of(client, role, &hash), thumbnail_of(client, role, &hash));
        signature_json(record, entry, label, revocation, thumbnail)
    });
    Ok(futures::future::join_all(futures).await)
}

/// One list from a newer signing DNA and an older one (named here for v1.6
/// over v1.5; v1.7 goes over that list the same way): an older row whose
/// copy is on the newer (the copy names it, or both name one original)
/// gives way to the copy.
pub(crate) fn merge_versions(v16: Vec<serde_json::Value>, mut v15: Vec<serde_json::Value>) -> Vec<serde_json::Value> {
    let originals: std::collections::HashSet<String> =
        v16.iter().filter_map(|s| s.get("original_action_hash")?.as_str().map(String::from)).collect();
    let field = |s: &serde_json::Value, k: &str| s.get(k).and_then(|v| v.as_str()).map(String::from);
    v15.retain(|s| {
        !field(s, "action_hash").is_some_and(|h| originals.contains(&h)) && !field(s, "original_action_hash").is_some_and(|h| originals.contains(&h))
    });
    let mut all = v16;
    all.append(&mut v15);
    merge_own(Vec::new(), all)
}

/// Signatures of linked agents (a migrated web account's key) on the 0.7
/// cell: carried there by Flowsta's node, or native once the account moved.
pub(crate) async fn linked_signatures(state: &Arc<AppState>, linked_keys: &[AgentPubKey]) -> Result<Vec<serde_json::Value>, String> {
    let (on_v16, on_v17) = versions_read(&state.identity_root());
    let mut all = Vec::new();
    if !crate::bundles::newest_only(&state.identity_root()) {
        let (client, role) = signing_client(state, Line::V07).await?;
        all = linked_on(&client, &role, &signing_app_label(Line::V07), linked_keys).await?;
        let v16 = async {
            let (client16, role16) = crate::signing_v16::client(state).await?;
            linked_on(&client16, &role16, &v16_label(), linked_keys).await
        };
        all = merge_versions(later_version(v16.await, on_v16, "1.6")?, all);
    }
    let v17 = async {
        let (client17, role17) = crate::signing_v17::client(state).await?;
        linked_on(&client17, &role17, &crate::signing_v17::label(), linked_keys).await
    };
    all = merge_versions(later_version(v17.await, on_v17, "1.7")?, all);
    // The same mark as on the person's own list: one signature, one state.
    mark_kept_revoked(&mut all, &crate::own_key::kept_revoked(state));
    Ok(all)
}

async fn linked_on(client: &AppClient, role: &str, label: &str, linked_keys: &[AgentPubKey]) -> Result<Vec<serde_json::Value>, String> {
    let label = label.to_string();
    let mut all = Vec::new();
    for key in linked_keys {
        // A network read: a cold conductor must not hold the list for the
        // websocket's five minutes (the v1.4 rev 2 lesson).
        let call = client.call(role, "signing", "get_signatures_for_agent", mp(key)?);
        let bytes = match tokio::time::timeout(ENRICH_WAIT, call).await {
            Ok(r) => r?,
            Err(_) => return Err(format!("get_signatures_for_agent timed out after {} s (0.7)", ENRICH_WAIT.as_secs())),
        };
        let records = crate::hc::records(Line::V07, &bytes)?;
        for record in records {
            let Ok(entry) = record.entry_as::<SignatureEntry>() else { continue };
            if !signature_stands(&entry.file_hash, &entry.signature, &entry.signer) {
                continue;
            }
            let hash = ActionHash::from_raw_39(record.action_hash.clone());
            let thumbnail = thumbnail_of(client, role, &hash).await;
            all.push(signature_json(&record, &entry, &label, (false, None, None), thumbnail));
        }
    }
    Ok(all)
}

/// One list from the 0.6 view and the 0.7 view: a record carried to 0.7
/// replaces its 0.6 original (the carried copy is the one that stays), and
/// a `supersedes` that names a carried original is re-pointed at the
/// carried copy so the chain reads whole.
pub(crate) fn merge_own(mut from_06: Vec<serde_json::Value>, from_07: Vec<serde_json::Value>) -> Vec<serde_json::Value> {
    let from_07 = one_copy_per_original(from_07);
    let carried: std::collections::HashMap<String, String> = from_07
        .iter()
        .filter_map(|s| Some((s.get("original_action_hash")?.as_str()?.to_string(), s.get("action_hash")?.as_str()?.to_string())))
        .collect();
    from_06.retain(|s| s.get("action_hash").and_then(|h| h.as_str()).map(|h| !carried.contains_key(h)).unwrap_or(true));
    let mut all = from_07;
    all.append(&mut from_06);
    for s in all.iter_mut() {
        let Some(sup) = s.get("supersedes").and_then(|v| v.as_str()).map(String::from) else { continue };
        if let Some(new_hash) = carried.get(&sup) {
            s["supersedes"] = serde_json::json!(new_hash);
        }
    }
    all
}

/// One row per original: every device of an identity carries the same
/// record itself (a cold cell reads only its own carried copies, so the
/// DNA's idempotency is per witness), and a three-device identity listed
/// each web-era signature three times with the Overview counting them all
/// (Team Flowsta, beta13, 10-28). The first copy seen stays; a `supersedes`
/// that names a dropped copy is re-pointed at the kept one so the chain
/// still reads whole. Rows without an original (native) pass through.
pub(crate) fn one_copy_per_original(sigs: Vec<serde_json::Value>) -> Vec<serde_json::Value> {
    let mut kept_for: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut dropped_to_kept: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut out = Vec::with_capacity(sigs.len());
    for s in sigs {
        let original = s.get("original_action_hash").and_then(|v| v.as_str()).map(String::from);
        let hash = s.get("action_hash").and_then(|v| v.as_str()).map(String::from);
        match (original, hash) {
            (Some(o), Some(h)) => match kept_for.get(&o) {
                Some(kept) => {
                    dropped_to_kept.insert(h, kept.clone());
                }
                None => {
                    kept_for.insert(o, h);
                    out.push(s);
                }
            },
            _ => out.push(s),
        }
    }
    if !dropped_to_kept.is_empty() {
        for s in out.iter_mut() {
            let Some(sup) = s.get("supersedes").and_then(|v| v.as_str()).map(String::from) else { continue };
            if let Some(kept) = dropped_to_kept.get(&sup) {
                s["supersedes"] = serde_json::json!(kept);
            }
        }
    }
    out
}

// ── The carries (the move) ──────────────────────────────────────────────

/// The hash on the 0.7 network of a record carried from `original` (39
/// bytes), or None when it has not been carried.
pub(crate) async fn carried(client: &AppClient, role: &str, original: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let bytes = client.call(role, "signing", "get_carried", mp(&ActionHash::from_raw_39(original.to_vec()))?).await?;
    let h: Option<ActionHash> = rmp_serde::from_slice(&bytes).map_err(|e| format!("get_carried decode: {}", e))?;
    Ok(h.map(|h| h.get_raw_39().to_vec()))
}

/// `carry_signature`: the v1.4 record's entry bytes spliced in as `record`
/// unchanged (byte-identical provenance), with where it came from. Returns
/// the record's hash on the 0.7 network (the existing one on a repeat).
pub(crate) async fn carry_signature(client: &AppClient, role: &str, original: &RecordView) -> Result<Vec<u8>, String> {
    let entry = original.entry.as_ref().ok_or("the signature record has no entry")?;
    let mut buf = Vec::with_capacity(entry.len() + original.signed_action.len() + 128);
    rmp::encode::write_map_len(&mut buf, 4).map_err(|e| e.to_string())?;
    rmp::encode::write_str(&mut buf, "record").map_err(|e| e.to_string())?;
    buf.extend_from_slice(entry);
    rmp::encode::write_str(&mut buf, "original_action_hash").map_err(|e| e.to_string())?;
    buf.extend_from_slice(&mp(&ActionHash::from_raw_39(original.action_hash.clone()))?);
    rmp::encode::write_str(&mut buf, "original_timestamp").map_err(|e| e.to_string())?;
    buf.extend_from_slice(&mp(&original.timestamp_us)?);
    rmp::encode::write_str(&mut buf, "original_signed_action").map_err(|e| e.to_string())?;
    buf.extend_from_slice(&mp(&Some(original.signed_action.clone()))?);
    let result = committing("carry_signature", || client.call(role, "signing", "carry_signature", buf.clone())).await?;
    let h: ActionHash = rmp_serde::from_slice(&result).map_err(|e| format!("carry_signature decode: {}", e))?;
    Ok(h.get_raw_39().to_vec())
}

/// A v1.4 revocation record, read for the carry.
pub(crate) struct Revocation06 {
    pub record: RecordView,
    pub revoked_at: i64,
    pub reason: Option<String>,
}

/// The agent key this device's 0.6 signing cell runs as (39 bytes): a
/// carried thumbnail may be its own edit of a web-era signature's.
pub(crate) async fn signing_agent_06(state: &Arc<AppState>) -> Result<Vec<u8>, String> {
    use holochain_client::AdminWebsocket;
    let (admin_port, _) = crate::hc::line_ports(state, Line::V06)?;
    let admin_ws = AdminWebsocket::connect(format!("localhost:{}", admin_port), Some(crate::conductor::node_origin()))
        .await
        .map_err(|e| format!("Admin WS: {}", e))?;
    let apps = admin_ws.list_apps(None).await.map_err(|e| format!("list_apps: {}", e))?;
    let app_id = signing_app_id(Line::V06);
    let app = apps.iter().find(|a| a.installed_app_id == app_id).ok_or_else(|| format!("{} is not installed", app_id))?;
    Ok(app.agent_pub_key.get_raw_39().to_vec())
}

/// Whether `record` was written by one of `authors` (39-byte keys): a carry
/// takes the signer's own revocations and history (and, for a thumbnail,
/// this device's too).
pub(crate) fn written_by(record: &RecordView, authors: &[&[u8]]) -> bool {
    authors.iter().any(|a| *a == record.author.as_slice())
}

/// The person's own revocations of one v1.4 signature.
pub(crate) async fn revocations_06(client: &AppClient, role: &str, signature_action: &[u8]) -> Result<Vec<Revocation06>, String> {
    let bytes = client
        .call(role, "signing", "get_own_revocations_for_signature", mp(&ActionHash::from_raw_39(signature_action.to_vec()))?)
        .await?;
    let records = crate::hc::records(client.line(), &bytes)?;
    Ok(records
        .into_iter()
        .filter_map(|record| {
            let e = record.entry_as::<RevocationEntry>().ok()?;
            Some(Revocation06 { record, revoked_at: e.revoked_at, reason: e.reason })
        })
        .collect())
}

/// `carry_revocation` for one revocation, against the signature's hash on
/// the 0.7 network.
pub(crate) async fn carry_revocation(client: &AppClient, role: &str, signature_on_07: &[u8], rev: &Revocation06) -> Result<Vec<u8>, String> {
    #[derive(Serialize)]
    struct Input {
        signature_action: ActionHash,
        revoked_at: i64,
        reason: Option<String>,
        original_author: AgentPubKey,
        original_action_hash: ActionHash,
        original_timestamp: i64,
        original_signed_action: Vec<u8>,
    }
    let payload = mp(&Input {
        signature_action: ActionHash::from_raw_39(signature_on_07.to_vec()),
        revoked_at: rev.revoked_at,
        reason: rev.reason.clone(),
        original_author: AgentPubKey::from_raw_39(rev.record.author.clone()),
        original_action_hash: ActionHash::from_raw_39(rev.record.action_hash.clone()),
        original_timestamp: rev.record.timestamp_us,
        original_signed_action: rev.record.signed_action.clone(),
    })?;
    let result = committing("carry_revocation", || client.call(role, "signing", "carry_revocation", payload.clone())).await?;
    let h: ActionHash = rmp_serde::from_slice(&result).map_err(|e| format!("carry_revocation decode: {}", e))?;
    Ok(h.get_raw_39().to_vec())
}

/// A v1.4 thumbnail record (the latest one), read for the carry.
pub(crate) struct Thumbnail06 {
    pub record: RecordView,
    pub thumbnail: String,
    pub updated_at: i64,
}

pub(crate) async fn thumbnail_06(client: &AppClient, role: &str, signature_action: &[u8]) -> Result<Option<Thumbnail06>, String> {
    let bytes = client.call(role, "signing", "get_thumbnail", mp(&ActionHash::from_raw_39(signature_action.to_vec()))?).await?;
    let Some(record) = crate::hc::record_opt(client.line(), &bytes)? else { return Ok(None) };
    let e = record.entry_as::<ThumbnailEntry>()?;
    let updated_at = if e.updated_at > 0 { e.updated_at } else { record.timestamp_us / 1000 };
    Ok(Some(Thumbnail06 { record, thumbnail: e.thumbnail, updated_at }))
}

pub(crate) async fn carry_thumbnail(client: &AppClient, role: &str, signature_on_07: &[u8], thumb: &Thumbnail06) -> Result<Vec<u8>, String> {
    #[derive(Serialize)]
    struct Input {
        signature_action: ActionHash,
        thumbnail: String,
        updated_at: i64,
        original_author: AgentPubKey,
        original_action_hash: ActionHash,
        original_timestamp: i64,
        original_signed_action: Vec<u8>,
    }
    let payload = mp(&Input {
        signature_action: ActionHash::from_raw_39(signature_on_07.to_vec()),
        thumbnail: thumb.thumbnail.clone(),
        updated_at: thumb.updated_at,
        original_author: AgentPubKey::from_raw_39(thumb.record.author.clone()),
        original_action_hash: ActionHash::from_raw_39(thumb.record.action_hash.clone()),
        original_timestamp: thumb.record.timestamp_us,
        original_signed_action: thumb.record.signed_action.clone(),
    })?;
    let result = committing("carry_thumbnail", || client.call(role, "signing", "carry_thumbnail", payload.clone())).await?;
    let h: ActionHash = rmp_serde::from_slice(&result).map_err(|e| format!("carry_thumbnail decode: {}", e))?;
    Ok(h.get_raw_39().to_vec())
}

/// The records one agent signed on the v1.4 network, oldest first: the web
/// key a migrated identity came from. A network read with a budget (the
/// pass runs in the background and tries again next round).
pub(crate) async fn records_for_agent_06(client: &AppClient, role: &str, agent: &AgentPubKey) -> Result<Vec<(RecordView, SignatureEntry)>, String> {
    let call = client.call(role, "signing", "get_signatures_for_agent", mp(agent)?);
    let bytes = match tokio::time::timeout(CARRY_READ_WAIT, call).await {
        Ok(r) => r?,
        Err(_) => return Err(format!("get_signatures_for_agent timed out after {} s (0.6)", CARRY_READ_WAIT.as_secs())),
    };
    let records = crate::hc::records(client.line(), &bytes)?;
    let mut seen = std::collections::HashSet::new();
    let mut entries: Vec<(RecordView, SignatureEntry)> = records
        .into_iter()
        // Only the agent's own signatures.
        .filter(|r| seen.insert(r.action_hash.clone()) && written_by(r, &[agent.get_raw_39()]))
        .filter_map(|r| r.entry_as::<SignatureEntry>().ok().map(|e| (r, e)))
        .filter(|(_, e)| signature_stands(&e.file_hash, &e.signature, &e.signer))
        .collect();
    entries.sort_by_key(|(_, e)| e.signed_at);
    Ok(entries)
}

/// Every revocation of one v1.4 signature the network returns (a network
/// read): for the web key's records; the carry keeps the web key's own.
pub(crate) async fn revocations_network_06(client: &AppClient, role: &str, signature_action: &[u8]) -> Result<Vec<Revocation06>, String> {
    let call = client.call(role, "signing", "get_revocations_for_signature", mp(&ActionHash::from_raw_39(signature_action.to_vec()))?);
    let bytes = match tokio::time::timeout(CARRY_READ_WAIT, call).await {
        Ok(r) => r?,
        Err(_) => return Err(format!("get_revocations_for_signature timed out after {} s (0.6)", CARRY_READ_WAIT.as_secs())),
    };
    let records = crate::hc::records(client.line(), &bytes)?;
    Ok(records
        .into_iter()
        .filter_map(|record| {
            let e = record.entry_as::<RevocationEntry>().ok()?;
            Some(Revocation06 { record, revoked_at: e.revoked_at, reason: e.reason })
        })
        .collect())
}

/// How long the carry waits for a network read of the 0.6 cell.
const CARRY_READ_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// The person's own v1.4 records (native ones; a v1.4 cell carries none),
/// oldest first, as the carry wants them.
pub(crate) async fn own_records_06(client: &AppClient, role: &str) -> Result<Vec<(RecordView, SignatureEntry)>, String> {
    let bytes = client.call(role, "signing", "get_my_signatures", mp(&())?).await?;
    let records = crate::hc::records(client.line(), &bytes)?;
    // A record reached through two links (the zome's own signing path links
    // it twice) is one record.
    let mut seen = std::collections::HashSet::new();
    let mut entries: Vec<(RecordView, SignatureEntry)> = records
        .into_iter()
        .filter(|r| seen.insert(r.action_hash.clone()))
        .filter_map(|r| r.entry_as::<SignatureEntry>().ok().map(|e| (r, e)))
        .filter(|(_, e)| signature_stands(&e.file_hash, &e.signature, &e.signer))
        .collect();
    entries.sort_by_key(|(_, e)| e.signed_at);
    Ok(entries)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_revocation_kept_on_the_device_marks_the_copy_it_names_and_no_other_row() {
        let mut rows = vec![
            serde_json::json!({ "file_hash": "a", "revoked": false, "revoked_at": null, "revocation_reason": null, "original_action_hash": "0102" }),
            serde_json::json!({ "file_hash": "b", "revoked": false, "revoked_at": null, "revocation_reason": null, "original_action_hash": "0103" }),
            serde_json::json!({ "file_hash": "c", "revoked": false, "revoked_at": null, "revocation_reason": null }),
            serde_json::json!({ "file_hash": "d", "revoked": true, "revoked_at": 5, "revocation_reason": "first", "original_action_hash": "0102" }),
        ];
        let kept = std::collections::HashMap::from([(vec![1u8, 2], (Some(9i64), Some("mistake".to_string())))]);
        super::mark_kept_revoked(&mut rows, &kept);
        assert_eq!((rows[0]["revoked"].clone(), rows[0]["revoked_at"].clone(), rows[0]["revocation_reason"].clone()), (serde_json::json!(true), serde_json::json!(9), serde_json::json!("mistake")));
        assert_eq!((rows[1]["revoked"].clone(), rows[2]["revoked"].clone()), (serde_json::json!(false), serde_json::json!(false)));
        assert_eq!(rows[3]["revocation_reason"], "first", "a revocation that is written stands as read");
        let before = rows.clone();
        super::mark_kept_revoked(&mut rows, &Default::default());
        assert_eq!(rows, before);
    }

    #[test]
    fn a_later_signing_version_this_device_has_not_written_on_is_an_extra_read() {
        let rows = vec![serde_json::json!({ "file_hash": "a" })];
        assert_eq!(later_version(Ok(rows.clone()), false, "1.7"), Ok(rows.clone()), "a sibling's rows are listed before this device moves");
        assert_eq!(later_version(Err("cold".into()), false, "1.7"), Ok(Vec::new()), "and a cell that does not answer does not fail the list");
        assert_eq!(later_version(Err("cold".into()), true, "1.7"), Err("cold".into()), "where this device wrote, a failed read fails the list");
        assert_eq!(later_version(Ok(rows.clone()), true, "1.6"), Ok(rows));
    }

    use super::*;

    fn sig(hash: &str, supersedes: Option<&str>, original: Option<&str>) -> serde_json::Value {
        let mut v = serde_json::json!({ "action_hash": hash, "supersedes": supersedes, "signed_at": 1 });
        if let Some(o) = original {
            v["original_action_hash"] = serde_json::json!(o);
        }
        v
    }

    #[test]
    fn carried_copies_from_several_devices_collapse_to_one_row_per_original() {
        // Team Flowsta, three devices: the original carried three times, its
        // amendment three times, each amendment copy naming one of the
        // original's copies.
        let c = |hash: &str, original: &str, supersedes: Option<&str>| {
            serde_json::json!({ "action_hash": hash, "original_action_hash": original, "supersedes": supersedes })
        };
        let rows = vec![
            c("o1", "orig", None),
            c("a1", "amend", Some("o2")),
            c("o2", "orig", None),
            c("a2", "amend", Some("o2")),
            c("o3", "orig", None),
            c("a3", "amend", Some("o3")),
            serde_json::json!({ "action_hash": "native", "supersedes": null }),
        ];
        let out = one_copy_per_original(rows);
        let hashes: Vec<&str> = out.iter().map(|s| s["action_hash"].as_str().unwrap()).collect();
        assert_eq!(hashes, vec!["o1", "a1", "native"], "the first copy of each original stays, in order");
        assert_eq!(out[1]["supersedes"], "o1", "the amendment now names the kept copy of the original");
        assert!(out[2]["supersedes"].is_null());
    }

    #[test]
    fn a_carried_record_replaces_its_original_and_keeps_the_chain() {
        let from_06 = vec![sig("aa", None, None), sig("bb", Some("aa"), None), sig("cc", None, None)];
        // aa and bb carried; cc not yet.
        let from_07 = vec![sig("a7", None, Some("aa")), sig("b7", Some("aa"), Some("bb"))];
        let all = merge_own(from_06, from_07);
        let hashes: Vec<&str> = all.iter().map(|s| s["action_hash"].as_str().unwrap()).collect();
        assert_eq!(hashes, vec!["a7", "b7", "cc"]);
        // b7's supersedes named the 0.6 hash of aa; it now names aa's carried copy.
        assert_eq!(all[1]["supersedes"], "a7");
    }

    #[test]
    fn two_carried_copies_of_one_original_are_one_record() {
        // Device a and device b each carried the web key's record aa.
        let from_07 = vec![sig("a7", None, Some("aa")), sig("b7", None, Some("aa")), sig("c7", Some("aa"), Some("cc"))];
        let all = merge_own(vec![sig("aa", None, None), sig("cc", Some("aa"), None)], from_07);
        let hashes: Vec<&str> = all.iter().map(|s| s["action_hash"].as_str().unwrap()).collect();
        assert_eq!(hashes, vec!["a7", "c7"]);
        assert_eq!(all[1]["supersedes"], "a7");
    }

    #[test]
    fn nothing_carried_leaves_the_list_as_it_was() {
        let from_06 = vec![sig("aa", None, None), sig("bb", Some("aa"), None)];
        let all = merge_own(from_06.clone(), Vec::new());
        assert_eq!(all, from_06);
    }

    #[test]
    fn the_carry_input_is_the_record_spliced_in_unchanged() {
        // The spliced map decodes as the DNA's CarrySignatureInput shape,
        // with the entry bytes exactly as they were.
        #[derive(Serialize, Deserialize, PartialEq, Debug)]
        struct Rec {
            file_hash: Vec<u8>,
            signed_at: i64,
        }
        #[derive(Deserialize)]
        struct Input {
            record: Rec,
            original_action_hash: ActionHash,
            original_timestamp: i64,
            original_signed_action: Option<Vec<u8>>,
        }
        let rec = Rec { file_hash: vec![1, 2, 3], signed_at: 42 };
        // Real-shaped hashes: 39 bytes = a type prefix and 32 bytes of hash.
        let hash_39 = ActionHash::from_raw_32(vec![5u8; 32]).get_raw_39().to_vec();
        let view = RecordView {
            action_hash: hash_39.clone(),
            author: AgentPubKey::from_raw_32(vec![6u8; 32]).get_raw_39().to_vec(),
            timestamp_us: 1_000,
            entry: Some(rmp_serde::to_vec_named(&rec).unwrap()),
            signed_action: vec![9, 9, 9],
            line: Line::V06,
        };
        let mut buf = Vec::new();
        rmp::encode::write_map_len(&mut buf, 4).unwrap();
        rmp::encode::write_str(&mut buf, "record").unwrap();
        buf.extend_from_slice(view.entry.as_ref().unwrap());
        rmp::encode::write_str(&mut buf, "original_action_hash").unwrap();
        buf.extend_from_slice(&mp(&ActionHash::from_raw_39(view.action_hash.clone())).unwrap());
        rmp::encode::write_str(&mut buf, "original_timestamp").unwrap();
        buf.extend_from_slice(&mp(&view.timestamp_us).unwrap());
        rmp::encode::write_str(&mut buf, "original_signed_action").unwrap();
        buf.extend_from_slice(&mp(&Some(view.signed_action.clone())).unwrap());
        let input: Input = rmp_serde::from_slice(&buf).unwrap();
        assert_eq!(input.record, rec);
        assert_eq!(input.original_action_hash.get_raw_39(), &hash_39[..]);
        assert_eq!(input.original_timestamp, 1_000);
        assert_eq!(input.original_signed_action, Some(vec![9, 9, 9]));
    }
}

#[cfg(test)]
mod stands_tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn a_signature_stands_only_when_its_signer_signed_its_file_hash() {
        let (alice, mallory) = (SigningKey::from_bytes(&[1; 32]), SigningKey::from_bytes(&[2; 32]));
        let agent = |k: &SigningKey| AgentPubKey::from_raw_39(crate::key_derivation::construct_agent_pub_key_bytes(&k.verifying_key().to_bytes()).to_vec());
        let file = [5u8; 32];
        let good = alice.sign(&file).to_bytes();
        assert!(signature_stands(&file, &good, &agent(&alice)));
        // Someone else's bytes under Alice's name; Alice's signature under another file or a short hash.
        assert!(!signature_stands(&file, &mallory.sign(&file).to_bytes(), &agent(&alice)));
        assert!(!signature_stands(&file, &[9u8; 64], &agent(&alice)));
        assert!(!signature_stands(&[6u8; 32], &good, &agent(&alice)));
        assert!(!signature_stands(&file[..31], &alice.sign(&file[..31]).to_bytes(), &agent(&alice)));
        assert!(!signature_stands(&file, &good[..63], &agent(&alice)));
    }
}
