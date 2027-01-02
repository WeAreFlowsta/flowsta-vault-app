//! The identity's device statements on the 0.7 line: identity 1.5's
//! `devices` zome (`planning/DEVICE_CERTIFICATES_0_7.md` § 4).
//!
//! The same statements the Vault sends to Flowsta's device registry, signed
//! by the identity key, published where any reader can check them without
//! the API: that the identity has an enrollment key (so only the phrase or
//! one of its devices can add a device), and that it removed a device,
//! named by the hash of its key. Nothing here names a device's key in the
//! clear or counts devices. Best effort everywhere: the registry stays the
//! enforcement for sign-in in 1.7.0; these records are what the next
//! readers build on.
//!
//! Identity 1.6 (frozen 2026-12-06) holds the same statements under rules
//! that read a record only as the kind it was written as, and files a
//! removal under its identity and the device together. Both networks are
//! installed. While 1.5 lives a removal is written to both, so a device of
//! the identity that still reads 1.5 learns of it; whatever the identity
//! has on 1.5 (its own writes and its other devices') is copied to 1.6 by
//! `carry_to_v16`, exactly as it was signed. A device counts as removed
//! when either network holds this identity's own removal of it.

use crate::commands::AppState;
use crate::hc::{AppClient, Line};
use crate::key_derivation::{base64_standard_encode, construct_agent_pub_key_bytes, public_key_of_seed, sign_with_device_seed};
use holochain_types::prelude::{ActionHash, AgentPubKey};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::sync::Arc;

const APP_ID: &str = "flowsta_identity_v1_5";
pub(crate) const APP_ID_V16: &str = "flowsta_identity_v1_6";
const ENROLLMENT_PREFIX: &str = "flowsta-enrollment-register:v1:";
const REMOVED_PREFIX: &str = "flowsta-device-removed:v1:";
const WAIT: std::time::Duration = std::time::Duration::from_secs(15);
/// How long a devices round waits for identity 1.6 to take the enrollment
/// key before it leaves it for the next round.
const REGISTER_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

async fn identity_client(state: &Arc<AppState>) -> Result<(AppClient, String), String> {
    let (admin_port, app_port) = crate::hc::line_ports(state, Line::V07)?;
    let (ws, role) = crate::hc::connect_app_07(state, admin_port, app_port, APP_ID, "flowsta_identity").await?;
    Ok((AppClient::V07(ws), role))
}

pub(crate) async fn identity_client_v16(state: &Arc<AppState>) -> Result<(AppClient, String), String> {
    let (admin_port, app_port) = crate::hc::line_ports(state, Line::V07)?;
    let (ws, role) = crate::hc::connect_app_07(state, admin_port, app_port, APP_ID_V16, "flowsta_identity").await?;
    Ok((AppClient::V07(ws), role))
}

fn mp<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    rmp_serde::to_vec_named(value).map_err(|e| e.to_string())
}

fn identity_agent(identity_seed: &[u8; 32]) -> AgentPubKey {
    AgentPubKey::from_raw_39(construct_agent_pub_key_bytes(&public_key_of_seed(identity_seed)).to_vec())
}

/// The statement the enrollment record carries, as the DNA checks it.
pub(crate) fn enrollment_statement(identity_public: &[u8; 32], enrollment_public: &[u8; 32], created_at_ms: i64) -> String {
    format!("{}{}:{}:{}", ENROLLMENT_PREFIX, base64_standard_encode(identity_public), base64_standard_encode(enrollment_public), created_at_ms)
}

/// The statement a removal carries: the device by the hash of its key.
pub(crate) fn removal_statement(identity_public: &[u8; 32], device_key_32: &[u8; 32], at_ms: i64) -> String {
    format!("{}{}:{}:{}", REMOVED_PREFIX, base64_standard_encode(identity_public), hex::encode(Sha256::digest(device_key_32)), at_ms)
}

/// Whether one identity network already lists this enrollment key for the
/// identity. False when it could not be asked in time.
async fn lists_enrollment_key(client: &AppClient, role: &str, identity: &AgentPubKey, enrollment_public: &[u8; 32]) -> Result<bool, String> {
    Ok(listed_enrollment_keys(client, role, identity).await?.contains(enrollment_public))
}

/// The enrollment keys one identity network lists for an identity. None
/// when it could not be asked in time.
async fn listed_enrollment_keys(client: &AppClient, role: &str, identity: &AgentPubKey) -> Result<Vec<[u8; 32]>, String> {
    #[derive(serde::Deserialize)]
    struct EnrollmentKeyEntry {
        enrollment_key: Vec<u8>,
    }
    let listed = tokio::time::timeout(WAIT, client.call(role, "devices", "get_enrollment_keys", mp(identity)?)).await;
    let Ok(Ok(bytes)) = listed else { return Ok(Vec::new()) };
    Ok(crate::hc::records(Line::V07, &bytes)?.iter().filter_map(|r| r.entry_as::<EnrollmentKeyEntry>().ok()).filter_map(|e| e.enrollment_key.try_into().ok()).collect())
}

/// The enrollment keys the identity networks list for an identity, the
/// newest network's last. Whoever asks decides which of them to believe:
/// any device of the identity can have written one.
pub(crate) async fn enrollment_keys_of(state: &Arc<AppState>, identity: &[u8; 32]) -> Vec<[u8; 32]> {
    let agent = AgentPubKey::from_raw_39(construct_agent_pub_key_bytes(identity).to_vec());
    let mut keys = Vec::new();
    for line in [identity_client(state).await, identity_client_v16(state).await] {
        let Ok((client, role)) = line else { continue };
        keys.extend(listed_enrollment_keys(&client, &role, &agent).await.unwrap_or_default());
    }
    keys
}

/// Publish the identity's enrollment key, once per device (a marker beside
/// the identity's files; the first publish also looks on the network so a
/// second device of the identity does not add a second first key). It goes
/// on identity 1.5, from where it is copied to 1.6; an identity that loads
/// the newest bundles alone (`bundles`) publishes it on 1.6. Identity 1.6
/// is looked at first either way: a device that restored such an identity
/// from its phrase does not know what it is, and the key is there. Only
/// the key's public half is needed: the statement is signed by the
/// identity key. The 0.7 line must be up; otherwise the registration keeps
/// a pending note and the devices round tries again
/// (`device_registry::publish_pending_enrollment`).
pub(crate) async fn publish_enrollment_key(state: &Arc<AppState>, identity_seed: &[u8; 32], enrollment_public: &[u8; 32], created_at_ms: i64) -> Result<bool, String> {
    let marker = state.identity_root().join("enrollment-published-07");
    if marker.exists() {
        return Ok(false);
    }
    let identity = identity_agent(identity_seed);
    let enrollment_public = *enrollment_public;
    let newest_only = crate::bundles::newest_only(&state.identity_root());
    // Already there (this identity's other device published it)?
    let on_v16 = identity_client_v16(state).await;
    if let Ok((client16, role16)) = &on_v16 {
        if lists_enrollment_key(client16, role16, &identity, &enrollment_public).await? {
            let _ = std::fs::write(&marker, b"");
            return Ok(false);
        }
    }
    let (client, role) = if newest_only { on_v16? } else { identity_client(state).await? };
    if !newest_only && lists_enrollment_key(&client, &role, &identity, &enrollment_public).await? {
        let _ = std::fs::write(&marker, b"");
        return Ok(false);
    }
    #[derive(Serialize)]
    struct RegisterEnrollmentKeyInput {
        identity: AgentPubKey,
        enrollment_key: Vec<u8>,
        created_at: i64,
        previous: Option<ActionHash>,
        identity_signature: Vec<u8>,
    }
    let statement = enrollment_statement(&public_key_of_seed(identity_seed), &enrollment_public, created_at_ms);
    let input = RegisterEnrollmentKeyInput {
        identity,
        enrollment_key: enrollment_public.to_vec(),
        created_at: created_at_ms,
        previous: None,
        identity_signature: sign_with_device_seed(identity_seed, statement.as_bytes()).to_vec(),
    };
    let register = client.call(&role, "devices", "register_enrollment_key", rmp_serde::to_vec_named(&input).map_err(|e| e.to_string())?);
    if newest_only {
        // 1.6 looks on the network for the statement before it writes, and
        // a conductor that has just started can take minutes over its
        // first network read. The devices round is not held for that: the
        // next round asks again, and 1.6 answers a statement it already
        // holds with the record it has.
        tokio::time::timeout(REGISTER_WAIT, register).await.map_err(|_| format!("identity 1.6 did not answer in {} s", REGISTER_WAIT.as_secs()))??;
    } else {
        register.await?;
    }
    let _ = std::fs::write(&marker, b"");
    carry_soon();
    log::info!("[identity {}] this identity's enrollment key is published", if newest_only { "1.6" } else { "1.5" });
    Ok(true)
}

/// A removal signed by the identity key, as both networks take it.
fn removal_payload(identity_seed: &[u8; 32], device_key_32: &[u8; 32], at_ms: i64) -> Result<Vec<u8>, String> {
    #[derive(Serialize)]
    enum RemovalSigner {
        Identity,
    }
    #[derive(Serialize)]
    struct RemoveDeviceInput {
        identity: AgentPubKey,
        device_key: Vec<u8>,
        at: i64,
        signer: RemovalSigner,
        signature: Vec<u8>,
    }
    let statement = removal_statement(&public_key_of_seed(identity_seed), device_key_32, at_ms);
    mp(&RemoveDeviceInput {
        identity: identity_agent(identity_seed),
        device_key: device_key_32.to_vec(),
        at: at_ms,
        signer: RemovalSigner::Identity,
        signature: sign_with_device_seed(identity_seed, statement.as_bytes()).to_vec(),
    })
}

/// A removal as a Vault from before identity 1.6 writes it: on 1.5 alone.
#[cfg(test)]
pub(crate) async fn publish_removal_on_v15_alone(state: &Arc<AppState>, identity_seed: &[u8; 32], device_key_32: &[u8; 32], at_ms: i64) -> Result<(), String> {
    let (client, role) = identity_client(state).await?;
    client.call(&role, "devices", "remove_device", removal_payload(identity_seed, device_key_32, at_ms)?).await?;
    Ok(())
}

/// Publish that the identity removed a device (signed by the identity key),
/// on identity 1.5 and on 1.6; on 1.6 alone for an identity that loads the
/// newest bundles alone. An error when either did not take it: the caller
/// keeps the removal as owed and this is called again, writing only where
/// it is missing.
pub(crate) async fn publish_removal(state: &Arc<AppState>, identity_seed: &[u8; 32], device_key_32: &[u8; 32], at_ms: i64) -> Result<(), String> {
    let identity_public = public_key_of_seed(identity_seed);
    let payload = removal_payload(identity_seed, device_key_32, at_ms)?;
    let newest_only = crate::bundles::newest_only(&state.identity_root());
    // 1.5 takes the same removal twice as two records, so it is asked first.
    let on_v15 = async {
        if newest_only {
            return Ok(());
        }
        if removed_on(state, Network::V15, &identity_public, device_key_32).await == Some(true) {
            return Ok(());
        }
        let (client, role) = identity_client(state).await?;
        client.call(&role, "devices", "remove_device", payload.clone()).await?;
        log::info!("[identity 1.5] a device removal is published");
        Ok::<(), String>(())
    }
    .await;
    // 1.6 answers with the record it already holds.
    let on_v16 = async {
        let (client, role) = identity_client_v16(state).await?;
        client.call(&role, "devices", "remove_device", payload.clone()).await?;
        log::info!("[identity 1.6] a device removal is published");
        Ok::<(), String>(())
    }
    .await;
    on_v15.and(on_v16)
}

/// Whether every network this identity writes removals on holds its
/// removal of a device (both; 1.6 alone for an identity that loads the
/// newest bundles alone): a removal that was owed is settled then.
pub(crate) async fn removal_published(state: &Arc<AppState>, device_key_32: &[u8; 32]) -> bool {
    let Some(identity) = my_identity(state) else { return false };
    let on_v15 = crate::bundles::newest_only(&state.identity_root()) || removed_on(state, Network::V15, &identity, device_key_32).await == Some(true);
    on_v15 && removed_on(state, Network::V16, &identity, device_key_32).await == Some(true)
}

/// The identity this Vault is, locked or unlocked.
fn my_identity(state: &AppState) -> Option<[u8; 32]> {
    let open = state.vault_config.lock().unwrap().as_ref().and_then(|c| flowsta_agreements::did_key(&c.did));
    open.or_else(|| state.kept_conductor.lock().unwrap().as_ref().and_then(|k| k.base.as_ref()).and_then(|base| base.get_raw_32().try_into().ok()))
}

/// Whether a removal record's entry is this identity's own word about this
/// device: it names this identity and this device, and the identity key
/// signed it. Anyone on the network can write a removal under an identity
/// of their own that names any device's hash, and the lookup is by the
/// device alone, so what it returns says nothing until it is checked here.
/// A removal signed by anything but the identity key is not read: this
/// Vault publishes none, and the network's check of one is not enough to
/// stand down on.
pub(crate) fn removal_is_ours(entry: &[u8], identity_public: &[u8; 32], device_key_32: &[u8; 32]) -> bool {
    // Only the identity key's own removals decode: any other signer fails.
    #[derive(serde::Deserialize)]
    enum Signer {
        Identity,
    }
    #[derive(serde::Deserialize)]
    struct Removal {
        identity: AgentPubKey,
        #[serde(with = "serde_bytes")]
        device_hash: Vec<u8>,
        at: i64,
        #[allow(dead_code)]
        signer: Signer,
        #[serde(with = "serde_bytes")]
        signature: Vec<u8>,
    }
    let Ok(removal) = rmp_serde::from_slice::<Removal>(entry) else { return false };
    if removal.identity.get_raw_32() != identity_public || removal.device_hash != Sha256::digest(device_key_32).as_slice() {
        return false;
    }
    let (Ok(key), Ok(signature)) = (ed25519_dalek::VerifyingKey::from_bytes(identity_public), ed25519_dalek::Signature::from_slice(&removal.signature)) else { return false };
    key.verify_strict(removal_statement(identity_public, device_key_32, removal.at).as_bytes(), &signature).is_ok()
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Network {
    V15,
    V16,
}

/// Whether one identity network holds this identity's removal of this
/// device. `None` when it could not be asked.
async fn removed_on(state: &Arc<AppState>, network: Network, identity: &[u8; 32], device_key_32: &[u8; 32]) -> Option<bool> {
    #[derive(Serialize)]
    struct RemovalForDeviceInput {
        identity: AgentPubKey,
        device_key: Vec<u8>,
    }
    let ((client, role), payload) = match network {
        // 1.5 looks up by the device alone, whoever wrote the removal.
        Network::V15 => (identity_client(state).await.ok()?, mp(&device_key_32.to_vec()).ok()?),
        Network::V16 => (
            identity_client_v16(state).await.ok()?,
            mp(&RemovalForDeviceInput { identity: AgentPubKey::from_raw_39(construct_agent_pub_key_bytes(identity).to_vec()), device_key: device_key_32.to_vec() }).ok()?,
        ),
    };
    let bytes = tokio::time::timeout(WAIT, client.call(&role, "devices", "get_removal_for_device", payload)).await.ok()?.ok()?;
    let record = crate::hc::record_opt(Line::V07, &bytes).ok()?;
    Some(record.and_then(|r| r.entry).is_some_and(|entry| removal_is_ours(&entry, identity, device_key_32)))
}

/// Whether another identity's public word is that it removed one of its
/// devices: asked of identity 1.6 and 1.5, as for this identity's own.
/// `None` when neither could be asked.
pub(crate) async fn removed_by(state: &Arc<AppState>, identity: &[u8; 32], device_key_32: &[u8; 32]) -> Option<bool> {
    // Identity 1.6 has to answer: a removal written there alone would be
    // missed by a "no" from 1.5.
    if removed_on(state, Network::V16, identity, device_key_32).await? {
        return Some(true);
    }
    Some(removed_on(state, Network::V15, identity, device_key_32).await == Some(true))
}

/// What the two networks' answers come to: removed when either holds the
/// removal, not removed when at least one answered and none holds it, and
/// unknown when neither could be asked.
fn either(v16: Option<bool>, v15: Option<bool>) -> Option<bool> {
    match (v16, v15) {
        (Some(true), _) | (_, Some(true)) => Some(true),
        (None, None) => None,
        _ => Some(false),
    }
}

/// Whether the identity's public word, on identity 1.6 or 1.5, is that it
/// removed this device. `None` when the question could not be answered (no
/// 0.7 line, cold network, no identity known).
pub(crate) async fn removed_on_07(state: &Arc<AppState>, device_key_32: &[u8; 32]) -> Option<bool> {
    let identity = my_identity(state)?;
    let v16 = removed_on(state, Network::V16, &identity, device_key_32).await;
    if v16 == Some(true) || crate::bundles::newest_only(&state.identity_root()) {
        return v16;
    }
    either(v16, removed_on(state, Network::V15, &identity, device_key_32).await)
}

// ── What the identity has on 1.5, copied to 1.6 ─────────────────────────

/// When the copy last went through with nothing failing.
static CARRIED_AT: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
static CARRYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// A copy that went through is not repeated for this long: the identity's
/// other devices may still write on 1.5.
const CARRY_EVERY: std::time::Duration = std::time::Duration::from_secs(6 * 60 * 60);

/// The next round copies again, whenever the last copy was.
pub(crate) fn carry_again() {
    *CARRIED_AT.lock().unwrap() = None;
}

/// Copy in the background, unless one is running or one went through lately.
pub(crate) fn schedule_carry(state: Arc<AppState>) {
    // An identity that loads 1.6 alone has nothing on 1.5. A device that
    // just learned so (`bundles::learn`) and could not copy once more then
    // does it here, while its conductor still runs 1.5.
    if crate::bundles::newest_only(&state.identity_root()) && !crate::bundles::copy_owed(&state.identity_root()) {
        return;
    }
    if CARRIED_AT.lock().unwrap().is_some_and(|at| at.elapsed() < CARRY_EVERY) {
        return;
    }
    if CARRYING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        match carry_to_v16(&state).await {
            Ok((n, _)) => {
                crate::bundles::copied_after_learning();
                // Said once per start when there is nothing, so a pass that
                // went through can be told from one that never ran.
                static SAID_NOTHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                if n > 0 {
                    log::info!("[identity 1.6] the identity's {} device statement(s) on 1.5 are on 1.6", n);
                } else if !SAID_NOTHING.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    log::info!("[identity 1.6] identity 1.5 holds no device statement of this identity: nothing to copy");
                }
                *CARRIED_AT.lock().unwrap() = Some(std::time::Instant::now());
            }
            Err(e) => log::info!("[identity 1.6] not copied this round: {}", e.chars().take(160).collect::<String>()),
        }
        CARRYING.store(false, std::sync::atomic::Ordering::SeqCst);
    });
}

/// After a write on 1.5 that the next copy should take.
pub(crate) fn carry_soon() {
    *CARRIED_AT.lock().unwrap() = None;
}

#[derive(serde::Deserialize)]
struct EnrollmentKeyRecord {
    identity: AgentPubKey,
    enrollment_key: Vec<u8>,
    created_at: i64,
    previous: Option<ActionHash>,
    identity_signature: Vec<u8>,
}

#[derive(serde::Deserialize)]
struct CancelledRecord {
    identity: AgentPubKey,
    enrollment_record: ActionHash,
    enrollment_key: Vec<u8>,
    at: i64,
    identity_signature: Vec<u8>,
}

#[derive(Serialize, serde::Deserialize, Clone)]
struct CertificateRecord {
    identity: AgentPubKey,
    device_key: Vec<u8>,
    install_id: String,
    capabilities: String,
    issued_at: i64,
    identity_signature: Vec<u8>,
    enrollment_signature: Option<Vec<u8>>,
}

#[derive(Serialize, serde::Deserialize, Clone)]
enum SignerRecord {
    Identity,
    Enrollment { enrollment_record: ActionHash },
    Device { certificate: CertificateRecord },
}

#[derive(serde::Deserialize)]
struct RemovedRecord {
    identity: AgentPubKey,
    device_hash: Vec<u8>,
    at: i64,
    signer: SignerRecord,
    signature: Vec<u8>,
}

/// The order enrollment keys are written in: each after the one it names.
fn oldest_first<T>(mut keys: Vec<(T, EnrollmentKeyRecord)>) -> Vec<(T, EnrollmentKeyRecord)> {
    keys.sort_by_key(|(_, k)| k.created_at);
    keys
}

/// A removal's signer as 1.6 takes it: a removal an enrollment key signed
/// names that key's record, which is another record on 1.6. `None` when
/// that record was not copied.
fn signer_on_v16(signer: &SignerRecord, copy_of: &std::collections::HashMap<Vec<u8>, ActionHash>) -> Option<SignerRecord> {
    match signer {
        SignerRecord::Enrollment { enrollment_record } => copy_of.get(enrollment_record.get_raw_39()).map(|copy| SignerRecord::Enrollment { enrollment_record: copy.clone() }),
        other => Some(other.clone()),
    }
}

/// Copy this identity's enrollment keys, cancellations and removals from
/// identity 1.5 to 1.6, each exactly as it was signed (nothing is signed
/// again). The two fields that name another record by its address are
/// pointed at that record's copy. 1.6 answers a statement it already holds
/// with the record it has, so a copy made twice writes nothing the second
/// time. Returns how many statements it copied, and how many 1.5 holds
/// that it left there (one that names a record 1.5 did not give, or that
/// does not read); an error when one could not be read or written, and the
/// next round copies again.
pub(crate) async fn carry_to_v16(state: &Arc<AppState>) -> Result<(usize, usize), String> {
    let identity = my_identity(state).ok_or("no identity known")?;
    let identity = AgentPubKey::from_raw_39(construct_agent_pub_key_bytes(&identity).to_vec());
    let (from, from_role) = identity_client(state).await?;
    let (to, to_role) = identity_client_v16(state).await?;
    let asked = mp(&identity)?;
    let read = |what: &'static str| {
        let (from, from_role, asked) = (&from, &from_role, asked.clone());
        async move {
            let bytes = tokio::time::timeout(WAIT, from.call(from_role, "devices", what, asked)).await.map_err(|_| format!("{what} on 1.5 did not answer in time"))??;
            crate::hc::records(Line::V07, &bytes)
        }
    };
    let write = |what: &'static str, payload: Vec<u8>| {
        let (to, to_role) = (&to, &to_role);
        async move {
            let bytes = to.call(to_role, "devices", what, payload).await?;
            rmp_serde::from_slice::<ActionHash>(&bytes).map_err(|e| format!("{what} on 1.6: {e}"))
        }
    };

    #[derive(Serialize)]
    struct RegisterEnrollmentKeyInput {
        identity: AgentPubKey,
        enrollment_key: Vec<u8>,
        created_at: i64,
        previous: Option<ActionHash>,
        identity_signature: Vec<u8>,
    }
    let keys = read("get_enrollment_keys").await?;
    let held = keys.len();
    let keys = oldest_first(keys.into_iter().filter_map(|r| r.entry_as::<EnrollmentKeyRecord>().ok().map(|k| (r.action_hash.clone(), k))).collect());
    let mut copy_of: std::collections::HashMap<Vec<u8>, ActionHash> = Default::default();
    let mut carried = 0;
    let mut left = held - keys.len();
    for (hash, key) in keys {
        let previous = match &key.previous {
            None => None,
            // A key whose earlier key is not there to copy is left: 1.6
            // would refuse it, and 1.5 still holds it.
            Some(p) => match copy_of.get(p.get_raw_39()) {
                Some(copy) => Some(copy.clone()),
                None => {
                    left += 1;
                    continue;
                }
            },
        };
        let copy = write(
            "register_enrollment_key",
            mp(&RegisterEnrollmentKeyInput { identity: key.identity, enrollment_key: key.enrollment_key, created_at: key.created_at, previous, identity_signature: key.identity_signature })?,
        )
        .await?;
        copy_of.insert(hash, copy);
        carried += 1;
    }

    #[derive(Serialize)]
    struct CancelEnrollmentKeyInput {
        identity: AgentPubKey,
        enrollment_record: ActionHash,
        enrollment_key: Vec<u8>,
        at: i64,
        identity_signature: Vec<u8>,
    }
    for record in read("get_enrollment_cancellations").await? {
        let Some(c) = record.entry_as::<CancelledRecord>().ok() else {
            left += 1;
            continue;
        };
        let Some(enrollment_record) = copy_of.get(c.enrollment_record.get_raw_39()).cloned() else {
            left += 1;
            continue;
        };
        write("cancel_enrollment_key", mp(&CancelEnrollmentKeyInput { identity: c.identity, enrollment_record, enrollment_key: c.enrollment_key, at: c.at, identity_signature: c.identity_signature })?).await?;
        carried += 1;
    }

    #[derive(Serialize)]
    struct CarryRemovalInput {
        identity: AgentPubKey,
        device_hash: Vec<u8>,
        at: i64,
        signer: SignerRecord,
        signature: Vec<u8>,
    }
    for record in read("get_removals").await? {
        let Some(r) = record.entry_as::<RemovedRecord>().ok() else {
            left += 1;
            continue;
        };
        let Some(signer) = signer_on_v16(&r.signer, &copy_of) else {
            left += 1;
            continue;
        };
        write("carry_removal", mp(&CarryRemovalInput { identity: r.identity, device_hash: r.device_hash, at: r.at, signer, signature: r.signature })?).await?;
        carried += 1;
    }
    Ok((carried, left))
}

/// How many enrollment keys identity 1.6 holds for this identity.
#[cfg(test)]
pub(crate) async fn enrollment_keys_on_v16(state: &Arc<AppState>) -> Option<usize> {
    let identity = my_identity(state)?;
    let (client, role) = identity_client_v16(state).await.ok()?;
    let bytes = client.call(&role, "devices", "get_enrollment_keys", mp(&AgentPubKey::from_raw_39(construct_agent_pub_key_bytes(&identity).to_vec())).ok()?).await.ok()?;
    Some(crate::hc::records(Line::V07, &bytes).ok()?.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_identitys_own_signed_removal_of_this_device_counts() {
        #[derive(Serialize)]
        enum Signer {
            Identity,
            Enrollment { enrollment_record: ActionHash },
        }
        #[derive(Serialize)]
        struct Removal {
            identity: AgentPubKey,
            device_hash: Vec<u8>,
            at: i64,
            signer: Signer,
            signature: Vec<u8>,
        }
        let (mine, stranger, device, other_device) = ([1u8; 32], [2u8; 32], [3u8; 32], [4u8; 32]);
        let me = public_key_of_seed(&mine);
        let entry = |seed: &[u8; 32], named: &[u8; 32], device: &[u8; 32], signer: Signer| {
            let statement = removal_statement(&public_key_of_seed(named), device, 1790000000000);
            rmp_serde::to_vec_named(&Removal {
                identity: identity_agent(named),
                device_hash: Sha256::digest(device).to_vec(),
                at: 1790000000000,
                signer,
                signature: sign_with_device_seed(seed, statement.as_bytes()).to_vec(),
            })
            .unwrap()
        };
        assert!(removal_is_ours(&entry(&mine, &mine, &device, Signer::Identity), &me, &device));
        // A stranger's removal under their own identity, naming this device: valid on the network, nothing here.
        assert!(!removal_is_ours(&entry(&stranger, &stranger, &device, Signer::Identity), &me, &device));
        // Naming this identity, signed by someone else.
        assert!(!removal_is_ours(&entry(&stranger, &mine, &device, Signer::Identity), &me, &device));
        // This identity's removal of another device.
        assert!(!removal_is_ours(&entry(&mine, &mine, &other_device, Signer::Identity), &me, &device));
        // Any signer but the identity key.
        let record = ActionHash::from_raw_36(vec![7u8; 36]);
        assert!(!removal_is_ours(&entry(&mine, &mine, &device, Signer::Enrollment { enrollment_record: record }), &me, &device));
        assert!(!removal_is_ours(b"not an entry", &me, &device));
    }

    #[test]
    fn a_device_is_removed_when_either_network_says_so() {
        assert_eq!(either(Some(true), None), Some(true));
        assert_eq!(either(None, Some(true)), Some(true));
        assert_eq!(either(Some(false), Some(true)), Some(true), "a removal an older device wrote on 1.5 only");
        assert_eq!(either(Some(false), Some(false)), Some(false));
        assert_eq!(either(Some(false), None), Some(false));
        assert_eq!(either(None, Some(false)), Some(false));
        assert_eq!(either(None, None), None, "neither could be asked: not known");
    }

    #[test]
    fn the_copy_writes_keys_oldest_first_and_points_a_removal_at_its_keys_copy() {
        let agent = AgentPubKey::from_raw_39(construct_agent_pub_key_bytes(&[1u8; 32]).to_vec());
        let key = |created_at: i64| EnrollmentKeyRecord { identity: agent.clone(), enrollment_key: vec![2; 32], created_at, previous: None, identity_signature: vec![3; 64] };
        let order: Vec<i64> = oldest_first(vec![("c", key(30)), ("a", key(10)), ("b", key(20))]).iter().map(|(_, k)| k.created_at).collect();
        assert_eq!(order, vec![10, 20, 30]);

        let (on_15, on_16, unknown) = (ActionHash::from_raw_36(vec![5u8; 36]), ActionHash::from_raw_36(vec![6u8; 36]), ActionHash::from_raw_36(vec![7u8; 36]));
        let copy_of: std::collections::HashMap<Vec<u8>, ActionHash> = [(on_15.get_raw_39().to_vec(), on_16.clone())].into_iter().collect();
        assert!(matches!(signer_on_v16(&SignerRecord::Identity, &copy_of), Some(SignerRecord::Identity)));
        match signer_on_v16(&SignerRecord::Enrollment { enrollment_record: on_15 }, &copy_of) {
            Some(SignerRecord::Enrollment { enrollment_record }) => assert_eq!(enrollment_record, on_16),
            _ => panic!("the removal names its key's copy"),
        }
        assert!(signer_on_v16(&SignerRecord::Enrollment { enrollment_record: unknown }, &copy_of).is_none(), "a removal whose key was not copied is left for the next round");
        // As the networks write a signer: a unit variant by its name, the others as a map.
        assert_eq!(rmp_serde::to_vec_named(&SignerRecord::Identity).unwrap(), rmp_serde::to_vec_named(&"Identity").unwrap());
    }

    #[test]
    fn the_statements_are_the_registry_statements_the_dna_checks() {
        let identity = [1u8; 32];
        let enrollment = [2u8; 32];
        let device = [3u8; 32];
        assert_eq!(
            enrollment_statement(&identity, &enrollment, 1790000000000),
            format!("flowsta-enrollment-register:v1:{}:{}:1790000000000", base64_standard_encode(&identity), base64_standard_encode(&enrollment))
        );
        assert_eq!(
            removal_statement(&identity, &device, 1790000000000),
            format!("flowsta-device-removed:v1:{}:{}:1790000000000", base64_standard_encode(&identity), hex::encode(Sha256::digest(device)))
        );
        // A unit variant serializes as its name: the DNA's `RemovalSigner::Identity`.
        #[derive(Serialize)]
        enum RemovalSigner {
            Identity,
        }
        assert_eq!(rmp_serde::to_vec_named(&RemovalSigner::Identity).unwrap(), rmp_serde::to_vec_named(&"Identity").unwrap());
    }
}
