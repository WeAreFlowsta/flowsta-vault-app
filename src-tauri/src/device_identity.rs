//! Device-hosted identity: create a sovereign identity in Vault,
//! register it with the Flowsta API, and authenticate via Vault-grant
//! challenge-response. No web password, no API-hosted cells.
//!
//! Signature contracts (must match `api/src/routes/deviceIdentity.js`):
//! - Registration: raw Ed25519 over the canonical UTF-8 string
//!   `flowsta-register-identity:v1:{agentPubKeyB64}:{recoveryLookupHash}:{emailHashHex}:{unixSeconds}`
//!   where emailHash = sha256(lowercase(trim(email))) hex.
//! - Registration of an identity without an email: the same with the other
//!   prefix and no hash,
//!   `flowsta-register-identity-no-email:v1:{agentPubKeyB64}:{recoveryLookupHash}:{unixSeconds}`,
//!   so that neither can be read as the other.
//! - Login: raw Ed25519 over the server-issued challenge string
//!   `flowsta-auth-challenge:v1:{nonce}:{client_id}` - signed exactly as
//!   received; the server rejects unprefixed challenges.

use crate::commands::AppState;
use crate::key_derivation::{
    base64_standard_encode, construct_agent_pub_key_bytes, construct_agent_pub_key_string,
    decode_agent_pub_key_flexible, derive_device_keypair, derive_recovery_lookup_hash, derive_seed,
    sign_with_device_seed, validate_mnemonic, DEVICE_1_CONSTANT,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use tauri::State;

const VAULT_CLIENT_ID: &str = "flowsta-vault";

/// Generate a fresh 24-word BIP39 mnemonic from OS entropy.
/// Vault was restore-only before this - creation is net-new.
#[tauri::command]
pub fn generate_new_mnemonic() -> Result<String, String> {
    use rand::RngCore;
    let mut entropy = [0u8; 32]; // 256 bits -> 24 words
    rand::rngs::OsRng.fill_bytes(&mut entropy);
    let mnemonic = bip39::Mnemonic::from_entropy(&entropy)
        .map_err(|e| format!("Mnemonic generation failed: {}", e))?;
    Ok(mnemonic.to_string())
}

#[derive(Serialize)]
pub struct RegisterResult {
    pub user_id: String,
    pub did: String,
    pub agent_pub_key: String,
    /// Server-generated identicon (from the DID) - the account's default
    /// picture until the user uploads one. The wizard stores it in the
    /// vault config so the identity has a face from the first unlock.
    pub profile_picture: Option<String>,
}

#[derive(Deserialize)]
struct ApiUser {
    id: Option<String>,
    did: Option<String>,
    #[serde(rename = "agentPubKey")]
    agent_pub_key: Option<String>,
    #[serde(rename = "displayName")]
    display_name: Option<String>,
    username: Option<String>,
    #[serde(rename = "profilePicture")]
    profile_picture: Option<String>,
    #[serde(rename = "emailVerified")]
    email_verified: Option<bool>,
}

#[derive(Deserialize)]
struct ApiEnvelope {
    success: Option<bool>,
    user: Option<ApiUser>,
    token: Option<String>,
    error: Option<String>,
    message: Option<String>,
}

fn api_error(status: reqwest::StatusCode, body: &ApiEnvelope, context: &str) -> String {
    // The limiters answer 429 with a human sentence in `error`; give callers
    // one machine code to branch on instead of the raw sentence.
    let code = if status.as_u16() == 429 { "rate_limited" } else { body.error.as_deref().unwrap_or("unknown_error") };
    let msg = body.message.as_deref().unwrap_or("");
    format!("{}: {} ({}) [{}]", context, code, msg, status.as_u16())
}

/// The API refuses a signed request whose timestamp is more than five
/// minutes from ITS clock (`stale_timestamp`). Nearly always the person's
/// device clock is off, and the raw code helped nobody (field report
/// 2026-09-26). The server's `Date` response header says what time it
/// thinks it is; the difference to our clock is the message.
fn clock_skew_message(server_date: Option<&str>) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let server = server_date.and_then(|date| httpdate::parse_http_date(date).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64));
    match server {
        Some(server) if (now - server).abs() >= 60 => {
            let diff = now - server;
            let mins = diff.abs() / 60;
            let amount = if mins >= 120 { format!("{} hours", mins / 60) } else { format!("{} minutes", mins) };
            format!(
                "Your device's clock is about {} {} of the real time. Turn on automatic date and time in your system settings, then try again.",
                amount,
                if diff > 0 { "ahead" } else { "behind" }
            )
        }
        _ => "Your device's clock does not match the real time closely enough. Turn on automatic date and time in your system settings, then try again.".to_string(),
    }
}

fn server_date_header(resp: &reqwest::Response) -> Option<String> {
    resp.headers().get(reqwest::header::DATE).and_then(|v| v.to_str().ok()).map(String::from)
}

/// The server's clock, from its `Date` response header, as unix seconds.
fn server_unix_secs(server_date: Option<&str>) -> Option<u64> {
    server_date
        .and_then(|date| httpdate::parse_http_date(date).ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
}

fn unix_now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A device clock never blocks a person (field report, 2026-09-25): when
/// the API refuses a signed request as `stale_timestamp` and says what
/// time it is, the request is signed again with the server's time and sent
/// once more. Replay protection is unchanged - every retry is a fresh
/// signature and the server keeps its five-minute window. Returns the
/// timestamp to retry with, or None when no retry can help.
fn retry_timestamp(status: reqwest::StatusCode, error: Option<&str>, server_date: Option<&str>, already_retried: bool, context: &str) -> Option<u64> {
    if status.is_success() || error != Some("stale_timestamp") || already_retried {
        return None;
    }
    let server = server_unix_secs(server_date)?;
    log::warn!("[{}] clock skew {}s - retried with the server's time", context, unix_now_secs() as i64 - server as i64);
    Some(server)
}

/// The message an identity's key signs to register it (see the top of this file).
fn registration_message(agent_b64: &str, lookup_hash: &str, email: Option<&str>, ts: u64) -> String {
    match email {
        Some(email) => format!("flowsta-register-identity:v1:{}:{}:{}:{}", agent_b64, lookup_hash, hex::encode(Sha256::digest(email.trim().to_lowercase().as_bytes())), ts),
        None => format!("flowsta-register-identity-no-email:v1:{}:{}:{}", agent_b64, lookup_hash, ts),
    }
}

/// Register a Vault-created identity as a new Flowsta account, with an
/// email or without one.
/// Creates NO cells anywhere - the API stores only the pubkey + credential.
#[tauri::command]
pub async fn register_device_identity(
    api_url: String,
    mnemonic: String,
    email: Option<String>,
    display_name: Option<String>,
) -> Result<RegisterResult, String> {
    if !validate_mnemonic(&mnemonic) {
        return Err("Invalid recovery phrase".into());
    }
    let email = email.filter(|e| !e.trim().is_empty()).map(|e| crate::commands::normalize_email(&e)).transpose()?;

    let signing_key =
        derive_device_keypair(&mnemonic).map_err(|e| format!("Key derivation failed: {}", e))?;
    let pub_key_bytes = signing_key.verifying_key().to_bytes();
    let agent_pub_key_39 = construct_agent_pub_key_bytes(&pub_key_bytes);
    let agent_b64 = base64_standard_encode(&agent_pub_key_39);
    let lookup_hash = derive_recovery_lookup_hash(&mnemonic)
        .map_err(|e| format!("Lookup hash derivation failed: {}", e))?
        .to_lowercase();
    let device_seed = derive_seed(&mnemonic, DEVICE_1_CONSTANT)
        .map_err(|e| format!("Device seed derivation failed: {}", e))?;

    // The identity's enrollment key (see device_registry.rs): its public
    // half goes with the account, so only the phrase or a device of the
    // identity can add a device from the start.
    let enrollment_seed = derive_seed(&mnemonic, crate::key_derivation::ENROLLMENT_CONSTANT)
        .map_err(|e| format!("Enrollment key derivation failed: {}", e))?;

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| format!("HTTP client build failed: {}", e))?;
    let url = format!(
        "{}/auth/register-device-identity",
        api_url.trim_end_matches('/')
    );
    let mut ts = unix_now_secs();
    let mut retried = false;
    let (status, server_date, body) = loop {
        // Canonical registration message - signed raw (no MessagePack).
        let canonical = registration_message(&agent_b64, &lookup_hash, email.as_deref(), ts);
        let signature = hex::encode(sign_with_device_seed(&device_seed, canonical.as_bytes()));
        let (enrollment_key, enrollment_signature) =
            crate::device_registry::enrollment_fields(&pub_key_bytes, &enrollment_seed, ts);
        let resp = client
            .post(&url)
            .json(&serde_json::json!({
                "agent_pub_key": agent_b64,
                "email": email,
                "display_name": display_name,
                "recovery_lookup_hash": lookup_hash,
                "timestamp": ts,
                "signature": signature,
                "enrollment_key": enrollment_key,
                "enrollment_signature": enrollment_signature,
            }))
            .send()
            .await
            .map_err(|e| format!("api_unreachable: registration request failed: {}", e))?;

        let status = resp.status();
        let server_date = server_date_header(&resp);
        let body: ApiEnvelope = resp
            .json()
            .await
            .map_err(|e| format!("Registration response parse failed: {}", e))?;
        if let Some(server_ts) = retry_timestamp(status, body.error.as_deref(), server_date.as_deref(), retried, "register") {
            ts = server_ts;
            retried = true;
            continue;
        }
        break (status, server_date, body);
    };

    if !status.is_success() {
        if body.error.as_deref() == Some("stale_timestamp") {
            let msg = clock_skew_message(server_date.as_deref());
            log::warn!("[register] stale_timestamp - {}", msg);
            return Err(msg);
        }
        return Err(api_error(status, &body, "registration_failed"));
    }

    let user = body.user.ok_or("Registration response missing user")?;
    log::info!(
        "Device identity registered with Flowsta (zero cells): {}",
        user.did.as_deref().unwrap_or("?")
    );
    Ok(RegisterResult {
        user_id: user.id.unwrap_or_default(),
        did: user.did.unwrap_or_default(),
        agent_pub_key: user.agent_pub_key.unwrap_or_else(|| {
            construct_agent_pub_key_string(&pub_key_bytes)
        }),
        profile_picture: user.profile_picture,
    })
}

#[derive(Serialize)]
pub struct VaultGrantResult {
    pub token: String,
    pub did: String,
    pub agent_pub_key: String,
    pub display_name: Option<String>,
    pub username: Option<String>,
    pub profile_picture: Option<String>,
    /// For migrated accounts only: the original (pre-upgrade) web agent
    /// key, recovered from the DID, standard-base64 of the 39-byte form -
    /// the same shape migration stores in `VaultConfig.web_agent_pub_key`.
    /// None for born-device-hosted accounts. Only `restore_device_identity`
    /// fills this in.
    pub web_agent_pub_key: Option<String>,
    /// Whether the account's email is verified (server truth). The Vault
    /// caches it: only a verified email is ever shared with an app.
    pub email_verified: Option<bool>,
}

/// Shared vault-grant flow: fetch a challenge, sign it raw with the device seed,
/// trade the signature for a JWT.
async fn vault_grant(
    api_url: &str,
    device_seed: &[u8; 32],
    agent_b64: &str,
) -> Result<VaultGrantResult, String> {
    // A device the account has said was removed does not keep asking: every
    // try would be refused, and the whole network shares the sign-in limit.
    if crate::device_registry::told_removed() {
        return Err("vault_grant_failed: device_removed".into());
    }
    // 10s timeout: without one, a HUNG (not refused) API held the restore
    // wizard's spinner forever. Send errors carry the `api_unreachable:`
    // marker - the documented offline signal alongside `unknown_agent_key`
    // and `not_device_hosted` in the error contract.
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| format!("HTTP client build failed: {}", e))?;
    let base = api_url.trim_end_matches('/');

    let resp = client
        .post(format!("{}/auth/vault/challenge", base))
        .json(&serde_json::json!({ "client_id": VAULT_CLIENT_ID }))
        .send()
        .await
        .map_err(|e| format!("api_unreachable: challenge request failed: {}", e))?;
    let status = resp.status();
    #[derive(Deserialize)]
    struct ChallengeResp {
        challenge: Option<String>,
        error: Option<String>,
    }
    let ch: ChallengeResp = resp
        .json()
        .await
        .map_err(|e| format!("Challenge parse failed: {}", e))?;
    if !status.is_success() {
        return Err(format!(
            "challenge_failed: {} [{}]",
            ch.error.unwrap_or_default(),
            status.as_u16()
        ));
    }
    let challenge = ch.challenge.ok_or("Challenge response missing challenge")?;

    // Domain separation: the challenge string is signed exactly as received.
    let signature = base64_standard_encode(&sign_with_device_seed(
        device_seed,
        challenge.as_bytes(),
    ));

    let mut token_request = serde_json::json!({
        "challenge": challenge,
        "agent_pub_key": agent_b64,
        "signature": signature,
    });
    // This device signs beside the identity key (see device_registry.rs).
    if let Some((device_key, device_signature)) = crate::device_registry::cosign(&challenge) {
        token_request["device_key"] = serde_json::json!(device_key);
        token_request["device_signature"] = serde_json::json!(device_signature);
    }

    let resp = client
        .post(format!("{}/auth/vault/token", base))
        .json(&token_request)
        .send()
        .await
        .map_err(|e| format!("api_unreachable: token request failed: {}", e))?;
    let status = resp.status();
    let body: ApiEnvelope = resp
        .json()
        .await
        .map_err(|e| format!("Token response parse failed: {}", e))?;
    if !status.is_success() {
        // Preserve the machine-readable code - the restore path branches on it.
        crate::device_registry::note_answer(body.error.as_deref().unwrap_or(""));
        return Err(api_error(status, &body, "vault_grant_failed"));
    }

    let user = body.user.ok_or("Token response missing user")?;
    Ok(VaultGrantResult {
        token: body.token.ok_or("Token response missing token")?,
        did: user.did.unwrap_or_default(),
        agent_pub_key: user.agent_pub_key.unwrap_or_default(),
        display_name: user.display_name,
        username: user.username,
        profile_picture: user.profile_picture,
        web_agent_pub_key: None,
        email_verified: user.email_verified,
    })
}

/// Vault-grant with explicit key material - used by the account-migration
/// flow (and its staging test) where the seed is derived from the phrase
/// in hand rather than read from an unlocked vault.
pub(crate) async fn vault_grant_with_seed(
    api_url: &str,
    device_seed: &[u8; 32],
    agent_b64: &str,
) -> Result<VaultGrantResult, String> {
    vault_grant(api_url, device_seed, agent_b64).await
}

/// Authenticate the unlocked vault's device identity with the API.
/// Usable any time post-unlock (e.g. to refresh a session for API calls).
#[tauri::command]
pub async fn vault_grant_login(
    api_url: String,
    state: State<'_, Arc<AppState>>,
) -> Result<VaultGrantResult, String> {
    let (seed_vec, agent_b64) = {
        let config = state.vault_config.lock().unwrap();
        let cfg = config.as_ref().ok_or("Vault is locked")?;
        (
            cfg.device_seed.clone().ok_or("No device seed in vault")?,
            cfg.agent_pub_key_raw_b64
                .clone()
                .ok_or("No raw agent key in vault")?,
        )
    };
    let mut seed = [0u8; 32];
    if seed_vec.len() != 32 {
        return Err("Invalid device seed length".into());
    }
    seed.copy_from_slice(&seed_vec);

    let result = vault_grant(&api_url, &seed, &agent_b64).await?;

    // Self-heal for migrated vaults whose config lacks the original web
    // agent key - the account DID still embeds it.
    let needs_web_key = {
        let config = state.vault_config.lock().unwrap();
        config
            .as_ref()
            .map(|c| {
                c.hosting_model.as_deref() == Some("device-hosted")
                    && c.web_agent_pub_key.is_none()
            })
            .unwrap_or(false)
    };
    if needs_web_key {
        if let Some(key_b64) = derive_legacy_web_key(&result.did, &agent_b64) {
            log::info!("Recovered legacy web agent key from account DID - persisting");
            crate::commands::persist_web_agent_pub_key(state.inner(), &key_b64);
        }
    }

    Ok(result)
}

/// Reconcile the account layer after an OFFLINE restore: one A4 grant
/// fills the fields the offline path couldn't fetch (username, display
/// name, picture, legacy web key), then clears `pending_reconcile`.
///
/// Cadence contract (API-audit): the challenge endpoint allows 20/15min
/// per IP and every SUCCESSFUL grant writes an auth_events row - so this
/// is attempted once per conductor start plus once when the frontend
/// sees the API come back online. Never a poll loop.
///
/// Fill rule: only-None fields - offline in-app edits are never
/// clobbered.
pub(crate) async fn reconcile_account_layer(
    state: &Arc<AppState>,
    api_url: &str,
    app_handle: &tauri::AppHandle,
) {
    use tauri::Emitter;

    let (pending, pending_registration, seed_vec, agent_b64) = {
        let config = state.vault_config.lock().unwrap();
        match config.as_ref() {
            Some(c) => (
                c.pending_reconcile,
                c.pending_registration,
                c.device_seed.clone(),
                c.agent_pub_key_raw_b64.clone(),
            ),
            None => (false, false, None, None),
        }
    };
    if !pending && !pending_registration {
        return;
    }

    // Offline-created identities register FIRST (a grant can't succeed for
    // an unregistered key). Idempotent: agent_key_already_registered counts
    // as attached, so an interrupted run just repeats harmlessly.
    let mut registration_attached = false;
    if pending_registration {
        match register_deferred(state, api_url).await {
            Ok(()) => {
                registration_attached = true;
                *state.registration_conflict.lock().unwrap() = false;
            }
            Err(e) if e.contains("api_unreachable") => {
                log::info!("[reconcile] API still unreachable - retrying on next unlock/online");
                return;
            }
            Err(e) if e.contains("email_already_registered") => {
                log::warn!("[reconcile] deferred registration: email already registered - asking for a different address");
                *state.registration_conflict.lock().unwrap() = true;
                // The Overview learns about the conflict by refetching
                // get_identity - which it only does on an event. Without
                // this emit the collision UI never appeared (drill find).
                let _ = app_handle.emit("profile-updated", serde_json::json!({}));
                return;
            }
            Err(e) => {
                log::warn!("[reconcile] deferred registration failed: {}", e);
                return;
            }
        }
    }
    let (Some(seed_vec), Some(agent_b64)) = (seed_vec, agent_b64) else {
        return;
    };
    if seed_vec.len() != 32 {
        return;
    }
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&seed_vec);

    match vault_grant(api_url, &seed, &agent_b64).await {
        Ok(grant) => {
            let legacy_web_key = derive_legacy_web_key(&grant.did, &agent_b64);

            // Persist under the cached passphrase, read UNDER the config lock
            // (a password change swaps it while holding that lock).
            let vault_path = state.vault_path.lock().unwrap().clone();
            {
                let mut config = state.vault_config.lock().unwrap();
                let passphrase = crate::commands::live_passphrase(state);
                let Some(pw) = passphrase else {
                    log::warn!("[reconcile] skipped: no cached passphrase");
                    return;
                };
                if let Some(cfg) = config.as_mut() {
                    if cfg.display_name.is_none() {
                        cfg.display_name = grant.display_name.clone();
                    }
                    if cfg.web_username.is_none() {
                        cfg.web_username = grant.username.clone();
                    }
                    if cfg.profile_picture.is_none() {
                        cfg.profile_picture = grant.profile_picture.clone();
                    }
                    if cfg.web_agent_pub_key.is_none() {
                        cfg.web_agent_pub_key = legacy_web_key.clone();
                    }
                    cfg.pending_reconcile = false;
                    if registration_attached {
                        cfg.pending_registration = false;
                    }
                    match crate::vault::encrypt_vault(cfg, &pw) {
                        Ok(mut encrypted) => {
                            encrypted.display_email =
                                cfg.web_email.clone().or(cfg.web_username.clone());
                            if let Err(e) = crate::vault::save_vault(&vault_path, &encrypted) {
                                log::warn!("[reconcile] persist failed (non-fatal): {}", e);
                            }
                        }
                        Err(e) => log::warn!("[reconcile] encrypt failed (non-fatal): {}", e),
                    }
                }
            }
            if let Some(ref key) = legacy_web_key {
                *state.linked_web_agent_key.lock().unwrap() = Some(key.clone());
            }
            // The frontend refetches profile + signatures on this event.
            let _ = app_handle.emit("profile-synced", ());
            log::info!("[reconcile] account layer reattached - pending_reconcile cleared");
        }
        Err(e) if e.contains("api_unreachable") => {
            log::info!("[reconcile] API still unreachable - retrying on next unlock/online");
        }
        Err(e) if e.contains("unknown_agent_key") => {
            // Offline-restored phrase with no registered account. Leave the
            // flag set: Build 2's deferred registration is the eventual
            // answer; retries are cheap (failed grants write nothing).
            log::info!("[reconcile] no Flowsta account for this identity yet - leaving pending");
        }
        Err(e) if e.contains("not_device_hosted") => {
            log::warn!(
                "[reconcile] this phrase belongs to a custodial flowsta.com account - \
                 restore online (or sign in with the Flowsta account) to upgrade it"
            );
        }
        Err(e) => {
            log::warn!("[reconcile] grant failed: {}", e);
            // A refusal that is not about this identity (a rate limit, a
            // server error) is tried again later, a few times: without this
            // the notice stayed until the next start (11-18: two 429s on
            // staging and "Reattaching your Flowsta account" for the rest
            // of the session).
            schedule_reconcile_retry();
        }
    }
}

/// When a failed reattach is tried again, and how many times this session.
static RECONCILE_RETRY: std::sync::Mutex<(u32, Option<std::time::Instant>)> = std::sync::Mutex::new((0, None));
/// Waits before each further try: 2, 10 and 30 minutes. Four grants an hour
/// at the most, well inside the challenge endpoint's 20 per 15 minutes.
const RECONCILE_RETRY_AFTER_SECS: [u64; 3] = [120, 600, 1800];

/// How long to wait before the next try after `failed` earlier tries this
/// session, or `None`: enough tries, the next start asks again.
fn reconcile_retry_wait(failed: u32) -> Option<u64> {
    RECONCILE_RETRY_AFTER_SECS.get(failed as usize).copied()
}

fn schedule_reconcile_retry() {
    let mut retry = RECONCILE_RETRY.lock().unwrap();
    retry.1 = reconcile_retry_wait(retry.0).map(|secs| std::time::Instant::now() + std::time::Duration::from_secs(secs));
    retry.0 += 1;
}

/// Whether a scheduled retry is due now; taking it clears it.
fn reconcile_retry_due() -> bool {
    let mut retry = RECONCILE_RETRY.lock().unwrap();
    match retry.1 {
        Some(at) if std::time::Instant::now() >= at => {
            retry.1 = None;
            true
        }
        _ => false,
    }
}

/// Called from the devices round: a reattach that failed earlier is tried
/// again when its wait is over. A no-op otherwise.
pub(crate) async fn retry_reconcile_if_due(state: &Arc<AppState>, api_url: &str, app_handle: &tauri::AppHandle) {
    if !reconcile_retry_due() {
        return;
    }
    // Reattached meanwhile (the page asks when Flowsta comes back): nothing to do or say.
    let pending = state.vault_config.lock().unwrap().as_ref().map(|c| c.pending_reconcile || c.pending_registration).unwrap_or(false);
    if !pending {
        return;
    }
    log::info!("[reconcile] trying again to reattach the account");
    reconcile_account_layer(state, api_url, app_handle).await;
}

#[cfg(test)]
mod reconcile_retry_tests {
    use super::*;

    /// A failed reattach is tried again after 2, 10 and 30 minutes, then
    /// not again this session: four grants an hour at the most, where the
    /// challenge endpoint allows twenty in fifteen minutes.
    #[test]
    fn a_failed_reattach_is_tried_again_three_times_with_longer_waits() {
        assert_eq!(reconcile_retry_wait(0), Some(120));
        assert_eq!(reconcile_retry_wait(1), Some(600));
        assert_eq!(reconcile_retry_wait(2), Some(1800));
        assert_eq!(reconcile_retry_wait(3), None);
        assert_eq!(reconcile_retry_wait(40), None);
        let within_an_hour: u64 = RECONCILE_RETRY_AFTER_SECS.iter().sum();
        assert!(within_an_hour <= 3600 && RECONCILE_RETRY_AFTER_SECS.len() + 1 <= 4);
    }
}

/// Deferred A3 registration for an offline-CREATED identity. Everything
/// the canonical registration message needs survives in the config:
/// device_seed signs, agent_pub_key_raw_b64 + recovery_lookup_hash +
/// web_email + display_name fill the payload (fresh timestamp - the
/// server enforces a 5-minute staleness window, so signing happens at
/// ATTACH time, not create time).
///
/// Returns Ok(()) when the account exists after the call (fresh
/// registration OR agent_key_already_registered - idempotent), and the
/// raw error code otherwise (email_already_registered is the one the
/// UI acts on).
async fn register_deferred(state: &Arc<AppState>, api_url: &str) -> Result<(), String> {
    let (seed_vec, agent_b64, lookup_hash, email, display_name) = {
        let config = state.vault_config.lock().unwrap();
        let cfg = config.as_ref().ok_or("Vault is locked")?;
        (
            cfg.device_seed.clone().ok_or("No device seed")?,
            cfg.agent_pub_key_raw_b64.clone().ok_or("No raw agent key")?,
            cfg.recovery_lookup_hash.clone().ok_or("No lookup hash")?,
            cfg.web_email.clone().map(|e| e.trim().to_string()).filter(|e| !e.is_empty()),
            cfg.display_name.clone(),
        )
    };
    if seed_vec.len() != 32 {
        return Err("Invalid device seed length".into());
    }
    let mut device_seed = [0u8; 32];
    device_seed.copy_from_slice(&seed_vec);

    let lookup_hash = lookup_hash.to_lowercase();

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| format!("HTTP client build failed: {}", e))?;
    let mut ts = unix_now_secs();
    let mut retried = false;
    let (status, server_date, body) = loop {
        let canonical = registration_message(&agent_b64, &lookup_hash, email.as_deref(), ts);
        let signature = hex::encode(sign_with_device_seed(&device_seed, canonical.as_bytes()));
        let resp = client
            .post(format!(
                "{}/auth/register-device-identity",
                api_url.trim_end_matches('/')
            ))
            .json(&serde_json::json!({
                "agent_pub_key": agent_b64,
                "email": email,
                "display_name": display_name,
                "recovery_lookup_hash": lookup_hash,
                "timestamp": ts,
                "signature": signature,
            }))
            .send()
            .await
            .map_err(|e| format!("api_unreachable: registration request failed: {}", e))?;

        let status = resp.status();
        let server_date = server_date_header(&resp);
        let body: ApiEnvelope = resp
            .json()
            .await
            .map_err(|e| format!("Registration response parse failed: {}", e))?;
        if let Some(server_ts) = retry_timestamp(status, body.error.as_deref(), server_date.as_deref(), retried, "reconcile") {
            ts = server_ts;
            retried = true;
            continue;
        }
        break (status, server_date, body);
    };

    if body.error.as_deref() == Some("stale_timestamp") {
        log::warn!("[reconcile] stale_timestamp - {}", clock_skew_message(server_date.as_deref()));
    }
    if status.is_success() {
        // Seed the identicon the server just generated, matching the
        // online create path - only if the user hasn't set a picture.
        if let Some(pic) = body.user.and_then(|u| u.profile_picture) {
            let mut config = state.vault_config.lock().unwrap();
            if let Some(cfg) = config.as_mut() {
                if cfg.profile_picture.is_none() {
                    cfg.profile_picture = Some(pic);
                }
            }
        }
        log::info!("[reconcile] deferred registration landed - account attached");
        return Ok(());
    }
    let code = body.error.as_deref().unwrap_or("registration_failed");
    if code == "agent_key_already_registered" {
        log::info!("[reconcile] deferred registration: key already registered - treating as attached");
        return Ok(());
    }
    Err(code.to_string())
}

/// Change the email for a pending (offline-created) registration, or go on
/// without one, and
/// retry the attach immediately - the Overview's email_already_registered
/// banner calls this.
#[tauri::command]
pub async fn update_pending_registration_email(
    api_url: String,
    email: Option<String>,
    app_handle: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let email = email.map(|e| crate::commands::normalize_email(&e)).transpose()?;
    // Persist the new address (set_web_email pattern; passphrase read under
    // the config lock).
    {
        let vault_path = state.vault_path.lock().unwrap().clone();
        let mut config = state.vault_config.lock().unwrap();
        let passphrase = crate::commands::live_passphrase(state.inner());
        let Some(pw) = passphrase else {
            return Err("Vault is locked".into());
        };
        let cfg = config.as_mut().ok_or("Vault is locked")?;
        cfg.web_email = email;
        if let Ok(mut encrypted) = crate::vault::encrypt_vault(cfg, &pw) {
            encrypted.display_email = cfg.web_email.clone().or(cfg.web_username.clone());
            let _ = crate::vault::save_vault(&vault_path, &encrypted);
        }
    }
    *state.registration_conflict.lock().unwrap() = false;
    reconcile_account_layer(state.inner(), &api_url, &app_handle).await;
    // Report the (possibly repeated) conflict so the UI can react in-line.
    if *state.registration_conflict.lock().unwrap() {
        return Err("email_already_registered".into());
    }
    Ok(())
}

/// Frontend-triggered reconcile attempt - invoked when the connectivity
/// poll observes the API coming back online (and harmless any other
/// time: no-ops instantly unless `pending_reconcile` is set).
#[tauri::command]
pub async fn attempt_account_reconcile(
    api_url: String,
    app_handle: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    reconcile_account_layer(state.inner(), &api_url, &app_handle).await;
    Ok(())
}

/// If `did` embeds an agent key DIFFERENT from ours, return it in the
/// vault-config shape (standard base64 of the 39-byte key). A migrated
/// account's DID carries its original (pre-upgrade) web agent key; a
/// born-device-hosted account's DID embeds the device key itself.
pub(crate) fn derive_legacy_web_key(did: &str, device_agent_b64: &str) -> Option<String> {
    let did_key = did.strip_prefix("did:flowsta:")?;
    let did_39 = decode_agent_pub_key_flexible(did_key)?;
    let device = crate::commands::base64_standard_decode(device_agent_b64).ok()?;
    if device.len() != 39 || did_39[3..35] == device[3..35] {
        return None;
    }
    Some(base64_standard_encode(&did_39))
}

/// Startup self-heal: recover a migrated account's original web agent key
/// from its DID when the vault config lacks it (phrase restores that
/// predate the wizard-side recovery). Runs after conductor startup; cheap
/// no-op when nothing is missing, silent no-op offline.
pub(crate) async fn heal_web_agent_key_from_did(
    state: &std::sync::Arc<crate::AppState>,
    api_url: &str,
) {
    let (needs, seed_vec, agent_b64) = {
        let config = state.vault_config.lock().unwrap();
        match config.as_ref() {
            Some(c) => (
                c.hosting_model.as_deref() == Some("device-hosted")
                    && c.web_agent_pub_key.is_none(),
                c.device_seed.clone(),
                c.agent_pub_key_raw_b64.clone(),
            ),
            None => (false, None, None),
        }
    };
    if !needs {
        return;
    }
    let (Some(seed_vec), Some(agent_b64)) = (seed_vec, agent_b64) else {
        return;
    };
    if seed_vec.len() != 32 {
        return;
    }
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&seed_vec);

    match vault_grant(api_url, &seed, &agent_b64).await {
        Ok(grant) => {
            if let Some(key_b64) = derive_legacy_web_key(&grant.did, &agent_b64) {
                log::info!("Recovered legacy web agent key from account DID - persisting");
                crate::commands::persist_web_agent_pub_key(state, &key_b64);
            } else {
                log::info!("Web-key heal: DID matches device key (born device-hosted) - nothing to recover");
            }
        }
        Err(e) => log::info!("Web-key heal grant skipped (offline?): {}", e),
    }
}

/// Restore a device-hosted identity from the recovery phrase alone.
/// Derives the key, proves it via challenge-response, and returns the account's
/// public profile so the wizard can rebuild local state. Never re-registers.
///
/// Error contract for the wizard:
/// - contains `unknown_agent_key` -> no device-hosted account for this phrase
/// - contains `not_device_hosted` -> phrase belongs to a custodial web account
///   (use the restore-from-web sign-in path instead)
/// - contains `api_unreachable` -> Flowsta's API can't be reached - offer the
///   OFFLINE restore (identity rebuilds locally; account layer reconciles
///   when the API returns)
#[tauri::command]
pub async fn restore_device_identity(
    api_url: String,
    mnemonic: String,
    state: State<'_, Arc<AppState>>,
) -> Result<VaultGrantResult, String> {
    let install_id = crate::paths::install_id(&state.data_dir).ok_or("no install id")?;
    restore_device_identity_inner(api_url, mnemonic, &install_id).await
}

/// The phrase door. This device is added to the identity's account BEFORE
/// it signs in: an account that has removed a device accepts a sign-in
/// only from a device it knows. The phrase holder may add a device (the
/// enrollment key is derived from the phrase), so: make this device's own
/// key, register it with the enrollment key's signature, then sign in as
/// that device. Setup takes the same key.
pub(crate) async fn restore_device_identity_inner(
    api_url: String,
    mnemonic: String,
    install_id: &str,
) -> Result<VaultGrantResult, String> {
    if !validate_mnemonic(&mnemonic) {
        return Err("Invalid recovery phrase".into());
    }
    let signing_key =
        derive_device_keypair(&mnemonic).map_err(|e| format!("Key derivation failed: {}", e))?;
    let pub_key_bytes = signing_key.verifying_key().to_bytes();
    let device_39 = construct_agent_pub_key_bytes(&pub_key_bytes);
    let agent_b64 = base64_standard_encode(&device_39);
    let device_seed = derive_seed(&mnemonic, DEVICE_1_CONSTANT)
        .map_err(|e| format!("Device seed derivation failed: {}", e))?;
    let enrollment_seed = derive_seed(&mnemonic, crate::key_derivation::ENROLLMENT_CONSTANT)
        .map_err(|e| format!("Enrollment key derivation failed: {}", e))?;

    let conductor_seed = crate::key_derivation::new_conductor_seed();
    crate::device_registry::register_new_device(&api_url, &agent_b64, &device_seed, &conductor_seed, install_id, &enrollment_seed)
        .await?;
    crate::device_registry::set_device_signer(Some(conductor_seed));
    let granted = vault_grant(&api_url, &device_seed, &agent_b64).await;
    if granted.is_err() {
        crate::device_registry::set_device_signer(None);
    }
    let mut result = granted?;
    crate::device_registry::hold_joining_seed(conductor_seed);

    // A migrated account keeps the DID minted for its ORIGINAL web agent
    // key; a born-device-hosted account's DID embeds the device key. When
    // the DID's key differs from ours, it is the legacy web agent - the
    // handle to the account's pre-upgrade signatures. Migration persists
    // it in the vault config; a phrase restore must recover it here or
    // linked-signature reads start from a cold DHT walk instead.
    result.web_agent_pub_key = derive_legacy_web_key(&result.did, &agent_b64);
    if result.web_agent_pub_key.is_some() {
        log::info!("Restore: DID carries a legacy web agent key (migrated account)");
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAGING: &str = "https://auth-api-staging.flowsta.com";

    fn now_ms() -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64
    }

    /// The two registrations cannot pass for one another, and neither changes
    /// with how the address was typed.
    #[test]
    fn what_is_signed_to_register_says_whether_there_is_an_email() {
        let with = registration_message("KEY", "lookup", Some(" Sam@Example.com "), 7);
        assert_eq!(with, registration_message("KEY", "lookup", Some("sam@example.com"), 7));
        assert_eq!(with, format!("flowsta-register-identity:v1:KEY:lookup:{}:7", hex::encode(Sha256::digest(b"sam@example.com"))));
        assert_eq!(registration_message("KEY", "lookup", None, 7), "flowsta-register-identity-no-email:v1:KEY:lookup:7");
    }

    /// An identity without an email, against the live STAGING API: it
    /// registers and is there to be restored.
    #[tokio::test]
    #[ignore]
    async fn an_identity_without_an_email_registers_on_staging() {
        let mnemonic = generate_new_mnemonic().unwrap();
        let reg = register_device_identity(STAGING.into(), mnemonic.clone(), None, None).await.expect("registered without an email");
        assert!(reg.did.starts_with("did:flowsta:uhCAk"), "did: {}", reg.did);
        let restored = restore_device_identity_inner(STAGING.into(), mnemonic, &hex::encode(&crate::key_derivation::new_conductor_seed()[..16])).await.expect("restored");
        assert_eq!((restored.did, restored.email_verified), (reg.did, Some(false)));
    }

    /// Full register + restore contract test against the live STAGING API using the real
    /// derivation + signing code. Ignored by default - run explicitly:
    /// `cargo test --lib device_identity -- --ignored`
    #[tokio::test]
    #[ignore]
    async fn test_register_and_restore_against_staging() {
        // Fresh phrase
        let mnemonic = generate_new_mnemonic().unwrap();
        assert_eq!(mnemonic.split(' ').count(), 24);

        let email = format!(
            "btest-{}@example.com",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs()
        );

        // Register
        let reg = register_device_identity(
            STAGING.into(),
            mnemonic.clone(),
            Some(email.clone()),
            Some("Device Test".into()),
        )
        .await
        .expect("registration should succeed");
        assert!(reg.did.starts_with("did:flowsta:uhCAk"), "did: {}", reg.did);
        assert!(!reg.user_id.is_empty());

        // Duplicate registration must be rejected (409 - restore is the re-entry path)
        let dup = register_device_identity(
            STAGING.into(),
            mnemonic.clone(),
            Some(email.clone()),
            None,
        )
        .await;
        assert!(
            dup.as_ref().err().map(|e| e.contains("agent_key_already_registered")).unwrap_or(false),
            "duplicate registration must 409: {:?}",
            dup.as_ref().err()
        );

        // Restore from phrase alone (challenge-response). The phrase door
        // registers this device first, then signs in as it.
        let first_install = hex::encode(&crate::key_derivation::new_conductor_seed()[..16]);
        let restored = restore_device_identity_inner(STAGING.into(), mnemonic.clone(), &first_install)
            .await
            .expect("restore should succeed");
        assert_eq!(restored.did, reg.did, "restore must recover the SAME identity");
        assert_eq!(restored.display_name.as_deref(), Some("Device Test"));
        assert!(!restored.token.is_empty(), "restore must yield a session token");
        let first_device = crate::device_registry::take_joining_seed().expect("the key setup would take");
        crate::device_registry::set_device_signer(None);

        // That device removes itself. From here the account accepts a
        // sign-in only from a device it knows (the 2026-10-05 session bug).
        let identity_seed = derive_seed(&mnemonic, DEVICE_1_CONSTANT).unwrap();
        let agent_b64 = base64_standard_encode(&construct_agent_pub_key_bytes(
            &crate::key_derivation::public_key_of_seed(&identity_seed),
        ));
        let target = base64_standard_encode(&crate::key_derivation::public_key_of_seed(&first_device));
        let removal = crate::device_registry::removal_body(&agent_b64, &identity_seed, &first_device, &target, now_ms()).unwrap();
        let removed = reqwest::Client::new()
            .post(format!("{}/auth/devices/remove", STAGING))
            .json(&removal)
            .send()
            .await
            .unwrap();
        assert_eq!(removed.status().as_u16(), 200, "the first device removes itself");
        let plain = vault_grant(STAGING, &identity_seed, &agent_b64).await;
        assert!(
            plain.as_ref().err().map(|e| e.contains("vault_update_required")).unwrap_or(false),
            "a sign-in naming no device is now told to update: {:?}",
            plain.as_ref().err()
        );
        // The phrase door still works: it adds the new device before signing in.
        let second_install = hex::encode(&crate::key_derivation::new_conductor_seed()[..16]);
        let again = restore_device_identity_inner(STAGING.into(), mnemonic.clone(), &second_install)
            .await
            .expect("restore after a removal should succeed");
        assert_eq!(again.did, reg.did);
        assert!(crate::device_registry::take_joining_seed().is_some());
        crate::device_registry::set_device_signer(None);

        // A wrong phrase must NOT find an account
        let other = generate_new_mnemonic().unwrap();
        let miss = restore_device_identity_inner(STAGING.into(), other, &first_install).await;
        assert!(
            miss.as_ref().err().map(|e| e.contains("unknown_agent_key")).unwrap_or(false),
            "unknown phrase must be rejected: {:?}",
            miss.as_ref().err()
        );

        // C3: the web phrase-reset path must refuse this device-hosted account.
        // The server recomputes the lookup hash from the phrase, so this uses
        // the real cross-language derivation - a faithful end-to-end check.
        let reset = reqwest::Client::new()
            .post(format!("{}/auth/reset-password-with-phrase", STAGING))
            .json(&serde_json::json!({
                "recoveryPhrase": mnemonic,
                "newPassword": "irrelevant-should-be-refused-1",
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(
            reset.status().as_u16(),
            403,
            "device-hosted phrase-reset must be refused"
        );
        let reset_body: serde_json::Value = reset.json().await.unwrap();
        assert_eq!(
            reset_body["error"], "device_hosted_account",
            "reset refusal reason: {:?}",
            reset_body
        );
    }
}

#[cfg(test)]
mod clock_skew_tests {
    use super::*;
    fn http_date(secs_from_now: i64) -> String {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64
            + secs_from_now;
        httpdate_string(t)
    }
    fn httpdate_string(unix: i64) -> String {
        // RFC 7231 IMF-fixdate without a date crate: days since epoch → civil date.
        let days = unix.div_euclid(86_400);
        let secs = unix.rem_euclid(86_400);
        let (h, m, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
        // civil_from_days (Howard Hinnant)
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let mth = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = if mth <= 2 { y + 1 } else { y };
        let wd = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][days.rem_euclid(7) as usize];
        let mn = ["Jan","Feb","Mar","Apr","May","Jun","Jul","Aug","Sep","Oct","Nov","Dec"][(mth - 1) as usize];
        format!("{}, {:02} {} {} {:02}:{:02}:{:02} GMT", wd, d, mn, y, h, m, s)
    }
    #[test]
    fn says_how_far_and_which_way() {
        // our clock is 12 minutes AHEAD of the server = server date 12 min ago
        let m = clock_skew_message(Some(&http_date(-12 * 60)));
        assert!(m.contains("12 minutes ahead"), "{}", m);
        // 3 hours behind
        let m = clock_skew_message(Some(&http_date(3 * 3600)));
        assert!(m.contains("3 hours behind"), "{}", m);
        // no header or an unparseable one: the plain sentence
        assert!(clock_skew_message(None).starts_with("Your device's clock does not match"));
        assert!(clock_skew_message(Some("garbage")).starts_with("Your device's clock does not match"));
    }

    #[test]
    fn a_stale_timestamp_with_a_server_date_is_retried_once_with_the_servers_time() {
        let bad = reqwest::StatusCode::UNAUTHORIZED;
        let date = http_date(-10 * 60);
        let server = server_unix_secs(Some(&date)).unwrap();
        assert_eq!(retry_timestamp(bad, Some("stale_timestamp"), Some(&date), false, "t"), Some(server));
        // Once only; never without the server's time; never for another error or a success.
        assert_eq!(retry_timestamp(bad, Some("stale_timestamp"), Some(&date), true, "t"), None);
        assert_eq!(retry_timestamp(bad, Some("stale_timestamp"), None, false, "t"), None);
        assert_eq!(retry_timestamp(bad, Some("stale_timestamp"), Some("garbage"), false, "t"), None);
        assert_eq!(retry_timestamp(bad, Some("email_already_registered"), Some(&date), false, "t"), None);
        assert_eq!(retry_timestamp(reqwest::StatusCode::OK, Some("stale_timestamp"), Some(&date), false, "t"), None);
    }
}
