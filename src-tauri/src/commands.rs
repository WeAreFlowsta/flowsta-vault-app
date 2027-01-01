use crate::key_derivation::{
    base64_standard_encode, build_sorted_agent_pair_payload, construct_agent_pub_key_bytes,
    construct_agent_pub_key_string, derive_device_keypair, derive_recovery_lookup_hash,
    derive_seed, msgpack_encode_bytes, sign_with_device_seed, validate_mnemonic,
    DEVICE_1_CONSTANT,
};
use crate::conductor::ConductorStatus;
use crate::vault::{
    decrypt_vault, encrypt_vault, load_vault, save_vault, vault_exists, VaultConfig,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tauri::{Emitter, State};
// Release-only: the resource-dir arms in the conductor start/recovery paths
// call `app_handle.path()`, which the Manager trait provides. cfg-guarded so
// debug builds don't flag it unused and tempt another cleanup - removing it
// breaks ONLY release builds (the trap that failed the first 1.0.0-beta1 CI).
#[cfg(not(debug_assertions))]
use tauri::Manager;

/// AppWebsocket request timeout for the signature-fetch + sign / revoke /
/// amend paths. The holochain_websocket default is **60 s** - fine for a
/// warm conductor, but on first launch with a returning agent the DHT
/// hasn't yet gossiped the agent's history in, and `get_links` / `get`
/// calls inside the signing zome can easily exceed a minute waiting for
/// peer data. The Vault log "Websocket error: Timeout" is exactly this
/// firing. 300 s covers realistic cold-start DHT warmup; the loading UX
/// holds the user with a progress message while it runs.
pub(crate) fn long_request_ws_config() -> Arc<holochain_client::WebsocketConfig> {
    let mut cfg = holochain_client::WebsocketConfig::CLIENT_DEFAULT;
    cfg.default_request_timeout = std::time::Duration::from_secs(300);
    Arc::new(cfg)
}

/// Short-fuse config for calls wrapped in a retry loop. set_thumbnail's
/// zome fn opens with a network get_links that can hang for minutes on a
/// cold conductor - better to fail an attempt fast and retry than to hold
/// the caller for the full 5-minute default.
pub(crate) fn retryable_request_ws_config() -> Arc<holochain_client::WebsocketConfig> {
    let mut cfg = holochain_client::WebsocketConfig::CLIENT_DEFAULT;
    cfg.default_request_timeout = std::time::Duration::from_secs(45);
    Arc::new(cfg)
}

// ── Connected Sites tracking ────────────────────────────────────────

/// A site (browser origin) that has made requests to the IPC server.
#[derive(Clone, Serialize)]
pub struct ConnectedSite {
    pub origin: String,
    pub first_seen: i64,
    pub last_request: i64,
    pub request_count: u64,
    pub last_action: String,
    /// Whether this origin was given a sign-in since the Vault started.
    pub has_authenticated: bool,
    /// When it last was, in unix seconds.
    #[serde(default)]
    pub last_sign_in: Option<i64>,
    /// Whether this origin is auto-approved for /authenticate (populated at query time).
    pub trusted: bool,
    /// The app this origin belongs to, once a link or link-status call
    /// named it: the Connections page shows one row per app.
    #[serde(default)]
    pub client_id: Option<String>,
}

/// What the sign-in dialog shows. Held in the request queue as the request's
/// summary (requests.rs), with `id` the queue's id.
#[derive(Clone, Serialize, Deserialize)]
pub struct AuthRequestInfo {
    pub id: String,
    pub app_name: String,
    pub origin: Option<String>,
    pub reason: Option<String>,
    /// The registered app this sign-in is for (None for unregistered callers).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    /// Scopes the app asked for and is registered for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scopes: Vec<String>,
    /// The address that will be shared if the user allows - present only
    /// when `email` is requested AND the Vault holds a verified email.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share_email: Option<String>,
    /// `email` was requested but the Vault's email is not verified yet, so
    /// nothing will be shared (the dialog says so).
    #[serde(default)]
    pub email_unverified: bool,
    /// `email` was requested and the Vault holds none: the window asks for
    /// one first.
    #[serde(default)]
    pub email_missing: bool,
    /// The registered app's own name, where this origin is known to be
    /// that app's. `app_name` is what the caller calls itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub known_name: Option<String>,
    /// This origin speaks for the app `client_id` names: what is shared
    /// with it stands among the person's connections.
    #[serde(default)]
    pub bound: bool,
    /// "Without asking me" would be kept to for this caller.
    #[serde(default)]
    pub can_remember: bool,
}

/// One app's email grant, filed when the user allowed `email` in a Vault
/// dialog. Keyed by client_id in `email-grants.json`. The address itself is
/// never stored here - it is read live from the vault config, so a change
/// of email flows through automatically.
#[derive(Clone, Serialize, Deserialize)]
pub struct EmailGrant {
    pub app_name: String,
    pub granted_at: i64,
    /// True once the server has the same grant on file (/auth/email-grant).
    /// False = filed locally while offline; retried on the next sign-in.
    #[serde(default)]
    pub synced: bool,
}

/// API-verified app info returned by /api/v1/apps/verify.
#[derive(Clone, Serialize, Deserialize)]
pub struct VerifiedAppInfo {
    pub name: String,
    pub description: Option<String>,
    pub app_type: String,
    pub logo_url: Option<String>,
    pub scopes: Vec<String>,
    pub organization_name: Option<String>,
    /// The web app that belongs to this desktop app (dev portal
    /// `companion_client_id`): a linked desktop app may have the web-login
    /// challenge for its companion signed, so its web app opens signed in.
    #[serde(default)]
    pub companion_client_id: Option<String>,
    /// The origins the app's maker registered for it (empty: none
    /// registered). A link request for the app from any other origin is
    /// refused.
    #[serde(default)]
    pub allowed_origins: Vec<String>,
    /// What the app's maker says it lets people do in a team, as the
    /// registration gives it. Read and checked where it is used.
    #[serde(default)]
    pub team_powers: Option<serde_json::Value>,
}

/// A third-party app that has been linked via /link-identity.
#[derive(Clone, Serialize, Deserialize)]
pub struct LinkedThirdPartyApp {
    pub app_name: String,
    pub app_agent_pub_key: String,
    pub linked_at: i64,
    /// Developer client_id from dev.flowsta.com (for MAU tracking).
    #[serde(default)]
    pub client_id: Option<String>,
    /// The HTTP origin that made the /link-identity request.
    /// Used by /status to match caller origin → client_id → granted scopes.
    #[serde(default)]
    pub origin: Option<String>,
    /// The app's companion web client (from the registration at link time):
    /// this app may obtain a web-login signature for it (desktop-to-web hand-off).
    #[serde(default)]
    pub companion_client_id: Option<String>,
    /// SHA-256 (hex) of the link token the Vault handed this install at
    /// /link-identity. A request that presents the token is this install,
    /// whatever else shares its origin. Never the token itself.
    #[serde(default)]
    pub link_token_hash: Option<String>,
    /// The app asked that this link be reachable only with its token.
    #[serde(default)]
    pub token_required: bool,
    /// The person said this app may see their teams that use it (each
    /// such team's name, their role there and what they may do in the
    /// app): the app's id in teams the yes was given for. A registration
    /// that later goes by another id is asked about again.
    #[serde(default)]
    pub teams_allowed_as: Option<String>,
    /// The person said this program may see every team they are in (a
    /// program on this computer, such as the `flowsta` tool).
    #[serde(default)]
    pub teams_listed: bool,
    /// The person said this app may seal things under their identity:
    /// the day's public record then also covers what the app asked for.
    #[serde(default)]
    pub seals_allowed: bool,
    /// A program that connected under a name of its own, through the
    /// `flowsta` tool (programs.rs). None for an app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<crate::programs::Program>,
}

/// Application state shared across commands.
pub struct AppState {
    /// The decrypted vault config (None = locked).
    pub vault_config: Mutex<Option<VaultConfig>>,
    /// Path to the vault file.
    pub vault_path: Mutex<std::path::PathBuf>,
    /// Device root: Tauri's app data directory. Holds device-level files only
    /// (active-identity marker, settings, autostart marker, download cache).
    pub data_dir: std::path::PathBuf,
    /// Identity root: where this identity's files live (vault, lair, conductor,
    /// backups, app-link stores, MAU, quota, activity). Equal to `data_dir` for
    /// the legacy single-identity layout; Phase 2 partitioning points it at
    /// `<data_dir>/identities/<partition key>/`. Read it at call time - never
    /// capture it for longer than one operation.
    pub identity_root: Mutex<std::path::PathBuf>,
    /// Sites that have connected via the IPC server (origin → info).
    pub connected_sites: Mutex<HashMap<String, ConnectedSite>>,
    /// Everything waiting for the person, of every kind (requests.rs).
    pub requests: crate::requests::RequestQueue,
    /// Origins the user has chosen to auto-approve for /authenticate.
    pub approved_apps: Mutex<Vec<String>>,
    /// Third-party apps linked via /link-identity.
    pub linked_third_party_apps: Mutex<Vec<LinkedThirdPartyApp>>,
    /// Handle to the running conductor + lair processes (None = not running).
    /// Set while the Vault is locked but its conductor keeps running, so
    /// the identity's devices keep syncing: whose conductor it is and what
    /// it runs as (to bring it back if it stops).
    pub kept_conductor: Mutex<Option<KeptConductor>>,
    /// This device's end of the lane app backups travel on between the
    /// identity's devices, while its conductor runs.
    pub backup_lane: tokio::sync::Mutex<Option<Arc<crate::backup_lane::Lane>>>,
    /// Live tests point the record layer at a conductor they started themselves.
    #[cfg(test)]
    pub test_conductor_ports: Mutex<Option<(u16, u16)>>,
    /// The same for a 0.7 conductor a live test started.
    #[cfg(test)]
    pub test_conductor_ports_07: Mutex<Option<(u16, u16)>>,
    /// Current conductor status (for frontend polling).
    pub conductor_status: Mutex<ConductorStatus>,
    /// MAU tracking state (loaded on unlock, encrypted on disk).
    pub mau_state: crate::mau::MauState,
    /// Cache of API-verified apps (client_id → app info). Enables offline re-linking.
    pub verified_apps: Mutex<HashMap<String, VerifiedAppInfo>>,
    /// Scopes granted to each linked app at link time (client_id → scopes).
    /// Persisted to linked-app-scopes.json. Used by /status for scope-filtered responses.
    pub linked_app_scopes: Mutex<HashMap<String, Vec<String>>>,
    /// A vault-grant JWT reused by the email-change poll and cancel, so a
    /// 60 s poll does not mint a fresh challenge each time (the challenge
    /// endpoint is rate-limited per IP). Cleared on lock.
    /// (token, issued at, agent key it was issued FOR). The key is checked on
    /// every use: a token from a previous identity on this machine (reset →
    /// restore, or a switch) must never be presented as the current one.
    pub grant_token_cache: Mutex<Option<(String, std::time::Instant, String)>>,
    /// Apps the user has allowed to receive their email (client_id → grant).
    /// Persisted to email-grants.json. A remembered site does NOT imply an
    /// email grant: the first request for `email` always shows the dialog.
    pub email_grants: Mutex<HashMap<String, EmailGrant>>,
    /// What happened in this Vault, newest last (activity.json).
    pub activity: crate::activity::ActivityLog,
    /// Derived backup encryption key - persists through vault lock so apps
    /// can store backups while the vault is locked. Derived from device_seed
    /// via HMAC (cannot recover seed or sign).
    pub backup_key: Mutex<Option<[u8; 32]>>,
    /// Identity-level backup key (D1); `None` on vaults that predate it.
    pub backup_key_identity: Mutex<Option<[u8; 32]>>,
    /// Web agent key from auto-link (base64 39-byte AgentPubKey).
    /// Cached here so get_my_signatures can query linked agent's signatures
    /// without waiting for identity DNA gossip.
    pub linked_web_agent_key: Mutex<Option<String>>,
    /// Files passed to the app via the OS file-explorer integration
    /// ("Sign with Flowsta Vault" right-click) before the frontend was ready
    /// to handle them. Drained by `take_pending_sign_paths`.
    pub pending_sign_paths: Mutex<Vec<std::path::PathBuf>>,
    /// Agreement files opened from outside (a double click, a drop on the
    /// window) that the Agreements page has not taken yet.
    pub pending_agreement_paths: Mutex<Vec<std::path::PathBuf>>,
    /// A relay-login code that arrived via flowsta:// while the vault was
    /// locked or before the frontend mounted - drained by
    /// `take_pending_relay_code`.
    pub pending_relay_code: Mutex<Option<String>>,
    /// Nonces received through `flowsta://claim/v1` (relay_login.rs), with
    /// when: `/status` lists the fresh ones so a page can find THIS user's
    /// Vault among the ports.
    pub recent_claims: Mutex<Vec<(String, std::time::Instant)>>,
    /// The claimed relay session between claim and approve/deny.
    /// Held Rust-side so approve signs the server-issued challenge, never a
    /// frontend-supplied one.
    pub pending_relay_claim: Mutex<Option<crate::relay_login::RelayClaim>>,
    /// Lair-keystore passphrase, held while the vault is unlocked so the
    /// runtime watchdog can restart the conductor without re-prompting
    /// the user. Stored in a `sodoken::LockedArray` (memory-locked pages,
    /// zeroed on drop). `None` when locked.
    pub unlock_passphrase: Mutex<Option<lair_keystore_api::dependencies::sodoken::LockedArray>>,
    /// Serializes concurrent watchdog restart attempts. Two commands that
    /// fail simultaneously and call `ensure_conductor_alive` should not
    /// both spawn a fresh conductor - the first one wins, the others
    /// observe the recovered state.
    pub conductor_restart_lock: tokio::sync::Mutex<()>,
    /// True while the one-time relocation into a partition root is moving files;
    /// backup reads and writes refuse for those milliseconds (see backup.rs).
    pub relocating: std::sync::atomic::AtomicBool,
    /// Above zero while the identity's own lists are being read from the
    /// disk: what is in memory is not them yet.
    lists_being_read: std::sync::atomic::AtomicUsize,
    /// Set by a relocation; the unlock-time conductor start that follows it
    /// keeps the set-aside `lair.old-<ts>` for one more unlock instead of
    /// sweeping it in the same second (a failed re-init still has the old
    /// store on disk). Cleared by that start.
    pub skip_lair_sweep_once: std::sync::atomic::AtomicBool,
    /// Transient: the deferred (offline-create) registration failed with
    /// email_already_registered - surfaced via get_identity so the
    /// Overview can ask for a different address. Cleared on retry.
    pub registration_conflict: Mutex<bool>,
    /// Dev-only (headless test harness): passphrase stashed by the bridge's
    /// /dev/lock so /dev/unlock can re-unlock without a secret ever leaving
    /// the process. Only written while the auto-approve harness flag is
    /// active; the endpoints that touch it 404 in release builds.
    pub dev_relock_passphrase: Mutex<Option<lair_keystore_api::dependencies::sodoken::LockedArray>>,
    /// The cells that have answered this conductor session: a conductor
    /// lists a cell as enabled before it runs. Calls are signed with the
    /// cell's own agent key through the key store (`cell_signer`), so no
    /// signing grant is written to any chain (a grant was one chain action
    /// per cell at every unlock, and per call before that: seq 500+ in a
    /// day). Cleared on lock and on conductor start.
    pub cells_ready: Mutex<std::collections::HashSet<holochain_types::prelude::CellId>>,
    /// The same for the cells on the 0.7 line (its own key type).
    pub cells_ready_07: Mutex<std::collections::HashSet<holochain_types_07::prelude::CellId>>,
    /// Each line's key store, connected for signing zome calls with the
    /// cell's own agent key. Dropped wherever the two sets are cleared.
    pub key_store_06: Mutex<Option<Arc<lair_keystore_api::LairClient>>>,
    pub key_store_07: Mutex<Option<Arc<lair_keystore_api_07::LairClient>>>,
    /// An app interface attached for asking cells before the line's own
    /// exists (one per conductor session; forgotten with the sets).
    /// Where each line's key store listens (0.6, 0.7), as its last setup
    /// was told.
    pub key_store_urls: Mutex<[Option<String>; 2]>,
    pub ask_port_06: Mutex<Option<u16>>,
    pub ask_port_07: Mutex<Option<u16>>,
    /// Committing operations write to the device's source chains - run them
    /// one at a time (shared by the IPC bridge and in-app commands). Two
    /// concurrent publishes would fight over the chain head and one fails.
    pub commit_serial: tokio::sync::Mutex<()>,
    /// Single-flights credential fills: N concurrent cache misses must not
    /// each commit a cap grant (three startup probes racing = three chain
    /// writes = "chain head has moved" under a user's first sign).
    pub credentials_fill_lock: tokio::sync::Mutex<()>,
    /// Each line's probes of its cells still asking (`dna::ensure_cells_ready_06`
    /// and `_07`), and the newest one's number: an older probe stops at its
    /// next try.
    pub cell_probes_06: std::sync::atomic::AtomicUsize,
    pub cell_probe_gen_06: std::sync::atomic::AtomicU64,
    pub cell_probes_07: std::sync::atomic::AtomicUsize,
    pub cell_probe_gen_07: std::sync::atomic::AtomicU64,
}

/// The label a refused signer carries in its error text: the cell did not
/// answer. Right after an unlock that usually passes on a retry, so retry
/// loops check for it.
pub(crate) const AUTH_CREDS: &str = "auth creds";

/// What signs a cell's calls on the 0.6 line: the cell's own agent key, in
/// the key store. A cell takes its own agent's calls, so nothing is written
/// to its chain (a signing grant was one action per cell at every unlock)
/// and the Vault holds no secret for it.
pub(crate) type CellSigner = Arc<dyn holochain_client::AgentSigner + Send + Sync>;
/// The same on the 0.7 line.
pub(crate) type CellSigner07 = Arc<dyn holochain_client_07::AgentSigner + Send + Sync>;

/// A line's key store is up at `url` (told at the start of the line's
/// setup, before the supervisor counts the line as running). The address
/// carries the connection key: never log it.
pub(crate) fn note_key_store(state: &AppState, line: crate::hc::Line, url: &str) {
    let slot = if line == crate::hc::Line::V06 { 0 } else { 1 };
    state.key_store_urls.lock().unwrap()[slot] = Some(url.to_string());
    match line {
        crate::hc::Line::V06 => *state.key_store_06.lock().unwrap() = None,
        crate::hc::Line::V07 => *state.key_store_07.lock().unwrap() = None,
    }
}

/// Forget which 0.6 cells answered, and the connection to their key store
/// (a new conductor session has a new one).
pub(crate) fn forget_cells_06(state: &AppState) {
    state.cells_ready.lock().unwrap().clear();
    *state.key_store_06.lock().unwrap() = None;
    *state.ask_port_06.lock().unwrap() = None;
}

/// [`forget_cells_06`] on the 0.7 line.
pub(crate) fn forget_cells_07(state: &AppState) {
    state.cells_ready_07.lock().unwrap().clear();
    *state.key_store_07.lock().unwrap() = None;
    *state.ask_port_07.lock().unwrap() = None;
}

/// The 0.6 key store, connected once per conductor session and dropped
/// where the record of ready cells is cleared.
async fn key_store_06(state: &AppState) -> Result<Arc<lair_keystore_api::LairClient>, String> {
    if let Some(c) = state.key_store_06.lock().unwrap().as_ref() {
        return Ok(c.clone());
    }
    let url = state.key_store_urls.lock().unwrap()[0].clone().or_else(|| crate::conductor::supervisor().key_store_url(crate::hc::Line::V06)).ok_or("the 0.6 key store is not running")?;
    let passphrase = live_passphrase(state).ok_or("the Vault is locked")?;
    let client = flowsta_hc_lines::keystore::v06::connect(&url, &passphrase, std::time::Duration::from_secs(30)).await.map_err(|e| format!("key store: {e}"))?;
    let client = Arc::new(client);
    *state.key_store_06.lock().unwrap() = Some(client.clone());
    Ok(client)
}

/// The 0.7 key store ([`key_store_06`]).
async fn key_store_07(state: &AppState) -> Result<Arc<lair_keystore_api_07::LairClient>, String> {
    if let Some(c) = state.key_store_07.lock().unwrap().as_ref() {
        return Ok(c.clone());
    }
    let url = state.key_store_urls.lock().unwrap()[1].clone().or_else(|| crate::conductor::supervisor().key_store_url(crate::hc::Line::V07)).ok_or("the 0.7 key store is not running")?;
    let passphrase = live_passphrase(state).ok_or("the Vault is locked")?;
    let client = flowsta_hc_lines::keystore::v07::connect(&url, &passphrase, std::time::Duration::from_secs(30)).await.map_err(|e| format!("key store (0.7): {e}"))?;
    let client = Arc::new(client);
    *state.key_store_07.lock().unwrap() = Some(client.clone());
    Ok(client)
}

/// A signer for one 0.6 cell, whether or not the cell has answered.
pub(crate) async fn signer_for(state: &AppState, cell_id: &holochain_types::prelude::CellId) -> Result<CellSigner, String> {
    let mut signer = holochain_client::LairAgentSigner::new(key_store_06(state).await?);
    signer.add_credentials(cell_id.clone(), cell_id.agent_pubkey().clone());
    Ok(Arc::new(signer))
}

/// A signer for one 0.7 cell, whether or not the cell has answered.
pub(crate) async fn signer_for_07(state: &AppState, cell_id: &holochain_types_07::prelude::CellId) -> Result<CellSigner07, String> {
    let mut signer = holochain_client_07::LairAgentSigner::new(key_store_07(state).await?);
    signer.add_credentials(cell_id.clone(), cell_id.agent_pubkey().clone());
    Ok(Arc::new(signer))
}

/// Does this 0.6 cell run? Asked without writing: a call to a zome no cell
/// has, over a connection of its own. Some(true) when it answers that the
/// zome is not there, Some(false) when it says it is not running, Err for
/// anything else.
pub(crate) async fn ask_cell_06(state: &AppState, admin_ws: &holochain_client::AdminWebsocket, app_id: &str, cell_id: &holochain_types::prelude::CellId) -> Result<bool, String> {
    use holochain_client::{AllowedOrigins, AppWebsocket, IssueAppAuthenticationTokenPayload, ZomeCallTarget};
    let signer = signer_for(state, cell_id).await?;
    let origin = crate::conductor::node_origin();
    // The line's app interface once it has one; before that (a start still
    // setting up) one of this session's own, attached once.
    let known = crate::conductor::supervisor().ports(crate::hc::Line::V06).map(|(_, app)| app).filter(|p| *p != 0).or(*state.ask_port_06.lock().unwrap());
    let port = match known {
        Some(p) => p,
        None => {
            let p = admin_ws
                .attach_app_interface(0, None, AllowedOrigins::Origins(std::collections::HashSet::from([origin.clone()])), None)
                .await
                .map_err(|e| format!("attach_app_interface: {e}"))?;
            *state.ask_port_06.lock().unwrap() = Some(p);
            p
        }
    };
    let issued = admin_ws
        .issue_app_auth_token(IssueAppAuthenticationTokenPayload::for_installed_app_id(app_id.to_string()))
        .await
        .map_err(|e| format!("issue_app_auth_token: {e}"))?;
    let ws = AppWebsocket::connect(format!("localhost:{port}"), issued.token, signer, Some(origin)).await.map_err(|e| format!("app connect: {e}"))?;
    match ws
        .call_zome(ZomeCallTarget::CellId(cell_id.clone()), flowsta_hc_lines::NO_SUCH_ZOME.into(), "is_the_cell_running".into(), holochain_types::prelude::ExternIO::from(vec![0xc0]))
        .await
    {
        Ok(_) => Ok(true),
        Err(e) => {
            let detail = format!("{e:?}");
            if flowsta_hc_lines::says_the_cell_runs(&detail) {
                Ok(true)
            } else if flowsta_hc_lines::client::kind_06(&e) == flowsta_hc_lines::ZomeErrorKind::CellNotRunning {
                Ok(false)
            } else {
                Err(detail)
            }
        }
    }
}

/// [`ask_cell_06`] on the 0.7 line.
pub(crate) async fn ask_cell_07(state: &AppState, admin_ws: &holochain_client_07::AdminWebsocket, app_id: &str, cell_id: &holochain_types_07::prelude::CellId) -> Result<bool, String> {
    use holochain_client_07::{AllowedOrigins, AppWebsocket, IssueAppAuthenticationTokenPayload, ZomeCallTarget};
    let signer = signer_for_07(state, cell_id).await?;
    let origin = crate::conductor::node_origin();
    let known = crate::conductor::supervisor().ports(crate::hc::Line::V07).map(|(_, app)| app).filter(|p| *p != 0).or(*state.ask_port_07.lock().unwrap());
    let port = match known {
        Some(p) => p,
        None => {
            let p = admin_ws
                .attach_app_interface(0, None, AllowedOrigins::Origins(std::collections::HashSet::from([origin.clone()])), None)
                .await
                .map_err(|e| format!("attach_app_interface (0.7): {e}"))?;
            *state.ask_port_07.lock().unwrap() = Some(p);
            p
        }
    };
    let issued = admin_ws
        .issue_app_auth_token(IssueAppAuthenticationTokenPayload::for_installed_app_id(app_id.to_string()))
        .await
        .map_err(|e| format!("issue_app_auth_token (0.7): {e}"))?;
    let ws = AppWebsocket::connect(format!("localhost:{port}"), issued.token, signer, Some(origin)).await.map_err(|e| format!("app connect (0.7): {e}"))?;
    match ws
        .call_zome(ZomeCallTarget::CellId(cell_id.clone()), flowsta_hc_lines::NO_SUCH_ZOME.into(), "is_the_cell_running".into(), holochain_types_07::prelude::ExternIO::from(vec![0xc0]))
        .await
    {
        Ok(_) => Ok(true),
        Err(e) => {
            let detail = format!("{e:?}");
            if flowsta_hc_lines::says_the_cell_runs(&detail) {
                Ok(true)
            } else if flowsta_hc_lines::client::kind_07(&e) == flowsta_hc_lines::ZomeErrorKind::CellNotRunning {
                Ok(false)
            } else {
                Err(detail)
            }
        }
    }
}

/// The signer for a 0.7 cell that has answered this conductor session. A
/// cell not yet marked waits for the line's probe to reach it; one the probe
/// did not reach is asked here, once at a time, and marked when it answers.
/// A cell that is not running is refused with [`AUTH_CREDS`], as a failed
/// grant was.
pub(crate) async fn cell_signer_07(
    state: &Arc<AppState>,
    admin_ws: &holochain_client_07::AdminWebsocket,
    app_id: &str,
    cell_id: &holochain_types_07::prelude::CellId,
) -> Result<CellSigner07, String> {
    if state.cells_ready_07.lock().unwrap().contains(cell_id) {
        return signer_for_07(state, cell_id).await.map_err(|e| format!("{AUTH_CREDS} (0.7): {e}"));
    }
    // Right after a start the cell can still be coming up: wait for the
    // line's probe to reach it.
    crate::dna::wait_for_cell(state, crate::hc::Line::V07, || state.cells_ready_07.lock().unwrap().contains(cell_id)).await;
    let _fill = state.credentials_fill_lock.lock().await;
    if !state.cells_ready_07.lock().unwrap().contains(cell_id) {
        match ask_cell_07(state, admin_ws, app_id, cell_id).await {
            Ok(true) => {
                state.cells_ready_07.lock().unwrap().insert(cell_id.clone());
            }
            Ok(false) => return Err(format!("{AUTH_CREDS} (0.7): CellNotRunning: the cell of {app_id} is not running yet")),
            Err(e) => return Err(format!("{AUTH_CREDS} (0.7): {e}")),
        }
    }
    signer_for_07(state, cell_id).await.map_err(|e| format!("{AUTH_CREDS} (0.7): {e}"))
}

/// [`cell_signer_07`] on the 0.6 line. All zome-call setup paths go
/// through one of the two.
pub(crate) async fn cell_signer(
    state: &Arc<AppState>,
    admin_ws: &holochain_client::AdminWebsocket,
    app_id: &str,
    cell_id: &holochain_types::prelude::CellId,
) -> Result<CellSigner, String> {
    if state.cells_ready.lock().unwrap().contains(cell_id) {
        return signer_for(state, cell_id).await.map_err(|e| format!("{AUTH_CREDS}: {e}"));
    }
    crate::dna::wait_for_cell(state, crate::hc::Line::V06, || state.cells_ready.lock().unwrap().contains(cell_id)).await;
    // One asker at a time: the others find the cell marked on the re-check.
    let _fill = state.credentials_fill_lock.lock().await;
    if !state.cells_ready.lock().unwrap().contains(cell_id) {
        match ask_cell_06(state, admin_ws, app_id, cell_id).await {
            Ok(true) => {
                state.cells_ready.lock().unwrap().insert(cell_id.clone());
            }
            Ok(false) => return Err(format!("{AUTH_CREDS}: CellDisabled: the cell of {app_id} is not running yet")),
            Err(e) => return Err(format!("{AUTH_CREDS}: {e}")),
        }
    }
    signer_for(state, cell_id).await.map_err(|e| format!("{AUTH_CREDS}: {e}"))
}

/// Forget which cells answered - call when a zome call fails
/// "unauthorized" (the chain was reset underneath, say) so the next attempt
/// asks its cell again.
pub(crate) fn invalidate_cell_credentials(state: &Arc<AppState>) {
    crate::commands::forget_cells_06(&state);
    crate::commands::forget_cells_07(&state);
}

/// For as long as this stands, the identity's own lists count as not known.
pub(crate) struct ListsBeingRead<'a>(&'a std::sync::atomic::AtomicUsize);

impl Drop for ListsBeingRead<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

impl AppState {
    /// Taken before the key or the root changes, so that nobody takes what
    /// is in memory for the lists of the identity it changes to.
    pub(crate) fn lists_are_being_read(&self) -> ListsBeingRead<'_> {
        self.lists_being_read.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        ListsBeingRead(&self.lists_being_read)
    }

    fn lists_are_read(&self) -> bool {
        self.lists_being_read.load(std::sync::atomic::Ordering::SeqCst) == 0
    }

    /// The current identity root (see the field). Cheap clone.
    pub fn identity_root(&self) -> std::path::PathBuf {
        self.identity_root.lock().unwrap().clone()
    }

    /// Point a LOCKED state at another identity root: the vault file, the
    /// activity log and every per-identity store follow. Callers guard the
    /// locked/no-conductor condition (`identities::select_identity_inner`,
    /// relocation). The active-identity marker is not touched here - the
    /// unlock that follows writes it.
    pub fn repoint_root(&self, root: &std::path::Path) {
        let _reading = self.lists_are_being_read();
        *self.identity_root.lock().unwrap() = root.to_path_buf();
        *self.vault_path.lock().unwrap() = crate::paths::vault_file(root);
        self.load_own_lists(root);
        *self.backup_key.lock().unwrap() = None;
        *self.backup_key_identity.lock().unwrap() = None;
        *self.grant_token_cache.lock().unwrap() = None;
    }

    /// The identity's own lists from the disk; empty ones until it is unlocked.
    fn load_own_lists(&self, root: &std::path::Path) {
        self.activity.set_root(root);
        *self.linked_third_party_apps.lock().unwrap() = load_linked_apps(root);
        *self.verified_apps.lock().unwrap() = load_verified_apps(root);
        *self.linked_app_scopes.lock().unwrap() = load_linked_app_scopes(root);
        *self.approved_apps.lock().unwrap() = load_approved_sites(root);
        *self.email_grants.lock().unwrap() = load_email_grants(root);
    }

    /// At an unlock and at a setup, before the identity counts as unlocked:
    /// read its own files with the key its seed gives, and encrypt the ones
    /// that are still plain. Whether the vault file has something new to note.
    pub(crate) fn open_own_files(&self, config: &mut VaultConfig) -> bool {
        let root = self.identity_root();
        let first = !crate::at_rest::is_open(&root);
        let _reading = first.then(|| self.lists_are_being_read());
        if first {
            crate::at_rest::open(&root, config.device_seed.as_deref(), &config.encrypted_files);
        }
        let encrypted = crate::at_rest::encrypt_what_is_plain(&root);
        if first {
            self.load_own_lists(&root);
            crate::at_rest::write_known_links(&root, &self.linked_third_party_apps.lock().unwrap());
        }
        let news = encrypted != config.encrypted_files;
        config.encrypted_files = encrypted;
        news
    }

    /// Whether who is connected is known: it is from the first unlock after
    /// a start, once the lists are read, and where there is no identity yet.
    pub(crate) fn connections_known(&self) -> bool {
        // In this order: the key is there before the lists are.
        (crate::at_rest::is_open(&self.identity_root()) || !vault_exists(&self.vault_path.lock().unwrap())) && self.lists_are_read()
    }

    pub fn new(data_dir: std::path::PathBuf) -> Self {
        // Before unlock the marker (if any) decides which identity root to
        // open; without a marker or a partition folder this is the legacy
        // single-identity layout: the identity root is the device root.
        let root = crate::paths::select_identity_root(&data_dir);
        if root != data_dir {
            log::info!("Identity root: {:?}", root);
        }
        let activity = crate::activity::ActivityLog::load(&root);
        let vault_path = crate::paths::vault_file(&root);

        // Load persisted linked apps, verified apps cache, and granted scopes
        let linked_apps = load_linked_apps(&root);
        let verified_apps = load_verified_apps(&root);
        let linked_app_scopes = load_linked_app_scopes(&root);
        let approved_sites = load_approved_sites(&root);
        let email_grants = load_email_grants(&root);

        Self {
            vault_config: Mutex::new(None),
            vault_path: Mutex::new(vault_path),
            identity_root: Mutex::new(root),
            data_dir,
            connected_sites: Mutex::new(HashMap::new()),
            requests: crate::requests::RequestQueue::new(),
            approved_apps: Mutex::new(approved_sites),
            linked_third_party_apps: Mutex::new(linked_apps),
            kept_conductor: Mutex::new(None),
            backup_lane: tokio::sync::Mutex::new(None),
            #[cfg(test)]
            test_conductor_ports: Mutex::new(None),
            #[cfg(test)]
            test_conductor_ports_07: Mutex::new(None),
            conductor_status: Mutex::new(ConductorStatus::Stopped),
            mau_state: crate::mau::MauState::new(),
            verified_apps: Mutex::new(verified_apps),
            linked_app_scopes: Mutex::new(linked_app_scopes),
            email_grants: Mutex::new(email_grants),
            activity,
            grant_token_cache: Mutex::new(None),
            backup_key: Mutex::new(None),
            backup_key_identity: Mutex::new(None),
            linked_web_agent_key: Mutex::new(None),
            pending_sign_paths: Mutex::new(Vec::new()),
            pending_agreement_paths: Mutex::new(Vec::new()),
            pending_relay_code: Mutex::new(None),
            recent_claims: Mutex::new(Vec::new()),
            pending_relay_claim: Mutex::new(None),
            unlock_passphrase: Mutex::new(None),
            conductor_restart_lock: tokio::sync::Mutex::new(()),
            relocating: std::sync::atomic::AtomicBool::new(false),
            lists_being_read: std::sync::atomic::AtomicUsize::new(0),
            skip_lair_sweep_once: std::sync::atomic::AtomicBool::new(false),
            registration_conflict: Mutex::new(false),
            dev_relock_passphrase: Mutex::new(None),
            cells_ready: Mutex::new(std::collections::HashSet::new()),
            cells_ready_07: Mutex::new(std::collections::HashSet::new()),
            key_store_06: Mutex::new(None),
            key_store_07: Mutex::new(None),
            key_store_urls: Mutex::new([None, None]),
            ask_port_06: Mutex::new(None),
            ask_port_07: Mutex::new(None),
            credentials_fill_lock: tokio::sync::Mutex::new(()),
            commit_serial: tokio::sync::Mutex::new(()),
            cell_probes_06: std::sync::atomic::AtomicUsize::new(0),
            cell_probe_gen_06: std::sync::atomic::AtomicU64::new(0),
            cell_probes_07: std::sync::atomic::AtomicUsize::new(0),
            cell_probe_gen_07: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Save one of the lists as it is when its turn comes; never one that
    /// is not read yet, nor one identity's in another's place.
    fn save_own<T: Serialize>(&self, name: &str, now: impl FnOnce() -> T) {
        let root = self.identity_root();
        let written = crate::at_rest::write_as_it_is_now(&root, name, || {
            let known = self.lists_are_read();
            let value = now();
            if known && self.lists_are_read() && self.identity_root() == root { Ok(value) } else { Err("the lists are being read".into()) }
        });
        if let Err(e) = written {
            log::warn!("{name} was not saved: {e}");
        }
    }

    /// Persist the verified apps cache to disk.
    pub fn save_verified_apps(&self) {
        self.save_own(crate::paths::VERIFIED_APPS, || self.verified_apps.lock().unwrap().clone());
    }

    /// Persist the current linked apps list to disk.
    pub fn save_linked_apps(&self) {
        // Copied under the lock, written without it: holding a std Mutex
        // across a disk write makes concurrent readers (/status polling
        // get_scopes_for_origin) block worker threads, which under load can
        // starve the IPC accept loop.
        let now = || self.linked_third_party_apps.lock().unwrap().clone();
        static NOTE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _note = NOTE.lock().unwrap_or_else(|e| e.into_inner());
        self.save_own(crate::paths::LINKED_APPS, now);
        let (root, apps) = (self.identity_root(), now());
        if self.connections_known() && self.identity_root() == root {
            crate::at_rest::write_known_links(&root, &apps);
        }
    }

    /// Persist the remembered sites (origins the user chose to auto-approve
    /// for /authenticate). A remembered site stays remembered until the user
    /// revokes it in Connections - across lock and across restarts - because
    /// the unlock password is what authenticated the human; a fresh dialog
    /// on every launch only trains people to click through.
    pub fn save_approved_sites(&self) {
        self.save_own(crate::paths::APPROVED_SITES, || self.approved_apps.lock().unwrap().clone());
    }

    /// Persist the email grants to disk.
    pub fn save_email_grants(&self) {
        self.save_own(crate::paths::EMAIL_GRANTS, || self.email_grants.lock().unwrap().clone());
    }

    /// Persist the granted scopes store to disk.
    pub fn save_linked_app_scopes(&self) {
        self.save_own(crate::paths::LINKED_APP_SCOPES, || self.linked_app_scopes.lock().unwrap().clone());
    }
}

pub(crate) fn load_linked_apps(data_dir: &std::path::Path) -> Vec<LinkedThirdPartyApp> {
    crate::at_rest::read(data_dir, crate::paths::LINKED_APPS)
}

pub(crate) fn load_approved_sites(data_dir: &std::path::Path) -> Vec<String> {
    crate::at_rest::read(data_dir, crate::paths::APPROVED_SITES)
}

fn load_linked_app_scopes(data_dir: &std::path::Path) -> HashMap<String, Vec<String>> {
    crate::at_rest::read(data_dir, crate::paths::LINKED_APP_SCOPES)
}

fn load_email_grants(data_dir: &std::path::Path) -> HashMap<String, EmailGrant> {
    crate::at_rest::read(data_dir, crate::paths::EMAIL_GRANTS)
}

fn load_verified_apps(data_dir: &std::path::Path) -> HashMap<String, VerifiedAppInfo> {
    crate::at_rest::read(data_dir, crate::paths::VERIFIED_APPS)
}

#[derive(Serialize)]
pub struct VaultStatus {
    pub initialized: bool,
    pub unlocked: bool,
    pub version: String,
    pub agent_pub_key: Option<String>,
    pub did: Option<String>,
    /// Locked, and this identity's devices are still syncing.
    pub syncing_while_locked: bool,
    /// This device was removed from the selected identity: it stays locked
    /// and does not sync until it is added back or its copy is erased.
    pub removed: bool,
}

/// Get the current vault status.
#[tauri::command]
pub fn get_vault_status(state: State<'_, Arc<AppState>>) -> VaultStatus {
    let vault_path = state.vault_path.lock().unwrap().clone();
    let config = state.vault_config.lock().unwrap();

    VaultStatus {
        initialized: vault_exists(&vault_path),
        unlocked: config.is_some(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        agent_pub_key: config.as_ref().map(|c| c.agent_pub_key.clone()),
        did: config.as_ref().map(|c| c.did.clone()),
        syncing_while_locked: config.is_none() && state.kept_conductor.lock().unwrap().is_some(),
        removed: crate::paths::removed_marker_path(&state.identity_root()).exists(),
    }
}

/// The conductor of a locked Vault that keeps syncing.
pub struct KeptConductor {
    pub agent_pub_key: String,
    pub seed: [u8; 32],
    pub tag: String,
    /// The identity's key in the form its records are linked from: where a
    /// locked Vault finds the list of app backups it may read and write
    /// (`backup_sync::locked_round`).
    pub base: Option<holochain_types::prelude::AgentPubKey>,
}

impl Drop for KeptConductor {
    fn drop(&mut self) {
        self.seed.fill(0);
    }
}

/// The Vault's state in the tray's words.
pub(crate) fn tray_state_label(state: &AppState) -> &'static str {
    if state.vault_config.lock().unwrap().is_some() {
        "Unlocked"
    } else if state.kept_conductor.lock().unwrap().is_some() {
        "Locked - still syncing"
    } else {
        "Locked"
    }
}

/// A locked Vault that kept syncing stops: another identity is about to be
/// opened, added or moved on this device. Does nothing while unlocked.
pub(crate) fn stop_syncing_while_locked(state: &AppState) {
    if state.vault_config.lock().unwrap().is_some() {
        return;
    }
    if state.kept_conductor.lock().unwrap().take().is_none() {
        return;
    }
    crate::conductor::end_starts();
    crate::conductor::stop_all_lines();
    *state.conductor_status.lock().unwrap() = ConductorStatus::Stopped;
    *state.unlock_passphrase.lock().unwrap() = None;
    crate::commands::forget_cells_06(&state);
    crate::commands::forget_cells_07(&state);
    crate::devices::forget_kept_list();
    log::info!("Stopped syncing while locked.");
}

#[derive(Serialize)]
pub struct SetupResult {
    pub agent_pub_key: String,
    pub did: String,
    /// Set when this unlock opened a different identity than the device's
    /// marker held: the previous identity's name, for the page to narrate
    /// the switch while the conductor comes up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switched_from: Option<String>,
}

/// Vault-password policy - MUST mirror src/lib/password-strength.ts
/// `checkVaultPassword`. Enforced server-side wherever the user CHOOSES a
/// vault password (setup_vault, change_vault_password) so the rule can't be
/// bypassed. NOT applied to migration's internal `setup_vault_inner`, which
/// may reuse a legacy web-account password that predates this policy.
pub(crate) fn validate_vault_password(pw: &str) -> Result<(), String> {
    const MIN: usize = 10;
    const PASSPHRASE: usize = 16;
    let len = pw.chars().count();
    if len < MIN {
        return Err(format!("Vault password must be at least {} characters.", MIN));
    }
    let lower = pw.to_lowercase();
    let is_all_same = pw.chars().next().is_some_and(|c0| pw.chars().all(|c| c == c0));
    let (mut asc, mut desc) = (len >= 4, len >= 4);
    let chars: Vec<char> = lower.chars().collect();
    for w in chars.windows(2) {
        let d = w[1] as i32 - w[0] as i32;
        if d != 1 {
            asc = false;
        }
        if d != -1 {
            desc = false;
        }
    }
    const COMMON: &[&str] = &[
        "password", "passw0rd", "password1", "password12", "password123",
        "1234567890", "12345678", "123456789", "qwertyuiop", "qwerty123",
        "letmein", "welcome", "welcome1", "iloveyou", "admin123", "administrator",
        "changeme", "trustno1", "monkey123", "dragon123", "flowsta", "flowstavault",
        "flowsta123", "recoveryphrase", "vaultpassword", "0000000000", "1111111111",
    ];
    if is_all_same || asc || desc || COMMON.contains(&lower.as_str()) {
        return Err("That's a common or predictable password - choose something unique.".into());
    }
    let classes = [
        pw.chars().any(|c| c.is_ascii_lowercase()),
        pw.chars().any(|c| c.is_ascii_uppercase()),
        pw.chars().any(|c| c.is_ascii_digit()),
        pw.chars().any(|c| !c.is_ascii_alphanumeric()),
    ]
    .iter()
    .filter(|&&b| b)
    .count();
    if classes < 3 && len < PASSPHRASE {
        return Err(
            "Mix in upper- and lower-case, numbers, or symbols - or make it 16+ characters."
                .into(),
        );
    }
    Ok(())
}

/// The ONE email normalization rule for every boundary the user's address
/// crosses (setup wizard, registration, resend, conflict repair, change):
/// trim + lowercase, then a light shape check. The server hashes the
/// lowercased form, so anything else stored on-device silently diverges
/// from the account (403 email_mismatch later). Mirrors `normalizeEmail`
/// in src/lib/email.ts.
pub(crate) fn normalize_email(raw: &str) -> Result<String, String> {
    let email = raw.trim().to_lowercase();
    let Some((local, domain)) = email.split_once('@') else {
        return Err("That doesn't look like an email address.".into());
    };
    let shape_ok = !local.is_empty()
        && !domain.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && email.matches('@').count() == 1
        && !email.chars().any(char::is_whitespace);
    if !shape_ok {
        return Err("That doesn't look like an email address.".into());
    }
    Ok(email)
}

/// Set up a new vault from a recovery phrase and web account password.
/// The web login password is used to encrypt the vault on disk.
/// After setup, spawns the Holochain conductor in the background.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub fn setup_vault(
    mnemonic: String,
    password: String,
    web_agent_pub_key: Option<String>,
    web_email: Option<String>,
    web_username: Option<String>,
    display_name: Option<String>,
    profile_picture: Option<String>,
    hosting_model: Option<String>,
    pending_reconcile: Option<bool>,
    pending_registration: Option<bool>,
    is_restore: Option<bool>,
    app_handle: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<SetupResult, String> {
    validate_vault_password(&password)?;
    // Wizard-entered emails are normalized HERE (the command), not in
    // setup_vault_inner: migration and the dev endpoints pass through inner
    // with server-supplied or absent addresses.
    let web_email = web_email
        .filter(|e| !e.trim().is_empty())
        .map(|e| normalize_email(&e))
        .transpose()?;
    // An account still on the web runs its phrase key here, as before.
    let joining = is_restore.unwrap_or(false) && hosting_model.as_deref() == Some("device-hosted");
    let result = setup_vault_inner(
        mnemonic,
        password,
        web_agent_pub_key,
        web_email,
        web_username,
        display_name,
        profile_picture,
        hosting_model,
        pending_reconcile.unwrap_or(false),
        pending_registration.unwrap_or(false),
        // Restoring = the identity already exists: this device is added to it.
        joining,
        // Created here, not restored: born on the 0.7 line.
        !is_restore.unwrap_or(false),
        app_handle,
        &state,
    )?;
    // Restores hold third-party backup writes until the user answers the
    // restore-or-fresh question (see RESTORE_CHOICE_MARKER). Deliberately
    // NOT in setup_vault_inner: the migration orchestrator calls that
    // directly and must keep writing.
    if is_restore.unwrap_or(false) {
        if let Err(e) = std::fs::write(restore_choice_pending_path(&state.identity_root()), b"") {
            log::warn!("could not write the restore-choice marker: {}", e);
        }
    }
    record_identity_setup(&state, is_restore.unwrap_or(false));
    Ok(result)
}

/// The activity line for a finished setup - shared by the wizard command
/// and the dev harness endpoint so both paths log the same way.
pub(crate) fn record_identity_setup(state: &Arc<AppState>, is_restore: bool) {
    if is_restore {
        state.activity.record("identity_restored", "Restored your identity on this device", None, None, None);
    } else {
        state.activity.record("identity_created", "Created your identity on this device", None, None, None);
    }
}

/// The runs between test Vaults need installs as they were made before
/// every device had a key of its own (debug builds only).
fn first_device_as_identity_key() -> bool {
    cfg!(debug_assertions) && std::env::var_os("VAULT_TEST_FIRST_AS_IDENTITY_KEY").is_some()
}

/// Those runs keep such an install as it is, unless the switch says
/// "moves": then it is given its own key by itself, as a person's is.
pub(crate) fn test_installs_stay_on_the_identity_key() -> bool {
    first_device_as_identity_key() && std::env::var("VAULT_TEST_FIRST_AS_IDENTITY_KEY").ok().as_deref() != Some("moves")
}

/// Vault creation shared by the wizard command and the account-migration
/// flow (which creates the vault mid-migration, before importing data).
#[allow(clippy::too_many_arguments)]
pub(crate) fn setup_vault_inner(
    mnemonic: String,
    password: String,
    web_agent_pub_key: Option<String>,
    web_email: Option<String>,
    web_username: Option<String>,
    display_name: Option<String>,
    profile_picture: Option<String>,
    hosting_model: Option<String>,
    pending_reconcile: bool,
    pending_registration: bool,
    joining: bool,
    born_here: bool,
    app_handle: tauri::AppHandle,
    state: &Arc<AppState>,
) -> Result<SetupResult, String> {
    // Validate mnemonic
    if !validate_mnemonic(&mnemonic) {
        return Err("Invalid recovery phrase".into());
    }
    let keys = IdentityKeys::from_phrase(&mnemonic)?;
    // Every device runs a conductor key of its own: one added to an
    // identity, and the first device of an identity created here. The key
    // is made on the device and is nothing a person keeps: the phrase
    // alone sets up any device. (An account still on the web, or one
    // carried from it, runs its phrase key as before.)
    let first_of_its_own = born_here && !joining && hosting_model.as_deref() == Some("device-hosted") && !first_device_as_identity_key();
    let own_conductor_seed = if joining {
        Some(crate::device_registry::take_joining_seed().unwrap_or_else(crate::key_derivation::new_conductor_seed))
    } else {
        first_of_its_own.then(crate::key_derivation::new_conductor_seed)
    };
    // The phrase was typed here: this device registers with its enrollment key.
    crate::device_registry::hold_enrollment_from_phrase(&mnemonic);
    let result = setup_vault_from_keys(
        keys,
        password,
        web_agent_pub_key,
        web_email,
        None,
        web_username,
        display_name,
        profile_picture,
        hosting_model,
        pending_reconcile,
        pending_registration,
        own_conductor_seed,
        joining,
        born_here && !joining,
        false,
        app_handle,
        state,
    );
    if result.is_err() {
        crate::device_registry::forget_enrollment_seed();
    }
    result
}

/// Everything a device holds of an identity: what the recovery phrase
/// derives. A device gets it from the phrase or from another device of the
/// identity (pairing).
pub(crate) struct IdentityKeys {
    pub identity_seed: [u8; 32],
    pub recovery_lookup_hash: Option<String>,
    pub data_key: [u8; 32],
    pub private_network_seed: String,
    pub backup_key: [u8; 32],
}

impl IdentityKeys {
    pub(crate) fn from_phrase(mnemonic: &str) -> Result<Self, String> {
        Ok(IdentityKeys {
            identity_seed: derive_seed(mnemonic, DEVICE_1_CONSTANT)
                .map_err(|e| format!("Device seed derivation failed: {}", e))?,
            recovery_lookup_hash: Some(
                derive_recovery_lookup_hash(mnemonic).map_err(|e| format!("Lookup hash derivation failed: {}", e))?,
            ),
            // The private network's material: the key its records are
            // sealed with and the seed of the identity's own network. The
            // same values on every device of the identity.
            data_key: crate::key_derivation::derive_data_encryption_key(mnemonic)
                .map_err(|e| format!("Data key derivation failed: {}", e))?,
            private_network_seed: crate::key_derivation::derive_private_network_seed(mnemonic)
                .map_err(|e| format!("Network seed derivation failed: {}", e))?,
            backup_key: crate::key_derivation::derive_backup_identity_key(mnemonic)
                .map_err(|e| format!("Backup key derivation failed: {}", e))?,
        })
    }
}

/// Create this device's vault for an identity and start its conductor.
/// `own_conductor_seed`: set when the identity already exists on another
/// device, so this one runs a conductor key of its own and takes the other
/// devices' records over its own first ones.
#[allow(clippy::too_many_arguments)]
pub(crate) fn setup_vault_from_keys(
    keys: IdentityKeys,
    password: String,
    web_agent_pub_key: Option<String>,
    web_email: Option<String>,
    email_verified: Option<bool>,
    web_username: Option<String>,
    display_name: Option<String>,
    profile_picture: Option<String>,
    hosting_model: Option<String>,
    pending_reconcile: bool,
    pending_registration: bool,
    own_conductor_seed: Option<[u8; 32]>,
    // The identity already exists on another device: this one takes the
    // other devices' records over its own first ones.
    joined: bool,
    // The identity is created here and now (not restored from a phrase,
    // not added from another device, not an account from the web): it is
    // born on the 0.7 line and never has a 0.6 one.
    born_here: bool,
    // The device that added this one said the identity loads the newest
    // identity and signing bundles alone (`bundles`).
    handed_newest_only: bool,
    app_handle: tauri::AppHandle,
    state: &Arc<AppState>,
) -> Result<SetupResult, String> {
    let device_seed = keys.identity_seed;
    let pub_key_bytes = &crate::key_derivation::public_key_of_seed(&device_seed);

    // Proper 39-byte Holochain AgentPubKey (with DHT location)
    let agent_pub_key = construct_agent_pub_key_string(pub_key_bytes);
    let did = format!("did:flowsta:{}", agent_pub_key);
    // This identity's files go into its own partition from birth (a second
    // identity is added beside the first; a fresh install lands there too).
    let vault_path = crate::identities::adopt_partition_before_setup(state, &agent_pub_key)?;

    // Full 39-byte key as standard base64 (for API zome calls)
    let agent_pub_key_39 = construct_agent_pub_key_bytes(pub_key_bytes);
    let agent_pub_key_raw_b64 = base64_standard_encode(&agent_pub_key_39);

    let data_key = keys.data_key;
    let private_network_seed = keys.private_network_seed.clone();
    let backup_identity_key = keys.backup_key;

    // Kept for the public label written after the save (the config below
    // takes the originals).
    let label_display_name = display_name.clone();
    let label_username = web_username.clone();
    let label_picture = profile_picture.clone();
    let label_email = web_email.clone();
    let web_agent_pub_key_present = web_agent_pub_key.is_some();
    // Create vault config
    let mut config = VaultConfig {
        agent_pub_key: agent_pub_key.clone(),
        did: did.clone(),
        installed_app_ids: vec![],
        created_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64,
        device_seed: Some(device_seed.to_vec()),
        // A device added to an identity runs a conductor key of its own;
        // an identity created here runs its own seed.
        conductor_seed: own_conductor_seed.map(|seed| seed.to_vec()),
        pending_conductor_seed: None,
        encrypted_files: Vec::new(),
        joined_existing: joined,
        // Asked of the person (a phrase restore) or set by the pairing (the
        // other device approved it): never guessed from the network.
        has_other_device: None,
        continued_without: false,
        profile_applied_at: None,
        recovery_lookup_hash: keys.recovery_lookup_hash.clone(),
        agent_pub_key_raw_b64: Some(agent_pub_key_raw_b64),
        web_agent_pub_key,
        web_email: web_email.clone(),
        pending_email: None,
        email_verified,
        web_username,
        display_name,
        profile_picture,
        // Set initial DNA versions to the bundled defaults
        private_dna_version: Some(crate::dna::BUNDLED_PRIVATE_VERSION.to_string()),
        identity_dna_version: Some(crate::dna::BUNDLED_IDENTITY_VERSION.to_string()),
        conductor_version: Some("0.6.0".to_string()),
        hosting_model,
        data_key: Some(data_key.to_vec()),
        backup_key: Some(backup_identity_key.to_vec()),
        private_network_seed: Some(private_network_seed),
        totp_secret: None,
        totp_backup_codes: None,
        totp_enabled: None,
        pending_reconcile,
        pending_registration,
    };

    state.open_own_files(&mut config);

    // Encrypt and save (with unencrypted display identifier for unlock screen)
    let mut encrypted =
        encrypt_vault(&config, &password).map_err(|e| format!("Encryption failed: {}", e))?;
    encrypted.display_email = config.name_at_the_door();
    save_vault(&vault_path, &encrypted).map_err(|e| format!("Save failed: {}", e))?;
    // The public label the unlock screen lists this identity by (the
    // unlock refreshes it; this is what the picker shows right away).
    crate::identities::write_label(
        &state.identity_root(),
        &crate::identities::IdentityLabel {
            agent_pub_key: agent_pub_key.clone(),
            display_name: label_display_name,
            username: label_username,
            profile_picture: label_picture,
            email: label_email,
        },
    );

    // Extract conductor startup params before storing config
    let conductor_seed = conductor_start_params(&config);
    let conductor_data_dir = state.identity_root();
    let conductor_passphrase = password.clone();

    // Store decrypted config in app state (vault is now unlocked)
    {
        let mut state_config = state.vault_config.lock().unwrap();
        *state_config = Some(config);
    }

    // Cache both backup keys (they persist through lock): the identity-level
    // key that new backups are written with, and the legacy device-seed key
    // that older backups still decrypt with.
    {
        *state.backup_key.lock().unwrap() = Some(crate::backup::derive_backup_key_from_seed(&device_seed));
        *state.backup_key_identity.lock().unwrap() = Some(backup_identity_key);
    }
    write_active_identity_marker(&state.data_dir, &agent_pub_key);
    // Before the first start, which installs by it.
    if (born_here && crate::bundles::born_newest_only()) || handed_newest_only {
        match crate::bundles::mark_newest_only(&state.identity_root()) {
            Ok(()) => log::info!("This identity loads the newest identity and signing bundles alone"),
            Err(e) => log::warn!("That this identity needs only the newest bundles was not written ({}); it loads every bundle", e),
        }
    }
    if born_here {
        // Before the first start: the start reads it and runs 0.7 alone.
        match crate::move_07::mark_born(&state.identity_root()) {
            Ok(()) => log::info!("Identity born on the 0.7 line - no 0.6 line for it, ever"),
            Err(e) => log::warn!("The born-on-0.7 marker was not written ({}); this identity runs both lines", e),
        }
    } else {
        // Restored, joined or brought over from the web on this version:
        // 0.7 is the primary line from the first write; the 0.6 line is
        // attached when a device record names it or nothing has been heard
        // (and until a web account's signatures are carried).
        match crate::move_07::mark_restored(&state.identity_root(), web_agent_pub_key_present) {
            Ok(()) => log::info!("Identity restored on the 0.7 line{}", if web_agent_pub_key_present { " - its web key's signatures will be carried from 0.6" } else { "" }),
            Err(e) => log::warn!("The restored marker was not written ({}); this identity starts on 0.6 as before", e),
        }
    }

    seed_linked_web_agent_key(state);
    log::info!("Vault created and unlocked. Agent: {}", &agent_pub_key);

    // Load MAU state (fresh store for new vault)
    crate::mau::load_mau_state(state);

    // Cache the lair passphrase in a memory-locked, zero-on-drop buffer so
    // the runtime watchdog can restart the conductor without re-prompting.
    *state.unlock_passphrase.lock().unwrap() = Some(
        lair_keystore_api::dependencies::sodoken::LockedArray::from(
            conductor_passphrase.as_bytes().to_vec(),
        ),
    );

    // Spawn conductor startup in background
    spawn_conductor_startup(
        conductor_seed,
        conductor_data_dir,
        conductor_passphrase,
        app_handle,
        state.clone(),
    );

    Ok(SetupResult {
        agent_pub_key,
        did,
        switched_from: None,
    })
}

/// Unlock an existing vault with the master password.
/// After unlock, spawns the Holochain conductor in the background.
#[tauri::command(async)]
pub fn unlock_vault(
    password: String,
    app_handle: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<SetupResult, String> {
    unlock_vault_inner(password, app_handle, state.inner())
}

pub(crate) fn unlock_vault_inner(
    password: String,
    app_handle: tauri::AppHandle,
    state: &Arc<AppState>,
) -> Result<SetupResult, String> {
    let vault_path = state.vault_path.lock().unwrap().clone();

    if !vault_exists(&vault_path) {
        return Err("No vault found. Run setup first.".into());
    }
    if crate::paths::removed_marker_path(&state.identity_root()).exists() {
        return Err("device_removed".into());
    }

    // Load and decrypt
    let encrypted =
        load_vault(&vault_path).map_err(|e| format!("Failed to read vault: {}", e))?;
    let mut config = decrypt_vault(&encrypted, &password).map_err(|e| match e {
        crate::vault::VaultError::Decryption => "Wrong password".to_string(),
        // The key opened the box but the contents did not match the config
        // shape: the password was right, the file is damaged.
        crate::vault::VaultError::Serialization(d) => format!(
            "Your vault file is damaged ({}). Your password was right - restore this identity from its recovery phrase.",
            d
        ),
        other => other.to_string(),
    })?;

    let mut result = SetupResult {
        agent_pub_key: config.agent_pub_key.clone(),
        did: config.did.clone(),
        switched_from: None,
    };

    // One-time move of a legacy layout under its partition root. Runs here
    // because this is the only moment the identity is certain while nothing
    // is running; it is all-or-nothing and a skip leaves the vault working
    // exactly as before (relocate.rs).
    let _ = crate::relocate::relocate_if_legacy(state, &config.agent_pub_key);
    // An install given a key of its own that closed mid-way finishes here.
    crate::own_key::before_start(&state.identity_root(), &config);
    if state.open_own_files(&mut config) {
        let noted = encrypt_vault(&config, &password).map_err(|e| e.to_string()).and_then(|mut encrypted| {
            encrypted.display_email = config.name_at_the_door();
            let path = state.vault_path.lock().unwrap().clone();
            save_vault(&path, &encrypted).map_err(|e| e.to_string())
        });
        if let Err(e) = noted {
            log::warn!("which files are encrypted was not noted (tried again at the next unlock): {}", e);
        }
    }
    {
        // Backups can be hundreds of megabytes: beside the unlock, not in it.
        let root = state.identity_root();
        std::thread::spawn(move || match crate::backup_sync::put_away_between_rounds(&root) {
            0 => {}
            n => log::info!("{n} app backups from before now say nothing of their app on the disk"),
        });
    }

    // Extract conductor startup params before storing config
    let conductor_seed = conductor_start_params(&config);
    let device_seed = config.device_seed.clone();
    let data_dir = state.identity_root();
    let passphrase = password.clone();
    let agent_key_for_marker = config.agent_pub_key.clone();
    // A switch = the device's marker named another identity before this
    // unlock. Narrated in the activity log and to the page; apps see it
    // through the epoch bump the marker write makes.
    let switched_from: Option<String> = crate::paths::read_active_identity(&state.data_dir)
        .filter(|prev| prev != &agent_key_for_marker)
        .map(|prev| {
            let prev_label = crate::paths::partition_key(&prev)
                .map(|pk| crate::paths::identity_root_for(&state.data_dir, &pk))
                .and_then(|root| crate::identities::read_label(&root));
            prev_label
                .and_then(|l| l.display_name.or(l.username.map(|u| format!("@{}", u))).or(l.email))
                .unwrap_or_else(|| format!("identity …{}", &prev[prev.len().saturating_sub(6)..]))
        });
    if let Some(ref from) = switched_from {
        let to = config
            .display_name
            .clone()
            .or(config.web_username.clone().map(|u| format!("@{}", u)))
            .or(config.web_email.clone())
            .unwrap_or_else(|| "another identity".to_string());
        log::info!("Identity switch on unlock: {} → {}", crate::logged::mark(from), crate::logged::mark(&to));
        // Not which one it was before: this line is kept with, and exported
        // by, the identity switched to, and goes to its other devices.
        state.activity.record("identity_switched", format!("Switched to {}", to), None, None, None);
    }
    result.switched_from = switched_from;

    // Store decrypted config in app state
    {
        let mut state_config = state.vault_config.lock().unwrap();
        *state_config = Some(config);
    }
    write_active_identity_marker(&state.data_dir, &agent_key_for_marker);
    // The public label the unlock screen lists this identity by.
    {
        let cfg = state.vault_config.lock().unwrap();
        if let Some(c) = cfg.as_ref() {
            crate::identities::write_label(
                &data_dir,
                &crate::identities::IdentityLabel {
                    agent_pub_key: c.agent_pub_key.clone(),
                    display_name: c.display_name.clone(),
                    username: c.web_username.clone(),
                    profile_picture: c.profile_picture.clone(),
                    email: c.web_email.clone(),
                },
            );
        }
    }

    // Cache both backup keys (they persist through lock). The identity-level
    // key exists only on vaults created or restored since it was introduced;
    // older vaults keep `None` here and write with the legacy key.
    if let Some(ref seed_vec) = device_seed {
        if seed_vec.len() == 32 {
            let mut seed_arr = [0u8; 32];
            seed_arr.copy_from_slice(seed_vec);
            *state.backup_key.lock().unwrap() = Some(crate::backup::derive_backup_key_from_seed(&seed_arr));
        }
    }
    {
        let identity = state.vault_config.lock().unwrap().as_ref().and_then(|c| c.backup_key.clone());
        if let Some(k) = identity.filter(|k| k.len() == 32) {
            let mut arr = [0u8; 32];
            arr.copy_from_slice(&k);
            *state.backup_key_identity.lock().unwrap() = Some(arr);
        }
    }

    seed_linked_web_agent_key(state);
    log::info!("Vault unlocked.");
    // Which key this install's conductor runs as, for anyone reading the
    // log: every device added since 1.6.0 has a key of its own; an install
    // set up before that, and the first device of an identity, runs as the
    // identity's key. Two installs of one identity running as the
    // identity's key cannot sync (each keeps its own chain under it).
    if let Some(own) = state.vault_config.lock().unwrap().as_ref().map(|c| c.has_own_conductor_key()) {
        log::info!("[device] this install's conductor runs as {}", if own { "a key of its own" } else { "the identity's key" });
    }

    // Load MAU state from encrypted disk storage
    crate::mau::load_mau_state(&state);

    // Cache the lair passphrase in a memory-locked, zero-on-drop buffer so
    // the runtime watchdog can restart the conductor without re-prompting.
    *state.unlock_passphrase.lock().unwrap() = Some(
        lair_keystore_api::dependencies::sodoken::LockedArray::from(
            passphrase.as_bytes().to_vec(),
        ),
    );

    // This identity's conductor kept running while locked: attach to it.
    let kept = state.kept_conductor.lock().unwrap().take();
    let was_kept = kept.is_some();
    let kept_for_this_identity = kept.map(|k| k.agent_pub_key == agent_key_for_marker).unwrap_or(false);
    let still_running = crate::conductor::supervisor().primary_alive();
    if kept_for_this_identity && still_running {
        log::info!("Unlocked onto the running conductor.");
        this_device_comes_online(conductor_seed.as_ref().map(|(seed, _)| *seed), state);
        let ready = state.conductor_status.lock().unwrap().clone();
        let _ = app_handle.emit("conductor-status", ready);
        spawn_after_ready(state.clone(), app_handle);
        return Ok(result);
    }
    if was_kept {
        // It stopped, or it was another identity's: start afresh.
        crate::conductor::stop_all_lines();
    }

    // Spawn conductor startup in background (if device seed is available)
    spawn_conductor_startup(conductor_seed, data_dir, passphrase, app_handle, state.clone());

    Ok(result)
}

/// Lock the vault: nothing can be approved, signed or read until it is
/// unlocked again. The identity's devices keep syncing unless
/// `stop_syncing` is set.
#[tauri::command(async)]
pub fn lock_vault(
    stop_syncing: Option<bool>,
    app_handle: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    if stop_syncing.unwrap_or(false) {
        return lock_vault_inner(state.inner());
    }
    lock_and_keep_syncing(state.inner(), app_handle)
}

/// Stop syncing on a Vault that is already locked.
#[tauri::command(async)]
pub fn stop_syncing(state: State<'_, Arc<AppState>>) {
    stop_syncing_while_locked(state.inner());
}

/// Locked, with this identity's conductor kept running.
pub(crate) fn syncing_while_locked(state: &AppState) -> bool {
    state.vault_config.lock().unwrap().is_none() && state.kept_conductor.lock().unwrap().is_some()
}

/// What a locked Vault tells apps about syncing: their backups pass between
/// the person's devices only once the identity's records are on the 0.7
/// line (`backup_sync::locked_round`). Locked before its move finished (the
/// first unlock after an update to 1.7.0 or later, locked again within
/// minutes), the conductor still runs and nothing of an app's passes: an
/// app is told syncing is stopped, and says what restarts it (unlock).
pub(crate) fn apps_sync_while_locked(state: &AppState) -> bool {
    syncing_while_locked(state) && crate::move_07::moved(&state.identity_root())
}

/// How often a locked Vault that keeps syncing checks its conductor.
const KEPT_CONDUCTOR_CHECK: std::time::Duration = std::time::Duration::from_secs(60);
/// Counts the locks that kept syncing, so each one's loop knows when a
/// later lock has taken over.
static KEPT_LOCKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Every missing copy is tried on the first locked round and each this many
/// after it; between them only what was announced since the last round.
const LOCKED_FETCH_ALL_EVERY: u32 = 5;

/// Lock, leaving the conductor running where the identity has devices to
/// sync with (its private network). The unlock that follows attaches to it.
pub(crate) fn lock_and_keep_syncing(state: &Arc<AppState>, app_handle: tauri::AppHandle) -> Result<(), String> {
    let kept = {
        let config = state.vault_config.lock().unwrap();
        let running = matches!(*state.conductor_status.lock().unwrap(), ConductorStatus::Ready { .. });
        config
            .as_ref()
            .filter(|c| running && c.data_key.is_some() && c.hosting_model.as_deref() == Some("device-hosted"))
            .and_then(|c| conductor_start_params(c).map(|(seed, tag)| KeptConductor { agent_pub_key: c.agent_pub_key.clone(), seed, tag, base: None }))
    };
    let kept = kept.map(|mut k| {
        k.base = identity_agent_key(state);
        k
    });
    let Some(kept) = kept else {
        return lock_vault_inner(state);
    };
    // The conductor keeps running, so the permissions to call its cells stay
    // good, and the locked round uses them (a new one is a chain write).
    lock_secrets(state, true);
    *state.kept_conductor.lock().unwrap() = Some(kept);
    log::info!("Vault locked. Still syncing.");

    // Bring the conductor back if it stops while nobody is looking, and
    // keep the apps' backups passing.
    let state = state.clone();
    // One loop per lock: a Vault unlocked and locked again within a minute
    // would otherwise keep the earlier lock's loop beside the new one (two
    // rounds at once).
    let this_lock = KEPT_LOCKS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    tauri::async_runtime::spawn(async move {
        let mut rounds: u32 = 0;
        // A reason a round did not run, said once until it changes.
        let mut said: Option<String> = None;
        loop {
            tokio::time::sleep(KEPT_CONDUCTOR_CHECK).await;
            if KEPT_LOCKS.load(std::sync::atomic::Ordering::SeqCst) != this_lock || state.vault_config.lock().unwrap().is_some() || state.kept_conductor.lock().unwrap().is_none() {
                break;
            }
            let stopped = !crate::conductor::supervisor().primary_alive();
            if stopped {
                if let Err(e) = ensure_conductor_alive(&state, &app_handle).await {
                    log::warn!("[locked] conductor not restarted: {}", e);
                }
                continue;
            }
            // App backups keep passing between the identity's devices: this
            // device's list out, the others' in, their files fetched. No
            // private record is read or written for it.
            rounds += 1;
            match crate::backup_sync::locked_round(&state, rounds % LOCKED_FETCH_ALL_EVERY == 1).await {
                Ok(outcome) if outcome.changed() => {
                    log::info!("[locked] backups: said {} · fetched {} · dropped {} · still to fetch {}", outcome.recorded, outcome.fetched, outcome.dropped, outcome.waiting);
                    let _ = app_handle.emit("backups-changed", serde_json::json!({}));
                }
                Ok(_) => {}
                Err(e) => {
                    if said.as_deref() != Some(e.as_str()) {
                        log::info!("[locked] backups not passed this round: {}", e.chars().take(160).collect::<String>());
                        said = Some(e);
                    }
                }
            }
        }
    });
    Ok(())
}


/// Marker set when a vault is created by RESTORING an existing identity
/// (phrase restore, offline restore, or web-account sign-in) - the moment
/// the product owes the user its one missing instruction: import your
/// export BEFORE you open your apps. While it exists, third-party
/// `/backup` WRITES are refused (403 restore_choice_pending) so an app
/// launched too early can't fill an empty slot the user's export was
/// about to fill. Cleared by an explicit "start fresh", by a completed
/// import, and by the full erase. NEVER set by the account-migration
/// flow - the migration orchestrator is itself a restore and must write.
pub(crate) use crate::paths::RESTORE_CHOICE_MARKER;

pub(crate) fn restore_choice_pending_path(data_dir: &std::path::Path) -> std::path::PathBuf {
    crate::paths::restore_choice_path(data_dir)
}

pub(crate) fn clear_restore_choice(data_dir: &std::path::Path) {
    let p = restore_choice_pending_path(data_dir);
    if p.exists() {
        let _ = std::fs::remove_file(&p);
        log::info!("restore choice resolved - third-party backup writes resume");
    }
}

/// Whether the restore-or-fresh question is still unanswered.
#[tauri::command]
pub fn restore_choice_pending(state: State<'_, Arc<AppState>>) -> bool {
    restore_choice_pending_path(&state.identity_root()).exists()
}

/// The user chose "start fresh" (or finished importing) - resume backups.
#[tauri::command]
pub fn resolve_restore_choice(state: State<'_, Arc<AppState>>) {
    clear_restore_choice(&state.identity_root());
}

/// Record which identity this vault's on-disk state belongs to, readable
/// WITHOUT unlocking. The agent public key is public material (served
/// ungated by /status while unlocked; the DID is public), so a plaintext
/// sidecar leaks nothing new. It exists because backups deliberately keep
/// working while the vault is locked, and locked-state identity checks
/// have nothing else to compare against - the encrypted config is gone.
/// Written at create and unlock; removed only by the full erase.
pub(crate) fn write_active_identity_marker(data_dir: &std::path::Path, agent_pub_key: &str) {
    let path = crate::paths::active_identity_path(data_dir);
    if std::fs::read_to_string(&path)
        .map(|s| s.trim() == agent_pub_key)
        .unwrap_or(false)
    {
        return;
    }
    // Atomic: a torn marker would select the wrong root or none at startup.
    if let Err(e) = crate::vault::write_atomic(&path, agent_pub_key.as_bytes()) {
        log::warn!("could not write the active-identity marker: {}", e);
        return;
    }
    // The identity this device holds changed (first partition, restore of
    // another account, a switch): tell pollers of /status.
    let epoch = crate::paths::bump_identity_epoch(data_dir);
    log::info!("identity epoch {} (marker now {}…)", epoch, &agent_pub_key[..agent_pub_key.len().min(12)]);
}

/// Lock and stop everything (the conductor too).
pub(crate) fn lock_vault_inner(state: &Arc<AppState>) -> Result<(), String> {
    lock_secrets(state, false);
    crate::devices::forget_kept_list();
    *state.kept_conductor.lock().unwrap() = None;
    // The lane was open on the conductor that stops now.
    if let Ok(mut lane) = state.backup_lane.try_lock() {
        *lane = None;
    }

    // Shutdown conductor + lair if running, and any start still coming up
    // (it stops at its next step).
    crate::conductor::end_starts();
    crate::conductor::stop_all_lines();
    *state.conductor_status.lock().unwrap() = ConductorStatus::Stopped;

    // Drop the cached passphrase. `LockedArray::Drop` zeroes the bytes
    // and unlocks the memory pages.
    *state.unlock_passphrase.lock().unwrap() = None;

    log::info!("Vault locked.");
    Ok(())
}

/// What every lock does: the decrypted vault leaves memory and whatever was
/// waiting for an answer is refused.
fn lock_secrets(state: &Arc<AppState>, conductor_stays: bool) {
    // A yes that stands does not outlive the lock, whichever lock it is.
    crate::team_secrets::standing_clear();
    // Decrypted records read a moment ago do not outlive the lock.
    crate::sealed::forget_recent_versions();
    crate::sealed::forget_network_device_versions();
    crate::device_registry::set_device_signer(None);
    crate::device_registry::forget_enrollment_seed();
    crate::device_registry::hold_approval(None);
    crate::connections_sync::forget_elsewhere();
    crate::activity_sync::forget_elsewhere();
    // Cancel any open approval dialog: deny the waiting IPC request so it
    // returns immediately instead of hanging (and can never be approved
    // against a now-locked vault). The calling app sees a clean denial.
    state.requests.decline_unkept(crate::devices::now_ms());

    // Remembered sites deliberately survive a lock (and a restart): the user
    // chose "remember", and unlocking again is what proves it is still them.
    // Revoking in Connections is the way to forget one.

    // Cached cap-grant credentials don't either (a reset/re-create after
    // this lock would otherwise reuse grants from a dead chain).
    if !conductor_stays {
        crate::commands::forget_cells_06(&state);
        crate::commands::forget_cells_07(&state);
    }

    // Clear MAU state before clearing vault config (needs device_seed)
    crate::mau::clear_mau_state(&state);

    // The earlier web key belongs to the identity that just locked.
    *state.linked_web_agent_key.lock().unwrap() = None;

    *state.vault_config.lock().unwrap() = None;
    // A sign-in on another device that was claimed and not yet answered is
    // dropped too: it was claimed as this identity, and whoever unlocks next
    // may be another. It runs out by itself on the server. After the line
    // above, not before: a claim still on its way in is stored only while
    // the identity it was asked under is unlocked (`relay_claim`).
    *state.pending_relay_claim.lock().unwrap() = None;
    *state.grant_token_cache.lock().unwrap() = None;
}

/// The earlier web key of the identity that just became active, or none.
/// Set the moment an identity unlocks, so a read never uses the key of the
/// identity that was open before it.
fn seed_linked_web_agent_key(state: &Arc<AppState>) {
    let key = state.vault_config.lock().unwrap().as_ref().and_then(|c| {
        (c.hosting_model.as_deref() == Some("device-hosted"))
            .then(|| c.web_agent_pub_key.clone())
            .flatten()
    });
    *state.linked_web_agent_key.lock().unwrap() = key;
}

/// Get the current conductor status (for frontend polling).
#[tauri::command]
pub fn get_conductor_status(state: State<'_, Arc<AppState>>) -> ConductorStatus {
    state.conductor_status.lock().unwrap().clone()
}

/// Whether this device holds what a new device needs (data key, backup
/// key, private network seed). An identity set up before 1.6.0 lacks them
/// until the recovery phrase is typed once (`use_recovery_phrase_once`);
/// the Devices tab asks for it as the first step of Add, not after the code.
#[tauri::command]
pub fn can_hand_over(state: State<'_, Arc<AppState>>) -> Result<bool, String> {
    let config = state.vault_config.lock().unwrap();
    let cfg = config.as_ref().ok_or("vault_locked")?;
    Ok(cfg.data_key.is_some() && cfg.backup_key.is_some() && cfg.private_network_seed.is_some())
}

/// The person's answer to "is this identity on another device you still
/// have?". Kept on this device only. "No" lets setup end at the next
/// complete round; "Yes" waits for that device with no deadline.
#[tauri::command]
pub fn set_has_other_device(state: State<'_, Arc<AppState>>, yes: bool) -> Result<(), String> {
    {
        let mut guard = state.vault_config.lock().unwrap();
        guard.as_mut().ok_or("vault_locked")?.has_other_device = Some(yes);
    }
    persist_config_now(state.inner())?;
    log::info!("[devices] the person said the identity {} on another device they still have", if yes { "is" } else { "is not" });
    crate::devices::announce_again();
    Ok(())
}

/// "Continue without it": this device stops waiting for a device that has
/// not been heard. Nothing is removed; what that device holds arrives when
/// it is next on.
#[tauri::command]
pub fn continue_without_other_device(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    {
        let mut guard = state.vault_config.lock().unwrap();
        guard.as_mut().ok_or("vault_locked")?.continued_without = true;
    }
    persist_config_now(state.inner())?;
    log::info!("[devices] the person chose to continue without a device that has not been heard");
    Ok(())
}

/// Whether this device reaches the network (the rendezvous answers at
/// all). The Overview says "This device is offline" only on `false`.
#[tauri::command]
pub async fn reaches_network() -> bool {
    crate::conductor::reaches_rendezvous().await
}

/// A device that joined an identity, before its first full round has
/// brought the other devices' profile, connections and backups over.
#[tauri::command]
pub fn joined_setup_pending(state: State<'_, Arc<AppState>>) -> Result<bool, String> {
    let joined = {
        let config = state.vault_config.lock().unwrap();
        config.as_ref().ok_or("vault_locked")?.joined_existing
    };
    Ok(joined && !crate::paths::setup_done_path(&state.identity_root()).exists())
}

/// Whether this conductor session's cells have answered yet. After a start
/// the conductor is "ready" (admin socket up) minutes before its cells
/// are: kitsune2 rebuilds each cell's DHT model first, one hash sector at a
/// time over the whole database, and every zome call meanwhile returns
/// `CellDisabled`. The first authorized credential is the first answer;
/// the cache is emptied at every conductor start and at lock.
///
/// The answer is the PRIMARY line's: the 0.6 cache for an identity that has
/// not moved, the 0.7 cache for one that has (or was born on 1.7.0). A
/// 0.7-only start never fills the 0.6 cache, so reading that one alone kept
/// the badge on "still starting" for the whole session (beta6, every OS).
pub fn primary_cells_ready(state: &AppState) -> bool {
    let primary_07 = crate::conductor::supervisor().primary() == Some(crate::hc::Line::V07);
    if primary_07 {
        !state.cells_ready_07.lock().unwrap().is_empty()
    } else {
        !state.cells_ready.lock().unwrap().is_empty()
    }
}

#[tauri::command]
pub fn cells_ready(state: State<'_, Arc<AppState>>) -> bool {
    primary_cells_ready(&state)
}

/// Runtime conductor watchdog. Checks whether the conductor process is
/// still alive; if it has exited, runs the full `start_holochain` flow
/// again using the cached unlock-time credentials so the user doesn't
/// have to re-enter their password.
///
/// On Windows specifically, holochain.exe occasionally crashes mid-session
/// (`STATUS_ACCESS_VIOLATION` 0xc0000005) when admin calls touch the
/// signing cell. The startup auto-restart in `conductor::start_holochain`
/// only covers crashes during DNA install - runtime crashes are caught
/// here.
///
/// Concurrent callers are serialised by `conductor_restart_lock`: the
/// first to arrive does the restart, others wait and then observe the
/// recovered handle on a re-check.
///
/// Recoveries are limited (`conductor::watch_policy`): past the limit it
/// returns `WATCHDOG_HELD` and the sidebar says so until the window passes.
pub(crate) async fn ensure_conductor_alive(
    state: &Arc<AppState>,
    app_handle: &tauri::AppHandle,
) -> Result<(), String> {
    recover_conductor(state, app_handle, false).await
}

/// The start after a stop the Vault made itself: a password change, an
/// upgrade, a restart for memory, for a conductor that stopped answering, or
/// with the network's auth. Not a crash, so the limit neither counts nor
/// holds it: held after the stop, it left a working Vault with no conductor
/// for ten minutes (the fourth password change in a minute, gate 11-03).
/// Each of these is paced by its own rule, at most once a minute.
pub(crate) async fn start_after_own_stop(
    state: &Arc<AppState>,
    app_handle: &tauri::AppHandle,
) -> Result<(), String> {
    recover_conductor(state, app_handle, true).await
}

async fn recover_conductor(
    state: &Arc<AppState>,
    app_handle: &tauri::AppHandle,
    own_stop: bool,
) -> Result<(), String> {
    // An update's install or a quit stopped the lines on purpose. Said
    // once, so a log shows that a call asked during the stop and was refused.
    if crate::conductor::closing() {
        static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !SAID.swap(true, std::sync::atomic::Ordering::SeqCst) {
            log::info!("{}", CLOSING_NO_RESTART);
        }
        return Err(CLOSING_NO_RESTART.into());
    }
    // A lock while this waits below ends the start it would make.
    let since = crate::conductor::starts_ended();
    // Serialise restart attempts so two failed commands don't both try
    // to bring the conductor up.
    let _guard = state.conductor_restart_lock.lock().await;

    // Decide inside the lock: if a previous holder of the lock already
    // recovered, there is nothing to do.
    use flowsta_hc_lines::watch::{LinesNow, WatchAction};
    let (sup, policy) = (crate::conductor::supervisor(), crate::conductor::watch_policy());
    let action = if own_stop { flowsta_hc_lines::watch::decide(&LinesNow::of(sup), &policy) } else { crate::conductor::WATCHDOG.action(sup, &policy) };
    let reattach = match action {
        WatchAction::Nothing => {
            log::info!("[watchdog] conductor is alive (recovered by an earlier caller)");
            return Ok(());
        }
        WatchAction::LetGo(line) => {
            log::warn!("[watchdog] the {} conductor exited - let go; attached again next round if still wanted", line);
            crate::conductor::supervisor().stop_line(line);
            return Ok(());
        }
        // Said once, when the hold begins: every caller until the oldest
        // recovery leaves the window finds it held again.
        WatchAction::Hold => {
            let begins = {
                let mut status = state.conductor_status.lock().unwrap();
                let held = matches!(&*status, ConductorStatus::Error { message } if message == crate::conductor::HOLD_MESSAGE);
                if !held {
                    *status = ConductorStatus::Error { message: crate::conductor::HOLD_MESSAGE.into() };
                }
                !held
            };
            if begins {
                if let Some((most, within)) = crate::conductor::watch_policy().limit {
                    log::warn!("[watchdog] {} recoveries within {} s - held until the oldest is {} s old", most, within.as_secs(), within.as_secs());
                }
                let _ = app_handle.emit("conductor-status", ConductorStatus::Error { message: crate::conductor::HOLD_MESSAGE.into() });
            }
            return Err(WATCHDOG_HELD.into());
        }
        WatchAction::RestartSession => {
            if crate::conductor::supervisor().session().is_some() {
                log::warn!("[watchdog] conductor process exited - will restart");
            }
            None
        }
        // The current line beside a living primary: a conductor that died
        // mid-session (a moved identity's writes all fail while it is down,
        // and nothing else notices).
        WatchAction::Reattach(line) => Some(line),
    };

    // Extract the cached passphrase. Briefly copies the bytes into a
    // `String` for the duration of the start_holochain call; the
    // long-lived copy stays in the `LockedArray`.
    let passphrase = {
        let mut guard = state.unlock_passphrase.lock().unwrap();
        let arr = guard
            .as_mut()
            .ok_or("[watchdog] cannot restart: vault is locked (no cached passphrase)")?;
        let bytes_locked = arr.lock();
        // Do NOT include the FromUtf8Error in the message - its Display can
        // echo the offending (passphrase) bytes into the log.
        String::from_utf8(bytes_locked.to_vec())
            .map_err(|_| "[watchdog] cached passphrase is not valid UTF-8".to_string())?
    };

    if let Some(line) = reattach {
        log::warn!("[watchdog] the {} conductor exited - restarting that line", line);
        crate::conductor::supervisor().stop_line(line);
        let resource_dir = resolve_resource_dir(app_handle, &state.data_dir);
        crate::conductor::attach_line_from_state(state.clone(), line, resource_dir, passphrase, &format!("the {} conductor exited", line))
            .map_err(|e| format!("[watchdog] the {} line not restarted: {}", line, e))?;
        // The primary ran all along: a hold the sidebar showed is over.
        let ready = ConductorStatus::Ready { admin_port: crate::conductor::supervisor().primary_admin_port() };
        let cleared = {
            let mut status = state.conductor_status.lock().unwrap();
            let held = matches!(&*status, ConductorStatus::Error { message } if message == crate::conductor::HOLD_MESSAGE);
            if held {
                *status = ready.clone();
            }
            held
        };
        if cleared {
            let _ = app_handle.emit("conductor-status", ready);
        }
        return Ok(());
    }

    // Take the old (dead) handle and shut it down - this kills any
    // leftover lair-keystore process so the new conductor can take its
    // socket / port cleanly.
    if crate::conductor::stop_all_lines() {
        log::info!("[watchdog] stopped what was left of the last start");
    }
    *state.conductor_status.lock().unwrap() = ConductorStatus::Starting {
        message: "Recovering conductor...".into(),
    };
    let _ = app_handle.emit(
        "conductor-status",
        ConductorStatus::Starting {
            message: "Recovering conductor...".into(),
        },
    );

    // The conductor's own seed and key-store tag, from vault_config.
    let from_config = state.vault_config.lock().unwrap().as_ref().map(conductor_start_params);
    let (conductor_seed, conductor_tag) = match from_config {
        Some(params) => params.ok_or("[watchdog] no conductor seed in vault config")?,
        // Locked and still syncing: what the conductor ran as was kept.
        None => state
            .kept_conductor
            .lock()
            .unwrap()
            .as_ref()
            .map(|k| (k.seed, k.tag.clone()))
            .ok_or("[watchdog] vault config not available")?,
    };

    let data_dir = state.identity_root();
    let resource_dir = resolve_resource_dir(app_handle, &state.data_dir);

    log::info!("[watchdog] running start_holochain to bring conductor back");
    match crate::conductor::start_holochain(
        app_handle.clone(),
        data_dir,
        resource_dir,
        passphrase,
        conductor_seed,
        conductor_tag,
        since,
    )
    .await
    {
        Ok(_session) => {}
        Err(e) if e == flowsta_hc_lines::supervisor::NOT_WANTED => {
            return Err("[watchdog] the Vault locked during the restart - stopped it".into());
        }
        Err(e) => {
            // Say so in the sidebar - otherwise it sits on "Recovering
            // conductor..." forever with the real reason only in the log.
            let status = ConductorStatus::Error { message: e.clone() };
            *state.conductor_status.lock().unwrap() = status.clone();
            let _ = app_handle.emit("conductor-status", status);
            return Err(format!("[watchdog] restart failed: {}", e));
        }
    };

    let port = crate::conductor::supervisor().primary_admin_port();
    log::info!("[watchdog] conductor recovered (admin port {})", port);
    *state.conductor_status.lock().unwrap() = ConductorStatus::Ready { admin_port: port };
    let _ = app_handle.emit(
        "conductor-status",
        ConductorStatus::Ready { admin_port: port },
    );
    // The devices round runs whoever started the conductor.
    spawn_after_ready(state.clone(), app_handle.clone());
    Ok(())
}

/// What `ensure_conductor_alive` returns while recoveries are held.
pub(crate) const WATCHDOG_HELD: &str = "[watchdog] held: Holochain keeps stopping";

/// What a recovery says while the Vault is closing.
pub(crate) const CLOSING_NO_RESTART: &str = "[watchdog] the Vault is closing - the conductor stays stopped";

/// The watchdog's recovery from the devices round: a hold was logged when
/// it began, and a closing Vault stops its lines on purpose, so the rounds
/// during either stay quiet.
async fn recover_from_round(state: &Arc<AppState>, app_handle: &tauri::AppHandle) {
    match ensure_conductor_alive(state, app_handle).await {
        Err(e) if e != WATCHDOG_HELD && e != CLOSING_NO_RESTART => log::warn!("[devices] a stopped line was not recovered: {}", e),
        _ => {}
    }
}

/// Resolve the directory holding the bundled .happ files. Tauri's
/// resource_dir() can fail outright on some machines (seen in the wild on
/// Windows 2026-07: it errored and the old silent data-dir fallback made
/// every conductor start die with "hApp bundle not found" at a path the
/// bundles never live at). Fall back to the exe-relative resources dir,
/// then to the data dir - loudly, so the log names the real problem.
#[cfg(debug_assertions)]
pub(crate) fn resolve_resource_dir(
    _app_handle: &tauri::AppHandle,
    _data_dir: &std::path::Path,
) -> std::path::PathBuf {
    // Dev mode: Tauri doesn't copy resources to target/debug/, point at the
    // source resources/ folder.
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources")
}

#[cfg(not(debug_assertions))]
pub(crate) fn resolve_resource_dir(
    app_handle: &tauri::AppHandle,
    data_dir: &std::path::Path,
) -> std::path::PathBuf {
    match app_handle.path().resource_dir() {
        Ok(d) => return d.join("resources"),
        Err(e) => log::warn!(
            "[resources] resource_dir() failed: {} - trying exe-relative resources",
            e
        ),
    }
    match std::env::current_exe() {
        Ok(exe) => {
            if let Some(dir) = exe.parent() {
                let candidate = dir.join("resources");
                if candidate.is_dir() {
                    log::warn!("[resources] using exe-relative resources at {:?}", candidate);
                    return candidate;
                }
                log::warn!(
                    "[resources] exe-relative resources missing at {:?}",
                    candidate
                );
            }
        }
        Err(e) => log::warn!("[resources] current_exe() failed: {}", e),
    }
    log::warn!(
        "[resources] falling back to data dir {:?} - bundled DNAs will only be found if copied there",
        data_dir
    );
    data_dir.to_path_buf()
}

/// The seed this device's conductor runs as and its key-store tag: the
/// device's own key when it has one, else the identity seed under the tag
/// it has always had.
pub(crate) fn conductor_start_params(config: &VaultConfig) -> Option<([u8; 32], String)> {
    let seed = config.conductor_seed_bytes()?;
    let tag = crate::vault::conductor_lair_tag(&seed, config.device_seed.as_deref());
    Some((seed, tag))
}

/// Spawn the conductor startup sequence in a background task.
/// Called after vault unlock or setup.
fn spawn_conductor_startup(
    conductor: Option<([u8; 32], String)>,
    data_dir: std::path::PathBuf,
    passphrase: String,
    app_handle: tauri::AppHandle,
    state: Arc<AppState>,
) {
    this_device_comes_online(conductor.as_ref().map(|(seed, _)| *seed), &state);
    spawn_conductor_startup_inner(conductor, data_dir, passphrase, app_handle, state)
}

/// What a device does about its siblings once its conductor is ready, at
/// start and at every unlock: its own entry among the identity's devices
/// (written when missing, changed or a day old) and the profile another
/// device may have edited. Only where the encrypted private cell exists.
fn spawn_after_ready(devices_state: Arc<AppState>, devices_app: tauri::AppHandle) {
    // Every unlocked Vault, with a private cell or not.
    spawn_health_watch(devices_state.clone(), devices_app.clone());
    let has_private_cell = devices_state
        .vault_config
        .lock()
        .unwrap()
        .as_ref()
        .map(|c| c.data_key.is_some() && c.hosting_model.as_deref() == Some("device-hosted"))
        .unwrap_or(false);
    if !has_private_cell {
        return;
    }
    // A full round now, a light one every minute (what other devices
    // changed), a full one every few minutes (what this device holds),
    // while this identity stays unlocked. A newer unlock replaces this loop.
    let round = DEVICES_ROUND.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    tauri::async_runtime::spawn(async move {
        let mut pass: u32 = 0;
        // For holding a wanted 0.6 line back while this device's records
        // arrive on 0.7: since when, and how many the last look counted.
        let unlocked_at = std::time::Instant::now();
        let mut held_last: Option<usize> = None;
        loop {
            // Only a full round finishes a joined device's setup, so while it
            // is being set up the first ten rounds are all full: a profile
            // that lands a minute after the first round no longer waits five
            // minutes for the next. One whose setup cannot finish yet (a
            // sibling offline) then goes back to the usual pace, until a
            // device that is not itself being set up is heard: from then
            // every round is full again. 11-19: a Mac restarted by its
            // update heard its sibling after those ten rounds, held all 431
            // records, and kept "Your private data is on its way" up for the
            // minutes until the next full round came.
            let setting_up = crate::devices::setting_up_here(&devices_state)
                && crate::devices::setup_rounds_are_full(pass, FULL_EVERY_PASSES, !crate::devices::heard_settled_holds().is_empty());
            let full = pass % FULL_EVERY_PASSES == 0 || setting_up;
            // Records this install held before it was given a key of its own.
            // The log says when a round has been in one step for minutes
            // (`watch_round_steps`): a step that waits on a conductor that
            // no longer answers would otherwise show as nothing at all.
            watch_round_steps();
            round_step("the records carried from before an own key");
            crate::own_key::carry_in_if_owed(&devices_state, &resolve_resource_dir(&devices_app, &devices_state.data_dir)).await;
            round_step("word from another install");
            crate::own_key::hear_from_the_other(&devices_state).await;
            round_step("the start of the round");
            let wait = match devices_round(&devices_state, &devices_app, full).await {
                DevicesRound::StoodDown => break,
                DevicesRound::Done => {
                    // A line that died since the last round is the
                    // watchdog's (its cheap check: the decision alone, the
                    // recovery only when there is one). Otherwise, the 0.6
                    // line beside a 0.7 primary: a wanted one is attached (a
                    // device record naming 0.6, the web-era carry owed, a pass
                    // not yet complete, or a restored identity that has heard
                    // from nobody), once this device's records have arrived
                    // on 0.7 (at most 5 minutes after the unlock); one
                    // nothing wants any more is stopped.
                    {
                        round_step("after the round: the lines' health and the 0.6 line");
                        let sup = crate::conductor::supervisor();
                        let pending = flowsta_hc_lines::watch::decide(&flowsta_hc_lines::watch::LinesNow::of(sup), &crate::conductor::watch_policy());
                        let (primary_07, has_06) = (sup.primary() == Some(crate::hc::Line::V07), sup.has(crate::hc::Line::V06));
                        if pending != flowsta_hc_lines::watch::WatchAction::Nothing {
                            recover_from_round(&devices_state, &devices_app).await;
                        } else if crate::own_key::quietly_if_due(&devices_state, &devices_app).await {
                            // This install runs as a key of its own from here on.
                        } else if let Some((line, bytes)) = memory_restart_due_now(&devices_state) {
                            // Holochain 0.7.1 keeps every reloaded module's
                            // machine code until a restart (holochain#6064).
                            log::info!("[memory] the {} conductor holds {} MB: restarting the lines at a quiet moment to give it back", line, bytes >> 20);
                            *LAST_MEMORY_RESTART.lock().unwrap() = Some(std::time::Instant::now());
                            restart_primary(&devices_state, &devices_app).await;
                        } else if primary_07 {
                            // Every round, so the 0.6 copies follow who is on 0.6,
                            // and a 0.6 line nothing wants any more stops now.
                            let decision = crate::move_07::line_06_decision_now(&devices_state).await;
                            let wanted = decision.as_ref().map(|d| d.wanted());
                            let why = decision.as_ref().map(crate::move_07::why_06).unwrap_or_default();
                            if wanted == Some(false) && has_06 && crate::move_07::retire_06_now(&devices_state).await {
                                log::info!("[0.6] stopped: {}", why);
                            }
                            if wanted == Some(true) && !has_06 {
                                let held_now = crate::sealed::sealed_list_inner(&devices_state).await.map(|r| r.len()).unwrap_or(0);
                                let heard = crate::move_07::heard_another_device(&devices_state.identity_root());
                                let hold = crate::move_07::hold_06_for_arrival(heard, held_now, held_last, unlocked_at.elapsed());
                                held_last = Some(held_now);
                                let passphrase = if hold {
                                    log::info!(
                                        "[0.6] wanted; held back while this device's records arrive on 0.7 ({} so far, {})",
                                        held_now,
                                        if heard { "another device heard" } else { "no other device heard yet" }
                                    );
                                    None
                                } else {
                                    devices_state.unlock_passphrase.lock().unwrap().as_mut().and_then(|arr| String::from_utf8(arr.lock().to_vec()).ok())
                                };
                                if let Some(passphrase) = passphrase {
                                    let resource_dir = resolve_resource_dir(&devices_app, &devices_state.data_dir);
                                    if let Err(e) = crate::conductor::attach_line_from_state(devices_state.clone(), crate::hc::Line::V06, resource_dir, passphrase, &why) {
                                        log::warn!("[0.6] not attached: {}", e);
                                    }
                                }
                            }
                        }
                    }
                    // What the 0.6 cells hold and the 0.7 cells do not,
                    // carried over (the move, and the catch-up after it).
                    round_step("after the round: the enrollment key");
                    crate::move_07::schedule_pass(devices_state.clone(), "devices round");
                    // What this device wrote on the signing DNA it writes
                    // on (v1.6, or v1.5 with what it carried from v1.4),
                    // carried to v1.7 in one step; its writes go there once
                    // nothing is left. A move to v1.6 that had not finished
                    // is not gone on with: v1.5 still holds everything.
                    crate::signing_v17::schedule(devices_state.clone());
                    // The identity's device statements on identity 1.5,
                    // copied to 1.6 as they were signed.
                    crate::identity_07::schedule_carry(devices_state.clone());
                    // A device set up from the recovery phrase loads every
                    // bundle until the identity's other devices say there
                    // is nothing on the older ones.
                    crate::bundles::schedule_learn(devices_state.clone());
                    // The enrollment key a registration could not publish
                    // on identity 1.5 (the 0.7 line was not up yet).
                    crate::device_registry::publish_pending_enrollment(&devices_state).await;
                    pass += 1;
                    DEVICES_ROUND_EVERY
                }
                // The cells of a returning identity can take minutes to
                // answer. A conductor that has exited never answers: with the
                // primary down every round ends here, so a dead process is
                // brought back from here too (found when the 0.7 primary was
                // killed seconds after its start, before the first round).
                DevicesRound::NotReady => {
                    let sup = crate::conductor::supervisor();
                    let pending = flowsta_hc_lines::watch::decide(&flowsta_hc_lines::watch::LinesNow::of(sup), &crate::conductor::watch_policy());
                    if sup.session().is_some() && pending != flowsta_hc_lines::watch::WatchAction::Nothing {
                        recover_from_round(&devices_state, &devices_app).await;
                    }
                    // A start refused because this device's earlier folders
                    // were still in the way is asked again from here.
                    let refused = matches!(&*devices_state.conductor_status.lock().unwrap(), crate::conductor::ConductorStatus::Error { message } if message == crate::own_key::OLD_FOLDERS_IN_THE_WAY);
                    if refused {
                        let _ = start_after_own_stop(&devices_state, &devices_app).await;
                    }
                    DEVICES_ROUND_RETRY
                }
            };
            round_step(ROUND_IDLE);
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                // An app saved a backup: let its burst of saves finish, then
                // a pass says so to the other devices.
                _ = crate::backup_sync::SAVED.notified() => tokio::time::sleep(SAVED_SETTLE).await,
            }
            let current = DEVICES_ROUND.load(std::sync::atomic::Ordering::SeqCst) == round;
            if !current || devices_state.vault_config.lock().unwrap().is_none() {
                break;
            }
        }
    });
}

static DEVICES_ROUND: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// This device's own record failed to write: the next light pass tries again.
static OWN_WRITE_DUE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// This device's record should be written at the next pass (its records
/// just moved to the other line: the record there says so).
pub(crate) fn own_record_due() {
    OWN_WRITE_DUE.store(true, std::sync::atomic::Ordering::SeqCst);
}
const DEVICES_ROUND_EVERY: std::time::Duration = std::time::Duration::from_secs(60);
/// Where the running round is and since when, for the log when one step
/// has run for minutes (`watch_round_steps`).
static ROUND_STEP: std::sync::Mutex<(&str, bool, Option<std::time::Instant>)> = std::sync::Mutex::new(("", false, None));
const ROUND_IDLE: &str = "waiting for the next round";
fn round_step(name: &'static str) {
    *ROUND_STEP.lock().unwrap() = (name, false, Some(std::time::Instant::now()));
}
/// The step `name` is done: the round is in whatever follows it.
fn round_step_after(name: &'static str) {
    *ROUND_STEP.lock().unwrap() = (name, true, Some(std::time::Instant::now()));
}
/// Says in the log when the round has been in one step for two minutes, and
/// again every five: a step that waits on a conductor that no longer
/// answers used to show as nothing at all.
fn watch_round_steps() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        tauri::async_runtime::spawn(async {
            let mut said: Option<(std::time::Instant, u64)> = None;
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                let (name, _, since) = *ROUND_STEP.lock().unwrap();
                let Some(since) = since else { continue };
                if name == ROUND_IDLE || name.is_empty() {
                    continue;
                }
                let secs = since.elapsed().as_secs();
                let due = match said {
                    Some((s, at)) if s == since => secs >= at + 300,
                    _ => secs >= 120,
                };
                if due {
                    log::warn!("[devices] the round has been at {} for {} s", round_step_now(), secs);
                    said = Some((since, secs));
                }
            }
        });
    });
}
fn round_step_now() -> String {
    let (name, after, _) = *ROUND_STEP.lock().unwrap();
    if after { format!("the step after \"{}\"", name) } else { name.to_string() }
}
const DEVICES_ROUND_RETRY: std::time::Duration = std::time::Duration::from_secs(30);
/// After an app saves a backup, how long to wait for the rest of its burst.
const SAVED_SETTLE: std::time::Duration = std::time::Duration::from_secs(10);
/// Every fifth pass also says what this device holds (its record, backups).
const FULL_EVERY_PASSES: u32 = 5;

/// Since when copies of the other devices' backups have been waiting with
/// no progress. While it is recent the backup step runs every pass (each
/// minute), not only on the full ones; a device that stays out of reach is
/// asked every five minutes again after that.
static BACKUPS_WAITING_SINCE: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
const BACKUPS_RETRY_FOR: std::time::Duration = std::time::Duration::from_secs(10 * 60);

fn backups_retry_due() -> bool {
    BACKUPS_WAITING_SINCE.lock().unwrap().map(|t| t.elapsed() < BACKUPS_RETRY_FOR).unwrap_or(false)
}

fn note_backups_waiting(waiting: usize, fetched: usize) {
    let mut since = BACKUPS_WAITING_SINCE.lock().unwrap();
    *since = match (waiting, fetched) {
        (0, _) => None,
        // Progress: keep going each minute.
        (_, f) if f > 0 => Some(std::time::Instant::now()),
        _ => Some(since.unwrap_or_else(std::time::Instant::now)),
    };
}

enum DevicesRound {
    Done,
    /// The identity's records could not be read yet.
    NotReady,
    StoodDown,
}

/// When the last restart for memory was, this run of the Vault.
static LAST_MEMORY_RESTART: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// The health watch's run: a newer unlock replaces the loop.
static HEALTH_WATCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
const HEALTH_EVERY: std::time::Duration = std::time::Duration::from_secs(60);
const HEALTH_ANSWER_WITHIN: std::time::Duration = std::time::Duration::from_secs(20);
const HEALTH_MISSES: u32 = 3;

/// The primary conductor's own liveness, apart from the devices rounds: a
/// round waits on the conductor, so one that stopped answering while its
/// process runs hangs the round that would notice it (11-03: a conductor
/// frozen with SIGSTOP held a round for 10+ minutes; a graceful shutdown
/// that hung left a process with its sockets closed). Each minute an admin
/// call gets 20 s to answer; three misses in a row restart the lines. An
/// exited process is the watchdog's, and a restart under way is left alone.
fn spawn_health_watch(state: Arc<AppState>, app: tauri::AppHandle) {
    let generation = HEALTH_WATCH.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    tauri::async_runtime::spawn(async move {
        let mut misses = 0u32;
        loop {
            tokio::time::sleep(HEALTH_EVERY).await;
            if HEALTH_WATCH.load(std::sync::atomic::Ordering::SeqCst) != generation || state.vault_config.lock().unwrap().is_none() {
                break;
            }
            // A session that started offline (no rendezvous answering, so
            // without its auth): restarted with it once the rendezvous answers.
            if crate::conductor::started_offline() && state.conductor_restart_lock.try_lock().is_ok() && crate::conductor::primary_rendezvous_answers().await {
                log::info!("[network] the rendezvous answers again: restarting the lines with its auth");
                misses = 0;
                restart_primary(&state, &app).await;
                continue;
            }
            let sup = crate::conductor::supervisor();
            let Some(primary) = sup.primary() else {
                misses = 0;
                continue;
            };
            if sup.alive(primary) != Some(true) || state.conductor_restart_lock.try_lock().is_err() {
                misses = 0;
                continue;
            }
            let port = sup.primary_admin_port();
            let answered = tokio::time::timeout(HEALTH_ANSWER_WITHIN, async {
                let admin = flowsta_hc_lines::AdminClient::connect(primary, port, &crate::conductor::node_origin()).await.ok()?;
                admin.list_apps().await.ok()
            })
            .await
            .ok()
            .flatten()
            .is_some();
            misses = if answered { 0 } else { misses + 1 };
            if misses > 0 {
                log::info!("[watchdog] the {} conductor did not answer within {} s ({}/{})", primary, HEALTH_ANSWER_WITHIN.as_secs(), misses, HEALTH_MISSES);
            }
            if misses >= HEALTH_MISSES {
                log::warn!("[watchdog] the {} conductor runs but has not answered for {} minutes - restarting it", primary, misses);
                misses = 0;
                restart_primary(&state, &app).await;
            }
        }
    });
}

/// When the person last did something in the Vault's own window that works
/// on a line (a team or an agreement), in seconds since 1970.
static LAST_ACTED: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// The person is working in the Vault now.
pub(crate) fn person_acted() {
    LAST_ACTED.store(now_secs(), std::sync::atomic::Ordering::Relaxed);
}

/// Whether a command of the page is the person working on a team or an
/// agreement. The lists the page reads again by itself ("teams_...",
/// "agreements_...") are not: they would keep the Vault from ever being quiet.
pub(crate) fn is_persons_work(command: &str) -> bool {
    command.starts_with("team_") || command.starts_with("agreement_")
}

/// Nothing asked of the Vault by an app or site in the last two minutes, and
/// the person not at work on a team or an agreement in that time: a moment to
/// restart a conductor without anyone waiting on it. (A team change sent in
/// the seconds of such a restart was answered "Conductor not running".)
pub(crate) fn vault_quiet(state: &AppState) -> bool {
    let now = now_secs();
    now - LAST_ACTED.load(std::sync::atomic::Ordering::Relaxed) > 120 && state.connected_sites.lock().unwrap().values().all(|s| now - s.last_request > 120)
}

#[cfg(test)]
mod quiet_tests {
    #[test]
    fn work_on_a_team_or_an_agreement_counts_and_the_pages_own_reads_do_not() {
        for c in ["team_change_sign", "team_page_start", "agreement_act", "agreement_open"] {
            assert!(super::is_persons_work(c), "{c}");
        }
        for c in ["teams_list", "teams_starting", "agreements_list", "agreements_news_count", "get_vault_status"] {
            assert!(!super::is_persons_work(c), "{c}");
        }
    }
}

/// A line whose conductor is due a restart for its memory, and what it holds.
fn memory_restart_due_now(state: &AppState) -> Option<(crate::hc::Line, u64)> {
    let sup = crate::conductor::supervisor();
    let policy = crate::conductor::memory_policy();
    let last = LAST_MEMORY_RESTART.lock().unwrap().map(|t| t.elapsed());
    let quiet = vault_quiet(state);
    [crate::hc::Line::V07, crate::hc::Line::V06].into_iter().find_map(|line| {
        let m = flowsta_hc_lines::watch::conductor_memory(sup.conductor_pid(line)?)?;
        flowsta_hc_lines::watch::memory_restart_due(&m, last, quiet, &policy).then_some((line, m.resident_bytes))
    })
}

/// Stop the primary line and start the session again (the same start as a
/// conductor that exited, outside the watchdog's limit): for memory, for a
/// conductor that runs but no longer answers, or with the network's auth.
async fn restart_primary(state: &Arc<AppState>, app: &tauri::AppHandle) {
    if let Some(primary) = crate::conductor::supervisor().primary() {
        let _ = tokio::task::spawn_blocking(move || crate::conductor::supervisor().stop_line(primary)).await;
    }
    if let Err(e) = start_after_own_stop(state, app).await {
        log::warn!("[devices] the lines were not started again: {}", e);
    }
}

/// One full round now (the dev harness; the page's own refresh).
pub(crate) async fn run_devices_round(state: &Arc<AppState>, app: &tauri::AppHandle) -> &'static str {
    match devices_round(state, app, true).await {
        DevicesRound::Done => "done",
        DevicesRound::NotReady => "not_ready",
        DevicesRound::StoodDown => "stood_down",
    }
}

/// One round. `full` adds what this device says about itself (its record,
/// its backups); the light pass only follows what other devices changed.
async fn devices_round(devices_state: &Arc<AppState>, devices_app: &tauri::AppHandle, full: bool) -> DevicesRound {
    // A joined device is "being set up" until one full round has brought
    // everything over without a step failing; then the marker is written
    // and the Overview's banner goes.
    let mut complete = full;
    // How long each step took, said in the log when a round runs long
    // (10-26: the first round after an upgrade took six minutes on Windows,
    // four of them in steps that logged nothing).
    let round_started = std::time::Instant::now();
    let mut lap_started = std::time::Instant::now();
    let mut laps: Vec<(&str, u128)> = Vec::new();
    let mut lap = |name: &'static str| {
        laps.push((name, lap_started.elapsed().as_millis()));
        lap_started = std::time::Instant::now();
        round_step_after(name);
    };
    {
        // What the other devices hold about the identity's devices, before
        // anything below reads the list.
        crate::devices::ask_network_for_devices(devices_state).await;
        lap("ask");
        // And tell them about this one, directly (each minute at first).
        crate::devices::announce_to_siblings(devices_state).await;
        lap("announce");
        // Removed by another device of the identity: stand down. Nothing is
        // erased; the lock screen offers what comes next.
        let removed = match crate::devices::removed_here_now(devices_state).await {
            Ok(removed) => removed,
            Err(e) => {
                log::info!("Devices not checked yet: {}", e.chars().take(120).collect::<String>());
                return DevicesRound::NotReady;
            }
        };
        if removed {
            log::info!("This device was removed from the identity. Standing down.");
            let _ = std::fs::write(crate::paths::removed_marker_path(&devices_state.identity_root()), b"");
            devices_state.activity.record("device_stood_down", "This device was removed from your identity", None, None, None);
            let _ = lock_vault_inner(devices_state);
            let _ = devices_app.emit("device-removed", serde_json::json!({}));
            return DevicesRound::StoodDown;
        }
        lap("removed check");
        // A removal this device made whose public record did not get
        // published at the time: tried again each round.
        if crate::devices::publish_owed_removals(devices_state).await > 0 {
            lap("owed removals");
        }
        // The own record goes out on full rounds, and again on the next
        // light pass (a minute) when a write failed: the first write after
        // an upgrade timed out on a cold cell and waited five minutes for
        // the next full round (Windows, 10-26).
        if full || OWN_WRITE_DUE.swap(false, std::sync::atomic::Ordering::SeqCst) {
            match crate::devices::publish_own(devices_state).await {
                Ok(true) => {
                    log::info!("This device's record was written");
                    // The list stops calling this device "being set up".
                    let _ = devices_app.emit("devices-changed", serde_json::json!({ "added": Vec::<String>::new() }));
                }
                Ok(false) => {}
                Err(e) => {
                    complete = false;
                    OWN_WRITE_DUE.store(true, std::sync::atomic::Ordering::SeqCst);
                    log::info!("This device's record was not written (tried again next minute): {}", e);
                }
            }
        }
        lap("own record");
        if full {
            // The first device's picture reaches the others as a record.
            match ensure_profile_picture_record(devices_state).await {
                Ok(true) => log::info!("This device's profile picture was written"),
                Ok(false) => {}
                Err(e) => log::info!("Profile picture not written: {}", e),
            }
            // And its profile: the email, username and display name reach
            // the other devices the same way.
            match ensure_profile_record(devices_state).await {
                Ok(true) => log::info!("This device's profile record was written"),
                Ok(false) => {}
                Err(e) => log::info!("Profile record not written: {}", e),
            }
        }
        lap("picture");
        match apply_profile_from_other_devices(devices_state).await {
            Ok(true) => {
                log::info!("Profile updated from another device");
                let _ = devices_app.emit("profile-changed", serde_json::json!({}));
            }
            Ok(false) => {}
            Err(e) => { complete = false; log::info!("Profile not checked against other devices: {}", e); }
        }
        lap("profile");
        // Records from another device have arrived: the restore-or-fresh
        // question answers itself (the data is coming from the devices).
        if restore_choice_pending_path(&devices_state.identity_root()).exists() {
            let me = crate::paths::install_id(&devices_state.data_dir).unwrap_or_default();
            let arrived = crate::sealed::sealed_list_inner(devices_state)
                .await
                .map(|records| records.iter().any(|r| r.device.as_deref().map(|d| d != me).unwrap_or(false)))
                .unwrap_or(false);
            if arrived {
                clear_restore_choice(&devices_state.identity_root());
                let _ = devices_app.emit("restore-choice-resolved", serde_json::json!({}));
            }
        }
        // Every device is told when another one is added or removed.
        match crate::devices::notice_changes(devices_state).await {
            Ok(changes) if !changes.is_empty() => {
                let added: Vec<String> = changes
                    .iter()
                    .filter_map(|c| match c {
                        crate::devices::DeviceChange::Added(d) => Some(d.name.clone()),
                        _ => None,
                    })
                    .collect();
                for name in &added {
                    let shown = crate::notice::show(&devices_app, format!("{} was added to your identity. Not you? Remove it in Settings, Devices.", name));
                    match shown {
                        Ok(()) => log::info!("Told: a device was added to the identity (notification shown)"),
                        Err(e) => log::warn!("Told: a device was added to the identity (notification not shown: {})", e),
                    }
                }
                let _ = devices_app.emit("devices-changed", serde_json::json!({ "added": added }));
            }
            Ok(_) => {}
            Err(e) => log::info!("Devices not checked: {}", e),
        }
        lap("notices");
        // Activity: this device's lines go out; the other devices' come in.
        match crate::activity_sync::round(devices_state).await {
            Ok(true) => {
                let _ = devices_app.emit("activity-recorded", serde_json::json!({ "kind": "synced" }));
            }
            Ok(false) => {}
            Err(e) => log::info!("Activity not synced: {}", e),
        }
        lap("activity");
        // Connections and remembered sites follow the identity.
        match crate::connections_sync::round(devices_state).await {
            Ok(true) => {
                let _ = devices_app.emit("connections-changed", serde_json::json!({}));
            }
            Ok(false) => {}
            Err(e) => { complete = false; log::info!("Connections not checked: {}", e); }
        }
        lap("connections");
        // App backups, every pass: say what this device holds, and copy
        // what another device announced since the last pass (10-20: a change
        // waited for two five-minute rounds). Copies that keep failing - the
        // other device out of reach - are retried on full rounds, and each
        // minute for a while after progress (10-18).
        let fetch_all = full || backups_retry_due();
        let started = std::time::Instant::now();
        let result = crate::backup_sync::round(devices_state, fetch_all).await;
        let took = started.elapsed();
        if took > std::time::Duration::from_secs(5) {
            log::info!("[backups] the backup step took {} ms", took.as_millis());
        }
        match result {
            Ok(outcome) => {
                note_backups_waiting(outcome.waiting, outcome.fetched);
                if outcome.changed() {
                    log::info!(
                        "[backups] said {} · fetched {} · dropped {} · still to fetch {}",
                        outcome.recorded, outcome.fetched, outcome.dropped, outcome.waiting
                    );
                    let _ = devices_app.emit("backups-changed", serde_json::json!({}));
                }
                // Copies still to come from a device that has been heard:
                // not everything yet (10-16: "fetched 43 · still to fetch
                // 2", then "This device has everything"). Copies on a
                // device that has NOT been heard do not hold setup open:
                // they waited for ever when that device never came back.
                if outcome.waiting_from_heard > 0 {
                    complete = false;
                }
            }
            Err(e) => { complete = false; log::info!("Backups not checked: {}", e); }
        }
        lap("backups");
    }
    let round_took = round_started.elapsed();
    if round_took > std::time::Duration::from_secs(30) {
        let parts: Vec<String> = laps.iter().filter(|(_, ms)| *ms >= 1000).map(|(n, ms)| format!("{} {}s", n, ms / 1000)).collect();
        log::info!("[devices] a slow {} round ({}s): {}", if full { "full" } else { "light" }, round_took.as_secs(), parts.join(", "));
    }
    // A reattach of the account that failed earlier is tried again when
    // its wait is over (a no-op otherwise).
    round_step("the account, when a reattach is owed");
    crate::device_identity::retry_reconcile_if_due(devices_state, option_env!("FLOWSTA_API_URL").unwrap_or("https://auth-api.flowsta.com"), devices_app).await;
    // Agreements other people's Vaults have left for this identity, and
    // this identity's own that are still to be delivered.
    round_step("agreements and teams");
    Box::pin(crate::delivery::round(devices_state, devices_app)).await;
    round_step("the username statement");
    // The signed statement that this identity holds its username, asked
    // for once and kept with the person's own data.
    crate::names::round(devices_state).await;
    // What has come into force is queued for the day's seal.
    round_step("seals");
    match crate::seals::round(devices_state).await {
        Ok(true) => { let _ = devices_app.emit("agreements-changed", serde_json::json!({})); }
        Ok(false) => {}
        Err(e) => log::info!("[seals] nothing sealed this round: {}", e),
    }
    // The days shown on the public profile, for someone who switched that on.
    round_step("the days on the public profile");
    crate::agreement_days::round(devices_state, option_env!("FLOWSTA_API_URL").unwrap_or("https://auth-api.flowsta.com")).await;
    // A signature on an agreement counts once the agreement is in force.
    round_step("the allowance");
    match crate::allowance::round(devices_state).await {
        Ok(true) => { let _ = devices_app.emit("agreements-changed", serde_json::json!({})); }
        Ok(false) => {}
        Err(e) => log::info!("[allowance] nothing counted this round: {}", e),
    }
    // Read at every round while setup is open: "Continue without it" ends
    // it at any round, and a round that is not complete says why it waits.
    {
        let (joined, profile_seen) = {
            let config = devices_state.vault_config.lock().unwrap();
            let cfg = config.as_ref();
            (
                cfg.map(|c| c.joined_existing).unwrap_or(false),
                cfg.map(|c| c.profile_applied_at.is_some()).unwrap_or(false),
            )
        };
        let marker = crate::paths::setup_done_path(&devices_state.identity_root());
        if joined && !marker.exists() {
            // Setup ends when this device knows it can: the person said
            // there is no other device, or every device heard this session
            // holds no more than this one, or the person chose to continue
            // without a device that has not been heard. Never on a timer:
            // until 1.8.0 ten quiet minutes ended it, and the device told
            // the others it had everything (the `.pending` file was that
            // timer; one left by an earlier version is removed).
            let _ = std::fs::remove_file(marker.with_extension("pending"));
            let (has_other_device, continued_without) = {
                let config = devices_state.vault_config.lock().unwrap();
                config.as_ref().map(|c| (c.has_other_device, c.continued_without)).unwrap_or((None, false))
            };
            let facts = crate::devices::SetupFacts {
                has_other_device,
                continued_without,
                round_complete: complete,
                mine: crate::devices::own_holds(devices_state).await.records,
                heard_settled: crate::devices::heard_settled_holds(),
                still_arriving: crate::devices::still_receiving_records(devices_state).await,
            };
            if let Some(why) = crate::devices::setup_done(&facts) {
                // A profile record can arrive after this round's profile
                // step: apply it now, so the email and name are here before
                // the device says setup is done.
                if !profile_seen {
                    if let Ok(true) = apply_profile_from_other_devices(devices_state).await {
                        log::info!("Profile updated from another device");
                        let _ = devices_app.emit("profile-changed", serde_json::json!({}));
                    }
                }
                let _ = std::fs::write(&marker, b"");
                log::info!(
                    "Setup of this device is done: {}",
                    match why {
                        crate::devices::SetupDone::SaidOnlyDevice => "the person said it is the identity's only device",
                        crate::devices::SetupDone::HasWhatHeardDevicesHold => "it holds what every device heard this session holds",
                        crate::devices::SetupDone::ContinuedWithout => "the person continued without a device that has not been heard",
                    }
                );
                let _ = devices_app.emit("setup-complete", serde_json::json!({}));
                // The other devices stop showing this one as receiving: its
                // record says so now, and they hear it directly.
                match crate::devices::publish_own(devices_state).await {
                    Ok(_) => {
                        crate::devices::announce_again();
                        crate::devices::announce_to_siblings(devices_state).await;
                    }
                    Err(e) => log::info!("This device's record was not rewritten after setup: {}", e),
                }
            } else {
                // Why setup is still open, said once each time it changes:
                // without this a device that waits says nothing of why.
                let why = format!(
                    "the person's answer {:?}, the round {}, this device holds {} records, devices heard that are not being set up said {:?}, records {}",
                    facts.has_other_device,
                    if facts.round_complete { "complete" } else { "not complete" },
                    facts.mine,
                    facts.heard_settled,
                    if facts.still_arriving { "still arriving" } else { "not arriving" }
                );
                static SAID: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
                let mut said = SAID.lock().unwrap();
                if said.as_deref() != Some(why.as_str()) {
                    log::info!("Setup of this device is still open: {}", why);
                    *said = Some(why);
                }
            }
        }
    }
    DevicesRound::Done
}

/// From here this device signs beside the identity key at sign-in, and
/// makes itself known to the identity's account (repeating is harmless;
/// offline it is tried again at the next unlock).
pub(crate) fn this_device_comes_online(conductor_seed: Option<[u8; 32]>, state: &Arc<AppState>) {
    crate::device_registry::set_device_signer(conductor_seed);
    crate::certificate::write_for_first_device(state);
    {
        let registry_state = state.clone();
        tauri::async_runtime::spawn(async move {
            let api_url = option_env!("FLOWSTA_API_URL").unwrap_or("https://auth-api.flowsta.com");
            // A new identity's account may still be on its way: try again shortly.
            for wait_secs in [0u64, 30, 300] {
                tokio::time::sleep(std::time::Duration::from_secs(wait_secs)).await;
                match crate::device_registry::register_this_device(&registry_state, api_url).await {
                    Ok(true) => {
                        log::info!("This device is registered with the account");
                        break;
                    }
                    Ok(false) => break,
                    Err(e) => log::info!("This device was not registered this time: {}", e),
                }
            }
        });
    }
}

fn spawn_conductor_startup_inner(
    conductor: Option<([u8; 32], String)>,
    data_dir: std::path::PathBuf,
    passphrase: String,
    app_handle: tauri::AppHandle,
    state: Arc<AppState>,
) {
    if let Some((seed, tag)) = conductor {
        {

            *state.conductor_status.lock().unwrap() = ConductorStatus::Starting {
                message: "Initializing...".into(),
            };

            // Unlock-time start: no password change is in flight, so any
            // `lair.old-*` left by an interrupted one is garbage - except
            // right after a relocation, whose set-aside store stays until
            // the next unlock (relocate.rs).
            if state
                .skip_lair_sweep_once
                .swap(false, std::sync::atomic::Ordering::SeqCst)
            {
                log::info!("Keeping the set-aside key store until the next unlock (identity relocated this unlock)");
            } else {
                crate::lair::sweep_old_lair_dirs(&data_dir);
            }

            // Resolve the resource directory where bundled .happ files live
            // (resource_dir with exe-relative and data-dir fallbacks - see
            // resolve_resource_dir).
            // Bundled resources and the DNA download cache are device-level.
            let resource_dir = resolve_resource_dir(&app_handle, &state.data_dir);
            // A lock or erase from here on ends this start.
            let since = crate::conductor::starts_ended();

            tauri::async_runtime::spawn(async move {
                let app_handle_ref = app_handle.clone();
                // One start at a time: a command that finds the conductor
                // down waits here instead of starting a second one.
                let start_guard = state.conductor_restart_lock.lock().await;
                if !crate::conductor::start_wanted(since) {
                    log::info!("The Vault locked or is closing before its conductor started - not starting it");
                    return;
                }
                let running_port = crate::conductor::supervisor().primary_alive().then(|| crate::conductor::supervisor().primary_admin_port());
                let started = match running_port {
                    // The watchdog got here first. What follows a start
                    // still runs once, here.
                    Some(port) => {
                        log::info!("Conductor already started by the watchdog - not starting a second one");
                        Ok(port)
                    }
                    None => match crate::conductor::start_holochain(
                        app_handle,
                        data_dir.clone(),
                        resource_dir,
                        passphrase,
                        seed,
                        tag,
                        since,
                    )
                    .await
                    {
                        Ok(_session) => {
                            // The other line follows from a task (the
                            // supervisor's start order): the Vault is Ready on
                            // its primary now, not after the second line.
                            Ok(crate::conductor::supervisor().primary_admin_port())
                        }
                        Err(e) => Err(e),
                    },
                };
                drop(start_guard);
                match started {
                    Ok(port) => {
                        log::info!("Conductor started successfully on port {}", port);
                        let ready_status = ConductorStatus::Ready {
                            admin_port: port,
                        };
                        *state.conductor_status.lock().unwrap() = ready_status.clone();
                        // Emit ready event - conductor.rs also emits this, but the
                        // frontend listener may not be registered yet if startup is fast.
                        let _ = app_handle_ref.emit("conductor-status", ready_status);

                        spawn_after_ready(state.clone(), app_handle_ref.clone());

                        // Check for DNA updates from the server.
                        // Non-fatal - if offline or update fails, continue with current DNAs.
                        // Downloads go to data_dir (not resource_dir) to avoid triggering
                        // Tauri dev-mode hot-reload and to use a writable location in production.
                        // The updater speaks to the 0.6 line (the 0.7 bundles
                        // ship in the Vault; the first 0.7 bump gets its own).
                        let identity_was_updated = match crate::hc::line_ports(&state, crate::hc::Line::V06) {
                            Ok((admin_06, _)) => check_dna_updates(&state, &app_handle_ref, admin_06, &state.data_dir).await,
                            Err(_) => false,
                        };

                        // Migrated (device-hosted) vaults skip auto-link but
                        // carry the original web agent key from the migration -
                        // seed the cache so signature reads include pre-upgrade
                        // signatures immediately.
                        {
                            let config = state.vault_config.lock().unwrap();
                            if let Some(cfg) = config.as_ref() {
                                if cfg.hosting_model.as_deref() == Some("device-hosted") {
                                    if let Some(ref wk) = cfg.web_agent_pub_key {
                                        *state.linked_web_agent_key.lock().unwrap() = Some(wk.clone());
                                        log::info!("Seeded web agent key from migrated-account config");
                                    }
                                }
                            }
                        }

                        // Startup heal for migrated vaults whose config lacks
                        // that key (phrase restores predating the wizard-side
                        // recovery): derive it from the account DID. No-op for
                        // everyone else; persist_web_agent_pub_key seeds the
                        // in-memory cache too, so the signatures view's
                        // background retry picks it up on its next pass.
                        crate::device_identity::heal_web_agent_key_from_did(
                            &state,
                            option_env!("FLOWSTA_API_URL")
                                .unwrap_or("https://auth-api.flowsta.com"),
                        )
                        .await;

                        // Offline-restore reconcile: reattach the account
                        // layer (username/display/picture/legacy web key)
                        // after a restore done with the API unreachable.
                        // No-op unless pending_reconcile is set; also
                        // re-attempted by the frontend when connectivity
                        // returns mid-session.
                        crate::device_identity::reconcile_account_layer(
                            &state,
                            option_env!("FLOWSTA_API_URL")
                                .unwrap_or("https://auth-api.flowsta.com"),
                            &app_handle_ref,
                        )
                        .await;

                        // Auto-link with web account if not yet linked on DHT.
                        // Always attempt after identity DNA update (attestation is on old network).
                        let should_link = {
                            let config = state.vault_config.lock().unwrap();
                            if let Some(cfg) = config.as_ref() {
                                // Device-hosted identities have no separate web
                                // agent to link to (the device key IS the account
                                // key) - auto-link would resolve its own key and
                                // try to link an agent to itself.
                                cfg.hosting_model.as_deref() != Some("device-hosted")
                                    && cfg.recovery_lookup_hash.is_some()
                                    && cfg.device_seed.is_some()
                                    && cfg.agent_pub_key_raw_b64.is_some()
                            } else {
                                false
                            }
                        };

                        if should_link {
                            if identity_was_updated {
                                log::info!("Identity DNA was updated - re-establishing agent link on new network...");
                            } else {
                                log::info!("Auto-linking desktop agent with web account...");
                            }
                            match auto_link_web_account(&state).await {
                                Ok(result) => {
                                    if result.success {
                                        log::info!("Auto-link succeeded: {}", result.message);
                                        // Cache the web agent key for cross-agent signature lookup
                                        if let Some(ref key) = result.web_agent_key {
                                            let mut cached = state.linked_web_agent_key.lock().unwrap();
                                            *cached = Some(key.clone());
                                            log::info!("Cached web agent key for cross-agent signatures");
                                        }
                                    } else {
                                        log::warn!("Auto-link returned failure: {}", result.message);
                                    }
                                    // Notify frontend to refresh profile (profile data synced during auto-link)
                                    let _ = app_handle_ref.emit("profile-synced", ());
                                }
                                Err(e) => {
                                    // Non-fatal - user can retry manually from Identities page
                                    log::warn!("Auto-link failed (non-fatal): {}", e);
                                }
                            }
                        }

                        // Start periodic MAU sync (non-fatal if it fails)
                        crate::mau::spawn_mau_sync_task(state.clone());
                    }
                    Err(e) if e == flowsta_hc_lines::supervisor::NOT_WANTED => {
                        log::info!("The Vault locked while its conductor was starting - stopped it");
                    }
                    Err(e) => {
                        log::error!("Conductor startup failed: {}", e);
                        let status = ConductorStatus::Error {
                            message: e,
                        };
                        let _ = app_handle_ref.emit("conductor-status", status.clone());
                        *state.conductor_status.lock().unwrap() = status;
                    }
                }
            });
        }
    } else {
        log::info!("No usable conductor seed in vault - conductor not started");
    }
}

/// Check for DNA updates from the server and apply them.
///
/// Called after conductor startup. Non-fatal - returns `false` on any error
/// so the vault continues with its current DNAs.
/// Returns `true` if the identity DNA was updated (caller should re-link).
async fn check_dna_updates(
    state: &Arc<AppState>,
    app_handle: &tauri::AppHandle,
    admin_port: u16,
    download_dir: &std::path::Path,
) -> bool {
    // Extract needed values from VaultConfig.
    let (recovery_lookup_hash, current_private_ver, current_identity_ver) = {
        let config = state.vault_config.lock().unwrap();
        let cfg = match config.as_ref() {
            Some(c) => c,
            None => {
                log::warn!("VaultConfig not available for DNA update check");
                return false;
            }
        };
        // The bundle download is authorised by the lookup hash, which the
        // server only knows once the identity is registered/reconciled -
        // until then the check would just log a 401 as a failure.
        if cfg.pending_registration || cfg.pending_reconcile {
            log::info!("DNA update check deferred: account layer not attached yet");
            return false;
        }
        let rlh = match &cfg.recovery_lookup_hash {
            Some(h) => h.clone(),
            None => {
                log::info!("No recovery_lookup_hash - skipping DNA update check");
                return false;
            }
        };
        let priv_ver = cfg
            .private_dna_version
            .clone()
            .unwrap_or_else(|| crate::dna::BUNDLED_PRIVATE_VERSION.to_string());
        let id_ver = cfg
            .identity_dna_version
            .clone()
            .unwrap_or_else(|| crate::dna::BUNDLED_IDENTITY_VERSION.to_string());
        (rlh, priv_ver, id_ver)
    };

    // Prefer the AgentPubKey that lair actually has for the device seed.
    // The config's stored agent_pub_key_raw_b64 can drift from lair's key if
    // the vault was set up on an older derivation, so we authoritatively use
    // what lair reports - that's what the already-installed cells use, and
    // what install_app needs to be able to sign genesis records.
    let lair_agent_key = crate::conductor::supervisor().agent_key().map(|k| holochain_types::prelude::AgentPubKey::from_raw_32(k.to_vec()));

    let agent_key = if let Some(k) = lair_agent_key {
        k
    } else {
        // Fallback when the conductor handle is not available (should not
        // happen: the update check runs after conductor startup): the key
        // the conductor is started as, never the identity's key as stored.
        let seed = {
            let cfg = state.vault_config.lock().unwrap();
            cfg.as_ref().and_then(|c| c.conductor_seed_bytes())
        };
        match seed {
            Some(seed) => holochain_types::prelude::AgentPubKey::from_raw_32(
                crate::key_derivation::public_key_of_seed(&seed).to_vec(),
            ),
            None => {
                log::warn!("No conductor seed available - skipping DNA update check");
                return false;
            }
        }
    };

    // Emit update check status.
    let _ = app_handle.emit(
        "dna-update-status",
        serde_json::json!({"status": "checking"}),
    );

    let current_signing_ver = crate::dna::BUNDLED_SIGNING_VERSION.to_string();

    let result = crate::dna_updater::check_and_update_dnas(
        admin_port,
        download_dir,
        &recovery_lookup_hash,
        &current_private_ver,
        &current_identity_ver,
        &current_signing_ver,
        agent_key,
    )
    .await;

    let mut identity_updated = false;

    match &result {
        crate::dna_updater::UpdateResult::UpToDate => {
            log::info!("DNA update check: already up to date");
        }
        crate::dna_updater::UpdateResult::Offline => {
            log::info!("DNA update check: offline, continuing with current DNAs");
        }
        crate::dna_updater::UpdateResult::Updated {
            private_updated,
            identity_updated: id_upd,
            signing_updated,
        } => {
            // Persist new versions to VaultConfig - under the passphrase the
            // vault is unlocked with RIGHT NOW (read before the config lock;
            // writers take the passphrase first, then the config).
            let mut config_guard = state.vault_config.lock().unwrap();
            // Passphrase read UNDER the config lock: a password change swaps
            // the passphrase and saves the file while holding this same lock,
            // so a writer sees either the old world or the new one, never a
            // mix (config → passphrase is the one allowed nesting order).
            let live_pw = live_passphrase(state);
            if let Some(cfg) = config_guard.as_mut() {
                if let Some(change) = private_updated {
                    log::info!("Private DNA updated: {} → {}", change.from, change.to);
                    cfg.private_dna_version = Some(change.to.clone());
                }
                if let Some(change) = id_upd {
                    log::info!("Identity DNA updated: {} → {}", change.from, change.to);
                    cfg.identity_dna_version = Some(change.to.clone());
                    identity_updated = true;
                }
                if let Some(change) = signing_updated {
                    log::info!("Signing DNA updated: {} → {}", change.from, change.to);
                }

                // Re-encrypt and save vault with updated versions.
                match live_pw {
                    Some(pw) => {
                        let vault_path = state.vault_path.lock().unwrap().clone();
                        if let Ok(mut encrypted) = encrypt_vault(cfg, &pw) {
                            encrypted.display_email = cfg.name_at_the_door();
                            let _ = save_vault(&vault_path, &encrypted);
                            log::info!("VaultConfig saved with updated DNA versions");
                        }
                    }
                    None => log::warn!(
                        "DNA versions not persisted: vault locked during the update check"
                    ),
                }
            }
        }
        crate::dna_updater::UpdateResult::AppUpdateRequired { min_vault_version } => {
            log::warn!(
                "Vault app update required (min version: {})",
                min_vault_version
            );
            let _ = app_handle.emit(
                "dna-update-status",
                serde_json::json!({
                    "status": "app_update_required",
                    "min_vault_version": min_vault_version,
                }),
            );
        }
        crate::dna_updater::UpdateResult::Failed { error } => {
            log::error!("DNA update failed: {}", error);
        }
    }

    let _ = app_handle.emit(
        "dna-update-status",
        serde_json::json!({"status": "done"}),
    );

    identity_updated
}

/// Delete the vault file and clear in-memory state.
/// Returns the app to the "not initialized" state.
/// Remove the identity currently selected on this device. When other
/// identities remain, one of them is selected so the Vault lands on the
/// unlock picker; the last one leaves the device empty. Returns how many
/// identities remain.
///
/// Blocking work (it may wait for a start still coming up): run off the
/// async runtime's workers.
#[tauri::command]
pub async fn reset_vault(state: State<'_, Arc<AppState>>) -> Result<usize, String> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || remove_identity_inner(&state)).await.map_err(|e| format!("Remove did not finish: {}", e))?
}

/// Erase every identity on this device.
#[tauri::command]
pub async fn erase_device(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let state = state.inner().clone();
    tokio::task::spawn_blocking(move || erase_device_inner(&state)).await.map_err(|e| format!("Erase did not finish: {}", e))?
}

/// Stop the conductor and key store and forget the unlocked state before
/// any identity files are touched. Without this we'd leak processes and
/// (on Windows) the dir delete would fail on the still-open lair socket /
/// conductor files.
fn shutdown_for_erase(state: &Arc<AppState>) {
    crate::team_secrets::standing_clear();
    // First, what a conductor start reads (its seed, the passphrase): the
    // lines take seconds to stop, and a call that found the conductor gone
    // in those seconds asked the watchdog for a new one. It started on the
    // identity being erased, with these still in memory, and outlived the
    // erase: the identity set up next found "a conductor already started",
    // no key store, and never recovered (11-19, an identity removed and
    // restored from its phrase in one session).
    *state.kept_conductor.lock().unwrap() = None;
    *state.vault_config.lock().unwrap() = None;
    // A sign-in claimed as the identity being erased goes with it.
    *state.pending_relay_claim.lock().unwrap() = None;
    *state.unlock_passphrase.lock().unwrap() = None;
    // A start still coming up (an unlock a moment ago) stops too, and is
    // waited for: it writes into the folders removed next.
    crate::conductor::stop_lines_and_starts();
    *state.conductor_status.lock().unwrap() = ConductorStatus::Stopped;
    // Nothing signed in by the identity being erased may outlive it.
    *state.grant_token_cache.lock().unwrap() = None;
}

/// `remove_dir_all`, tried again twice a moment apart. The identity's
/// background work stops once its config is gone (`shutdown_for_erase`), but
/// a write already under way can land while the folder is removed
/// ("Directory not empty").
fn remove_tree(path: &std::path::Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match std::fs::remove_dir_all(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && tries < 2 => {
                tries += 1;
                log::info!("erase: {} not removed yet ({}) - trying again", path.display(), e);
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
            done => return done,
        }
    }
}

/// Remove one identity's files: the whole partition when partitioned, every
/// identity-scoped file and leftover when it is the legacy root. Each removal
/// is attempted; the first failure is reported through `note`.
fn remove_identity_files(root: &std::path::Path, device_root: &std::path::Path, note: &mut dyn FnMut(&str, std::io::Result<()>)) {
    crate::at_rest::close(root);
    if root != device_root {
        note("identity partition", remove_tree(root));
        return;
    }
    for name in crate::paths::IDENTITY_STORE_FILES {
        note(name, std::fs::remove_file(crate::paths::store_path(root, name)));
        note(name, std::fs::remove_file(root.join(format!("{}.bak", name))));
        note(name, std::fs::remove_file(root.join(format!("{}.tmp", name))));
    }
    note("kept records", std::fs::remove_file(crate::sealed::held_records_path(root, crate::hc::Line::V06)));
    note("kept records (0.7)", std::fs::remove_file(crate::sealed::held_records_path(root, crate::hc::Line::V07)));
    note("records being carried", std::fs::remove_file(crate::own_key::carry_path(root)));
    note("old folders owed", std::fs::remove_file(crate::own_key::folders_owed_path(root)));
    note("records kept from a carry", std::fs::remove_file(crate::own_key::kept_path(root)));
    for dir in [
        crate::paths::lair_dir(root),
        crate::paths::conductor_dir(root),
        crate::paths::lair_dir_07(root),
        crate::paths::conductor_dir_07(root),
        crate::paths::backups_dir(root),
        crate::paths::backup_copies_dir(root),
    ] {
        note(&dir.display().to_string(), remove_tree(&dir));
    }
    if let Ok(rd) = std::fs::read_dir(root) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if (crate::paths::is_lair_leftover_name(&name) || name.contains(crate::own_key::SET_ASIDE_MARK)) && e.path().is_dir() {
                note(&name, remove_tree(&e.path()));
            } else if name.contains(".corrupt-") && e.path().is_file() {
                note(&name, std::fs::remove_file(e.path()));
            }
        }
    }
}

/// Clear every in-memory value that belonged to an identity and point the
/// state at `root`.
fn clear_identity_memory(state: &Arc<AppState>, root: &std::path::Path) {
    crate::sealed::forget_recent_versions();
    crate::sealed::forget_network_device_versions();
    crate::device_registry::set_device_signer(None);
    crate::device_registry::forget_enrollment_seed();
    crate::device_registry::hold_approval(None);
    crate::connections_sync::forget_elsewhere();
    crate::activity_sync::forget_elsewhere();
    *state.identity_root.lock().unwrap() = root.to_path_buf();
    *state.vault_path.lock().unwrap() = crate::paths::vault_file(root);
    state.connected_sites.lock().unwrap().clear();
    state.approved_apps.lock().unwrap().clear();
    state.linked_third_party_apps.lock().unwrap().clear();
    state.verified_apps.lock().unwrap().clear();
    state.linked_app_scopes.lock().unwrap().clear();
    state.email_grants.lock().unwrap().clear();
    *state.linked_web_agent_key.lock().unwrap() = None;
    *state.backup_key.lock().unwrap() = None;
    *state.backup_key_identity.lock().unwrap() = None;
    *state.unlock_passphrase.lock().unwrap() = None;
    invalidate_cell_credentials(state);
    state.activity.clear();
    state.activity.set_root(root);
    crate::mau::clear_mau_state(state);
}

fn erase_noter(first_error: &mut Option<String>) -> impl FnMut(&str, std::io::Result<()>) + '_ {
    move |what: &str, r: std::io::Result<()>| {
        if let Err(e) = r {
            if e.kind() != std::io::ErrorKind::NotFound {
                log::warn!("erase: failed to remove {}: {}", what, e);
                if first_error.is_none() { *first_error = Some(format!("{}: {}", what, e)); }
            }
        }
    }
}

/// Remove the current identity from this device (Settings "Remove this
/// identity", the unlock screen's forgot-password path, the dev harness).
/// With other identities on the device one of them is selected and the
/// marker points at it, so the next launch lands on the unlock picker
/// instead of an empty wizard with the others stranded on disk (the 1.5.0
/// trap: 2026-09-29). With none left the device returns to the legacy
/// single-identity layout for whatever is created next. Never returns
/// early: every removal is attempted and the first failure is reported at
/// the end. Device-level files (settings, autostart marker) survive.
pub(crate) fn remove_identity_inner(state: &Arc<AppState>) -> Result<usize, String> {
    shutdown_for_erase(state);
    let device_root = state.data_dir.clone();
    let root = state.identity_root();
    let mut first_error: Option<String> = None;
    {
        let mut note = erase_noter(&mut first_error);
        remove_identity_files(&root, &device_root, &mut note);
        note("active-identity marker", std::fs::remove_file(crate::paths::active_identity_path(&device_root)));
    }
    // Removing an identity is a change too: a client that saw "A" must not
    // read what follows as still-A.
    let _ = crate::paths::bump_identity_epoch(&device_root);

    let mut remaining = crate::identities::list_on_disk(&device_root, &device_root)
        .into_iter()
        .filter(|e| std::path::Path::new(&e.root) != root.as_path())
        .collect::<Vec<_>>();
    // An identity partitioned by 1.4.0 and never unlocked since has no
    // label, so no marker can name it and the next launch would show the
    // setup wizard. Choose one with a label first; the unlabelled one stays
    // on disk and returns to the picker once another is unlocked.
    remaining.sort_by_key(|e| e.label.as_ref().map(|l| l.agent_pub_key.is_empty()).unwrap_or(true));
    let next_root = match remaining.first() {
        Some(next) if next.key != crate::identities::LEGACY_KEY => {
            let next_root = std::path::PathBuf::from(&next.root);
            match next.label.as_ref().map(|l| l.agent_pub_key.clone()).filter(|k| !k.is_empty()) {
                Some(agent) => write_active_identity_marker(&device_root, &agent),
                None => log::warn!("remaining identity {} has no label; it is selected for this session but the next launch cannot find it by marker", next.key),
            }
            log::info!("Identity removed; {} selected for the next unlock", next.key);
            next_root
        }
        Some(_) => device_root.clone(),
        None => {
            let _ = std::fs::remove_dir(crate::paths::identities_dir(&device_root));
            device_root.clone()
        }
    };
    clear_identity_memory(state, &next_root);
    if next_root != device_root {
        // Load the selected identity's per-root stores the way a switch does.
        state.repoint_root(&next_root);
    }
    match first_error {
        None => {
            log::info!("Identity removed from this device ({} remaining)", remaining.len());
            Ok(remaining.len())
        }
        Some(e) => Err(format!("Remove incomplete - {}", e)),
    }
}

/// Erase every identity on this device (Settings "Erase everything").
pub(crate) fn erase_device_inner(state: &Arc<AppState>) -> Result<(), String> {
    shutdown_for_erase(state);
    let device_root = state.data_dir.clone();
    let mut first_error: Option<String> = None;
    {
        let mut note = erase_noter(&mut first_error);
        for entry in crate::identities::list_on_disk(&device_root, &device_root) {
            remove_identity_files(std::path::Path::new(&entry.root), &device_root, &mut note);
        }
        // The current root too, in case it holds no vault file yet (a partition
        // created for a setup that never finished).
        let current = state.identity_root();
        if current != device_root && current.is_dir() {
            note("current partition", remove_tree(&current));
        }
        let _ = std::fs::remove_dir(crate::paths::identities_dir(&device_root));
        note("active-identity marker", std::fs::remove_file(crate::paths::active_identity_path(&device_root)));
    }
    let _ = crate::paths::bump_identity_epoch(&device_root);
    clear_identity_memory(state, &device_root);
    match first_error {
        None => {
            log::info!("Device fully erased - every identity, its keys, conductor data, app links, scopes and backups cleared.");
            Ok(())
        }
        Some(e) => Err(format!("Erase incomplete - {}", e)),
    }
}

/// Kept for the callers that still say "reset": the current identity only.
pub(crate) fn reset_vault_inner(state: &Arc<AppState>) -> Result<(), String> {
    remove_identity_inner(state).map(|_| ())
}

/// Get the identity info (only when unlocked).
#[tauri::command]
pub fn get_identity(state: State<'_, Arc<AppState>>) -> Result<VaultIdentity, String> {
    let config = state.vault_config.lock().unwrap();
    let config = config.as_ref().ok_or("Vault is locked")?;

    // Prefer the in-memory linked_web_agent_key (populated by auto-link on unlock)
    // over the config field, which is often stale or None for users who linked
    // after vault setup.
    let web_agent_pub_key = {
        let cached = state.linked_web_agent_key.lock().unwrap();
        cached.clone().or_else(|| config.web_agent_pub_key.clone())
    };

    Ok(VaultIdentity {
        agent_pub_key: config.agent_pub_key.clone(),
        did: config.did.clone(),
        installed_app_ids: config.installed_app_ids.clone(),
        created_at: config.created_at,
        display_name: config.display_name.clone(),
        joined_existing: config.joined_existing,
        has_other_device: config.has_other_device,
        profile_picture: config.profile_picture.clone(),
        web_email: config.web_email.clone(),
        email_verified: config.email_verified,
        pending_email: config.pending_email.clone(),
        web_username: config.web_username.clone(),
        web_agent_pub_key,
        hosting_model: config.hosting_model.clone(),
        pending_reconcile: config.pending_reconcile,
        pending_registration: config.pending_registration,
        registration_conflict: *state.registration_conflict.lock().unwrap(),
    })
}

#[derive(Serialize)]
pub struct VaultIdentity {
    pub agent_pub_key: String,
    pub did: String,
    pub installed_app_ids: Vec<String>,
    pub created_at: i64,
    pub display_name: Option<String>,
    /// This device was added to an identity that already existed elsewhere.
    #[serde(default)]
    pub joined_existing: bool,
    /// The person's answer to whether the identity is on another device they
    /// still have (`null`: not asked yet).
    #[serde(default)]
    pub has_other_device: Option<bool>,
    pub profile_picture: Option<String>,
    pub web_email: Option<String>,
    /// Whether Flowsta has confirmed that address (None = not learned yet).
    /// The Overview shows the verify-first step from this instead of letting
    /// a username claim fail and explain afterwards.
    pub email_verified: Option<bool>,
    /// Email change requested from this Vault, awaiting the user's click
    /// on the verification link.
    pub pending_email: Option<String>,
    pub web_username: Option<String>,
    pub web_agent_pub_key: Option<String>,
    /// "device-hosted" = this vault IS the account; anything else = a
    /// custodial-linked (sync-mode) vault companioning a web account.
    pub hosting_model: Option<String>,
    /// True after an OFFLINE restore until the account layer (username,
    /// display name, picture) has been reattached via one A4 grant.
    pub pending_reconcile: bool,
    /// True for an offline-CREATED identity until its deferred A3
    /// registration lands.
    pub pending_registration: bool,
    /// Transient: the deferred registration hit email_already_registered -
    /// the Overview asks for a different address.
    pub registration_conflict: bool,
}

/// Validate a recovery phrase without storing it.
#[tauri::command]
pub fn validate_recovery_phrase(mnemonic: String) -> bool {
    validate_mnemonic(&mnemonic)
}

/// True when the phrase re-derives THIS vault's device identity. The
/// account-upgrade flow checks this before anything server-side runs -
/// upgrading an existing vault only makes sense with the phrase that
/// seeded it.
#[tauri::command]
pub fn phrase_matches_vault(
    mnemonic: String,
    state: State<'_, Arc<AppState>>,
) -> Result<bool, String> {
    let mnemonic = crate::migration::normalize_mnemonic(&mnemonic);
    if !validate_mnemonic(&mnemonic) {
        return Ok(false);
    }
    let expected = {
        let config = state.vault_config.lock().unwrap();
        config
            .as_ref()
            .ok_or("Vault is locked")?
            .agent_pub_key
            .clone()
    };
    let signing_key =
        derive_device_keypair(&mnemonic).map_err(|e| format!("Key derivation failed: {}", e))?;
    Ok(construct_agent_pub_key_string(signing_key.verifying_key().as_bytes()) == expected)
}

/// Where does the ACCOUNT bound to this vault's phrase live right now?
/// Resolves the recovery lookup hash and compares the registered agent key
/// against this device's key.
///   "device"  - the account's auth authority is this device (upgraded)
///   "web"     - the account is still custodial (upgrade pending/needed)
///   "unknown" - no binding resolved or the API is unreachable
#[tauri::command]
pub async fn check_account_hosting(
    api_url: String,
    state: State<'_, Arc<AppState>>,
) -> Result<String, String> {
    let (lookup_hash, device_core32) = {
        let config = state.vault_config.lock().unwrap();
        let cfg = config.as_ref().ok_or("Vault is locked")?;
        let hash = match cfg.recovery_lookup_hash.clone() {
            Some(h) => h.to_lowercase(),
            None => return Ok("unknown".into()),
        };
        let core: Option<[u8; 32]> = cfg
            .agent_pub_key_raw_b64
            .as_deref()
            .and_then(|b64| base64_standard_decode(b64).ok())
            .filter(|b| b.len() == 39)
            .map(|b| {
                let mut k = [0u8; 32];
                k.copy_from_slice(&b[3..35]);
                k
            });
        match core {
            Some(c) => (hash, c),
            None => return Ok("unknown".into()),
        }
    };

    let resp = reqwest::Client::new()
        .get(format!(
            "{}/auth/agent-key-by-lookup-hash?hash={}",
            api_url.trim_end_matches('/'),
            lookup_hash
        ))
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .map_err(|_| "api_unreachable".to_string())?;
    if !resp.status().is_success() {
        return Ok("unknown".into());
    }
    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|_| "api_unreachable".to_string())?;
    let key_b64 = match body.get("agent_pub_key").and_then(|v| v.as_str()) {
        Some(k) => k,
        None => return Ok("unknown".into()),
    };
    let bytes = match base64_standard_decode(key_b64) {
        Ok(b) => b,
        Err(_) => return Ok("unknown".into()),
    };
    let resolved_core: [u8; 32] = match bytes.len() {
        32 => {
            let mut k = [0u8; 32];
            k.copy_from_slice(&bytes);
            k
        }
        39 => {
            let mut k = [0u8; 32];
            k.copy_from_slice(&bytes[3..35]);
            k
        }
        _ => return Ok("unknown".into()),
    };
    Ok(if resolved_core == device_core32 {
        "device".into()
    } else {
        "web".into()
    })
}

// ── Web Authentication Commands ─────────────────────────────────────

#[derive(Serialize)]
pub struct AuthResult {
    pub success: bool,
    pub requires_2fa: bool,
    pub temp_token: Option<String>,
    pub token: Option<String>,
    pub email: Option<String>,
    pub username: Option<String>,
    pub agent_pub_key: Option<String>,
    pub display_name: Option<String>,
    pub profile_picture: Option<String>,
}

// ── Moving an account made on the website into the Vault ───────────────────
// The password sign-in below (and its two-factor step, and the phrase reset
// in migration.rs) exists for one flow only: a person who made their
// Flowsta account on the website, with a password, moves it into this Vault
// once. A Vault identity has no account password: it is unlocked on this
// device and proves itself with its keys. This code goes when that move is
// retired.

/// Authenticate against the Flowsta web API.
/// Returns user info + JWT on success, or requires_2fa + temp_token for 2FA accounts.
#[tauri::command]
pub async fn authenticate_web_account(
    api_url: String,
    email_or_username: String,
    password: String,
) -> Result<AuthResult, String> {
    let client = reqwest::Client::new();
    let url = format!("{}/auth/login", api_url.trim_end_matches('/'));

    let resp = client
        .post(&url)
        .json(&serde_json::json!({
            "emailOrUsername": email_or_username,
            "password": password,
            // Marks this as the Vault app's sign-in: after the cutover
            // closes the web password door, this path must keep working so
            // remaining custodial accounts can complete their upgrade.
            "vault_migration": true,
        }))
        .send()
        .await
        .map_err(|e| format!("Failed to reach API: {}", e))?;

    let status = resp.status();
    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid API response: {}", e))?;

    if !status.is_success() {
        // Prefer the human sentence; `error` is a machine code
        // (account_blocked, device_hosted_account, ...) the wizard showed raw.
        let err = body
            .get("message")
            .or_else(|| body.get("error"))
            .and_then(|v| v.as_str())
            .unwrap_or("Login failed");
        return Err(err.to_string());
    }

    // Check if 2FA is required
    if body.get("requires2FA").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Ok(AuthResult {
            success: true,
            requires_2fa: true,
            temp_token: body.get("tempToken").and_then(|v| v.as_str()).map(String::from),
            token: None,
            email: None,
            username: None,
            agent_pub_key: None,
            display_name: None,
            profile_picture: None,
        });
    }

    // Successful login
    let user = body.get("user");
    Ok(AuthResult {
        success: true,
        requires_2fa: false,
        temp_token: None,
        token: body.get("token").and_then(|v| v.as_str()).map(String::from),
        email: user.and_then(|u| u.get("email")).and_then(|v| v.as_str()).map(String::from),
        username: user.and_then(|u| u.get("username")).and_then(|v| v.as_str()).map(String::from),
        agent_pub_key: user.and_then(|u| u.get("agentPubKey")).and_then(|v| v.as_str()).map(String::from),
        display_name: user.and_then(|u| u.get("displayName")).and_then(|v| v.as_str()).map(String::from),
        profile_picture: user.and_then(|u| u.get("profilePicture")).and_then(|v| v.as_str()).map(String::from),
    })
}

/// Complete 2FA authentication.
#[tauri::command]
pub async fn authenticate_2fa(
    api_url: String,
    temp_token: String,
    code: String,
) -> Result<AuthResult, String> {
    let client = reqwest::Client::new();
    let url = format!("{}/auth/login/2fa", api_url.trim_end_matches('/'));

    let resp = client
        .post(&url)
        .json(&serde_json::json!({
            "tempToken": temp_token,
            "code": code,
        }))
        .send()
        .await
        .map_err(|e| format!("Failed to reach API: {}", e))?;

    let status = resp.status();
    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid API response: {}", e))?;

    if !status.is_success() {
        let err = body
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("2FA verification failed");
        return Err(err.to_string());
    }

    let user = body.get("user");
    Ok(AuthResult {
        success: true,
        requires_2fa: false,
        temp_token: None,
        token: body.get("token").and_then(|v| v.as_str()).map(String::from),
        email: user.and_then(|u| u.get("email")).and_then(|v| v.as_str()).map(String::from),
        username: user.and_then(|u| u.get("username")).and_then(|v| v.as_str()).map(String::from),
        agent_pub_key: user.and_then(|u| u.get("agentPubKey")).and_then(|v| v.as_str()).map(String::from),
        display_name: user.and_then(|u| u.get("displayName")).and_then(|v| v.as_str()).map(String::from),
        profile_picture: user.and_then(|u| u.get("profilePicture")).and_then(|v| v.as_str()).map(String::from),
    })
}

/// Check if the authenticated user has set up a recovery phrase.
/// Calls GET /auth/recovery-phrase-status with the JWT token.
#[derive(Serialize)]
pub struct RecoveryPhraseStatus {
    pub has_recovery_phrase: bool,
    pub verified: bool,
}

#[tauri::command]
pub async fn check_recovery_phrase_status(
    api_url: String,
    jwt: String,
) -> Result<RecoveryPhraseStatus, String> {
    let client = reqwest::Client::new();
    let url = format!(
        "{}/auth/recovery-phrase-status",
        api_url.trim_end_matches('/')
    );

    let resp = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", jwt))
        .send()
        .await
        .map_err(|e| format!("Failed to reach API: {}", e))?;

    if !resp.status().is_success() {
        return Err("Could not check recovery phrase status".into());
    }

    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid response: {}", e))?;

    Ok(RecoveryPhraseStatus {
        has_recovery_phrase: body
            .get("hasRecoveryPhrase")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        verified: body
            .get("verified")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    })
}

/// Cross-verify that a recovery phrase belongs to a Flowsta account
/// by checking the derived recovery lookup hash against the API.
///
/// The API stores a lookup hash per user (derived from their mnemonic).
/// We derive the same hash locally and ask the API if a user exists with it.
/// Cross-verify that a recovery phrase belongs to the signed-in Flowsta account.
///
/// 1. Derives the recovery lookup hash from the mnemonic
/// 2. Asks the API for the agent key associated with that hash
/// 3. Compares against the expected web agent key from sign-in
#[tauri::command]
pub async fn verify_phrase_matches_web_key(
    api_url: String,
    mnemonic: String,
    expected_web_agent_key: String,
) -> Result<bool, String> {
    // Derive the recovery lookup hash from the mnemonic
    let lookup_hash = derive_recovery_lookup_hash(&mnemonic)
        .map_err(|e| format!("Hash derivation failed: {}", e))?;

    // Ask the API if a user exists with this lookup hash
    let client = reqwest::Client::new();
    let url = format!(
        "{}/auth/agent-key-by-lookup-hash?hash={}",
        api_url.trim_end_matches('/'),
        lookup_hash
    );

    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Failed to reach API: {}", e))?;

    if !resp.status().is_success() {
        // 404 = phrase doesn't match any account
        return Ok(false);
    }

    let body: AgentKeyLookupResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid API response: {}", e))?;

    let returned_b64 = match body.agent_pub_key {
        Some(s) => s,
        None => return Ok(false),
    };

    // The two endpoints encode the same 39-byte agent key in different formats:
    //   /auth/agent-key-by-lookup-hash → standard base64
    //   /auth/login                    → literal "uhCAk" prefix + base58
    //                                    (publicKeyToAgentPubKey in api/src/services/crypto.js)
    // Decode both to raw bytes and compare.
    let returned_bytes = base64_standard_decode(&returned_b64)
        .map_err(|_| "Invalid agent_pub_key base64".to_string())?;

    let expected_after_prefix = expected_web_agent_key
        .strip_prefix("uhCAk")
        .ok_or_else(|| "expected_web_agent_key missing 'uhCAk' prefix".to_string())?;
    let expected_bytes = bs58::decode(expected_after_prefix)
        .into_vec()
        .map_err(|e| format!("Invalid expected_web_agent_key base58: {}", e))?;

    Ok(returned_bytes == expected_bytes)
}

/// Fetch user profile (displayName, profilePicture) from the web API.
/// Calls GET /auth/me with the JWT token.
#[derive(Serialize)]
pub struct WebProfile {
    pub display_name: Option<String>,
    pub profile_picture: Option<String>,
}

#[tauri::command]
pub async fn fetch_web_profile(
    api_url: String,
    jwt: String,
) -> Result<WebProfile, String> {
    let client = reqwest::Client::new();
    let url = format!("{}/auth/me", api_url.trim_end_matches('/'));

    let resp = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", jwt))
        .send()
        .await
        .map_err(|e| format!("Failed to reach API: {}", e))?;

    if !resp.status().is_success() {
        return Err("Could not fetch profile".into());
    }

    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid response: {}", e))?;

    let user = body.get("user");
    Ok(WebProfile {
        display_name: user
            .and_then(|u| u.get("displayName"))
            .and_then(|v| v.as_str())
            .map(String::from),
        profile_picture: user
            .and_then(|u| u.get("profilePicture"))
            .and_then(|v| v.as_str())
            .map(String::from),
    })
}

/// Refresh profile fields (username, display_name, profile_picture) from the API
/// using the user's current password. Called silently after vault unlock so that
/// changes made on the website are reflected without requiring a vault reset.
///
/// Fails silently - any error is non-fatal.
#[tauri::command]
pub async fn refresh_cached_profile(
    api_url: String,
    password: String,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    // Get the login identifier (email or username) from the current in-memory config.
    let (identifier, vault_path) = {
        let config = state.vault_config.lock().unwrap();
        let cfg = config.as_ref().ok_or("Vault is locked")?;
        // Device-hosted identities have no web password: the call would be
        // refused (403) and that refusal counts against the SAME per-IP
        // login limiter every vault-grant uses - a few unlocks locked the
        // user out of email changes and app grants.
        if cfg.hosting_model.as_deref() == Some("device-hosted") {
            return Ok(());
        }
        let id = cfg
            .web_email
            .clone()
            .or_else(|| cfg.web_username.clone())
            .ok_or("No web account linked")?;
        let path = state.vault_path.lock().unwrap().clone();
        (id, path)
    };

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .post(format!("{}/auth/login", api_url.trim_end_matches('/')))
        .json(&serde_json::json!({
            "emailOrUsername": identifier,
            "password": password,
            // The Vault's own sign-in stays allowed after the password cutover.
            "vault_migration": true,
        }))
        .send()
        .await
        .map_err(|_| "offline")?;

    // 2FA accounts return 200 with requires2FA - treat as non-fatal skip.
    if !resp.status().is_success() {
        return Ok(());
    }

    let body: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    if body.get("requires2FA").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Ok(());
    }

    let user = match body.get("user") {
        Some(u) => u,
        None => return Ok(()),
    };

    let new_username = user.get("username").and_then(|v| v.as_str()).map(String::from);
    let new_display_name = user
        .get("displayName")
        .and_then(|v| v.as_str())
        .map(String::from);
    let new_profile_picture = user
        .get("profilePicture")
        .and_then(|v| v.as_str())
        .map(String::from);

    // Update in-memory config and re-save to disk (re-encrypted with the same password).
    {
        let mut config = state.vault_config.lock().unwrap();
        if let Some(cfg) = config.as_mut() {
            if new_username.is_some() {
                cfg.web_username = new_username;
            }
            if new_display_name.is_some() {
                cfg.display_name = new_display_name;
            }
            if new_profile_picture.is_some() {
                cfg.profile_picture = new_profile_picture;
            }

            if let Ok(mut encrypted) = encrypt_vault(cfg, &password) {
                encrypted.display_email = cfg.name_at_the_door();
                let _ = save_vault(&vault_path, &encrypted);
            }
        }
    }

    Ok(())
}

/// Get unencrypted vault metadata (email) for the unlock screen.
#[derive(Serialize)]
pub struct VaultDisplayInfo {
    pub display_email: Option<String>,
}

#[tauri::command]
pub fn get_vault_display_info(
    state: State<'_, Arc<AppState>>,
) -> Result<VaultDisplayInfo, String> {
    let vault_path = state.vault_path.lock().unwrap().clone();
    if !vault_exists(&vault_path) {
        return Err("No vault found".into());
    }
    let encrypted =
        load_vault(&vault_path).map_err(|e| format!("Failed to read vault: {}", e))?;
    Ok(VaultDisplayInfo {
        display_email: encrypted.display_email,
    })
}

/// Check if the Flowsta API is reachable.
/// Returns true if any HTTP response is received (even an error), false if unreachable.
#[tauri::command]
pub async fn check_api_connectivity(api_url: String) -> bool {
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
    {
        Ok(c) => c,
        Err(_) => return false,
    };

    client
        .get(format!("{}/health", api_url.trim_end_matches('/')))
        .send()
        .await
        .map(|r| r.status().is_success())
        .unwrap_or(false)
}

/// Re-wrap a conductor's SQLCipher key file (`databases/db.key`) under a
/// new passphrase, with that line's own code (flowsta-hc-lines
/// `keystore::rekey_db_key`). The inner database key and its salt are kept,
/// so the databases stay readable.
///
/// Repair-idempotent: a file that already opens with the new password (a
/// previous change was interrupted between file writes) is left as it is.
fn rekey_conductor_db_key(
    db_key_path: &std::path::Path,
    line: crate::hc::Line,
    current_password: &str,
    new_password: &str,
) -> Result<(), String> {
    use flowsta_hc_lines::keystore::KeyStoreError;
    match flowsta_hc_lines::keystore::rekey_db_key(db_key_path, line, current_password, new_password) {
        Ok(_) => Ok(()),
        Err(flowsta_hc_lines::Error::KeyStore(KeyStoreError::DbKeyWrongPassword(_))) => {
            Err("The conductor's database key doesn't open with the current password".into())
        }
        Err(e) => Err(e.to_string()),
    }
}

/// Change the vault password - fully local, no server involved.
///
/// The password protects three things on this device, all rotated in one
/// step: the encrypted vault file, the conductor's database key file
/// (`databases/db.key`), and the lair keystore. Lair has no rekey
/// operation, so its store is moved aside and re-initialized on the restart
/// that follows - the device key is re-imported from the vault's seed on
/// every conductor start, so no key material is lost.
///
/// Transactional: the vault-file save is the commit point. Anything that
/// fails before it is undone and the running stack is brought back under
/// the current password; if the stack fails to come up under the NEW
/// password afterwards, everything is rolled back to the current one and
/// the command fails - so the password the user knows always opens a vault
/// whose key store agrees with it.
#[tauri::command]
pub async fn change_vault_password(
    current_password: String,
    new_password: String,
    app_handle: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    change_vault_password_inner(current_password, new_password, app_handle, state.inner()).await
}

/// Remove a directory, retrying briefly: on Windows a just-killed child can
/// hold its files for a moment after `wait()` returns.
fn remove_dir_with_retry(path: &std::path::Path) -> std::io::Result<()> {
    let mut last = None;
    for _ in 0..5 {
        match std::fs::remove_dir_all(path) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => {
                last = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
        }
    }
    Err(last.unwrap())
}

/// Put the pre-change keystore back: drop whatever the failed start
/// created under `lair/` and rename `lair.old-<ts>/` into place.
fn restore_lair_dir(lair_dir: &std::path::Path, backup: &Option<std::path::PathBuf>) {
    let Some(backup) = backup else { return };
    if lair_dir.exists() {
        if let Err(e) = remove_dir_with_retry(lair_dir) {
            log::error!("rollback: could not remove the new keystore {:?}: {}", lair_dir, e);
            return;
        }
    }
    match std::fs::rename(backup, lair_dir) {
        Ok(()) => log::info!("rollback: restored the previous keystore"),
        Err(e) => log::error!("rollback: could not restore {:?} → {:?}: {}", backup, lair_dir, e),
    }
}

/// Callers hold the `vault_config` fence and pass whether the vault is
/// still unlocked - a vault locked mid-change (auto-lock) must not get a
/// passphrase re-populated.
fn set_cached_passphrase(state: &AppState, pw: &str, still_unlocked: bool) {
    if !still_unlocked {
        log::warn!("passphrase not cached: vault locked during the change");
        return;
    }
    *state.unlock_passphrase.lock().unwrap() = Some(
        lair_keystore_api::dependencies::sodoken::LockedArray::from(pw.as_bytes().to_vec()),
    );
}

fn emit_starting(state: &AppState, app_handle: &tauri::AppHandle, message: &str) {
    let status = ConductorStatus::Starting { message: message.to_string() };
    *state.conductor_status.lock().unwrap() = status.clone();
    let _ = app_handle.emit("conductor-status", status);
}

pub(crate) async fn change_vault_password_inner(
    current_password: String,
    new_password: String,
    app_handle: tauri::AppHandle,
    state: &Arc<AppState>,
) -> Result<(), String> {
    validate_vault_password(&new_password)?;
    if new_password == current_password {
        return Err("New password must be different from the current password".into());
    }

    // Wait out a conductor start in flight - lair and the database key file
    // are being actively created underneath us. Startup normally takes
    // seconds; first runs (WASM compile) can take a couple of minutes.
    {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
        loop {
            let starting = matches!(
                *state.conductor_status.lock().unwrap(),
                ConductorStatus::Starting { .. }
            );
            if !starting {
                break;
            }
            if std::time::Instant::now() > deadline {
                return Err(
                    "The vault is still starting up - wait for it to finish, then try again."
                        .into(),
                );
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    }

    // Serialise with the runtime watchdog so it can't restart the
    // conductor with the old passphrase mid-change.
    let restart_guard = state.conductor_restart_lock.lock().await;

    let vault_path = state.vault_path.lock().unwrap().clone();
    let config_snapshot = {
        let cfg_guard = state.vault_config.lock().unwrap();
        cfg_guard.as_ref().ok_or("Vault is locked")?.clone()
    };

    // 1. Verify the current password against the on-disk vault file.
    {
        let encrypted =
            load_vault(&vault_path).map_err(|e| format!("Failed to read vault: {}", e))?;
        let current = current_password.clone();
        tokio::task::spawn_blocking(move || {
            decrypt_vault(&encrypted, &current)
                .map(|_| ())
                .map_err(|_| "Current password is incorrect".to_string())
        })
        .await
        .map_err(|e| format!("Verify task failed: {}", e))??;
    }

    // 2. Compute the re-encrypted vault file before stopping anything.
    let mut new_encrypted = {
        let cfg = config_snapshot.clone();
        let pw = new_password.clone();
        tokio::task::spawn_blocking(move || encrypt_vault(&cfg, &pw))
            .await
            .map_err(|e| format!("Encrypt task failed: {}", e))?
            .map_err(|e| format!("Encryption failed: {}", e))?
    };
    new_encrypted.display_email = config_snapshot.name_at_the_door();

    // 3. Stop the conductor + lair. Bind the handle first so the state lock
    // is not held across the blocking kill/wait.
    emit_starting(state, &app_handle, "Applying new password...");
    let _ = tokio::task::spawn_blocking(crate::conductor::stop_all_lines).await;

    // From here on every failure must leave the device consistent under
    // the CURRENT password and bring the stack back up.
    let data_dir = state.identity_root();
    let lair_dir = crate::paths::lair_dir(&data_dir);
    let db_key_path = crate::paths::db_key_path(&data_dir);
    // The 0.7 line has its own key store and database key, rotated in the
    // same step; absent on a Vault whose 0.7 line never started.
    let lair_dir_07 = crate::paths::lair_dir_07(&data_dir);
    let db_key_path_07 = crate::paths::db_key_path_07(&data_dir);

    // 4. Move the lair keystore aside (rename, not delete: atomic, survives
    // the Windows file locks that made a delete fail halfway, and it is
    // what a rollback restores). The next start re-initializes `lair/`
    // under the new passphrase and re-imports the device seed.
    let set_aside_ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let lair_backup = if lair_dir.exists() {
        let backup = crate::paths::lair_old_dir(&data_dir, set_aside_ts);
        match std::fs::rename(&lair_dir, &backup) {
            Ok(()) => Some(backup),
            Err(e) => {
                drop(restart_guard);
                let _ = start_after_own_stop(state, &app_handle).await;
                return Err(format!("Could not set the key store aside: {}", e));
            }
        }
    } else {
        None
    };
    let lair_backup_07 = if lair_dir_07.exists() {
        let backup = crate::paths::lair_old_dir_07(&data_dir, set_aside_ts);
        match std::fs::rename(&lair_dir_07, &backup) {
            Ok(()) => Some(backup),
            Err(e) => {
                restore_lair_dir(&lair_dir, &lair_backup);
                drop(restart_guard);
                let _ = start_after_own_stop(state, &app_handle).await;
                return Err(format!("Could not set the 0.7 key store aside: {}", e));
            }
        }
    } else {
        None
    };

    // 5. Re-wrap the conductor's database key (only read at startup, so
    // this is safe with the conductor stopped). On failure: put lair back,
    // restart under the current password.
    let db_key_present = db_key_path.exists();
    if db_key_present {
        let (path, current, new) = (db_key_path.clone(), current_password.clone(), new_password.clone());
        let rekey = tokio::task::spawn_blocking(move || rekey_conductor_db_key(&path, crate::hc::Line::V06, &current, &new))
            .await
            .map_err(|e| format!("Rekey task failed: {}", e))
            .and_then(|r| r);
        if let Err(e) = rekey {
            restore_lair_dir(&lair_dir, &lair_backup);
            restore_lair_dir(&lair_dir_07, &lair_backup_07);
            drop(restart_guard);
            let _ = start_after_own_stop(state, &app_handle).await;
            return Err(format!("Could not re-protect the conductor database: {}", e));
        }
    } else {
        // No conductor databases yet - the key file will be generated
        // under the new (cached) passphrase on the next start.
        log::info!("No db.key found - skipping database key rewrap");
    }
    // The 0.7 conductor's database key: the same file format (checked
    // against a 0.7.1 conductor's file), rotated the same way. A failure
    // here rolls the whole change back like a 0.6 failure does - the 0.7
    // line's source chain is never left unopenable.
    let db_key_present_07 = db_key_path_07.exists();
    if db_key_present_07 {
        let (path, current, new) = (db_key_path_07.clone(), current_password.clone(), new_password.clone());
        let rekey = tokio::task::spawn_blocking(move || rekey_conductor_db_key(&path, crate::hc::Line::V07, &current, &new))
            .await
            .map_err(|e| format!("Rekey task failed: {}", e))
            .and_then(|r| r);
        if let Err(e) = rekey {
            if db_key_present {
                let _ = rekey_conductor_db_key(&db_key_path, crate::hc::Line::V06, &new_password, &current_password)
                    .map_err(|re| log::error!("rollback: db.key could not be re-wrapped to the current password: {}", re));
            }
            restore_lair_dir(&lair_dir, &lair_backup);
            restore_lair_dir(&lair_dir_07, &lair_backup_07);
            drop(restart_guard);
            let _ = start_after_own_stop(state, &app_handle).await;
            return Err(format!("Could not re-protect the 0.7 conductor database: {}", e));
        }
    }

    // 6 + 7. Swap the cached passphrase to NEW and COMMIT the new vault file
    // while holding the config lock: every config writer takes that lock
    // before it reads the passphrase, so none can read OLD, lose the race,
    // and re-save the file under OLD after this point. On failure undo 5 +
    // 6, put lair back, restart under the current password.
    let commit = {
        let fence = state.vault_config.lock().unwrap();
        set_cached_passphrase(state, &new_password, fence.is_some());
        save_vault(&vault_path, &new_encrypted)
    };
    if let Err(e) = commit {
        set_cached_passphrase(state, &current_password, state.vault_config.lock().unwrap().is_some());
        if db_key_present {
            let (path, current, new) = (db_key_path.clone(), current_password.clone(), new_password.clone());
            if let Err(re) = rekey_conductor_db_key(&path, crate::hc::Line::V06, &new, &current) {
                log::error!("rollback: db.key could not be re-wrapped to the current password: {}", re);
            }
        }
        if db_key_present_07 {
            if let Err(re) = rekey_conductor_db_key(&db_key_path_07, crate::hc::Line::V07, &new_password, &current_password) {
                log::error!("rollback: the 0.7 db.key could not be re-wrapped to the current password: {}", re);
            }
        }
        restore_lair_dir(&lair_dir, &lair_backup);
        restore_lair_dir(&lair_dir_07, &lair_backup_07);
        drop(restart_guard);
        let _ = start_after_own_stop(state, &app_handle).await;
        return Err(format!("Save failed: {}", e));
    }

    log::info!("Vault password changed - restarting conductor under the new passphrase.");
    state.activity.record("password_changed", "Changed your password", None, None, None);

    // 8. Restart the conductor stack under the new passphrase - via the
    // watchdog's recovery path, so it serialises on conductor_restart_lock
    // with any concurrent command that noticed the stopped conductor. A
    // parallel spawn here raced the watchdog and double-started the stack
    // (orphan lair + zombie conductor, seen live 2026-07-08). The command
    // returns only once the conductor is back up - or, if it is not, once
    // everything has been rolled back to the current password.
    drop(restart_guard);
    match start_after_own_stop(state, &app_handle).await {
        Ok(()) => {
            for backup in [lair_backup, lair_backup_07].into_iter().flatten() {
                if let Err(e) = remove_dir_with_retry(&backup) {
                    // Swept at the next unlock-time start (spawn_conductor_startup).
                    log::warn!("previous keystore {:?} not removed yet: {}", backup, e);
                }
            }
            // A fresh key store has just carried a whole password change, so
            // an older set-aside (a relocation's, kept for one unlock) is no
            // longer a rollback for anything - sweep it now, not at the next
            // unlock.
            crate::lair::sweep_old_lair_dirs(&data_dir);
            Ok(())
        }
        Err(e) => {
            log::error!("post-password-change start failed - rolling back: {}", e);
            let guard = state.conductor_restart_lock.lock().await;
            emit_starting(state, &app_handle, "Restoring your current password...");
            let _ = tokio::task::spawn_blocking(crate::conductor::stop_all_lines).await;
            restore_lair_dir(&lair_dir, &lair_backup);
            restore_lair_dir(&lair_dir_07, &lair_backup_07);
            for (present, path, line) in [(db_key_present, &db_key_path, crate::hc::Line::V06), (db_key_present_07, &db_key_path_07, crate::hc::Line::V07)] {
                if present {
                    let (path, current, new) = (path.clone(), current_password.clone(), new_password.clone());
                    let _ = tokio::task::spawn_blocking(move || {
                        rekey_conductor_db_key(&path, line, &new, &current).map_err(|re| {
                            log::error!("rollback: {:?} could not be re-wrapped to the current password: {}", path, re)
                        })
                    })
                    .await;
                } else if path.exists() {
                    // The failed start was the conductor's first ever: it created
                    // databases under NEW. Nothing existed before - drop them so the
                    // next start creates them under the current password.
                    if let Some(dbs) = path.parent() {
                        if let Err(re) = remove_dir_with_retry(dbs) {
                            log::error!("rollback: could not remove databases created under the new password: {}", re);
                        }
                    }
                }
            }
            // Re-save under the current password while holding the fence (see 6 + 7).
            let back = {
                let cfg = config_snapshot.clone();
                let pw = current_password.clone();
                tokio::task::spawn_blocking(move || encrypt_vault(&cfg, &pw))
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r.map_err(|e| e.to_string()))
            };
            let restored = match back {
                Ok(mut back) => {
                    back.display_email = new_encrypted.display_email.clone();
                    let fence = state.vault_config.lock().unwrap();
                    set_cached_passphrase(state, &current_password, fence.is_some());
                    save_vault(&vault_path, &back).map_err(|e| e.to_string())
                }
                Err(e) => Err(e),
            };
            drop(guard);
            match restored {
                Ok(()) => {
                    let _ = start_after_own_stop(state, &app_handle).await;
                    Err(format!(
                        "The new password could not be applied ({}). Your vault still uses your current password.",
                        e
                    ))
                }
                Err(re) => {
                    // The one state we could not undo: the file is under NEW,
                    // the cache under OLD. Say so loudly instead of hanging on
                    // "Restoring..." - the new password opens the vault.
                    let msg = format!(
                        "The password change could not be completed or undone ({}). Your vault file now uses the NEW password - lock the Vault and unlock it with the new password.",
                        re
                    );
                    let status = ConductorStatus::Error { message: msg.clone() };
                    *state.conductor_status.lock().unwrap() = status.clone();
                    let _ = app_handle.emit("conductor-status", status);
                    Err(msg)
                }
            }
        }
    }
}

/// Get the auto-lock timeout in minutes (0 = never).
#[tauri::command]
pub fn get_auto_lock_minutes(state: State<'_, Arc<AppState>>) -> Result<u32, String> {
    // Device-level: settings belong to the machine, not to an identity.
    let settings_path = crate::paths::settings_path(&state.data_dir);
    if settings_path.exists() {
        let data = std::fs::read_to_string(&settings_path)
            .map_err(|e| format!("Failed to read settings: {}", e))?;
        let val: serde_json::Value = serde_json::from_str(&data).unwrap_or_default();
        Ok(val
            .get("auto_lock_minutes")
            .and_then(|v| v.as_u64())
            .unwrap_or(15) as u32)
    } else {
        Ok(15)
    }
}

/// Set the auto-lock timeout and persist to disk.
/// Stored in a separate unencrypted file - no password needed.
#[tauri::command]
pub fn set_auto_lock_minutes(
    minutes: u32,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    // Device-level: settings belong to the machine, not to an identity.
    let settings_path = crate::paths::settings_path(&state.data_dir);

    // Read existing settings or start fresh
    let mut settings: serde_json::Value = if settings_path.exists() {
        let data = std::fs::read_to_string(&settings_path).unwrap_or_default();
        serde_json::from_str(&data).unwrap_or(serde_json::json!({}))
    } else {
        serde_json::json!({})
    };
    if !settings.is_object() {
        // Indexing a non-object Value by key panics; start clean instead.
        settings = serde_json::json!({});
    }

    settings["auto_lock_minutes"] = serde_json::json!(minutes);

    let data = serde_json::to_string_pretty(&settings)
        .map_err(|e| format!("Serialization failed: {}", e))?;
    crate::vault::write_atomic(&settings_path, data.as_bytes())
        .map_err(|e| format!("Failed to save settings: {}", e))?;

    log::info!("Auto-lock set to {} minutes.", minutes);
    Ok(())
}

/// Whether this system can keep a window out of screenshots. Linux has no
/// such thing, so there the switch is not shown.
const CAN_HIDE_FROM_CAPTURE: bool = cfg!(any(target_os = "windows", target_os = "macos"));

/// The person's choice, on until they turn it off.
fn hidden_from_capture(settings: &serde_json::Value) -> bool {
    settings.get("hide_from_capture").and_then(|v| v.as_bool()).unwrap_or(true)
}

fn read_settings(state: &AppState) -> serde_json::Value {
    std::fs::read_to_string(crate::paths::settings_path(&state.data_dir)).ok().and_then(|data| serde_json::from_str::<serde_json::Value>(&data).ok()).filter(|value| value.is_object()).unwrap_or_else(|| serde_json::json!({}))
}

/// Keeps the window out of screenshots and screen sharing, as the person
/// chose. Called at the start and when the switch is pressed.
pub(crate) fn apply_hide_from_capture(app: &tauri::AppHandle, state: &AppState) {
    use tauri::Manager;
    if !CAN_HIDE_FROM_CAPTURE {
        return;
    }
    let on = hidden_from_capture(&read_settings(state));
    if let Some(window) = app.get_webview_window("main") {
        if let Err(e) = window.set_content_protected(on) {
            log::warn!("the window could not be {} screenshots: {}", if on { "hidden from" } else { "shown in" }, e);
        }
    }
}

/// `None` where the system cannot do it.
#[tauri::command]
pub fn get_hide_from_capture(state: State<'_, Arc<AppState>>) -> Option<bool> {
    CAN_HIDE_FROM_CAPTURE.then(|| hidden_from_capture(&read_settings(&state)))
}

#[tauri::command]
pub fn set_hide_from_capture(on: bool, app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> Result<Option<bool>, String> {
    let mut settings = read_settings(&state);
    settings["hide_from_capture"] = serde_json::json!(on);
    let data = serde_json::to_string_pretty(&settings).map_err(|e| format!("Serialization failed: {}", e))?;
    crate::vault::write_atomic(&crate::paths::settings_path(&state.data_dir), data.as_bytes()).map_err(|e| format!("Failed to save settings: {}", e))?;
    apply_hide_from_capture(&app, &state);
    Ok(get_hide_from_capture(state))
}

/// The version of Holochain this Vault runs, for the About page.
#[tauri::command]
pub fn holochain_version() -> &'static str {
    crate::dna::KIT_07.conductor.version
}

/// Whether Flowsta Vault is registered to start at login.
#[tauri::command]
pub fn get_autostart_enabled(app: tauri::AppHandle) -> Result<bool, String> {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

/// Turn start-at-login on or off. Default-on for new installs (set once on
/// first run); this is the user's override.
#[tauri::command]
pub fn set_autostart_enabled(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    let mgr = app.autolaunch();
    let res = if enabled { mgr.enable() } else { mgr.disable() };
    res.map_err(|e| e.to_string())?;
    log::info!("Autostart {}", if enabled { "enabled" } else { "disabled" });
    Ok(())
}

// ── Agent Linking Commands ──────────────────────────────────────────

#[derive(Serialize)]
pub struct LinkResult {
    pub success: bool,
    pub web_agent_key: Option<String>,
    pub message: String,
}

#[derive(Deserialize)]
struct AgentKeyLookupResponse {
    agent_pub_key: Option<String>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct ProfileLookupResponse {
    display_name: Option<String>,
    profile_picture: Option<String>,
}

#[derive(Deserialize)]
struct LinkDesktopResponse {
    success: Option<bool>,
    web_agent_key: Option<String>,
    message: Option<String>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct LinkedAgentsResponse {
    linked_agents: Option<Vec<String>>,
    error: Option<String>,
}

/// Auto-link desktop agent with web account after conductor startup.
/// Called from spawn_conductor_startup - non-fatal on failure.
async fn auto_link_web_account(state: &Arc<AppState>) -> Result<LinkResult, String> {
    let api_url = option_env!("FLOWSTA_API_URL")
        .unwrap_or("https://auth-api.flowsta.com");

    let (device_seed, recovery_lookup_hash, agent_pub_key_raw_b64) = {
        let config = state.vault_config.lock().unwrap();
        let config = config.as_ref().ok_or("Vault is locked")?;

        // Same hard guard as link_web_account - the unlock-time caller
        // checks hosting_model too, but this must hold on its own.
        if config.hosting_model.as_deref() == Some("device-hosted") {
            return Err("Device-hosted identity has no web account to link".into());
        }

        let seed = config
            .device_seed
            .as_ref()
            .ok_or("No device seed")?;
        let hash = config
            .recovery_lookup_hash
            .as_ref()
            .ok_or("No recovery lookup hash")?;
        let raw_b64 = config
            .agent_pub_key_raw_b64
            .as_ref()
            .ok_or("No raw agent pub key")?;

        let mut seed_arr = [0u8; 32];
        seed_arr.copy_from_slice(seed);

        (seed_arr, hash.clone(), raw_b64.clone())
    };

    // Discover web agent key via API
    let client = reqwest::Client::new();
    let resp = client
        .get(format!(
            "{}/auth/agent-key-by-lookup-hash?hash={}",
            api_url, recovery_lookup_hash
        ))
        .send()
        .await
        .map_err(|e| format!("Failed to reach API: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("API returned {}: {}", status, body));
    }

    let lookup: AgentKeyLookupResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid API response: {}", e))?;

    // Sync profile data from web account via separate endpoint
    {
        let profile_resp = client
            .get(format!(
                "{}/auth/profile-by-lookup-hash?hash={}",
                api_url, recovery_lookup_hash
            ))
            .send()
            .await;

        if let Ok(resp) = profile_resp {
            if resp.status().is_success() {
                if let Ok(profile) = resp.json::<ProfileLookupResponse>().await {
                    let mut profile_updated = false;
                    {
                        let mut config = state.vault_config.lock().unwrap();
                        if let Some(config) = config.as_mut() {
                            if profile.display_name.is_some()
                                && profile.display_name != config.display_name
                            {
                                config.display_name = profile.display_name.clone();
                                profile_updated = true;
                            }
                            if profile.profile_picture.is_some()
                                && profile.profile_picture != config.profile_picture
                            {
                                config.profile_picture = profile.profile_picture.clone();
                                profile_updated = true;
                            }
                        }
                    }
                    if profile_updated {
                        // Live passphrase, never the unlock-time one (see
                        // live_passphrase) - read before the config lock.
                        let config = state.vault_config.lock().unwrap();
                        let live_pw = live_passphrase(state); // under the config lock - see check_dna_updates
                        if let (Some(config), Some(password)) = (config.as_ref(), live_pw.as_deref()) {
                            let vault_path = state.vault_path.lock().unwrap().clone();
                            if let Ok(mut encrypted) = encrypt_vault(config, password) {
                                encrypted.display_email = config.name_at_the_door();
                                let _ = save_vault(&vault_path, &encrypted);
                                log::info!("Profile data synced from web account.");
                            }
                        }
                    }
                }
            }
        }
    }

    let web_agent_key_b64 = lookup
        .agent_pub_key
        .ok_or("API response missing agent_pub_key")?;

    // Decode web agent key - API returns raw 32-byte key as base64.
    // Construct the 39-byte AgentPubKey (3-byte header + 32-byte key + 4-byte DHT location).
    let web_agent_bytes = base64_standard_decode(&web_agent_key_b64)
        .map_err(|_| "Failed to decode web agent key")?;
    let web_39 = if web_agent_bytes.len() == 32 {
        let mut key_32 = [0u8; 32];
        key_32.copy_from_slice(&web_agent_bytes);
        construct_agent_pub_key_bytes(&key_32)
    } else if web_agent_bytes.len() == 39 {
        let mut key_39 = [0u8; 39];
        key_39.copy_from_slice(&web_agent_bytes);
        key_39
    } else {
        return Err(format!("Web agent key is {} bytes, expected 32 or 39", web_agent_bytes.len()));
    };

    let desktop_bytes = base64_standard_decode(&agent_pub_key_raw_b64)
        .map_err(|_| "Failed to decode desktop agent key")?;
    if desktop_bytes.len() != 39 {
        return Err(format!("Desktop agent key is {} bytes, expected 39", desktop_bytes.len()));
    }
    let mut desktop_39 = [0u8; 39];
    desktop_39.copy_from_slice(&desktop_bytes);

    let raw_payload = build_sorted_agent_pair_payload(&desktop_39, &web_39);
    // MessagePack-encode before signing: Holochain's verify_signature() serializes
    // via MessagePack internally, so the signature must be over the encoded form.
    let msgpack_payload = msgpack_encode_bytes(&raw_payload);
    let signature = sign_with_device_seed(&device_seed, &msgpack_payload);

    // Submit to API
    let resp = client
        .post(format!("{}/auth/link-desktop-agent", api_url))
        .json(&serde_json::json!({
            "desktop_agent_key": base64_standard_encode(&desktop_39),
            "recovery_lookup_hash": recovery_lookup_hash,
            "signature": base64_standard_encode(&signature),
        }))
        .send()
        .await
        .map_err(|e| format!("Failed to reach API: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Link failed ({}): {}", status, body));
    }

    let link_resp: LinkDesktopResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid API response: {}", e))?;

    if let Some(err) = link_resp.error {
        return Err(format!("Link error: {}", err));
    }

    // Always include the web agent key (base64 of 39-byte AgentPubKey)
    // so it can be cached for cross-agent signature lookup.
    let web_key_str = base64_standard_encode(&web_39);

    Ok(LinkResult {
        success: link_resp.success.unwrap_or(false),
        web_agent_key: Some(web_key_str),
        message: link_resp
            .message
            .unwrap_or_else(|| "Linked successfully".to_string()),
    })
}

/// Link this desktop identity with the web account.
///
/// Flow:
/// 1. Uses stored recovery_lookup_hash to discover the web agent's key via API
/// 2. Decodes the web agent's 39-byte AgentPubKey
/// 3. Constructs the sorted 78-byte payload (matching the integrity zome)
/// 4. Signs the payload with the device's Ed25519 key
/// 5. Sends the signature + desktop key to the API, which calls create_direct_link
#[tauri::command]
pub async fn link_web_account(
    api_url: String,
    state: State<'_, std::sync::Arc<AppState>>,
) -> Result<LinkResult, String> {
    // Get vault config
    let (device_seed, recovery_lookup_hash, agent_pub_key_raw_b64) = {
        let config = state.vault_config.lock().unwrap();
        let config = config.as_ref().ok_or("Vault is locked")?;

        // Hard guard, not just UI hiding: for a device-hosted identity the
        // device key IS the account key - the lookup below would resolve to
        // this vault's own key and try to link an agent to itself.
        if config.hosting_model.as_deref() == Some("device-hosted") {
            return Err(
                "This identity was created in the Vault - it has no separate web \
                 account to link."
                    .into(),
            );
        }

        let seed = config
            .device_seed
            .as_ref()
            .ok_or("Vault was created before agent linking support. Please re-create it.")?;
        let hash = config
            .recovery_lookup_hash
            .as_ref()
            .ok_or("Vault missing recovery lookup hash")?;
        let raw_b64 = config
            .agent_pub_key_raw_b64
            .as_ref()
            .ok_or("Vault missing raw agent pub key")?;

        let mut seed_arr = [0u8; 32];
        seed_arr.copy_from_slice(seed);

        (seed_arr, hash.clone(), raw_b64.clone())
    };

    // Step 1: Discover web agent key via API
    let client = reqwest::Client::new();
    let lookup_url = format!(
        "{}/auth/agent-key-by-lookup-hash?hash={}",
        api_url.trim_end_matches('/'),
        recovery_lookup_hash
    );

    let resp = client
        .get(&lookup_url)
        .send()
        .await
        .map_err(|e| format!("Failed to reach API: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("API returned {}: {}", status, body));
    }

    let lookup: AgentKeyLookupResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid API response: {}", e))?;

    if let Some(err) = lookup.error {
        return Err(format!("API error: {}", err));
    }

    let web_agent_key_b64 = lookup
        .agent_pub_key
        .ok_or("API response missing agent_pub_key")?;

    // Step 2: Decode web agent key - API returns raw 32-byte key as base64.
    // Construct the 39-byte AgentPubKey if needed.
    let web_agent_bytes = base64_standard_decode(&web_agent_key_b64)
        .map_err(|_| "Failed to decode web agent key from base64")?;

    let web_39 = if web_agent_bytes.len() == 32 {
        let mut key_32 = [0u8; 32];
        key_32.copy_from_slice(&web_agent_bytes);
        construct_agent_pub_key_bytes(&key_32)
    } else if web_agent_bytes.len() == 39 {
        let mut key_39 = [0u8; 39];
        key_39.copy_from_slice(&web_agent_bytes);
        key_39
    } else {
        return Err(format!("Web agent key is {} bytes, expected 32 or 39", web_agent_bytes.len()));
    };

    // Step 3: Decode desktop's own 39-byte key
    let desktop_bytes = base64_standard_decode(&agent_pub_key_raw_b64)
        .map_err(|_| "Failed to decode desktop agent key from base64")?;

    if desktop_bytes.len() != 39 {
        return Err(format!(
            "Desktop agent key is {} bytes, expected 39",
            desktop_bytes.len()
        ));
    }

    let mut desktop_39 = [0u8; 39];
    desktop_39.copy_from_slice(&desktop_bytes);

    // Step 4: Build sorted payload, MessagePack-encode, and sign
    let raw_payload = build_sorted_agent_pair_payload(&desktop_39, &web_39);
    // MessagePack-encode before signing: Holochain's verify_signature() serializes
    // via MessagePack internally, so the signature must be over the encoded form.
    let msgpack_payload = msgpack_encode_bytes(&raw_payload);
    let signature = sign_with_device_seed(&device_seed, &msgpack_payload);

    // Step 5: Send to API
    let link_url = format!(
        "{}/auth/link-desktop-agent",
        api_url.trim_end_matches('/')
    );

    let resp = client
        .post(&link_url)
        .json(&serde_json::json!({
            "desktop_agent_key": base64_standard_encode(&desktop_39),
            "recovery_lookup_hash": recovery_lookup_hash,
            "signature": base64_standard_encode(&signature),
        }))
        .send()
        .await
        .map_err(|e| format!("Failed to reach API: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Link failed ({}): {}", status, body));
    }

    let link_resp: LinkDesktopResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid API response: {}", e))?;

    if let Some(err) = link_resp.error {
        return Err(format!("Link error: {}", err));
    }

    Ok(LinkResult {
        success: link_resp.success.unwrap_or(false),
        web_agent_key: link_resp.web_agent_key,
        message: link_resp
            .message
            .unwrap_or_else(|| "Linked successfully".to_string()),
    })
}

/// Get agents linked to this desktop identity.
#[tauri::command]
pub async fn get_linked_agents(
    api_url: String,
    jwt: String,
    state: State<'_, std::sync::Arc<AppState>>,
) -> Result<Vec<String>, String> {
    // Verify vault is unlocked
    {
        let config = state.vault_config.lock().unwrap();
        if config.is_none() {
            return Err("Vault is locked".into());
        }
    }

    let client = reqwest::Client::new();
    let url = format!(
        "{}/auth/linked-agents",
        api_url.trim_end_matches('/')
    );

    let resp = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", jwt))
        .send()
        .await
        .map_err(|e| format!("Failed to reach API: {}", e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("API returned {}: {}", status, body));
    }

    let data: LinkedAgentsResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid API response: {}", e))?;

    if let Some(err) = data.error {
        return Err(format!("API error: {}", err));
    }

    Ok(data.linked_agents.unwrap_or_default())
}

// ── Connected Sites + Auth Commands ─────────────────────────────────

/// The addresses seen since the Vault started, and with them every address
/// allowed to sign in without asking: those are kept, so each can be turned
/// off again whether or not it has been in touch since.
pub(crate) fn sites_with_approved(seen: &HashMap<String, ConnectedSite>, approved: &[String]) -> Vec<ConnectedSite> {
    let mut list: Vec<ConnectedSite> = seen
        .values()
        .map(|s| ConnectedSite { trusted: approved.contains(&s.origin), ..s.clone() })
        .collect();
    for origin in approved.iter().filter(|origin| !seen.contains_key(*origin)) {
        list.push(ConnectedSite { origin: origin.clone(), first_seen: 0, last_request: 0, request_count: 0, last_action: String::new(), has_authenticated: false, last_sign_in: None, trusted: true, client_id: None });
    }
    list.sort_by(|a, b| b.last_request.cmp(&a.last_request).then_with(|| a.origin.cmp(&b.origin)));
    list
}

/// Get all sites that have connected to the IPC server, and those kept as
/// allowed to sign in without asking.
#[tauri::command]
pub fn get_connected_sites(
    state: State<'_, Arc<AppState>>,
) -> Vec<ConnectedSite> {
    let sites = state.connected_sites.lock().unwrap();
    let approved = state.approved_apps.lock().unwrap();
    sites_with_approved(&sites, &approved)
}

/// Remove a connected site from the tracking list.
#[tauri::command]
pub fn revoke_site(
    origin: String,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let mut sites = state.connected_sites.lock().unwrap();
    sites.remove(&origin);
    // Also remove from approved apps if present
    {
        let mut approved = state.approved_apps.lock().unwrap();
        let before = approved.len();
        approved.retain(|o| o != &origin);
        if approved.len() != before {
            state.activity.record("site_forgotten", format!("Forgot {}", origin), Some("Sign-ins from this site ask again".into()), Some(origin.clone()), None);
        }
    }
    drop(sites);
    state.save_approved_sites();
    Ok(())
}

/// What the dialog for one kind of request shows now: the oldest one
/// waiting, as the payload its event carries, with "id" the queue's id.
pub(crate) fn request_waiting(state: &AppState, kind: crate::requests::RequestKind) -> Option<serde_json::Value> {
    let view = state.requests.head_of(kind, crate::devices::now_ms())?;
    Some(request_payload(&view))
}

fn request_payload(view: &crate::requests::RequestView) -> serde_json::Value {
    let mut payload = view.summary.clone();
    if let Some(map) = payload.as_object_mut() {
        map.insert("id".into(), serde_json::Value::String(view.id.clone()));
        if view.prove {
            map.insert("prove".into(), serde_json::Value::Bool(true));
        }
    }
    payload
}

/// Puts the oldest waiting request of a kind on screen, if there is one.
pub(crate) fn show_request_waiting(app: &tauri::AppHandle, state: &AppState, kind: crate::requests::RequestKind) {
    use tauri::Emitter;
    if let Some(next) = request_waiting(state, kind) {
        let _ = app.emit(kind.event(), next);
    }
}

/// The person's answer to the request a dialog showed. `id` names it, so the
/// answer can never land on another request; without it nothing is
/// answered. Returns what the dialog showed, or None when
/// that request is no longer waiting. The next request of the kind, if any,
/// goes on screen.
fn answer_shown(
    app: &tauri::AppHandle,
    state: &AppState,
    kind: crate::requests::RequestKind,
    id: Option<String>,
    approved: bool,
) -> Option<serde_json::Value> {
    let now = crate::devices::now_ms();
    let answered = state
        .requests
        .shown(kind, id.as_deref(), now)
        .and_then(|v| state.requests.answer(&v.id, approved, now).ok())
        .map(|v| request_payload(&v));
    show_request_waiting(app, state, kind);
    requests_changed(app);
    answered
}

/// Tells the front end the list of what is waiting has changed, so "Waiting
/// for you" reads it again.
pub(crate) fn requests_changed(app: &tauri::AppHandle) {
    use tauri::Emitter;
    let _ = app.emit("requests-changed", ());
}

/// Everything waiting for the person, oldest first ("Waiting for you").
#[tauri::command]
pub fn get_requests(state: State<'_, Arc<AppState>>) -> Vec<crate::requests::RequestView> {
    let mut waiting = state.requests.waiting(crate::devices::now_ms());
    for one in &mut waiting {
        // The list is read every few seconds; a picture is for the dialog only.
        if let Some(summary) = one.summary.as_object_mut() {
            summary.remove("picture");
        }
    }
    waiting
}

/// The person's no to any waiting request, by id. A yes is given only in the
/// request's own dialog, which shows what is asked: a list that names a
/// request in one line is no place to agree to it.
#[tauri::command]
pub fn answer_request(id: String, approved: bool, app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    if approved {
        return Err("Answer this in the request's own window.".to_string());
    }
    let kind = state
        .requests
        .status(&id, crate::devices::now_ms())
        .map(|v| v.kind)
        .ok_or_else(|| "This request is no longer waiting".to_string())?;
    answer_shown(&app, &state, kind, Some(id), approved)
        .map(|_| ())
        .ok_or_else(|| "This request is no longer waiting".to_string())
}

/// The person types the Vault's password in the window of a request a
/// program made, before its yes counts. True when it is the password; after
/// five that are not, the request is answered no.
#[tauri::command(async)]
pub fn prove_it_is_me(id: String, password: String, app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> Result<bool, String> {
    let gone = || "This request is no longer waiting.".to_string();
    let open = state.vault_config.lock().unwrap().as_ref().map(|config| config.agent_pub_key.clone()).ok_or("Your Vault is locked.")?;
    state.requests.status(&id, crate::devices::now_ms()).filter(|v| v.state == crate::requests::RequestState::Waiting).ok_or_else(gone)?;
    let path = state.vault_path.lock().unwrap().clone();
    let kept = load_vault(&path).map_err(|e| format!("Your Vault could not be read: {e}"))?;
    let right = match decrypt_vault(&kept, &password) {
        Ok(config) => config.agent_pub_key == open,
        Err(crate::vault::VaultError::Decryption) => false,
        Err(e) => return Err(format!("Your Vault could not be read: {e}")),
    };
    if !state.requests.proved(&id, right, crate::devices::now_ms()) {
        if !right {
            // Its window closes with the next line: the message beside it says why.
            use tauri::Emitter;
            let _ = app.emit("proof-refused", ());
        }
        requests_changed(&app);
        return Err(if right { gone() } else { "That was not your Vault's password five times, so this was answered with a no.".to_string() });
    }
    Ok(right)
}

/// Puts on screen whatever waits of every kind. The window asks for this
/// after it has closed a dialog whose request had gone, so the next one
/// behind it is not left without a dialog.
#[tauri::command]
pub fn show_requests_waiting(app: tauri::AppHandle, state: State<'_, Arc<AppState>>) {
    use crate::requests::RequestKind::*;
    for kind in [SignIn, Link, DocumentSign, ProfileUpdate, CellOp, RawSign, Manifest, TeamAccess, SealAccess, SecretUse, SecretSet] {
        show_request_waiting(&app, &state, kind);
    }
}

/// Get info about the current pending auth request (if any).
#[tauri::command]
pub fn get_pending_auth(state: State<'_, Arc<AppState>>) -> Option<serde_json::Value> {
    request_waiting(&state, crate::requests::RequestKind::SignIn)
}

/// Respond to a pending auth request (approve or deny).
#[tauri::command]
pub fn respond_auth_request(
    approved: bool,
    remember: bool,
    id: Option<String>,
    email_first: Option<bool>,
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    if let (Some(id), false, true) = (id.as_ref(), approved, email_first == Some(true)) {
        let mut waiting = EMAIL_FIRST.lock().unwrap();
        waiting.retain(|(_, at)| at.elapsed() < std::time::Duration::from_secs(60));
        waiting.push((id.clone(), std::time::Instant::now()));
    }
    let answered = answer_shown(&app, &state, crate::requests::RequestKind::SignIn, id, approved)
        .and_then(|payload| serde_json::from_value::<AuthRequestInfo>(payload).ok());

    // If user chose to remember and approved, save the origin
    if let Some(info) = answered.as_ref().filter(|info| approved && remember && info.can_remember) {
        let mut newly = None;
        if let Some(ref origin) = info.origin {
            let mut apps = state.approved_apps.lock().unwrap();
            if !apps.contains(origin) {
                apps.push(origin.clone());
                newly = Some(origin.clone());
            }
        }
        state.save_approved_sites();
        if let Some(origin) = newly {
            state.activity.record("site_remembered", format!("Remembered {}", origin), Some("Sign-ins from this site no longer ask".into()), Some(origin), Some(info.app_name.clone()));
        }
    }
    answered.map(|_| ()).ok_or_else(|| "No pending auth request".to_string())
}

/// Sign-ins the person did not refuse: they were sent a link to confirm
/// the email the app asked for, and sign in again after.
static EMAIL_FIRST: Mutex<Vec<(String, std::time::Instant)>> = Mutex::new(Vec::new());

/// Whether that is what became of this request. Several askers can wait on
/// one, so it is not taken off the list by the first.
pub(crate) fn email_comes_first(id: &str) -> bool {
    EMAIL_FIRST.lock().unwrap().iter().any(|(one, _)| one == id)
}

/// The Vault's activity log, newest first.
#[tauri::command]
pub fn get_activity(limit: Option<usize>, state: State<'_, Arc<AppState>>) -> Vec<crate::activity::ActivityEvent> {
    let limit = limit.unwrap_or(500);
    crate::activity_sync::merged(state.activity.recent(limit), limit)
}

/// Get info about the current pending link-identity request (if any).
#[tauri::command]
pub fn get_pending_link_identity(state: State<'_, Arc<AppState>>) -> Option<serde_json::Value> {
    request_waiting(&state, crate::requests::RequestKind::Link)
}

/// The waiting request of a connected app to see the person's teams that use it, if any.
#[tauri::command]
pub fn get_pending_team_access(state: State<'_, Arc<AppState>>) -> Option<serde_json::Value> {
    request_waiting(&state, crate::requests::RequestKind::TeamAccess)
}

/// Answers a connected app's request to see the person's teams that use it.
#[tauri::command]
pub fn respond_team_access_request(approved: bool, id: Option<String>, app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    answer_shown(&app, &state, crate::requests::RequestKind::TeamAccess, id, approved)
        .map(|_| ())
        .ok_or_else(|| "No pending request to see teams".to_string())
}

/// The waiting request of a connected app to seal things for the person, if any.
#[tauri::command]
pub fn get_pending_seal_access(state: State<'_, Arc<AppState>>) -> Option<serde_json::Value> {
    request_waiting(&state, crate::requests::RequestKind::SealAccess)
}

/// Answers a connected app's request to seal things for the person.
#[tauri::command]
pub fn respond_seal_access_request(approved: bool, id: Option<String>, app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    answer_shown(&app, &state, crate::requests::RequestKind::SealAccess, id, approved)
        .map(|_| ())
        .ok_or_else(|| "No pending request to seal".to_string())
}

/// The waiting request to run a program with one of a team's secrets, if any.
#[tauri::command]
pub fn get_pending_secret_use(state: State<'_, Arc<AppState>>) -> Option<serde_json::Value> {
    request_waiting(&state, crate::requests::RequestKind::SecretUse)
}

/// Answers a request to run a program with one of a team's secrets.
#[tauri::command]
pub fn respond_secret_use_request(approved: bool, id: Option<String>, again: Option<bool>, app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    // "Don't ask for an hour" is a yes, noted for the route that asked.
    if approved && again == Some(true) {
        // Noted only for the request this dialog showed, while it waits.
        if let Some(shown) = state.requests.shown(crate::requests::RequestKind::SecretUse, id.as_deref(), crate::devices::now_ms()).filter(|shown| state.requests.may_say_yes(&shown.id)) {
            crate::team_secrets::standing_wish(&shown.id);
        }
    }
    answer_shown(&app, &state, crate::requests::RequestKind::SecretUse, id, approved)
        .map(|_| ())
        .ok_or_else(|| "No pending request to use a secret".to_string())
}

/// The waiting request to supply one of a team's secrets, if any.
#[tauri::command]
pub fn get_pending_secret_set(state: State<'_, Arc<AppState>>) -> Option<serde_json::Value> {
    request_waiting(&state, crate::requests::RequestKind::SecretSet)
}

/// Answers a request to supply one of a team's secrets: with the value
/// the person typed, kept before the program is told; or with none, a no.
/// Which team and which secret come from the request, never from the page.
/// Gives what to say first where another secret has this value: nothing
/// is kept then and the request still waits. The program is not told.
#[tauri::command]
pub async fn respond_secret_set_request(value: Option<String>, file: Option<String>, anyway: Option<bool>, id: Option<String>, app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> Result<Option<String>, String> {
    let kind = crate::requests::RequestKind::SecretSet;
    let gone = || "That request is no longer waiting.".to_string();
    // The field names the request it was shown for; without that, nothing is kept.
    let shown = id.ok_or_else(gone)?;
    // Neither typed nor picked is "not now".
    if value.is_none() && file.is_none() {
        return answer_shown(&app, &state, kind, Some(shown), false).map(|_| None).ok_or_else(gone);
    }
    let kept = async {
        // Which identity was asked, and for which team and secret: as the
        // route wrote them on the request, never as a page says.
        let view = state.requests.status(&shown, crate::devices::now_ms()).filter(|v| v.kind == kind && v.state == crate::requests::RequestState::Waiting).ok_or_else(gone)?;
        let asked = |key: &str| view.summary.get(key).and_then(serde_json::Value::as_str).filter(|said| !said.is_empty()).map(str::to_string);
        let (identity, team, secret) = (asked("identity").ok_or_else(gone)?, asked("team_id").ok_or_else(gone)?, asked("secret").ok_or_else(gone)?);
        if crate::agreements::me(state.inner()).as_deref() != Some(identity.as_str()) {
            return Err("This was asked of another identity. Switch to it, or say not now.".to_string());
        }
        if !state.requests.may_say_yes(&shown) {
            return Err("Type your Vault's password first.".to_string());
        }
        // Only now is anything read: typed, or what the picked file holds.
        let mut bytes = crate::team_secrets::value_given(value, file)?.ok_or_else(gone)?;
        let kept = crate::team_home::secret_given(state.inner(), &team, &secret, &bytes, anyway.unwrap_or(false)).await;
        bytes.iter_mut().for_each(|byte| *byte = 0);
        kept
    }
    .await;
    if let Some(say) = kept? {
        return Ok(Some(say));
    }
    // Kept: the person is told so whatever became of the program that
    // asked (it may have stopped waiting while the value was written).
    {
        use tauri::Emitter;
        let _ = app.emit("agreements-changed", serde_json::json!({}));
    }
    if answer_shown(&app, &state, kind, Some(shown), true).is_none() {
        log::info!("[team secrets] a secret was supplied after the program that asked stopped waiting");
    }
    Ok(None)
}

/// Respond to a pending link-identity request (approve or deny).
#[tauri::command]
pub fn respond_link_identity_request(approved: bool, id: Option<String>, app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    answer_shown(&app, &state, crate::requests::RequestKind::Link, id, approved)
        .map(|_| ())
        .ok_or_else(|| "No pending link-identity request".to_string())
}

/// Respond to a pending document-sign request (approve or deny).
#[tauri::command]
pub fn respond_document_sign_request(approved: bool, id: Option<String>, app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    answer_shown(&app, &state, crate::requests::RequestKind::DocumentSign, id, approved)
        .map(|_| ())
        .ok_or_else(|| "No pending document-sign request".to_string())
}

/// Respond to a pending profile-update approval dialog.
#[tauri::command]
pub fn respond_profile_update_request(approved: bool, id: Option<String>, app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    answer_shown(&app, &state, crate::requests::RequestKind::ProfileUpdate, id, approved)
        .map(|_| ())
        .ok_or_else(|| "No pending profile-update request".to_string())
}

/// Respond to a pending signature-management approval dialog.
#[tauri::command]
pub fn respond_cell_op_request(approved: bool, id: Option<String>, app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    answer_shown(&app, &state, crate::requests::RequestKind::CellOp, id, approved)
        .map(|_| ())
        .ok_or_else(|| "No pending operation request".to_string())
}

/// Respond to a pending generic /sign approval dialog.
#[tauri::command]
pub fn respond_raw_sign_request(approved: bool, id: Option<String>, app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    answer_shown(&app, &state, crate::requests::RequestKind::RawSign, id, approved)
        .map(|_| ())
        .ok_or_else(|| "No pending sign request".to_string())
}

/// Respond to a pending manifest signing dialog (a node manifest or a
/// release manifest).
#[tauri::command]
pub fn respond_manifest_sign_request(approved: bool, id: Option<String>, app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    answer_shown(&app, &state, crate::requests::RequestKind::Manifest, id, approved)
        .map(|_| ())
        .ok_or_else(|| "No pending manifest to sign".to_string())
}

/// Get the pending document-sign request info (for the approval dialog).
#[tauri::command]
pub fn get_pending_document_sign(state: State<'_, Arc<AppState>>) -> Option<serde_json::Value> {
    request_waiting(&state, crate::requests::RequestKind::DocumentSign)
}

/// Get all third-party apps that have been linked via /link-identity.
#[tauri::command]
pub fn get_linked_third_party_apps(
    state: State<'_, Arc<AppState>>,
) -> Vec<LinkedThirdPartyApp> {
    crate::programs::end_unused(&state, crate::ipc_server::unix_now());
    state.linked_third_party_apps.lock().unwrap().clone()
}

/// Get all granted scopes for linked apps (client_id → scopes).
/// Used by the Vault UI to display what data each app can access.
#[tauri::command]
pub fn get_all_linked_app_scopes(
    state: State<'_, Arc<AppState>>,
) -> HashMap<String, Vec<String>> {
    state.linked_app_scopes.lock().unwrap().clone()
}

/// Remove a linked third-party app by its agent public key.
#[tauri::command]
pub fn revoke_linked_third_party_app(
    app_agent_pub_key: String,
    app_handle: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    // Capture client_id before removing the entry so we can purge its scopes.
    let client_id_to_remove = {
        let apps = state.linked_third_party_apps.lock().unwrap();
        apps.iter()
            .find(|a| a.app_agent_pub_key == app_agent_pub_key)
            .and_then(|a| a.client_id.clone())
    };

    let remembered_under = state.linked_third_party_apps.lock().unwrap().iter().find(|a| a.app_agent_pub_key == app_agent_pub_key).map(crate::programs::remembered_under);
    let unlinked_name = {
        let apps = state.linked_third_party_apps.lock().unwrap();
        apps.iter().find(|a| a.app_agent_pub_key == app_agent_pub_key).map(|a| (a.app_name.clone(), a.program.as_ref().map(|p| p.name.clone())))
    };
    match unlinked_name {
        Some((_, Some(program))) => state.activity.record("program_removed", format!("Removed {program}"), None, None, Some(program)),
        Some((name, None)) => state.activity.record("app_unlinked", format!("Unlinked {}", name), None, None, Some(name)),
        None => {}
    }
    {
        let mut apps = state.linked_third_party_apps.lock().unwrap();
        let before = apps.len();
        apps.retain(|a| a.app_agent_pub_key != app_agent_pub_key);
        if apps.len() == before {
            // Already gone, such as when it was disconnected on another device.
            return Ok(());
        }
    }
    // A standing yes to run without asking goes with the connection, once
    // it is gone: none can be added after.
    if let Some(asker) = remembered_under {
        crate::team_secrets::standing_stop_from(&asker);
    }
    state.save_linked_apps();
    // What it had waiting for the person goes with it.
    if state.requests.decline_from(&app_agent_pub_key, crate::devices::now_ms()) > 0 {
        requests_changed(&app_handle);
    }

    // The permissions and the email go with the app's last connection.
    let another = |cid: &String| state.linked_third_party_apps.lock().unwrap().iter().any(|a| a.client_id.as_ref() == Some(cid));
    if let Some(cid) = client_id_to_remove.filter(|cid| !another(cid)) {
        state.linked_app_scopes.lock().unwrap().remove(&cid);
        state.save_linked_app_scopes();
        revoke_email_grant(state.inner(), &cid);
    }

    Ok(())
}

/// Pause a program, or let it ask again. While it is paused it is told so,
/// and nothing it asks for reaches the person.
#[tauri::command]
pub fn pause_program(key: String, paused: bool, app_handle: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let name = {
        let mut apps = state.linked_third_party_apps.lock().unwrap();
        let program = apps.iter_mut().find(|a| a.app_agent_pub_key == key).and_then(|a| a.program.as_mut()).ok_or("It is no longer connected.")?;
        program.paused = paused;
        program.name.clone()
    };
    state.save_linked_apps();
    state.activity.record(if paused { "program_paused" } else { "program_resumed" }, format!("{} {name}", if paused { "Paused" } else { "Resumed" }), None, None, Some(name));
    if paused {
        state.requests.decline_from(&key, crate::devices::now_ms());
        requests_changed(&app_handle);
    }
    Ok(())
}

/// Forget an app's email grant locally and, best effort, on the server
/// (the server row is what /oauth/userinfo serves).
pub(crate) fn revoke_email_grant(state: &Arc<AppState>, client_id: &str) {
    let removed = state.email_grants.lock().unwrap().remove(client_id);
    let Some(grant) = removed else {
        return;
    };
    state.save_email_grants();
    // Owed until Flowsta has it too: its own copy is what a website reads.
    owe_email_stop(&state.identity_root(), client_id, true);
    state.activity.record("email_unshared", format!("Stopped sharing your email with {}", grant.app_name), None, None, Some(grant.app_name.clone()));
    let st = state.clone();
    let cid = client_id.to_string();
    tauri::async_runtime::spawn(async move {
        stop_email_on_server(&st, &cid).await;
    });
}

/// The apps Flowsta is still to be told no longer get the email address.
fn email_stops_owed(root: &std::path::Path) -> Vec<String> {
    crate::at_rest::read(root, crate::paths::EMAIL_STOPS_OWED)
}

fn owe_email_stop(root: &std::path::Path, client_id: &str, owed: bool) {
    // One change to the file at a time: several can be stopped at once.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut list = email_stops_owed(root);
    let had = list.iter().any(|c| c == client_id);
    if had == owed {
        return;
    }
    list.retain(|c| c != client_id);
    if owed {
        list.push(client_id.to_string());
    }
    if let Err(e) = crate::at_rest::write(root, crate::paths::EMAIL_STOPS_OWED, &list) {
        log::warn!("which apps to stop sharing the email with was not kept: {}", e);
    }
}

async fn stop_email_on_server(state: &Arc<AppState>, client_id: &str) {
    let root = state.identity_root();
    // Shared again in the meantime: there is nothing to stop.
    if state.email_grants.lock().unwrap().contains_key(client_id) {
        owe_email_stop(&root, client_id, false);
        return;
    }
    match file_email_grant_on_server(state, client_id, true).await {
        Ok(()) if state.identity_root() == root => owe_email_stop(&root, client_id, false),
        Ok(()) => {}
        // An account whose email Flowsta holds itself has no copy filed here to take back.
        Err(e) if e == "not device-hosted" => owe_email_stop(&root, client_id, false),
        Err(e) => log::warn!("Flowsta was not told yet to stop sharing the email with {}: {}", crate::logged::mark(&client_id), e),
    }
}

/// Record that the user allowed `client_id` to receive their email, then
/// file it with the server (signed by the device key). Local first: the
/// grant stands offline for Holochain apps reading /status; `synced` flips
/// once the server confirms.
pub(crate) async fn record_email_grant(state: &Arc<AppState>, client_id: &str, app_name: &str) {
    {
        let mut grants = state.email_grants.lock().unwrap();
        grants.insert(
            client_id.to_string(),
            EmailGrant { app_name: app_name.to_string(), granted_at: crate::ipc_server::unix_now() as i64, synced: false },
        );
    }
    state.save_email_grants();
    owe_email_stop(&state.identity_root(), client_id, false);
    state.activity.record("email_shared", format!("Shared your email with {}", app_name), Some("Only this app; revoke it any time in Connections".into()), None, Some(app_name.to_string()));
    match file_email_grant_on_server(state, client_id, false).await {
        Ok(()) => {
            if let Some(g) = state.email_grants.lock().unwrap().get_mut(client_id) {
                g.synced = true;
            }
            state.save_email_grants();
        }
        Err(e) => log::warn!("email grant for {} not yet filed with the server: {}", crate::logged::mark(&client_id), e),
    }
}

/// Tell Flowsta what it could not be told at the time: grants made and
/// sharing stopped while it was out of reach.
pub(crate) async fn sync_unsynced_email_grants(state: &Arc<AppState>) {
    for client_id in email_stops_owed(&state.identity_root()) {
        stop_email_on_server(state, &client_id).await;
    }
    let pending: Vec<String> = state
        .email_grants
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, g)| !g.synced)
        .map(|(cid, _)| cid.clone())
        .collect();
    for cid in pending {
        if file_email_grant_on_server(state, &cid, false).await.is_ok() {
            if let Some(g) = state.email_grants.lock().unwrap().get_mut(&cid) {
                g.synced = true;
            }
            state.save_email_grants();
        }
    }
}

/// POST (or DELETE) /auth/email-grant with a device signature over
/// `flowsta-email-grant[-revoke]:v1:{client_id}:{sha256(email)}:{ts}`.
async fn file_email_grant_on_server(state: &Arc<AppState>, client_id: &str, revoke: bool) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    let (seed, agent_b64, email) = {
        let config = state.vault_config.lock().unwrap();
        let cfg = config.as_ref().ok_or("Vault is locked")?;
        if cfg.hosting_model.as_deref() != Some("device-hosted") {
            return Err("not device-hosted".into());
        }
        let seed_vec = cfg.device_seed.clone().ok_or("No device seed")?;
        let mut seed = [0u8; 32];
        if seed_vec.len() != 32 {
            return Err("Invalid device seed length".into());
        }
        seed.copy_from_slice(&seed_vec);
        (
            seed,
            cfg.agent_pub_key_raw_b64.clone().ok_or("No raw agent key")?,
            cfg.web_email.clone().ok_or("No email in vault")?,
        )
    };
    let email_hash = hex::encode(Sha256::digest(email.to_lowercase().as_bytes()));
    let ts = crate::ipc_server::unix_now() as i64;
    let prefix = if revoke { "flowsta-email-grant-revoke:v1:" } else { "flowsta-email-grant:v1:" };
    let canonical = format!("{}{}:{}:{}", prefix, client_id, email_hash, ts);
    let signature = crate::key_derivation::base64_standard_encode(
        &crate::key_derivation::sign_with_device_seed(&seed, canonical.as_bytes()),
    );
    let api_url = option_env!("FLOWSTA_API_URL").unwrap_or("https://auth-api.flowsta.com");
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let url = format!("{}/auth/email-grant", api_url.trim_end_matches('/'));
    let body = serde_json::json!({
        "client_id": client_id,
        "agent_pub_key": agent_b64,
        "email": email,
        "timestamp": ts,
        "signature": signature,
    });
    let req = if revoke { client.delete(&url) } else { client.post(&url) };
    let resp = req.json(&body).send().await.map_err(|e| format!("api_unreachable: {}", e))?;
    let status = resp.status();
    if status.is_success() {
        return Ok(());
    }
    let data: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
    let code = if status.as_u16() == 429 {
        "rate_limited"
    } else {
        data.get("error").and_then(|v| v.as_str()).unwrap_or("email_grant_failed")
    };
    Err(format!("{} [{}]", code, status.as_u16()))
}

/// Apps the user has allowed to receive their email (client_id → grant).
#[tauri::command]
pub fn get_email_grants(state: State<'_, Arc<AppState>>) -> HashMap<String, EmailGrant> {
    // Older grants were labelled with the requesting page's own name; show
    // the registered name whenever the app is known here.
    let verified = state.verified_apps.lock().unwrap();
    let mut grants = state.email_grants.lock().unwrap().clone();
    for (cid, g) in grants.iter_mut() {
        if let Some(app) = verified.get(cid) {
            g.app_name = app.name.clone();
        }
    }
    grants
}

/// Stop sharing the email with one app (Connections).
#[tauri::command]
pub fn revoke_email_grant_command(client_id: String, state: State<'_, Arc<AppState>>) {
    revoke_email_grant(state.inner(), &client_id);
}

/// Toggle whether a connected site is trusted (auto-approved for /authenticate).
#[tauri::command]
pub fn toggle_site_trust(
    origin: String,
    trusted: bool,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    {
        let mut apps = state.approved_apps.lock().unwrap();
        if trusted {
            if !apps.contains(&origin) && !crate::ipc_server::hides_its_address(&origin) {
                apps.push(origin);
            }
        } else {
            apps.retain(|o| o != &origin);
        }
    }
    // Remembered sites persist (approved-sites.json) - so must a revoke,
    // or the site comes back at the next launch.
    state.save_approved_sites();
    Ok(())
}

/// Get the list of auto-approved app origins.
#[tauri::command]
pub fn get_approved_apps(
    state: State<'_, Arc<AppState>>,
) -> Vec<String> {
    state.approved_apps.lock().unwrap().clone()
}

/// Remove an origin from the auto-approved list.
#[tauri::command]
pub fn revoke_approved_app(
    origin: String,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    {
        let mut apps = state.approved_apps.lock().unwrap();
        let before = apps.len();
        apps.retain(|o| o != &origin);
        if apps.len() != before {
            state.activity.record("site_forgotten", format!("Forgot {}", origin), Some("Sign-ins from this site ask again".into()), Some(origin.clone()), None);
        }
    }
    state.save_approved_sites();
    Ok(())
}

// ── Backup commands ────────────────────────────────────────────────

/// Get backup stats for all apps (for Your Data page).
#[tauri::command(async)]
pub fn get_backup_stats(
    state: State<'_, Arc<AppState>>,
) -> crate::backup::BackupStats {
    crate::backup::get_backup_stats(&state.identity_root())
}

/// Delete all backups for a specific app.
#[tauri::command]
pub fn delete_app_backup(
    client_id: String,
    state: State<'_, Arc<AppState>>,
) -> Result<usize, String> {
    crate::backup::delete_app_backups(&state.identity_root(), &client_id)
}

/// Progress event for the Your Data page's long operations (export/import).
/// `current`/`total` are set when the stage has countable units; a stage
/// without them renders as indeterminate. `can_skip` marks a stage the user
/// may cut short (the signature wait - see `export_skip_signatures`).
#[derive(Clone, serde::Serialize)]
struct YourDataProgress {
    op: &'static str, // "export" | "import"
    stage: String,
    current: Option<usize>,
    total: Option<usize>,
    can_skip: bool,
}

/// Wait until the conductor is ready, narrating the wait over the given
/// progress op. Right after a restore the wizard offers the import while
/// the conductor is still starting; the old path failed at once with
/// "Could not read current records: Conductor not running" (field, 2026-09-28).
async fn wait_for_conductor_ready(
    state: &Arc<AppState>,
    app_handle: &tauri::AppHandle,
    op: &'static str,
    timeout: std::time::Duration,
) -> Result<(), String> {
    let start = std::time::Instant::now();
    let mut narrated = false;
    loop {
        let status = state.conductor_status.lock().unwrap().clone();
        match status {
            ConductorStatus::Ready { .. } => return Ok(()),
            ConductorStatus::Error { message } => {
                return Err(format!("Your Vault could not finish starting up: {}", message));
            }
            _ => {}
        }
        if start.elapsed() > timeout {
            return Err("Your Vault is still starting up. Give it a moment and try the import again.".into());
        }
        if !narrated {
            emit_your_data_progress(
                app_handle,
                op,
                "Your Vault is still starting. The first time takes a few minutes".into(),
                None,
                None,
            );
            narrated = true;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
}

fn emit_your_data_progress(
    app_handle: &tauri::AppHandle,
    op: &'static str,
    stage: String,
    current: Option<usize>,
    total: Option<usize>,
) {
    let _ = app_handle.emit(
        "your-data-progress",
        YourDataProgress { op, stage, current, total, can_skip: false },
    );
}

/// Per-attempt bound on the live signature query - keeps the wait loop
/// responsive so a hanging fetch can't block the user's skip for long.
const EXPORT_SIGNATURES_TIMEOUT_SECS: u64 = 30;
/// Outer cap on waiting for signatures. A complete export is the default -
/// signatures are part of the user's data - but a cold conductor can take
/// minutes to warm up, so the user gets a visible reason, a skip button,
/// and this ceiling. Signatures re-sync from the network on their own.
const EXPORT_SIGNATURES_MAX_WAIT_SECS: u64 = 600;
/// Retry pause between signature attempts while waiting for warmup.
const EXPORT_SIGNATURES_RETRY_SECS: u64 = 5;

/// Skip signal for the export's signature wait ("Finish without signatures").
static EXPORT_SKIP_SIGNATURES: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
fn export_skip_notify() -> &'static tokio::sync::Notify {
    static NOTIFY: std::sync::OnceLock<tokio::sync::Notify> = std::sync::OnceLock::new();
    NOTIFY.get_or_init(tokio::sync::Notify::new)
}

/// Called by the "Finish without signatures" button while an export is
/// waiting for the signature fetch.
#[tauri::command]
pub fn export_skip_signatures() {
    EXPORT_SKIP_SIGNATURES.store(true, std::sync::atomic::Ordering::SeqCst);
    export_skip_notify().notify_waiters();
}

/// Fetch signatures for the export: wait by default (complete export),
/// skip by explicit user choice, hard ceiling as the backstop. Emits the
/// waiting stage with `can_skip` so the UI can offer the button.
async fn export_fetch_signatures_waiting(
    state: &Arc<AppState>,
    app_handle: &tauri::AppHandle,
) -> Option<Vec<serde_json::Value>> {
    use std::sync::atomic::Ordering;
    EXPORT_SKIP_SIGNATURES.store(false, Ordering::SeqCst);
    let started = std::time::Instant::now();
    let mut first_attempt = true;

    loop {
        if EXPORT_SKIP_SIGNATURES.load(Ordering::SeqCst) {
            log::info!("export: user chose to finish without signatures");
            return None;
        }
        if started.elapsed().as_secs() > EXPORT_SIGNATURES_MAX_WAIT_SECS {
            log::warn!(
                "export: signature fetch still failing after {}s - exporting without",
                EXPORT_SIGNATURES_MAX_WAIT_SECS
            );
            return None;
        }
        let stage = if first_attempt {
            "Getting your signatures from the network".to_string()
        } else {
            "Still getting your signatures. This can take a few minutes after your Vault starts".to_string()
        };
        let _ = app_handle.emit(
            "your-data-progress",
            YourDataProgress {
                op: "export",
                stage,
                current: None,
                total: None,
                can_skip: true,
            },
        );

        let attempt = tokio::time::timeout(
            std::time::Duration::from_secs(EXPORT_SIGNATURES_TIMEOUT_SECS),
            get_my_signatures_inner(state),
        );
        tokio::select! {
            result = attempt => match result {
                Ok(Ok(sigs)) => return Some(sigs),
                Ok(Err(e)) => {
                    log::info!("export: signature fetch not ready yet ({}), retrying", e);
                }
                Err(_) => {
                    log::info!("export: signature fetch attempt timed out, retrying");
                }
            },
            _ = export_skip_notify().notified() => {
                log::info!("export: user chose to finish without signatures");
                return None;
            }
        }
        first_attempt = false;

        // Pause between attempts, still responsive to the skip button.
        tokio::select! {
            _ = tokio::time::sleep(std::time::Duration::from_secs(EXPORT_SIGNATURES_RETRY_SECS)) => {}
            _ = export_skip_notify().notified() => {
                log::info!("export: user chose to finish without signatures");
                return None;
            }
        }
    }
}

/// How long the export waits for the private records, which start a moment
/// after the Vault opens.
const EXPORT_RECORDS_MAX_WAIT_SECS: u64 = 180;

/// The private records for the export. Finishing without signatures is not
/// finishing without these: they may be nowhere else, so they are waited for
/// on their own. None once they could not be read in time.
async fn export_private_records_waiting(state: &Arc<AppState>, app_handle: &tauri::AppHandle) -> Option<Vec<serde_json::Value>> {
    let started = std::time::Instant::now();
    loop {
        let why = match tokio::time::timeout(std::time::Duration::from_secs(60), crate::sealed::sealed_export_records(state)).await {
            Ok(Ok(records)) => return Some(records),
            Ok(Err(why)) => why,
            Err(_) => "not read in a minute".to_string(),
        };
        let locked = state.vault_config.lock().unwrap().is_none();
        if locked || started.elapsed().as_secs() >= EXPORT_RECORDS_MAX_WAIT_SECS {
            log::warn!("export: the private records were not read: {}", why);
            return None;
        }
        log::info!("export: the private records are not ready yet ({}), trying again", why);
        emit_your_data_progress(app_handle, "export", "Waiting for your private data. This can take a minute after your Vault opens".into(), None, None);
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
}

/// Export all vault data straight to `path`, narrating progress via
/// `your-data-progress` events. The payload never crosses IPC to the
/// webview (a large export used to make the round trip TWICE and get
/// pretty-printed on the UI thread before the save dialog even appeared).
/// Returns small stats for the success message.
#[tauri::command]
pub async fn export_all_data_to_file(
    state: State<'_, Arc<AppState>>,
    app_handle: tauri::AppHandle,
    path: String,
) -> Result<serde_json::Value, String> {
    let signatures = export_fetch_signatures_waiting(state.inner(), &app_handle).await;
    let signatures_included = signatures.is_some();

    emit_your_data_progress(
        &app_handle,
        "export",
        "Adding your private data".into(),
        None,
        None,
    );
    let sealed = export_private_records_waiting(state.inner(), &app_handle).await;
    let records_included = sealed.is_some();
    let sealed_count = sealed.as_ref().map(|v| v.len()).unwrap_or(0);

    let (export, saves_left_out) = crate::backup::export_all_data_with_progress(
        &state,
        signatures,
        sealed,
        |current, total, app_name| {
            emit_your_data_progress(
                &app_handle,
                "export",
                format!("Adding what {} saved", app_name),
                Some(current),
                Some(total),
            );
        },
    )?;

    emit_your_data_progress(&app_handle, "export", "Writing the file".into(), None, None);
    let content = serde_json::to_string_pretty(&export)
        .map_err(|e| format!("Failed to serialize export: {}", e))?;
    let bytes = content.len();
    std::fs::write(&path, &content).map_err(|e| format!("Failed to write file: {}", e))?;
    // Only a file with all of it moves the date of the last export: the
    // date is what a person goes by before they erase a device. Signatures
    // are on the network either way.
    if records_included && saves_left_out == 0 {
        let at = crate::ipc_server::unix_now();
        if let Err(e) = crate::vault::write_atomic(&crate::paths::last_export_path(&state.identity_root()), at.to_string().as_bytes()) {
            log::warn!("the date of the export was not kept: {}", e);
        }
        state.activity.record("exported", "Exported everything", (!signatures_included).then(|| "Without your signatures".to_string()), None, None);
    } else {
        state.activity.record("exported_part", "Exported what could be read", Some(if records_included { "Some saves could not be opened" } else { "Without your private data" }.to_string()), None, None);
    }

    Ok(serde_json::json!({
        "bytes": bytes,
        "signatures_included": signatures_included,
        // False when the private records could not be read just then: the
        // person is told, since a file without them looks the same.
        "records_included": records_included,
        // Saves that did not open, and so are not in the file.
        "saves_left_out": saves_left_out,
        "sealed_records": sealed_count,
    }))
}

/// When everything was last exported from this device, in unix seconds.
#[tauri::command]
pub fn last_export(state: State<'_, Arc<AppState>>) -> Option<u64> {
    std::fs::read_to_string(crate::paths::last_export_path(&state.identity_root())).ok()?.trim().parse().ok()
}

/// Export (decrypt) one app's backup straight to `path` - the file-writing
/// sibling of `export_single_backup`, so the save dialog can come first and
/// the payload never crosses IPC. Returns `{ bytes }`.
#[tauri::command(async)]
pub fn export_single_backup_to_file(
    client_id: String,
    label: Option<String>,
    path: String,
    state: State<'_, Arc<AppState>>,
) -> Result<serde_json::Value, String> {
    let export = export_single_backup(client_id, label, state)?;
    let content = serde_json::to_string_pretty(&export)
        .map_err(|e| format!("Failed to serialize export: {}", e))?;
    let bytes = content.len();
    std::fs::write(&path, &content).map_err(|e| format!("Failed to write file: {}", e))?;
    Ok(serde_json::json!({ "bytes": bytes }))
}

/// Export all vault data (identity + backups + signatures) as JSON.
/// CAL-compliant export: everything needed to recreate the user's identity,
/// data, and signature history independently.
#[tauri::command]
pub async fn export_all_data(
    state: State<'_, Arc<AppState>>,
    app_handle: tauri::AppHandle,
) -> Result<serde_json::Value, String> {
    // Fetch the user's Sign It signatures from the local signing DNAs.
    // Non-fatal if it fails - export without signatures rather than blocking.
    let signatures = match get_my_signatures(state.clone(), app_handle).await {
        Ok(sigs) => Some(sigs),
        Err(e) => {
            log::warn!("export_all_data: failed to fetch signatures: {}", e);
            None
        }
    };
    // Sealed private records - the canonical private data, decrypted for
    // the export (they live only on this device). Non-fatal on failure.
    let sealed = match crate::sealed::sealed_export_records(state.inner()).await {
        Ok(records) => Some(records),
        Err(e) => {
            log::warn!("export_all_data: failed to list sealed records: {}", e);
            None
        }
    };
    crate::backup::export_all_data(&state, signatures, sealed)
}

/// Import a previously-exported vault file after a recovery-phrase
/// restore: re-store the sealed private records and app backups. Keys,
/// identity, signatures and server mirrors are NOT imported - the phrase
/// owns identity, the DHT gossips signatures back, the server owns its
/// mirrors. Idempotent: re-running skips records already present.
#[tauri::command]
pub async fn import_vault_export(
    state: State<'_, Arc<AppState>>,
    app_handle: tauri::AppHandle,
    path: String,
    overwrite: Option<bool>,
    api_url: Option<String>,
) -> Result<serde_json::Value, String> {
    let overwrite = overwrite.unwrap_or(false);
    emit_your_data_progress(&app_handle, "import", "Reading the file".into(), None, None);
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| format!("Could not read the export file: {}", e))?;
    let export: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|_| "That file is not a valid Flowsta export".to_string())?;

    // Identity gate - never import one person's data into another's vault.
    let my_agent = {
        let cfg = state.vault_config.lock().unwrap();
        cfg.as_ref().ok_or("Vault is locked")?.agent_pub_key.clone()
    };
    let export_agent = export
        .get("you")
        .and_then(|y| y.get("agent_pub_key"))
        .and_then(|v| v.as_str())
        .ok_or("That file is not a valid Flowsta export")?;
    if export_agent != my_agent {
        return Err(format!(
            "This export belongs to a different identity ({}…) than this vault ({}…). Restore the matching recovery phrase first.",
            &export_agent.chars().take(12).collect::<String>(),
            &my_agent.chars().take(12).collect::<String>(),
        ));
    }

    // ── Single-app export? ──────────────────────────────────────────
    // A per-app Export (app + backup blocks, none of the full-export
    // sections) restores just that app's backup. Without this branch the
    // walk below found nothing and reported "everything already here" -
    // untrue and misleading for this file type.
    let is_single_app = export.get("app").is_some()
        && export.get("backup").is_some()
        && export.get("app_data").is_none()
        && export.get("sealed_records").is_none();
    if is_single_app {
        wait_for_conductor_ready(state.inner(), &app_handle, "import", std::time::Duration::from_secs(180)).await?;
        emit_your_data_progress(
            &app_handle,
            "import",
            "Adding what is missing here".into(),
            None,
            None,
        );
        let client_id = export["app"]["client_id"]
            .as_str()
            .ok_or("That file is not a valid Flowsta export")?;
        let app_name = export["app"]["name"].as_str().unwrap_or(client_id);
        let backup = &export["backup"];
        let raw_b64 = backup
            .get("restore_base64")
            .and_then(|v| v.as_str())
            .ok_or(
                "That file is from an older Vault and cannot be brought back. You can still read it. \
                 Use a file with everything in it, or export this save again.",
            )?;
        let bytes = base64_standard_decode(raw_b64)
            .map_err(|_| "The save in that file is damaged".to_string())?;
        let label = backup.get("label").and_then(|v| v.as_str());
        let content_type = backup.get("content_type").and_then(|v| v.as_str());

        let existing_labels: std::collections::HashSet<String> =
            crate::backup::list_app_backups(&state.identity_root(), client_id)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|m| m.label)
                .collect();
        // The skip is a pure label-name comparison (no content check), so a
        // small stub under the same label shadows the real object forever -
        // `overwrite` is the explicit way out.
        let already_here =
            !overwrite && label.map(|l| existing_labels.contains(l)).unwrap_or(false);
        let (backups_restored, backups_skipped) = if already_here {
            (0, 1)
        } else {
            crate::backup::restore_backup(
                state.inner(),
                client_id,
                app_name,
                label,
                &bytes,
                content_type,
                backup.get("saved_at").and_then(|v| v.as_i64()),
                backup.get("team").and_then(|v| v.as_str()),
            )
            .map_err(|e| format!("Could not restore the backup: {}", e))?;
            (1, 0)
        };
        log::info!(
            "[import] single-app export for {}: restored {} (skipped {})",
            crate::logged::mark(client_id), backups_restored, backups_skipped
        );
        return Ok(serde_json::json!({
            "sealed_restored": 0,
            "sealed_skipped": 0,
            "backups_restored": backups_restored,
            "backups_skipped": backups_skipped,
            "backups_failed": 0,
            "backups_unsupported": 0,
        }));
    }

    // ── Sealed records ──────────────────────────────────────────────
    // A record is stored only when it is newer than the version of it this
    // device holds (by logical id; a record from before ids existed is
    // matched on its type and creation time). Re-running is a no-op, an
    // older export never replaces newer data, and a deletion in the export
    // is kept.
    wait_for_conductor_ready(state.inner(), &app_handle, "import", std::time::Duration::from_secs(180)).await?;
    let mut held = crate::sealed::sealed_held(state.inner())
        .await
        .map_err(|e| format!("Could not read current records: {}", e))?;

    let records = export
        .get("sealed_records")
        .and_then(|s| s.get("records"))
        .and_then(|r| r.as_array())
        .cloned()
        .unwrap_or_default();

    let mut sealed_restored = 0usize;
    let mut sealed_skipped = 0usize;
    let _guard = state.commit_serial.lock().await;
    let sealed_total = records.len();
    for (rec_index, rec) in records.iter().enumerate() {
        emit_your_data_progress(
            &app_handle,
            "import",
            "Adding what is missing here".into(),
            Some(rec_index + 1),
            Some(sealed_total),
        );
        let entry_type = rec.get("entry_type").and_then(|v| v.as_str()).unwrap_or("").to_string();
        match crate::sealed::import_decision(&held, rec) {
            crate::sealed::ImportDecision::Skip => {
                if !entry_type.is_empty() {
                    sealed_skipped += 1;
                }
            }
            crate::sealed::ImportDecision::Store { spec, supersedes } => {
                let id = spec.id.clone().unwrap_or_default();
                let payload_time = spec.updated_at.unwrap_or(spec.created_at);
                let (created_at, deleted) = (spec.created_at, spec.deleted);
                let stored = crate::sealed::sealed_store_spec(
                    state.inner(),
                    spec,
                    supersedes
                        .filter(|h| h.len() == 39)
                        .map(holochain_types::prelude::ActionHash::from_raw_39),
                )
                .await
                .map_err(|e| format!("Failed to restore a {} record: {}", entry_type, e))?;
                // The same record twice in one file is stored once.
                held.insert(
                    id.clone(),
                    crate::sealed::StoredVersion {
                        action_hash: hex::decode(&stored).unwrap_or_default(),
                        payload: crate::sealed::SealedPayload {
                            v: crate::sealed::SEALED_PAYLOAD_V2,
                            entry_type: entry_type.clone(),
                            created_at,
                            body: Vec::new(),
                            refs: Vec::new(),
                            id: Some(id),
                            updated_at: Some(payload_time),
                            device: None,
                            deleted,
                        },
                    },
                );
                sealed_restored += 1;
            }
        }
    }
    drop(_guard);

    // ── App backups ─────────────────────────────────────────────────
    // Re-save each snapshot's raw bytes verbatim (re-encrypted under this
    // device's backup key - identical, since the seed is re-derived from
    // the same phrase). Apps then self-restore via their own flow.
    let mut backups_restored = 0usize;
    let mut backups_skipped = 0usize;
    // Failures are counted and reported, never silently dropped: an import
    // where every snapshot fails (disk full, oversized objects) used to
    // report the same numbers as "everything already here".
    let mut backups_failed = 0usize;
    let mut backups_unsupported = 0usize; // older exports without restore bytes
    let mut first_failure: Option<String> = None;
    if let Some(apps) = export
        .get("app_data")
        .and_then(|a| a.get("apps"))
        .and_then(|a| a.as_array())
    {
        let apps_total = apps.len();
        for (app_index, app) in apps.iter().enumerate() {
            let client_id = app.get("client_id").and_then(|v| v.as_str()).unwrap_or("");
            let app_name = app.get("app_name").and_then(|v| v.as_str()).unwrap_or(client_id);
            emit_your_data_progress(
                &app_handle,
                "import",
                format!("Adding what {} saved", app_name),
                Some(app_index + 1),
                Some(apps_total),
            );
            if client_id.is_empty() {
                continue;
            }
            // Labels already present stay untouched - same-label saves
            // overwrite, so without this a re-run reports phantom restores.
            // Name-only comparison: a stub under a real label shadows the
            // export's copy, so `overwrite` explicitly replaces collisions.
            let existing_labels: std::collections::HashSet<String> =
                crate::backup::list_app_backups(&state.identity_root(), client_id)
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|m| m.label)
                    .collect();
            if let Some(snaps) = app.get("snapshots").and_then(|s| s.as_array()) {
                for snap in snaps {
                    let raw_b64 = match snap.get("restore_base64").and_then(|v| v.as_str()) {
                        Some(b) => b,
                        None => {
                            backups_unsupported += 1;
                            continue;
                        }
                    };
                    let label = snap.get("label").and_then(|v| v.as_str());
                    if !overwrite {
                        if let Some(l) = label {
                            if existing_labels.contains(l) {
                                backups_skipped += 1;
                                continue;
                            }
                        }
                    }
                    let bytes = match base64_standard_decode(raw_b64) {
                        Ok(b) => b,
                        Err(_) => {
                            backups_failed += 1;
                            first_failure.get_or_insert_with(|| {
                                format!("a save of {} is damaged in the file", app_name)
                            });
                            continue;
                        }
                    };
                    let content_type = snap.get("content_type").and_then(|v| v.as_str());
                    match crate::backup::restore_backup(
                        state.inner(),
                        client_id,
                        app_name,
                        label,
                        &bytes,
                        content_type,
                        snap.get("saved_at").and_then(|v| v.as_i64()),
                        snap.get("team").and_then(|v| v.as_str()),
                    ) {
                        Ok(_) => backups_restored += 1,
                        Err(e) => {
                            backups_failed += 1;
                            first_failure
                                .get_or_insert_with(|| format!("{}: {}", app_name, e));
                        }
                    }
                }
            }
        }
    }

    // The copies of other devices' backups the exporting device kept.
    if let Some(other_devices) = export
        .get("app_data")
        .and_then(|a| a.get("other_devices"))
        .and_then(|a| a.as_array())
    {
        let my_install = crate::paths::install_id(&state.data_dir).unwrap_or_default();
        let copies = crate::backup_sync::import_copies(state.inner(), other_devices, &my_install, overwrite);
        log::info!("[import] other devices' backups: {:?}", copies);
        backups_restored += copies.restored;
        backups_skipped += copies.skipped;
        backups_failed += copies.failed;
    }

    log::info!(
        "[import] sealed restored {} (skipped {}), backups restored {} (skipped {}, failed {}, unsupported {})",
        sealed_restored,
        sealed_skipped,
        backups_restored,
        backups_skipped,
        backups_failed,
        backups_unsupported
    );
    // A completed import answers the restore-or-fresh question (only when
    // it actually restored or confirmed everything present - a total
    // failure must keep holding app writes).
    if backups_failed == 0 {
        clear_restore_choice(&state.identity_root());
    }

    // ── Account email ───────────────────────────────────────────────
    // A phrase restore leaves the vault without its email (Flowsta keeps
    // only a hash), so the "Add the email you registered with" card came
    // back even after an import. The full export carries the address the
    // vault held when it was taken; confirm it against the account exactly
    // as that card does - the server stays the authority, a stale address
    // is refused and never stored, and being offline just leaves the card.
    let email_status =
        restore_email_from_export(state.inner(), &app_handle, &export, api_url.as_deref()).await;

    Ok(serde_json::json!({
        "sealed_restored": sealed_restored,
        "sealed_skipped": sealed_skipped,
        "backups_restored": backups_restored,
        "backups_skipped": backups_skipped,
        "backups_failed": backups_failed,
        "backups_unsupported": backups_unsupported,
        "first_failure": first_failure,
        "email_status": email_status,
    }))
}

/// The account email a full export carries (`you.email`), if any. Single-app
/// exports and pre-1.3.0 files have none.
pub(crate) fn export_email(export: &serde_json::Value) -> Option<String> {
    export
        .get("you")
        .and_then(|y| y.get("email"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

/// Outcome of putting the export's email back: `absent` (the file has
/// none), `already_set` (this vault has one), `restored` (confirmed and
/// stored), `mismatch` (the account no longer uses that address - nothing
/// stored) or `unreachable` (no API URL or Flowsta could not be reached -
/// the Overview card stays and the person can add it later).
async fn restore_email_from_export(
    state: &Arc<AppState>,
    app_handle: &tauri::AppHandle,
    export: &serde_json::Value,
    api_url: Option<&str>,
) -> &'static str {
    let Some(email) = export_email(export) else { return "absent" };
    let has_email = state
        .vault_config
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|c| c.web_email.clone())
        .is_some();
    if has_email {
        return "already_set";
    }
    let Some(api_url) = api_url else { return "unreachable" };
    emit_your_data_progress(
        app_handle,
        "import",
        "Confirming your email address with Flowsta".into(),
        None,
        None,
    );
    match confirm_account_email_inner(state, api_url, &email).await {
        Ok(_) => {
            log::info!("[import] account email restored from the export");
            "restored"
        }
        Err(e) if e == "email_mismatch" => {
            log::warn!("[import] the export's email no longer matches the account - not stored");
            "mismatch"
        }
        Err(e) => {
            log::warn!("[import] could not confirm the export's email ({}) - add it later", e);
            "unreachable"
        }
    }
}

#[cfg(test)]
mod import_email_tests {
    use super::export_email;
    #[test]
    fn full_export_email_is_read_and_trimmed() {
        let e = serde_json::json!({ "you": { "email": "  Person@Example.com " } });
        assert_eq!(export_email(&e).as_deref(), Some("Person@Example.com"));
    }
    #[test]
    fn missing_null_or_blank_email_reads_as_absent() {
        assert_eq!(export_email(&serde_json::json!({ "you": {} })), None);
        assert_eq!(export_email(&serde_json::json!({ "you": { "email": null } })), None);
        assert_eq!(export_email(&serde_json::json!({ "you": { "email": "  " } })), None);
        assert_eq!(export_email(&serde_json::json!({ "app": {}, "backup": {} })), None);
    }
}

/// List individual backup metadata for a specific app.
#[tauri::command(async)]
pub fn list_app_backup_details(
    client_id: String,
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<crate::backup::BackupMeta>, String> {
    crate::backup::list_app_backups(&state.identity_root(), &client_id)
}

/// Export (decrypt) a single app's backup, packaged to help the user
/// exercise their CAL §4.2.1 portability rights - **for any Holochain app
/// that backs up to Flowsta Vault**, not just Flowsta's own apps.
///
/// The Cryptographic Autonomy License obligates every app shipping under it
/// to provide users a portable copy of their User Data along with the
/// cryptographic seeds/keys needed to use the data independently. Vault is
/// the storage layer for third-party Holochain apps' backups; this export
/// gives those apps' users a self-contained file that includes:
///   - the user's Flowsta device seed + agent public key (these are
///     what Vault holds and the obligation Vault discharges directly),
///   - the app metadata (name + client_id),
///   - the backup itself with the canonical-shape `human_readable` view of
///     each record promoted to plain JSON, and
///   - per-section `_readme` text + the CAL-1.0 citation.
///
/// What this export does NOT include is any private key the third-party app
/// generated outside Vault - e.g. an independent Holochain agent key that
/// authored the records but was never derived from the Flowsta seed. If an
/// app needs to expose such keys to satisfy its own CAL §4.2.1 obligation
/// it must include them in the canonical backup payload it sends to Vault;
/// the SDK passes through arbitrary top-level fields (alongside `cells[]`
/// and `_summary`) so an app can add e.g. an `app_keys` block and Vault
/// will inline it here verbatim under `backup.data`.
#[tauri::command(async)]
pub fn export_single_backup(
    client_id: String,
    label: Option<String>,
    state: State<'_, Arc<AppState>>,
) -> Result<serde_json::Value, String> {
    let label_ref = label.as_deref();
    let (data, meta) = crate::backup::retrieve_backup(&state, &client_id, label_ref)?;

    // Vault identity + keys, same source as export_all_data.
    let config = {
        let config = state.vault_config.lock().unwrap();
        config.as_ref().ok_or("Vault is locked")?.clone()
    };
    let device_seed_hex = config.device_seed.as_ref().map(hex::encode);

    // Parse the backup data + canonicalise the human-readable view if it
    // follows the SDK's canonical shape; otherwise pass through unchanged.
    // Gzipped objects (per-conversation backups) decompress for the
    // readable view; restore_base64 below stays the verbatim bytes.
    let parsed_data = if meta.content_type.contains("json") {
        serde_json::from_slice::<serde_json::Value>(&crate::backup::plain_view(
            &data,
            &meta.content_type,
        ))
        .ok()
    } else {
        None
    };
    let data_value = match parsed_data {
        Some(json) if crate::backup::is_canonical_backup(&json) => {
            crate::backup::canonicalize_for_export(&json)
        }
        Some(json) => json,
        None => serde_json::Value::String(hex::encode(&data)),
    };

    Ok(serde_json::json!({
        "_readme": concat!(
            "This file is a single-app export of your data from Flowsta Vault. ",
            "It contains the cryptographic keys you need to use this data ",
            "on any other Holochain conductor, plus the data itself in ",
            "plain-readable JSON. KEEP THIS FILE SAFE - anyone with the ",
            "device_seed can sign as you on the Holochain network.",
        ),
        "format": {
            "version": "1.0",
            "exported_at": crate::backup::iso_now(),
            "license": "Cryptographic Autonomy License v1.0 (CAL-1.0)",
            "license_clause": "§4.2.1 No Withholding User Data",
        },
        "you": {
            "_readme": "Your Flowsta identity. The DID is your decentralized identifier; the agent_pub_key is your Holochain network address.",
            "display_name": config.display_name,
            "did": config.did,
            "agent_pub_key": config.agent_pub_key,
        },
        "keys": {
            "_readme": concat!(
                "Your private cryptographic keys. With this seed you can ",
                "recreate the same Holochain identity on any conductor and ",
                "re-author backed-up data. NEVER share these.",
            ),
            "device_seed_hex": device_seed_hex,
            "agent_pub_key_full_b64": config.agent_pub_key_raw_b64,
        },
        "app": {
            "_readme": "The app this backup belongs to.",
            "name": meta.app_name,
            "client_id": client_id,
        },
        "backup": {
            "_readme": "Your app data backup. Each record below is one thing you authored.",
            "label": meta.label,
            "saved_at": meta.created_at,
            "size_bytes": meta.data_size,
            "content_type": meta.content_type,
            "team": meta.team,
            "data": data_value,
            // Raw bytes (base64) so this single-app file can be re-imported
            // via Restore from an Export, same as the full export's snapshots.
            "restore_base64": crate::key_derivation::base64_standard_encode(&data),
        },
    }))
}


/// Delete a single backup by client_id + label.
#[tauri::command]
pub fn delete_single_backup(
    client_id: String,
    label: Option<String>,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    crate::backup::delete_backup(&state.identity_root(), &client_id, label.as_deref())
}

/// Write JSON content to a file path (used with save dialog from frontend).
#[tauri::command]
pub fn write_json_file(
    path: String,
    content: String,
) -> Result<(), String> {
    std::fs::write(&path, &content).map_err(|e| format!("Failed to write file: {}", e))
}

/// Standard base64 decoding (with + / and padding).
pub(crate) fn base64_standard_decode(input: &str) -> Result<Vec<u8>, ()> {
    fn val(c: u8) -> Result<u32, ()> {
        match c {
            b'A'..=b'Z' => Ok((c - b'A') as u32),
            b'a'..=b'z' => Ok((c - b'a' + 26) as u32),
            b'0'..=b'9' => Ok((c - b'0' + 52) as u32),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(()),
        }
    }
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        if chunk.len() < 2 {
            break;
        }
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push(((a << 2) | (b >> 4)) as u8);
        if chunk.len() > 2 && chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((((b & 0xF) << 4) | (c >> 2)) as u8);
            if chunk.len() > 3 && chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((((c & 0x3) << 6) | d) as u8);
            }
        }
    }
    Ok(out)
}

// ── Sign It commands ────────────────────────────────────────────────

// Cancel flag for the in-flight hash. Single-flight is enforced by the UI
// (one file at a time, batch is sequential). Each new hash_file call resets
// this flag at the start; cancel_hash flips it to true.
static HASH_CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Returns the size of a file in bytes. Cheap metadata read used by the
/// frontend to gate progress UI + integrity-analysis tier without hitting
/// the slower hash path first.
#[tauri::command]
pub fn get_file_size(path: String) -> Result<u64, String> {
    std::fs::metadata(&path)
        .map(|m| m.len())
        .map_err(|e| format!("Failed to read file metadata: {}", e))
}

/// Cancel the currently-running hash_file call (if any). The cancel flag is
/// checked between every 64KB read chunk inside the streaming hasher.
#[tauri::command]
pub fn cancel_hash() {
    HASH_CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Drain any files queued by the OS file-explorer integration (Linux
/// .desktop, Windows registry, macOS Service / Apple Event). Called by the
/// frontend on dashboard mount + on `sign-files-requested` events.
#[tauri::command]
pub fn take_pending_sign_paths(state: State<'_, Arc<AppState>>) -> Vec<String> {
    let mut queue = state.pending_sign_paths.lock().unwrap();
    let paths: Vec<String> = queue
        .drain(..)
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    paths
}

/// True for a file with the agreement extension: it opens in Agreements,
/// where any other file is offered for signing.
pub fn is_agreement_path(path: &std::path::Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("flowsta-agreement"))
}

/// Files handed in from outside, parted: the agreements, and the rest.
pub fn part_agreement_paths(paths: Vec<std::path::PathBuf>) -> (Vec<std::path::PathBuf>, Vec<std::path::PathBuf>) {
    paths.into_iter().partition(|p| is_agreement_path(p))
}

/// Whether agreement files wait to be opened: the layout goes to the
/// Agreements page, which takes them.
#[tauri::command]
pub fn has_pending_agreement_files(state: State<'_, Arc<AppState>>) -> bool {
    !state.pending_agreement_paths.lock().unwrap().is_empty()
}

/// One agreement file as it was read from disk.
#[derive(serde::Serialize)]
pub struct AgreementFileRead {
    pub name: String,
    /// The file's text, or nothing when it could not be read or is too
    /// large to be an agreement.
    pub text: Option<String>,
}

/// Reads an agreement file whole, if it is no larger than the format lets one be.
pub fn read_agreement_file(path: &std::path::Path) -> AgreementFileRead {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let small = std::fs::metadata(path).map(|m| m.is_file() && m.len() <= flowsta_agreements::MAX_FILE_BYTES as u64).unwrap_or(false);
    AgreementFileRead { name, text: small.then(|| std::fs::read_to_string(path).ok()).flatten() }
}

/// Takes the agreement files that wait, each read from disk.
#[tauri::command]
pub fn take_pending_agreement_files(state: State<'_, Arc<AppState>>) -> Vec<AgreementFileRead> {
    let paths: Vec<std::path::PathBuf> = state.pending_agreement_paths.lock().unwrap().drain(..).collect();
    paths.iter().map(|p| read_agreement_file(p)).collect()
}

/// Files dropped anywhere on the window: the agreements among them are
/// queued for the Agreements page. Says how many were.
#[tauri::command]
pub fn agreement_files_dropped(paths: Vec<String>, state: State<'_, Arc<AppState>>, app: tauri::AppHandle) -> usize {
    use tauri::Emitter;
    let (agreements, _) = part_agreement_paths(paths.into_iter().map(std::path::PathBuf::from).filter(|p| p.is_file()).collect());
    let count = agreements.len();
    if count > 0 {
        state.pending_agreement_paths.lock().unwrap().extend(agreements);
        let _ = app.emit("agreement-files-requested", ());
    }
    count
}

/// Filter a list of incoming OS args / Apple Event URLs down to existing
/// readable file paths. Used by the CLI / single-instance / `RunEvent::Opened`
/// handlers to keep the same validation logic in one place.
pub fn extract_sign_paths_from_args<I, S>(args: I) -> Vec<std::path::PathBuf>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter()
        .map(|s| s.as_ref().to_string())
        // Strip a `file://` prefix if present (RunEvent::Opened can deliver
        // file URLs on macOS / Windows).
        .map(|s| s.strip_prefix("file://").map(|t| t.to_string()).unwrap_or(s))
        // Skip flags / option args that aren't paths.
        .filter(|s| !s.starts_with("--") && !s.starts_with('-'))
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_file())
        .collect()
}

/// Hash a file using SHA-256. Returns hex-encoded hash string. Emits
/// `hash-progress` events with `{ hashed, total }` (bytes) throttled to
/// ~10 fps so UIs can show progress without IPC spam.
///
/// Runs on the blocking thread pool - file I/O of multi-GB files would
/// otherwise freeze the main thread (OS marks the app "not responding").
#[tauri::command]
pub async fn hash_file(path: String, app: tauri::AppHandle) -> Result<String, String> {
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};
    use tauri::Emitter;

    HASH_CANCEL.store(false, Ordering::Relaxed);

    tokio::task::spawn_blocking(move || {
        let mut last_emit = Instant::now() - Duration::from_secs(1); // emit immediately
        crate::file_analyzer::hash_file_with_progress(
            std::path::Path::new(&path),
            |hashed, total| {
                if HASH_CANCEL.load(Ordering::Relaxed) {
                    return false;
                }
                // Always emit the first event (so the UI sees `total`) and the
                // final completion event; throttle the middle to ~10 fps.
                let is_done = hashed == total;
                if is_done || last_emit.elapsed() >= Duration::from_millis(100) {
                    let _ = app.emit(
                        "hash-progress",
                        serde_json::json!({ "hashed": hashed, "total": total }),
                    );
                    last_emit = Instant::now();
                }
                true
            },
        )
    })
    .await
    .map_err(|e| format!("Hash task panicked: {}", e))?
}

/// Run integrity checks on a file. Returns an IntegrityReport.
/// Runs on the blocking thread pool - analyze_file reads the full file into
/// RAM and runs CPU-bound steg checks.
#[tauri::command]
pub async fn analyze_file(path: String) -> Result<crate::file_analyzer::IntegrityReport, String> {
    tokio::task::spawn_blocking(move || {
        crate::file_analyzer::analyze_file(std::path::Path::new(&path))
    })
    .await
    .map_err(|e| format!("Analyze task panicked: {}", e))?
}

/// Generate a perceptual hash for a file (for fuzzy matching).
/// Returns None for file types that don't support perceptual hashing.
/// Runs on the blocking thread pool - full-file read + image/audio decode.
#[tauri::command]
pub async fn generate_perceptual_hash(
    path: String,
) -> Result<Option<crate::file_analyzer::PerceptualHash>, String> {
    tokio::task::spawn_blocking(move || {
        let data = std::fs::read(&path).map_err(|e| format!("Failed to read file: {}", e))?;
        Ok(crate::file_analyzer::generate_perceptual_hash(&data))
    })
    .await
    .map_err(|e| format!("Perceptual hash task panicked: {}", e))?
}

/// Generate a thumbnail for an image file.
/// Returns a base64 JPEG data URI for images, None for other file types.
/// Runs on the blocking thread pool - full-file read + image decode + resize.
#[tauri::command]
pub async fn generate_thumbnail(path: String) -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(move || {
        let data = std::fs::read(&path).map_err(|e| format!("Failed to read file: {}", e))?;
        Ok(crate::file_analyzer::generate_image_thumbnail(&data))
    })
    .await
    .map_err(|e| format!("Thumbnail task panicked: {}", e))?
}

/// Sign a file hash and commit the SignatureRecord to the signing DNA.
///
/// This command:
/// 1. Signs the SHA-256 hash with the device Ed25519 key
/// 2. Commits a SignatureRecord entry to the signing DNA via the local conductor
/// 3. Returns the signature, agent key, and DHT action hash
#[tauri::command]
pub async fn sign_file(
    file_hash: String,
    intent: Option<String>,
    ai_generation: Option<String>,
    content_rights: Option<serde_json::Value>,
    integrity_report: Option<serde_json::Value>,
    perceptual_hash: Option<serde_json::Value>,
    // v1.3+ fields. comment is the signer-declared note; supersedes is
    // the previous version's action_hash (hex) when amending an existing
    // signature into a new chain entry.
    comment: Option<String>,
    supersedes: Option<String>,
    api_url: Option<String>,
    state: State<'_, Arc<AppState>>,
) -> Result<serde_json::Value, String> {
    // The allowance is checked here, not in the window: a signature the
    // person has no room for is refused before anything is signed. The
    // check reads the kept copy (the window refreshes it with
    // `sign_allowance` before it starts). A change to what a signature
    // says is a signature of its own and uses one, here as through an app.
    if let Ok(Some(kept)) = crate::quota_cache::read(&state.identity_root()) {
        if let Err(short) = crate::quota_cache::room(&kept, 1) {
            return Err(short.message());
        }
    }

    // 1. Decode and validate file hash
    let hash_bytes =
        hex::decode(&file_hash).map_err(|_| "file_hash must be valid hex".to_string())?;
    if hash_bytes.len() != 32 {
        return Err("file_hash must be exactly 64 hex characters (32 bytes)".to_string());
    }

    // 2. Sign with the key this device's conductor runs as: the signing
    //    network accepts a record only when its signer is the agent that
    //    commits it.
    let (signature_bytes, agent_pub_key_str) = {
        let config = state.vault_config.lock().unwrap();
        let config = config.as_ref().ok_or("Vault is locked")?;
        let seed_arr = config
            .conductor_seed_bytes()
            .ok_or("No device seed available")?;

        let signature =
            crate::key_derivation::sign_with_device_seed(&seed_arr, &hash_bytes);
        let pub_key = {
            let signing_key = ed25519_dalek::SigningKey::from_bytes(&seed_arr);
            *signing_key.verifying_key().as_bytes()
        };
        let agent_key = crate::key_derivation::construct_agent_pub_key_string(&pub_key);
        (signature, agent_key)
    };

    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;

    let signature_b64 = crate::key_derivation::base64_standard_encode(&signature_bytes);

    // 3. Commit SignatureRecord to signing DNA via conductor zome call
    // Extract ports from conductor handle (drop MutexGuard before any await)
    let conductor_ports = {
        let sup = crate::conductor::supervisor();
        // The 0.6 line's ports; an identity whose records are on 0.7 alone
        // takes the 0.7 branch of the call below and never reads them.
        sup.session().and_then(|_| sup.ports(crate::hc::Line::V06).or_else(|| (crate::hc::active_line(&state) == crate::hc::Line::V07).then_some((0, 0))))
    };

    // Decode supersedes hex to bytes once (any error → reject upfront so
    // we never commit a partial-payload signature).
    let supersedes_bytes = if let Some(hex_str) = supersedes.as_deref() {
        match hex::decode(hex_str) {
            Ok(bytes) => Some(bytes),
            Err(_) => return Err("supersedes must be a hex-encoded action_hash".to_string()),
        }
    } else {
        None
    };

    let action_hash = if let Some((admin_port, app_port)) = conductor_ports {
        match commit_signature_to_dht(
            state.inner(),
            admin_port,
            app_port,
            &hash_bytes,
            now_ms,
            intent.as_deref(),
            ai_generation.as_deref(),
            content_rights.as_ref(),
            integrity_report.as_ref(),
            perceptual_hash.as_ref(),
            comment.as_deref(),
            supersedes_bytes.as_deref(),
        )
        .await
        {
            Ok(hash) => Some(hash),
            Err(e) => {
                log::error!("Failed to commit signature to DHT: {}", e);
                None
            }
        }
    } else {
        log::warn!("Conductor not running - signature created locally only");
        None
    };

    // A published signature draws on the allowance: count it here and tell
    // the server in the background, so the window never keeps the count.
    let mut allowance = serde_json::Value::Null;
    if action_hash.is_some() {
        match crate::quota_cache::increment_used(&state.identity_root()) {
            Ok(Some(kept)) => allowance = allowance_view(&kept, false),
            Ok(None) => {}
            Err(e) => log::warn!("Quota cache increment failed (non-fatal): {}", e),
        }
        let sync_state = state.inner().clone();
        let api_url = api_url.unwrap_or_else(default_api_url);
        tauri::async_runtime::spawn(async move {
            if let Err(e) = sync_quota_to_server_inner(&sync_state, api_url, 1, None).await {
                log::warn!("Quota sync after a signature failed (non-fatal): {}", e);
            }
        });
    }

    Ok(serde_json::json!({
        "success": true,
        "allowance": allowance,
        "file_hash": file_hash,
        "signature": signature_b64,
        "agent_pub_key": agent_pub_key_str,
        "signed_at": now_ms,
        "action_hash": action_hash,
        // The bundled signing-DNA app id (e.g. "flowsta_signing_v1_4") -
        // matches what `commit_signature_to_dht` writes to and what
        // `build_own_signature_json` returns from `get_my_signatures`. The
        // frontend uses this field to decide which per-signature actions to
        // show (Edit Thumbnail is gated on v1.3+); without it, freshly-signed
        // entries spliced into the list lose those actions.
        "signing_app_id": crate::signing_07::signing_app_label(crate::hc::active_line(&state)),
        "intent": intent,
        "ai_generation": ai_generation,
        "content_rights": content_rights,
        "integrity_report": integrity_report,
        "comment": comment,
        "supersedes": supersedes,
    }))
}

/// SignatureEntry as committed by the signing DNA. Shared by own + linked
/// signature queries.
#[derive(serde::Deserialize, serde::Serialize)]
struct SignatureEntry {
    file_hash: Vec<u8>,
    signature: Vec<u8>,
    signer: holochain_types::prelude::AgentPubKey,
    signed_at: i64,
    intent: Option<String>,
    ai_generation: Option<String>,
    content_rights: Option<serde_json::Value>,
    integrity_report: Option<serde_json::Value>,
    perceptual_hash: Option<serde_json::Value>,
    // v1.3+ fields. Serde defaults keep deserialization working for
    // pre-v1.3 records (signing v1.0 / v1.1 / v1.2) that don't have them.
    // `supersedes` decoded as raw bytes to side-step HoloHash-via-msgpack
    // serde quirks; we hex-encode it for the JSON output ourselves.
    #[serde(default)]
    supersedes: Option<Vec<u8>>,
    #[serde(default)]
    expires_at: Option<i64>,
    #[serde(default)]
    tags: Option<Vec<String>>,
    #[serde(default)]
    comment: Option<String>,
}

/// Best-effort revocation lookup for one signature. Returns
/// `(false, None, None)` if no revocation records exist or the lookup fails;
/// `(true, ...)` if at least one revocation record exists, with metadata
/// populated when it parses cleanly.
async fn fetch_revocation_for_action(
    app_ws: &holochain_client::AppWebsocket,
    role_name: &str,
    action_hash: &holochain_types::prelude::ActionHash,
) -> (bool, Option<i64>, Option<String>) {
    use holochain_client::ZomeCallTarget;
    use holochain_types::prelude::{Entry, ExternIO, Record};

    let payload = match rmp_serde::to_vec_named(action_hash) {
        Ok(p) => p,
        Err(_) => return (false, None, None),
    };
    // 15s timeout: enrichment is per-sig and DHT-bound. On cold start
    // every call would otherwise wait up to 240s (kitsune2 request
    // timeout) before returning defaults - that's what made beta8 sit
    // at "Syncing" for an extra 2 min after the primary records came
    // back (Vault(14) log on 2026-05-24). 15 s is well above warm-DHT
    // response time (~ms) and well below the cold-DHT wall. Defaults
    // (not-revoked, no thumbnail) on a timeout fill in on the next
    // refresh once the DHT has gossiped them.
    // Counted in flight on the 0.6 line, so a retirement waits for it.
    let _calling = flowsta_hc_lines::calling(crate::hc::Line::V06);
    let call = app_ws.call_zome(
        ZomeCallTarget::RoleName(role_name.into()),
        "signing".into(),
        "get_own_revocations_for_signature".into(),
        ExternIO::from(payload),
    );
    let result = match tokio::time::timeout(std::time::Duration::from_secs(15), call).await {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => {
            // A call ERROR is not "not revoked" - swallowing it renders a
            // revoked record as clean. Seen live: a reinstall-regressed
            // coordinator made this fn vanish and every revocation
            // disappeared from the view with zero log evidence.
            log::warn!("revocation lookup failed for {}: {}", action_hash, e);
            return (false, None, None);
        }
        // Cold-DHT timeout: defaults fill in on the next refresh (see the
        // timeout rationale above); quiet by design.
        Err(_) => return (false, None, None),
    };
    let records: Vec<Record> = match rmp_serde::from_slice(result.as_bytes()) {
        Ok(r) => r,
        Err(e) => {
            log::warn!("revocation records decode failed for {}: {}", action_hash, e);
            return (false, None, None);
        }
    };
    let first = match records.first() {
        Some(f) => f,
        None => return (false, None, None),
    };
    if let Some(Entry::App(rev_entry)) = first.entry().as_option() {
        #[derive(serde::Deserialize)]
        struct RevEntry { revoked_at: i64, reason: Option<String> }
        if let Ok(rev) = rmp_serde::from_slice::<RevEntry>(rev_entry.bytes()) {
            return (true, Some(rev.revoked_at), rev.reason);
        }
    }
    (true, None, None)
}

/// Best-effort thumbnail lookup. Returns None if missing, timed out, or
/// any step fails. The 15 s timeout matches `fetch_revocation_for_action`
/// - see that doc for the cold-DHT rationale.
async fn fetch_thumbnail_for_action(
    app_ws: &holochain_client::AppWebsocket,
    role_name: &str,
    action_hash: &holochain_types::prelude::ActionHash,
) -> Option<String> {
    use holochain_client::ZomeCallTarget;
    use holochain_types::prelude::{Entry, ExternIO, Record};

    let payload = rmp_serde::to_vec_named(action_hash).ok()?;
    let _calling = flowsta_hc_lines::calling(crate::hc::Line::V06);
    let call = app_ws.call_zome(
        ZomeCallTarget::RoleName(role_name.into()),
        "signing".into(),
        "get_thumbnail".into(),
        ExternIO::from(payload),
    );
    let result = match tokio::time::timeout(std::time::Duration::from_secs(15), call).await {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => {
            // Same visibility rule as revocations: a call error must not
            // silently render as "no thumbnail".
            log::warn!("thumbnail lookup failed for {}: {}", action_hash, e);
            return None;
        }
        Err(_) => return None, // cold-DHT timeout, quiet by design
    };
    let thumb_record: Option<Record> = rmp_serde::from_slice(result.as_bytes()).ok()?;
    let record = thumb_record?;
    if let Some(Entry::App(thumb_entry)) = record.entry().as_option() {
        #[derive(serde::Deserialize)]
        struct ThumbEntry { thumbnail: String }
        if let Ok(te) = rmp_serde::from_slice::<ThumbEntry>(thumb_entry.bytes()) {
            return Some(te.thumbnail);
        }
    }
    None
}

/// Authorise + connect an AppWebsocket for the given signing app version.
/// Returns `(app_ws, role_name)` on success, or None (with a logged warning)
/// if any step fails - caller should skip this version.
pub(crate) async fn connect_signing_app_ws(
    state: &Arc<AppState>,
    admin_ws: &holochain_client::AdminWebsocket,
    app_port: u16,
    signing_app: &holochain_client::AppInfo,
) -> Option<(holochain_client::AppWebsocket, String)> {
    use holochain_client::{AppWebsocket, CellInfo,
        IssueAppAuthenticationTokenPayload};

    let role_name = signing_app.cell_info.keys()
        .find(|k| k.starts_with("flowsta_signing"))?
        .clone();
    let cell_id = signing_app.cell_info[&role_name].iter()
        .find_map(|c| match c {
            CellInfo::Provisioned(p) => Some(p.cell_id.clone()),
            _ => None,
        })?;
    let creds = match cell_signer(state, admin_ws, &signing_app.installed_app_id, &cell_id).await {
        Ok(c) => c,
        Err(e) => {
            log::warn!("auth creds for {}: {}", signing_app.installed_app_id, e);
            return None;
        }
    };
    let issued = match admin_ws.issue_app_auth_token(
        IssueAppAuthenticationTokenPayload::for_installed_app_id(
            signing_app.installed_app_id.clone(),
        ),
    ).await {
        Ok(t) => t,
        Err(e) => {
            log::warn!("token for {}: {}", signing_app.installed_app_id, e);
            return None;
        }
    };
    let signer = creds;
    let app_ws = match AppWebsocket::connect_with_config(
        format!("localhost:{}", app_port),
        long_request_ws_config(),
        issued.token, signer,
        Some(crate::conductor::node_origin()),
    ).await {
        Ok(ws) => ws,
        Err(e) => {
            log::warn!("app WS for {}: {}", signing_app.installed_app_id, e);
            return None;
        }
    };
    Some((app_ws, role_name))
}

/// Build the JSON for one own signature. Revocation + thumbnail fetches run
/// in parallel.
async fn build_own_signature_json(
    app_ws: &holochain_client::AppWebsocket,
    role_name: &str,
    record: &holochain_types::prelude::Record,
    entry: SignatureEntry,
    signing_app_id: &str,
) -> serde_json::Value {
    let action_hash = record.action_hashed().hash.clone();
    let (revocation, thumbnail) = tokio::join!(
        fetch_revocation_for_action(app_ws, role_name, &action_hash),
        fetch_thumbnail_for_action(app_ws, role_name, &action_hash),
    );
    let (revoked, revoked_at, revocation_reason) = revocation;
    let action_hash_hex = hex::encode(action_hash.get_raw_39());
    let raw_32 = entry.signer.get_raw_32();
    let pub_key_arr: [u8; 32] = raw_32.try_into().unwrap_or([0u8; 32]);
    let signer_str = crate::key_derivation::construct_agent_pub_key_string(&pub_key_arr);

    serde_json::json!({
        "file_hash": hex::encode(&entry.file_hash),
        "signature": crate::key_derivation::base64_standard_encode(&entry.signature),
        "agent_pub_key": signer_str,
        "signed_at": entry.signed_at,
        "action_hash": action_hash_hex,
        "signing_app_id": signing_app_id,
        "intent": entry.intent,
        "ai_generation": entry.ai_generation,
        "content_rights": entry.content_rights,
        "integrity_report": entry.integrity_report,
        "perceptual_hash": entry.perceptual_hash,
        "supersedes": entry.supersedes.as_ref().map(|b| hex::encode(b)),
        "expires_at": entry.expires_at,
        "tags": entry.tags,
        "comment": entry.comment,
        "revoked": revoked,
        "revoked_at": revoked_at,
        "revocation_reason": revocation_reason,
        "thumbnail": thumbnail,
    })
}

/// Build the JSON for one linked-agent signature. Matches existing behavior:
/// linked sigs assume not-revoked (only thumbnail is fetched).
async fn build_linked_signature_json(
    app_ws: &holochain_client::AppWebsocket,
    role_name: &str,
    record: &holochain_types::prelude::Record,
    entry: SignatureEntry,
    signing_app_id: &str,
) -> serde_json::Value {
    let action_hash = record.action_hashed().hash.clone();
    let thumbnail = fetch_thumbnail_for_action(app_ws, role_name, &action_hash).await;
    let action_hash_hex = hex::encode(action_hash.get_raw_39());
    let raw_32 = entry.signer.get_raw_32();
    let pub_key_arr: [u8; 32] = raw_32.try_into().unwrap_or([0u8; 32]);
    let signer_str = crate::key_derivation::construct_agent_pub_key_string(&pub_key_arr);

    serde_json::json!({
        "file_hash": hex::encode(&entry.file_hash),
        "signature": crate::key_derivation::base64_standard_encode(&entry.signature),
        "agent_pub_key": signer_str,
        "signed_at": entry.signed_at,
        "action_hash": action_hash_hex,
        "signing_app_id": signing_app_id,
        "intent": entry.intent,
        "ai_generation": entry.ai_generation,
        "content_rights": entry.content_rights,
        "integrity_report": entry.integrity_report,
        "perceptual_hash": entry.perceptual_hash,
        "supersedes": entry.supersedes.as_ref().map(|b| hex::encode(b)),
        "expires_at": entry.expires_at,
        "tags": entry.tags,
        "comment": entry.comment,
        "revoked": false,
        "revoked_at": serde_json::Value::Null,
        "revocation_reason": serde_json::Value::Null,
        "thumbnail": thumbnail,
    })
}

/// Query own signatures for one signing DNA version. Per-signature
/// enrichment runs in parallel. Returns `Err` on a transient failure
/// (zome call timeout, decode failure) so the caller can distinguish
/// "no sigs" from "couldn't reach the cell" - that distinction matters
/// for the frontend's "don't show a partial count" rule.
async fn query_own_sigs_for_version(
    state: &Arc<AppState>,
    admin_ws: &holochain_client::AdminWebsocket,
    app_port: u16,
    signing_app: &holochain_client::AppInfo,
) -> Result<Vec<serde_json::Value>, String> {
    use holochain_client::ZomeCallTarget;
    use holochain_types::prelude::{Entry, ExternIO, Record};

    let (app_ws, role_name) = connect_signing_app_ws(
        state, admin_ws, app_port, signing_app,
    ).await.ok_or_else(|| format!("connect_signing_app_ws failed for {}",
        signing_app.installed_app_id))?;

    let payload_mp = rmp_serde::to_vec_named(&())
        .map_err(|e| format!("msgpack ({}): {}", signing_app.installed_app_id, e))?;

    let _calling = flowsta_hc_lines::calling(crate::hc::Line::V06);
    let result = app_ws.call_zome(
        ZomeCallTarget::RoleName(role_name.clone().into()),
        "signing".into(),
        "get_my_signatures".into(),
        ExternIO::from(payload_mp),
    ).await.map_err(|e| format!(
        "get_my_signatures failed for {}: {}", signing_app.installed_app_id, e
    ))?;

    let records: Vec<Record> = rmp_serde::from_slice(result.as_bytes())
        .map_err(|e| format!("decode records ({}): {}", signing_app.installed_app_id, e))?;
    log::info!("Got {} signatures from {}", records.len(), signing_app.installed_app_id);

    let entries: Vec<(&Record, SignatureEntry)> = records.iter().filter_map(|record| {
        let entry_bytes = match record.entry().as_option() {
            Some(Entry::App(b)) => b,
            _ => return None,
        };
        rmp_serde::from_slice::<SignatureEntry>(entry_bytes.bytes())
            .ok()
            .map(|e| (record, e))
    }).collect();

    let futures = entries.into_iter().map(|(record, entry)| {
        build_own_signature_json(&app_ws, &role_name, record, entry,
            &signing_app.installed_app_id)
    });
    Ok(futures::future::join_all(futures).await)
}

/// Resolve the set of linked agents to query for cross-agent signatures.
/// Tries the identity DNA's `get_linked_agents` first, falls back to the
/// cached web agent key set during auto-link on unlock.
/// Resolve the agents linked to this identity. Returns the keys plus a
/// `dht_settled` flag: true only when the DHT walk actually completed
/// (successful zome call, even if it returned nothing). A timeout or zome
/// error with no cached key means "unknown", NOT "no linked agents" - the
/// caller must not treat that empty result as authoritative.
async fn fetch_linked_agent_keys(
    state: &Arc<AppState>,
    admin_ws: &holochain_client::AdminWebsocket,
    app_port: u16,
    apps: &[holochain_client::AppInfo],
    cached_web_agent_key: Option<String>,
) -> (Vec<holochain_types::prelude::AgentPubKey>, bool) {
    use holochain_client::{AppWebsocket,
        CellInfo, IssueAppAuthenticationTokenPayload, ZomeCallTarget};
    use holochain_types::prelude::{AgentPubKey, ExternIO};

    let mut identity_apps: Vec<_> = apps.iter()
        .filter(|a| a.installed_app_id.starts_with("flowsta_identity_v"))
        .collect();
    identity_apps.sort_by(|a, b| b.installed_app_id.cmp(&a.installed_app_id));
    let identity_app = match identity_apps.into_iter().next() {
        Some(a) => a,
        None => {
            log::info!("No identity DNA with agent_linking found - skipping cross-agent lookup");
            return (Vec::new(), true);
        }
    };

    let identity_role = match identity_app.cell_info.keys()
        .find(|k| k.starts_with("flowsta_identity")) {
        Some(r) => r.clone(),
        None => return (Vec::new(), false),
    };
    let identity_cell_id = match identity_app.cell_info[&identity_role].iter()
        .find_map(|c| match c {
            CellInfo::Provisioned(p) => Some(p.cell_id.clone()),
            _ => None,
        }) {
        Some(c) => c,
        None => return (Vec::new(), false),
    };

    let my_agent_key = identity_cell_id.agent_pubkey().clone();
    // Links hang from the IDENTITY's key. On a device whose conductor runs a
    // key of its own that is a different key from the cell's agent, so the
    // walk starts at the identity (in the form the network uses) and the
    // identity itself counts as one of this person's agents.
    let identity_key = identity_agent_key(state).unwrap_or_else(|| my_agent_key.clone());

    let creds = match cell_signer(state, admin_ws, &identity_app.installed_app_id, &identity_cell_id).await {
        Ok(c) => c,
        Err(e) => { log::warn!("identity auth creds: {}", e); return (Vec::new(), false); }
    };
    let issued = match admin_ws.issue_app_auth_token(
        IssueAppAuthenticationTokenPayload::for_installed_app_id(
            identity_app.installed_app_id.clone(),
        ),
    ).await {
        Ok(t) => t,
        Err(e) => { log::warn!("identity token: {}", e); return (Vec::new(), false); }
    };
    let signer = creds;
    let identity_ws = match AppWebsocket::connect_with_config(
        format!("localhost:{}", app_port),
        long_request_ws_config(),
        issued.token, signer,
        Some(crate::conductor::node_origin()),
    ).await {
        Ok(ws) => ws,
        Err(e) => { log::warn!("identity app WS: {}", e); return (Vec::new(), false); }
    };

    let payload_mp = match rmp_serde::to_vec_named(&identity_key) {
        Ok(p) => p,
        Err(_) => return (Vec::new(), false),
    };

    // Seed with the cached web agent key immediately. The Vault(14) log
    // showed `get_linked_agents` waiting the full 240 s kitsune2 timeout
    // before falling back to this same cache - wasted minutes when the
    // answer was already in memory. We still try the DHT below to catch
    // any additional linked agents (rare today; non-web links would only
    // come from future features), but with a short opportunistic budget.
    let mut linked_keys: Vec<AgentPubKey> = Vec::new();
    if let Some(ref cached) = cached_web_agent_key {
        match base64_standard_decode(cached) {
            Ok(key_bytes) if key_bytes.len() == 39 => {
                linked_keys.push(AgentPubKey::from_raw_39(key_bytes));
                log::info!("Seeded linked agents from cached web agent key");
            }
            Ok(key_bytes) => {
                log::warn!("Cached web agent key is {} bytes, expected 39", key_bytes.len());
            }
            Err(_) => log::warn!("Failed to decode cached web agent key"),
        }
    }

    // Opportunistic DHT pass - 10 s budget. If gossip has already
    // landed the link record, we pick up any extras; otherwise we
    // skip the wait and rely on the cached seed.
    let mut dht_settled = false;
    let _calling = flowsta_hc_lines::calling(crate::hc::Line::V06);
    let dht_call = identity_ws.call_zome(
        ZomeCallTarget::RoleName(identity_role.into()),
        "agent_linking".into(),
        "get_linked_agents".into(),
        ExternIO::from(payload_mp),
    );
    match tokio::time::timeout(std::time::Duration::from_secs(10), dht_call).await {
        Ok(Ok(result)) => {
            dht_settled = true;
            let extras: Vec<AgentPubKey> = rmp_serde::from_slice(result.as_bytes())
                .unwrap_or_default();
            for key in extras {
                if !linked_keys.contains(&key) {
                    linked_keys.push(key);
                }
            }
        }
        Ok(Err(e)) => log::info!("get_linked_agents zome error (using cached only): {}", e),
        Err(_) => log::info!("get_linked_agents timed out at 10s (using cached only)"),
    }

    // Self-heal: a phrase-restored migrated vault can predate the config
    // carrying its original web agent key. When the DHT walk is what found
    // the linked agent, persist it so every later unlock seeds instantly
    // instead of depending on a cold network walk.
    if cached_web_agent_key.is_none() {
        let (device_hosted, config_key_missing) = {
            let config = state.vault_config.lock().unwrap();
            match config.as_ref() {
                Some(c) => (
                    c.hosting_model.as_deref() == Some("device-hosted"),
                    c.web_agent_pub_key.is_none(),
                ),
                None => (false, false),
            }
        };
        if device_hosted && config_key_missing {
            // The earlier web key is the one linked key that is neither the
            // identity nor this device. With more than one candidate the
            // walk cannot tell a web key from another device, so nothing is
            // recorded (the DID-based recovery covers that case).
            let others: Vec<&AgentPubKey> = linked_keys
                .iter()
                .filter(|k| k.get_raw_32() != identity_key.get_raw_32() && k.get_raw_32() != my_agent_key.get_raw_32())
                .collect();
            if let [found] = others.as_slice() {
                let key_b64 = base64_standard_encode(found.get_raw_39());
                log::info!("Persisting web agent key discovered via the DHT link graph");
                persist_web_agent_pub_key(state, &key_b64);
            }
        }
    }

    // On a device with its own conductor key, what the identity key itself
    // authored belongs to this person too.
    if identity_key.get_raw_32() != my_agent_key.get_raw_32() && !linked_keys.contains(&identity_key) {
        linked_keys.push(identity_key.clone());
    }

    // So does what each of the identity's devices authored with its own key.
    // Best effort: an unread list adds none here, and an empty result is
    // proof of nothing unless the walk settled (the caller checks that).
    for key in identity_device_keys(state).await.unwrap_or_default() {
        let same = |a: &AgentPubKey, b: &AgentPubKey| a.get_raw_32() == b.get_raw_32();
        if !same(&key, &my_agent_key) && !linked_keys.iter().any(|k| same(k, &key)) {
            linked_keys.push(key);
        }
    }

    if linked_keys.is_empty() {
        log::info!("No linked agents found (no cache, no DHT result)");
    }
    (linked_keys, dht_settled)
}

/// The folder of the open identity, if that is the one `agent` names.
fn folder_of_open(state: &AppState, agent: &str) -> Option<std::path::PathBuf> {
    let config = state.vault_config.lock().unwrap();
    (config.as_ref()?.agent_pub_key == agent).then(|| state.identity_root())
}

/// The signature list the page kept last, to show while it reads a new one.
#[tauri::command(async)]
pub fn kept_signature_list(state: State<'_, Arc<AppState>>, agent: String) -> Vec<serde_json::Value> {
    folder_of_open(&state, &agent).map(|root| crate::at_rest::read(&root, crate::paths::SIGNATURE_LIST)).unwrap_or_default()
}

#[tauri::command(async)]
pub fn keep_signature_list(state: State<'_, Arc<AppState>>, agent: String, signatures: Vec<serde_json::Value>) -> Result<(), String> {
    let root = folder_of_open(&state, &agent).ok_or("vault_locked")?;
    crate::at_rest::write(&root, crate::paths::SIGNATURE_LIST, &signatures)
}

/// Every key that signs as this identity, in the form a signature record
/// carries its signer: the identity key, this device's own key, the key of
/// an earlier web account, and the key of every device this one has known.
/// The signatures view shows nothing signed by any other key.
#[tauri::command]
pub fn my_signing_keys(state: State<'_, Arc<AppState>>) -> Result<Vec<String>, String> {
    let mut keys: Vec<[u8; 32]> = Vec::new();
    {
        let config = state.vault_config.lock().unwrap();
        let cfg = config.as_ref().ok_or("vault_locked")?;
        let raw32 = |b64: &str| -> Option<[u8; 32]> {
            let raw = base64_standard_decode(b64).ok()?;
            (raw.len() == 39).then(|| raw[3..35].try_into().ok()).flatten()
        };
        if let Some(k) = cfg.agent_pub_key_raw_b64.as_deref().and_then(raw32) {
            keys.push(k);
        }
        // An older config may carry the identity key only as its string.
        if let Some(raw) = crate::key_derivation::decode_agent_pub_key_flexible(&cfg.agent_pub_key) {
            if let Ok(k) = <[u8; 32]>::try_from(&raw[3..35]) {
                keys.push(k);
            }
        }
        if let Some((seed, _)) = conductor_start_params(cfg) {
            keys.push(crate::key_derivation::public_key_of_seed(&seed));
        }
        if let Some(k) = cfg.web_agent_pub_key.as_deref().and_then(raw32) {
            keys.push(k);
        }
    }
    if let Some(k) = state.linked_web_agent_key.lock().unwrap().as_deref().and_then(|b64| {
        let raw = base64_standard_decode(b64).ok()?;
        (raw.len() == 39).then(|| <[u8; 32]>::try_from(&raw[3..35]).ok()).flatten()
    }) {
        keys.push(k);
    }
    keys.extend(crate::devices::known_device_keys(&state));
    // And every device the account named with the identity's signature (a
    // device lost before this one was set up).
    if let Some(identity) = keys.first().copied() {
        keys.extend(crate::device_registry::account_device_keys(&state.identity_root(), &identity));
    }
    keys.sort();
    keys.dedup();
    Ok(keys.iter().map(crate::key_derivation::construct_agent_pub_key_string).collect())
}

/// The conductor key of every device the identity has or had, in the form
/// the network uses. Read from the identity's own records: nothing about a
/// device is asked of, or published to, the network.
///
/// Err when the records could not be read (a line still starting, a cell not
/// running) and the file this device keeps of the identity's devices names
/// no device but this one: "one device" is then unknown, not shown. An empty
/// list here once read as "no other devices", and the signatures page stopped
/// asking for the other devices' signatures (a line restarting after an install).
async fn identity_device_keys(state: &Arc<AppState>) -> Result<Vec<holochain_types::prelude::AgentPubKey>, String> {
    // The devices the identity's account named with the identity's own
    // signature count too: a device that was lost before this one was set
    // up left no record here, and what it signed is still this person's.
    let named: Vec<[u8; 32]> = identity_agent_key(state)
        .and_then(|k| <[u8; 32]>::try_from(k.get_raw_32()).ok())
        .map(|identity| crate::device_registry::account_device_keys(&state.identity_root(), &identity))
        .unwrap_or_default();
    let with_named = |mut keys: Vec<[u8; 32]>| {
        for key in &named {
            if !keys.contains(key) {
                keys.push(*key);
            }
        }
        keys
    };
    let raw32s: Vec<[u8; 32]> = match crate::sealed::sealed_list_inner(state).await {
        Ok(records) => with_named(
            crate::devices::conductor_keys_ever(&records)
                .iter()
                .filter_map(|k| base64_standard_decode(k).ok())
                .filter(|raw| raw.len() == 39)
                .filter_map(|raw| <[u8; 32]>::try_from(&raw[3..35]).ok())
                .collect(),
        ),
        Err(e) => {
            let own = own_conductor_key(state).and_then(|k| <[u8; 32]>::try_from(k.get_raw_32()).ok());
            // Named devices are added to a list that stands; by themselves
            // they do not make an unread list a read one.
            device_keys_when_unread(crate::devices::known_device_keys(state), own).map(with_named).ok_or(e)?
        }
    };
    Ok(raw32s.into_iter().map(|k| holochain_types::prelude::AgentPubKey::from_raw_32(k.to_vec())).collect())
}

/// The identity's device keys when its records could not be read: the kept
/// file's, if it names a device other than this one (a device that signed
/// as this identity stays one), else unknown.
fn device_keys_when_unread(known: Vec<[u8; 32]>, own: Option<[u8; 32]>) -> Option<Vec<[u8; 32]>> {
    known.iter().any(|k| Some(*k) != own).then_some(known)
}

#[cfg(test)]
mod device_keys_unread_tests {
    use super::device_keys_when_unread;

    #[test]
    fn the_kept_file_answers_only_when_it_names_another_device() {
        let own = [1u8; 32];
        let other = [2u8; 32];
        // Nothing kept, or only this device: one device is not shown, so unknown.
        assert_eq!(device_keys_when_unread(vec![], Some(own)), None);
        assert_eq!(device_keys_when_unread(vec![own], Some(own)), None);
        // Another device kept: its signatures are this identity's, so the list stands.
        assert_eq!(device_keys_when_unread(vec![own, other], Some(own)), Some(vec![own, other]));
        // This device's key unknown: any kept device is another one.
        assert_eq!(device_keys_when_unread(vec![other], None), Some(vec![other]));
    }
}

/// The conductor key this device signs with, in the form the network uses.
fn own_conductor_key(state: &AppState) -> Option<holochain_types::prelude::AgentPubKey> {
    let seed = state.vault_config.lock().unwrap().as_ref()?.conductor_seed_bytes()?;
    Some(holochain_types::prelude::AgentPubKey::from_raw_32(crate::key_derivation::public_key_of_seed(&seed).to_vec()))
}

/// The other devices' conductor keys: `identity_device_keys` without this
/// device's own. What this device signed is its own list; asking the
/// network for it as a linked agent's cost a cold read for nothing and
/// made a one-device identity look linked (beta8, a born identity).
async fn other_device_keys(state: &Arc<AppState>) -> Result<Vec<holochain_types::prelude::AgentPubKey>, String> {
    let own = own_conductor_key(state);
    Ok(identity_device_keys(state)
        .await?
        .into_iter()
        .filter(|k| own.as_ref().map(|o| o.get_raw_32() != k.get_raw_32()).unwrap_or(true))
        .collect())
}

/// The identity's agent key in the form the network uses, from the unlocked
/// config. `None` while locked or when the config carries no raw key.
pub(crate) fn identity_agent_key(state: &AppState) -> Option<holochain_types::prelude::AgentPubKey> {
    let config = state.vault_config.lock().unwrap();
    let raw = base64_standard_decode(config.as_ref()?.agent_pub_key_raw_b64.as_deref()?).ok()?;
    if raw.len() != 39 {
        return None;
    }
    Some(holochain_types::prelude::AgentPubKey::from_raw_32(raw[3..35].to_vec()))
}

/// Store a freshly discovered web agent key in the in-memory cache AND the
/// encrypted vault config (same shape migration writes: standard base64 of
/// the 39-byte key). Non-fatal on failure - the in-memory cache still
/// covers the current session.
/// The passphrase the vault is CURRENTLY unlocked with - the only key any
/// background writer may re-encrypt the vault file under. Never capture the
/// unlock-time password into a long-lived task instead: a password change
/// swaps this value, and a task holding the old one would re-save the vault
/// under the old password while lair and db.key already use the new one
/// (vault opens, key store dies on its passphrase - seen in the field).
pub(crate) fn live_passphrase(state: &AppState) -> Option<String> {
    let mut guard = state.unlock_passphrase.lock().unwrap();
    guard
        .as_mut()
        .and_then(|arr| String::from_utf8(arr.lock().to_vec()).ok())
}

pub(crate) fn persist_web_agent_pub_key(state: &Arc<AppState>, key_b64: &str) {
    *state.linked_web_agent_key.lock().unwrap() = Some(key_b64.to_string());
    // A marker written before this key was known says nothing is owed from
    // the web era; the key's signatures on 0.6 are carried from here.
    crate::move_07::owe_web_era_carry(&state.identity_root());

    let vault_path = state.vault_path.lock().unwrap().clone();
    let mut config = state.vault_config.lock().unwrap();
    let passphrase = live_passphrase(state); // under the config lock - see check_dna_updates
    let Some(pw) = passphrase else {
        log::warn!("web agent key persist skipped: no cached passphrase");
        return;
    };
    if let Some(cfg) = config.as_mut() {
        cfg.web_agent_pub_key = Some(key_b64.to_string());
        match crate::vault::encrypt_vault(cfg, &pw) {
            Ok(mut encrypted) => {
                encrypted.display_email = cfg.name_at_the_door();
                if let Err(e) = crate::vault::save_vault(&vault_path, &encrypted) {
                    log::warn!("web agent key persist failed (non-fatal): {}", e);
                }
            }
            Err(e) => log::warn!("web agent key config encrypt failed (non-fatal): {}", e),
        }
    }
}

/// Query linked agents' signatures for one signing DNA version.
/// Per-agent calls run serially (typically 1-2 linked agents); per-signature
/// enrichment within a returned batch runs in parallel.
///
/// Returns `Err` if any linked-agent query fails (DHT timeout, WS error)
/// - the caller needs to distinguish "linked agent has no sigs" from
/// "we couldn't fetch them yet". A silent `Vec::new()` here was the
/// root cause of beta7 showing 4/6 on cold-start Windows: when the
/// cold-DHT `get_signatures_for_agent` timed out, the call returned []
/// and the frontend treated it as authoritative.
async fn query_linked_sigs_for_version(
    state: &Arc<AppState>,
    admin_ws: &holochain_client::AdminWebsocket,
    app_port: u16,
    signing_app: &holochain_client::AppInfo,
    linked_keys: &[holochain_types::prelude::AgentPubKey],
) -> Result<Vec<serde_json::Value>, String> {
    use holochain_client::ZomeCallTarget;
    use holochain_types::prelude::{Entry, ExternIO, Record};

    let (app_ws, role_name) = connect_signing_app_ws(
        state, admin_ws, app_port, signing_app,
    ).await.ok_or_else(|| format!("connect_signing_app_ws failed for {}",
        signing_app.installed_app_id))?;

    let mut all = Vec::new();
    for linked_key in linked_keys {
        let payload = rmp_serde::to_vec_named(linked_key)
            .map_err(|e| format!("encode linked key: {}", e))?;
        let _calling = flowsta_hc_lines::calling(crate::hc::Line::V06);
        let result = app_ws.call_zome(
            ZomeCallTarget::RoleName(role_name.clone().into()),
            "signing".into(),
            "get_signatures_for_agent".into(),
            ExternIO::from(payload),
        ).await.map_err(|e| format!(
            "get_signatures_for_agent failed on {}: {}", signing_app.installed_app_id, e
        ))?;
        let records: Vec<Record> = rmp_serde::from_slice(result.as_bytes())
            .map_err(|e| format!("decode linked records ({}): {}",
                signing_app.installed_app_id, e))?;
        if !records.is_empty() {
            log::info!("Got {} signatures for linked agent from {}",
                records.len(), signing_app.installed_app_id);
        }

        let entries: Vec<(&Record, SignatureEntry)> = records.iter().filter_map(|record| {
            let entry_bytes = match record.entry().as_option() {
                Some(Entry::App(b)) => b,
                _ => return None,
            };
            rmp_serde::from_slice::<SignatureEntry>(entry_bytes.bytes())
                .ok()
                .filter(|e| crate::signing_07::signature_stands(&e.file_hash, &e.signature, &e.signer))
                .map(|e| (record, e))
        }).collect();

        let futures = entries.into_iter().map(|(record, entry)| {
            build_linked_signature_json(&app_ws, &role_name, record, entry,
                &signing_app.installed_app_id)
        });
        let mut sigs: Vec<serde_json::Value> = futures::future::join_all(futures).await;
        all.append(&mut sigs);
    }
    Ok(all)
}

/// True if `err` is one of the messages we see when the conductor's
/// admin WebSocket can't be reached - either the conductor closed the
/// connection (10054) or the process is gone entirely (10061).
fn is_conductor_unreachable_error(err: &str) -> bool {
    use crate::hc::ZomeErrorKind as K;
    matches!(flowsta_hc_lines::kind_of_message(err), K::ConnectionRefused | K::ConnectionClosed | K::NoAnswer)
}

/// Shared setup: open admin WS, ensure all apps enabled, list apps and
/// filter to the bundled signing-DNA version. Returns the admin WS, the
/// app port, the full app list (linked-agent discovery needs identity
/// app entries), and the filtered signing apps.
pub(crate) async fn open_signing_conductor(
    state: &Arc<AppState>,
) -> Result<(holochain_client::AdminWebsocket, u16,
            Vec<holochain_client::AppInfo>,
            Vec<holochain_client::AppInfo>), String> {
    use holochain_client::AdminWebsocket;

    let (admin_port, app_port) = crate::hc::line_ports(state, crate::hc::Line::V06)?;

    let admin_ws = AdminWebsocket::connect(
        format!("localhost:{}", admin_port),
        Some(crate::conductor::node_origin()),
    ).await.map_err(|e| format!("Admin WS: {}", e))?;

    crate::dna::ensure_apps_enabled(&admin_ws, state).await;

    let apps = admin_ws.list_apps(None).await.map_err(|e| format!("list_apps: {}", e))?;
    let signing_apps: Vec<_> = apps.iter()
        .filter(|a| a.installed_app_id ==
            crate::dna::make_app_id("signing", crate::dna::BUNDLED_SIGNING_VERSION))
        .cloned()
        .collect();
    Ok((admin_ws, app_port, apps, signing_apps))
}

/// Apply the reverse `superseded_by` pointer in place. The chain only
/// records the forward `supersedes` link; the frontend needs the reverse
/// so amended records drop out of the active list. Scoped within whatever
/// batch is passed in.
pub(crate) fn apply_superseded_by(signatures: &mut [serde_json::Value]) {
    // A record carried from the old line keeps the `supersedes` it was
    // signed with, which names the OLD hash of the record it amended; that
    // record's carried copy is the row here, under its new hash. Re-point
    // first, or an amendment and its original both show as current (seen
    // on beta8 for a migrated identity's web-era pair).
    let carried: std::collections::HashMap<String, String> = signatures.iter()
        .filter_map(|s| Some((s.get("original_action_hash")?.as_str()?.to_string(), s.get("action_hash")?.as_str()?.to_string())))
        .collect();
    if !carried.is_empty() {
        for sig in signatures.iter_mut() {
            let Some(sup) = sig.get("supersedes").and_then(|v| v.as_str()).map(String::from) else { continue };
            if let Some(new_hash) = carried.get(&sup) {
                sig["supersedes"] = serde_json::Value::String(new_hash.clone());
            }
        }
    }
    let map: std::collections::HashMap<String, String> = signatures.iter()
        .filter_map(|s| {
            let action_hash = s.get("action_hash")?.as_str()?.to_string();
            let supersedes = s.get("supersedes")?.as_str()?.to_string();
            Some((supersedes, action_hash))
        })
        .collect();
    if map.is_empty() { return; }
    for sig in signatures.iter_mut() {
        let action_hash = match sig.get("action_hash").and_then(|h| h.as_str()) {
            Some(h) => h.to_string(),
            None => continue,
        };
        if let Some(superseded_by) = map.get(&action_hash) {
            if let Some(obj) = sig.as_object_mut() {
                obj.insert(
                    "superseded_by".to_string(),
                    serde_json::Value::String(superseded_by.clone()),
                );
            }
        }
    }
}

/// Returns own signatures only. Split from the linked-agent fetch so the
/// frontend can run both in parallel with independent retry loops; the
/// linked path is the cold-start bottleneck and shouldn't gate the local
/// query that resolves in milliseconds. Returns `Err` on any version
/// failure so the frontend can retry - silently masking failures as `[]`
/// is what caused beta7 to display a 4/6 partial count on cold start.
#[tauri::command]
pub async fn get_my_own_signatures(
    state: State<'_, Arc<AppState>>,
    app_handle: tauri::AppHandle,
) -> Result<Vec<serde_json::Value>, String> {
    match get_my_own_signatures_inner(state.inner()).await {
        Ok(sigs) => Ok(sigs),
        Err(e) => {
            if !is_conductor_unreachable_error(&e) { return Err(e); }
            // A poll that lands during a lock (the conductor is being shut
            // down on purpose) has nothing to restart - say so quietly.
            if state.vault_config.lock().unwrap().is_none() {
                log::info!("[get_my_own_signatures] conductor unreachable while locked - nothing to restart");
                return Err(e);
            }
            log::warn!(
                "[get_my_own_signatures] conductor unreachable ({}) - running watchdog",
                e,
            );
            if let Err(re) = ensure_conductor_alive(state.inner(), &app_handle).await {
                log::warn!(
                    "[get_my_own_signatures] watchdog could not restart conductor: {}",
                    re,
                );
            }
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            get_my_own_signatures_inner(state.inner()).await
        }
    }
}

pub(crate) async fn get_my_own_signatures_inner(
    state: &Arc<AppState>,
) -> Result<Vec<serde_json::Value>, String> {
    // No 0.6 line (an identity born on 1.7.0): the 0.7 cell is the whole story.
    if crate::hc::line_ports(state, crate::hc::Line::V06).is_err() {
        let mut signatures = crate::signing_07::own_signatures(state).await?;
        apply_superseded_by(&mut signatures);
        return Ok(signatures);
    }
    let (admin_ws, app_port, _apps, signing_apps) = open_signing_conductor(state).await?;
    if signing_apps.is_empty() { return Ok(Vec::new()); }

    let results = futures::future::join_all(
        signing_apps.iter()
            .map(|app| query_own_sigs_for_version(state, &admin_ws, app_port, app)),
    ).await;
    // Any single-version failure surfaces as Err so the frontend retries.
    let mut signatures: Vec<serde_json::Value> = Vec::new();
    for r in results {
        signatures.extend(r?);
    }
    if crate::hc::active_line(state) == crate::hc::Line::V07 {
        let from_07 = crate::signing_07::own_signatures(state).await?;
        signatures = crate::signing_07::merge_own(signatures, from_07);
    }
    log::info!(
        "[get_my_own_signatures] {} sig(s) from {} version(s)",
        signatures.len(), signing_apps.len(),
    );
    apply_superseded_by(&mut signatures);
    Ok(signatures)
}

/// Wire-format result for `get_my_linked_signatures`. The `has_linked_agents`
/// flag lets the frontend distinguish two zero-signature cases:
///   - `has_linked_agents=false`: the agent has no linked accounts - the
///     empty result is authoritative, frontend can promote to loaded.
///   - `has_linked_agents=true`: linked accounts exist but returned no
///     sigs - could be legitimate, or cold-DHT-not-yet-gossiped, so the
///     frontend should keep retrying.
#[derive(serde::Serialize)]
pub struct LinkedSignaturesResult {
    pub signatures: Vec<serde_json::Value>,
    pub has_linked_agents: bool,
}

/// A linked-signatures read unanswered this long is a fault, not a cold start.
const LINKED_READ_IS_SLOW_AFTER: std::time::Duration = std::time::Duration::from_secs(8 * 60);

static LINKED_READ_UNANSWERED_SINCE: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// How long the linked-signatures read has gone unanswered, counting from
/// the first failure after its last answer; `None` once it answers.
fn linked_read_streak(answered: bool, now: std::time::Instant) -> Option<std::time::Duration> {
    let mut since = LINKED_READ_UNANSWERED_SINCE.lock().unwrap();
    next_streak(&mut since, answered, now)
}

fn next_streak(since: &mut Option<std::time::Instant>, answered: bool, now: std::time::Instant) -> Option<std::time::Duration> {
    if answered {
        *since = None;
        return None;
    }
    Some(now.duration_since(*since.get_or_insert(now)))
}

#[cfg(test)]
mod linked_read_streak_tests {
    use super::next_streak;
    use std::time::{Duration, Instant};

    #[test]
    fn a_streak_runs_from_the_first_failure_and_ends_at_an_answer() {
        let t0 = Instant::now();
        let mut since = None;
        assert_eq!(next_streak(&mut since, false, t0), Some(Duration::ZERO));
        assert_eq!(next_streak(&mut since, false, t0 + Duration::from_secs(300)), Some(Duration::from_secs(300)));
        assert_eq!(next_streak(&mut since, true, t0 + Duration::from_secs(310)), None);
        assert_eq!(next_streak(&mut since, false, t0 + Duration::from_secs(900)), Some(Duration::ZERO), "a new streak after an answer");
    }
}

/// Returns signatures from linked agents only. Split from the own-sigs
/// fetch - the cold-DHT `get_links` here can take minutes, so it must
/// not gate the local own-sigs result. Returns `Err` on any sig query
/// failure (per-version) so the frontend can retry without confusing
/// "timed out" with "no sigs".
#[tauri::command]
pub async fn get_my_linked_signatures(
    state: State<'_, Arc<AppState>>,
    app_handle: tauri::AppHandle,
) -> Result<LinkedSignaturesResult, String> {
    match get_my_linked_signatures_inner(state.inner()).await {
        Ok(r) => Ok(r),
        Err(e) => {
            if !is_conductor_unreachable_error(&e) { return Err(e); }
            // A poll that lands during a lock (the conductor is being shut
            // down on purpose) has nothing to restart - say so quietly.
            if state.vault_config.lock().unwrap().is_none() {
                log::info!("[get_my_linked_signatures] conductor unreachable while locked - nothing to restart");
                return Err(e);
            }
            log::warn!(
                "[get_my_linked_signatures] conductor unreachable ({}) - running watchdog",
                e,
            );
            if let Err(re) = ensure_conductor_alive(state.inner(), &app_handle).await {
                log::warn!(
                    "[get_my_linked_signatures] watchdog could not restart conductor: {}",
                    re,
                );
            }
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            get_my_linked_signatures_inner(state.inner()).await
        }
    }
}

pub(crate) async fn get_my_linked_signatures_inner(
    state: &Arc<AppState>,
) -> Result<LinkedSignaturesResult, String> {
    // No 0.6 line: an identity born on 1.7.0, or a moved one whose 0.6 line
    // has retired. The linked agents are the other devices' keys and, for
    // an identity that came from a web account, its web key: the move
    // carried that key's signatures to 0.7 under the same signer, so the
    // 0.7 line answers for it (beta6 asked only the device keys and showed
    // a migrated identity's web-era signatures as none).
    if crate::hc::line_ports(state, crate::hc::Line::V06).is_err() {
        let devices = other_device_keys(state).await;
        let mut keys = devices.clone().unwrap_or_default();
        // And the identity's own key, when this device runs a key of its
        // own: what the identity signed under it (its first device, or two
        // installs that shared it and each took a key of their own since)
        // is listed whether or not a device still runs as it. Until 11-13
        // it was asked only as some device's key, so an identity with no
        // device left on it listed none of those signatures.
        // (Only once the devices are read: "not read yet" below still asks again.)
        // (Never for an identity whose first device had a key of its own
        // from the start, while that device is its only one: nothing ever
        // ran as the identity's key, so there is nothing to ask a cold
        // network for every few seconds.)
        let first_with_own_key = keys.is_empty() && state.vault_config.lock().unwrap().as_ref().is_some_and(|c| c.conductor_seed.is_some() && !c.joined_existing);
        if let (true, false, Some(identity), Some(own)) = (devices.is_ok(), first_with_own_key, identity_agent_key(state), own_conductor_key(state)) {
            if identity.get_raw_32() != own.get_raw_32() && !keys.iter().any(|k| k.get_raw_32() == identity.get_raw_32()) {
                keys.push(identity);
            }
        }
        if let Some(cached) = state.linked_web_agent_key.lock().unwrap().clone() {
            match base64_standard_decode(&cached) {
                Ok(raw) if raw.len() == 39 => {
                    let web = holochain_types::prelude::AgentPubKey::from_raw_39(raw);
                    if !keys.contains(&web) {
                        keys.push(web);
                    }
                }
                _ => log::warn!("[get_my_linked_signatures] cached web agent key not decodable - web-era signatures not asked"),
            }
        }
        if keys.is_empty() {
            // Devices not read is not one device: the page takes "none" as
            // settled and stops asking, so it waits for a real read.
            if let Err(e) = devices {
                return Err(format!("the identity's devices not read yet ({}) - retry", e));
            }
            log::info!("[get_my_linked_signatures] one device, no web key - no linked agents by construction (0.7)");
            return Ok(LinkedSignaturesResult { signatures: Vec::new(), has_linked_agents: false });
        }
        log::info!("[get_my_linked_signatures] querying {} linked agent(s) on the 0.7 line", keys.len());
        // Every device carried the same records: one row per original.
        // Both callers pass the error on unlogged (the route drops it as
        // best-effort), so the log is the one place that says why.
        let read = crate::signing_07::linked_signatures(state, &keys).await;
        let unanswered_for = linked_read_streak(read.is_ok(), std::time::Instant::now());
        let read = read.map_err(|e| {
            // A conductor's first network read after a start takes minutes
            // (every page poll in that time fails the same way): that is
            // waiting, said once a minute at most. A read still unanswered
            // after LINKED_READ_IS_SLOW_AFTER is a fault worth a warning.
            match unanswered_for {
                Some(d) if d >= LINKED_READ_IS_SLOW_AFTER => log::warn!("[get_my_linked_signatures] the 0.7 line has not answered for {} linked agent(s) in {} min: {}", keys.len(), d.as_secs() / 60, e),
                Some(d) if d.as_secs() % 60 < 20 => log::info!("[get_my_linked_signatures] the 0.7 line has not answered yet for {} linked agent(s) (its first network read after a start takes a few minutes)", keys.len()),
                _ => {}
            }
            e
        })?;
        let mut signatures = crate::signing_07::one_copy_per_original(read);
        apply_superseded_by(&mut signatures);
        log::info!("[get_my_linked_signatures] {} sig(s) on the 0.7 line", signatures.len());
        return Ok(LinkedSignaturesResult { signatures, has_linked_agents: true });
    }
    let (admin_ws, app_port, apps, signing_apps) = open_signing_conductor(state).await?;
    if signing_apps.is_empty() {
        return Ok(LinkedSignaturesResult {
            signatures: Vec::new(),
            has_linked_agents: false,
        });
    }

    let cached_web_key = state.linked_web_agent_key.lock().unwrap().clone();
    // Auto-link races with the conductor-ready event that drives the
    // first refresh - if conductor reports ready before auto-link
    // finishes populating `linked_web_agent_key`, an empty linked_keys
    // result is a false negative ("not yet ready" misread as
    // "no linked agents") and the frontend would promote to a 4/6
    // partial display. Return Err so the frontend retries; the
    // `profile-synced` event fires the next refresh once auto-link
    // is done.
    //
    // Device-hosted vaults never auto-link (there is no web account to
    // link against), so the race doesn't exist for them - waiting here
    // would keep the signatures view on "loading" forever. They resolve
    // linked agents purely through the identity DNA's link graph (which
    // is how a migrated account still sees its pre-upgrade signatures).
    let device_hosted = {
        let config = state.vault_config.lock().unwrap();
        config
            .as_ref()
            .map(|c| c.hosting_model.as_deref() == Some("device-hosted"))
            .unwrap_or(false)
    };
    if cached_web_key.is_none() && !device_hosted {
        return Err("auto-link not yet complete (cached web agent key unset)".to_string());
    }

    // A native device-hosted account (created here via A3, never migrated)
    // has NO linked agents by construction: its DID is its own device key,
    // and it was never linked to a web account. Skip the identity-link-graph
    // walk entirely - otherwise a brand-new account sits on the signatures
    // "warming up" spinner waiting out the cold production DHT, trying to
    // prove an emptiness that is definitional. A migrated/restored account's
    // DID embeds its original (different) key, so this stays false for them
    // and the link-graph walk runs as before to surface pre-upgrade sigs.
    let is_native = {
        let config = state.vault_config.lock().unwrap();
        config
            .as_ref()
            .map(|c| c.did == format!("did:flowsta:{}", c.agent_pub_key))
            .unwrap_or(false)
    };
    // ...unless the identity is on more than one device: each device signs
    // with a key of its own, and those signatures are this person's too.
    // Asked only when the rest holds; a list not read is not one device.
    if device_hosted && is_native && cached_web_key.is_none() {
        let joined = state.vault_config.lock().unwrap().as_ref().map(|c| c.joined_existing).unwrap_or(false);
        let other_devices = joined
            || identity_device_keys(state)
                .await
                .map_err(|e| format!("the identity's devices not read yet ({}) - retry", e))?
                .len()
                > 1;
        if !other_devices {
            log::info!("[get_my_linked_signatures] native account - no linked agents by construction");
            return Ok(LinkedSignaturesResult {
                signatures: Vec::new(),
                has_linked_agents: false,
            });
        }
    }

    let had_cache = cached_web_key.is_some();
    let (linked_keys, dht_settled) =
        fetch_linked_agent_keys(state, &admin_ws, app_port, &apps, cached_web_key).await;
    if linked_keys.is_empty() {
        // Only a completed DHT walk (or a cached key) can prove "no linked
        // agents". A cold-DHT timeout on a cacheless vault - e.g. freshly
        // phrase-restored - is UNKNOWN: report Err so the frontend keeps
        // its background retry alive instead of freezing on a false
        // "authoritative empty" for the whole session.
        // That includes a cell that is still starting: with an earlier web
        // key known, an empty list can only mean the lookup did not run.
        if !dht_settled {
            let _ = had_cache;
            return Err("linked agents unresolved (network or cells not ready) - retry".to_string());
        }
        log::info!("[get_my_linked_signatures] no linked agents - authoritative empty");
        return Ok(LinkedSignaturesResult {
            signatures: Vec::new(),
            has_linked_agents: false,
        });
    }
    log::info!("[get_my_linked_signatures] querying {} linked agent(s)", linked_keys.len());

    let results = futures::future::join_all(
        signing_apps.iter()
            .map(|app| query_linked_sigs_for_version(state, &admin_ws, app_port, app, &linked_keys)),
    ).await;
    let mut signatures: Vec<serde_json::Value> = Vec::new();
    for r in results {
        signatures.extend(r?);
    }
    if crate::hc::active_line(state) == crate::hc::Line::V07 {
        let from_07 = crate::signing_07::linked_signatures(state, &linked_keys).await?;
        signatures = crate::signing_07::merge_own(signatures, from_07);
    }
    log::info!("[get_my_linked_signatures] {} sig(s)", signatures.len());
    apply_superseded_by(&mut signatures);
    Ok(LinkedSignaturesResult {
        signatures,
        has_linked_agents: true,
    })
}

/// Local signatures for one file hash - the Sign It page's OFFLINE
/// duplicate check ("you already signed this") when the API cannot be
/// reached. The frontend has called this since the page was built; the
/// command did not exist, so the check was silently dead.
#[tauri::command]
pub async fn get_signatures_for_hash(
    file_hash: String,
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<serde_json::Value>, String> {
    let wanted = file_hash.trim().to_lowercase();
    let all = get_my_signatures_inner(state.inner()).await?;
    Ok(all
        .into_iter()
        .filter(|v| {
            v.get("file_hash")
                .and_then(|h| h.as_str())
                .map(|h| h.eq_ignore_ascii_case(&wanted))
                .unwrap_or(false)
        })
        .collect())
}

/// Combined own + linked fetch, used by `export_all_data` where the
/// caller wants a single blocking result and is happy to wait. The
/// interactive UI uses `get_my_own_signatures` + `get_my_linked_signatures`
/// in parallel instead.
#[tauri::command]
pub async fn get_my_signatures(
    state: State<'_, Arc<AppState>>,
    app_handle: tauri::AppHandle,
) -> Result<Vec<serde_json::Value>, String> {
    match get_my_signatures_inner(state.inner()).await {
        Ok(sigs) => Ok(sigs),
        Err(e) => {
            if !is_conductor_unreachable_error(&e) { return Err(e); }
            // A poll that lands during a lock (the conductor is being shut
            // down on purpose) has nothing to restart - say so quietly.
            if state.vault_config.lock().unwrap().is_none() {
                log::info!("[get_my_signatures] conductor unreachable while locked - nothing to restart");
                return Err(e);
            }
            log::warn!(
                "[get_my_signatures] conductor unreachable ({}) - running watchdog",
                e,
            );
            if let Err(re) = ensure_conductor_alive(state.inner(), &app_handle).await {
                log::warn!(
                    "[get_my_signatures] watchdog could not restart conductor: {}",
                    re,
                );
            }
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            get_my_signatures_inner(state.inner()).await
        }
    }
}

async fn get_my_signatures_inner(
    state: &Arc<AppState>,
) -> Result<Vec<serde_json::Value>, String> {
    // No 0.6 line (an identity born on 1.7.0): own and other-device
    // records from the 0.7 cell, best effort as below.
    if crate::hc::line_ports(state, crate::hc::Line::V06).is_err() {
        let mut signatures = crate::signing_07::own_signatures(state).await?;
        let keys = other_device_keys(state).await.unwrap_or_else(|e| {
            log::warn!("[get_my_signatures] the identity's devices not read (0.7): {} - other devices' signatures left out", e);
            Vec::new()
        });
        if !keys.is_empty() {
            match crate::signing_07::linked_signatures(state, &keys).await {
                Ok(linked) => {
                    let existing: std::collections::HashSet<String> = signatures.iter().filter_map(|s| s.get("action_hash").and_then(|h| h.as_str()).map(String::from)).collect();
                    signatures.extend(linked.into_iter().filter(|s| s.get("action_hash").and_then(|h| h.as_str()).map(|h| !existing.contains(h)).unwrap_or(false)));
                }
                Err(e) => log::warn!("[get_my_signatures] other devices' signatures not read (0.7): {}", e),
            }
        }
        apply_superseded_by(&mut signatures);
        return Ok(signatures);
    }
    let (admin_ws, app_port, apps, signing_apps) = open_signing_conductor(state).await?;
    if signing_apps.is_empty() { return Ok(Vec::new()); }

    let cached_web_key = state.linked_web_agent_key.lock().unwrap().clone();
    let own_future = futures::future::join_all(
        signing_apps.iter()
            .map(|app| query_own_sigs_for_version(state, &admin_ws, app_port, app)),
    );
    let keys_future = fetch_linked_agent_keys(state, &admin_ws, app_port, &apps, cached_web_key);
    let (own_results, (linked_keys, _dht_settled)) = tokio::join!(own_future, keys_future);

    // Best-effort: this combined call is for `export_all_data` where a
    // missing per-version result shouldn't fail the whole export.
    let mut signatures: Vec<serde_json::Value> = own_results.into_iter()
        .filter_map(|r| r.ok())
        .flatten()
        .collect();
    if crate::hc::active_line(state) == crate::hc::Line::V07 {
        match crate::signing_07::own_signatures(state).await {
            Ok(from_07) => signatures = crate::signing_07::merge_own(signatures, from_07),
            Err(e) => log::warn!("[get_my_signatures] the 0.7 cell did not answer (0.6 view only): {}", e),
        }
    }
    log::info!(
        "Loaded {} own signatures from {} signing DNA version(s)",
        signatures.len(), signing_apps.len(),
    );

    if !linked_keys.is_empty() {
        log::info!("Found {} linked agent(s), querying their signatures", linked_keys.len());
        let linked_results = futures::future::join_all(
            signing_apps.iter()
                .map(|app| query_linked_sigs_for_version(state, &admin_ws, app_port, app, &linked_keys)),
        ).await;
        let mut linked_sigs: Vec<serde_json::Value> = linked_results.into_iter()
            .filter_map(|r| r.ok())
            .flatten()
            .collect();
        if crate::hc::active_line(state) == crate::hc::Line::V07 {
            match crate::signing_07::linked_signatures(state, &linked_keys).await {
                Ok(from_07) => linked_sigs = crate::signing_07::merge_own(linked_sigs, from_07),
                Err(e) => log::warn!("[get_my_signatures] linked signatures on the 0.7 cell not read: {}", e),
            }
        }
        if !linked_sigs.is_empty() {
            log::info!("Found {} signatures from linked agents", linked_sigs.len());
            let existing: std::collections::HashSet<String> = signatures.iter()
                .filter_map(|s| s.get("action_hash").and_then(|h| h.as_str()).map(String::from))
                .collect();
            for sig in linked_sigs {
                let hash = sig.get("action_hash").and_then(|h| h.as_str()).unwrap_or("").to_string();
                if !hash.is_empty() && !existing.contains(&hash) {
                    signatures.push(sig);
                }
            }
        }
    }

    apply_superseded_by(&mut signatures);
    log::info!("Total signatures (own + linked): {}", signatures.len());
    Ok(signatures)
}

/// Revoke a signature by action hash. Creates a RevocationEntry on the DHT.
#[tauri::command]
pub async fn revoke_signature(
    action_hash_hex: String,
    reason: Option<String>,
    state: State<'_, Arc<AppState>>,
) -> Result<String, String> {
    revoke_signature_inner(state.inner(), action_hash_hex, reason).await
}

/// Commit a revocation against one of this agent's signature records.
/// Shared by the in-app flow and web-delegated management.
///
/// Right after an unlock the conductor advertises readiness before the
/// cells truly are - the first admin round-trip (authorize credentials)
/// or zome call can fail with a transient internal error. Retry those,
/// like set_thumbnail does.
pub(crate) async fn revoke_signature_inner(
    state: &Arc<AppState>,
    action_hash_hex: String,
    reason: Option<String>,
) -> Result<String, String> {
    let mut last_err = String::new();
    for attempt in 1..=3u32 {
        match revoke_signature_attempt(state, action_hash_hex.clone(), reason.clone()).await {
            Ok(h) => return Ok(h),
            Err(e) => {
                use crate::hc::ZomeErrorKind as K;
                last_err = e;
                let kind = flowsta_hc_lines::kind_of_message(&last_err);
                // Stale cached grant (chain reset) → drop the cache so the
                // retry re-authorizes fresh credentials.
                if kind == K::Unauthorized {
                    invalidate_cell_credentials(state);
                }
                let transient = last_err.contains(AUTH_CREDS)
                    || matches!(kind, K::Unauthorized | K::CellNotRunning | K::Timeout | K::ChainHeadMoved | K::Internal);
                log::warn!("revoke_signature attempt {}/3 failed: {}", attempt, last_err);
                if !transient || attempt == 3 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            }
        }
    }
    Err(last_err)
}

async fn revoke_signature_attempt(
    state: &Arc<AppState>,
    action_hash_hex: String,
    reason: Option<String>,
) -> Result<String, String> {
    use holochain_client::{AdminWebsocket, AppWebsocket,
        CellInfo, IssueAppAuthenticationTokenPayload, ZomeCallTarget};
    use holochain_types::prelude::ExternIO;

    if crate::hc::active_line(state) == crate::hc::Line::V07 {
        let bytes = hex::decode(&action_hash_hex).map_err(|_| "Invalid action hash hex".to_string())?;
        return crate::signing_07::revoke_signature(state, bytes, reason).await;
    }

    let conductor_ports = {
        let sup = crate::conductor::supervisor();
        // The 0.6 line's ports; an identity whose records are on 0.7 alone
        // takes the 0.7 branch of the call below and never reads them.
        sup.session().and_then(|_| sup.ports(crate::hc::Line::V06).or_else(|| (crate::hc::active_line(&state) == crate::hc::Line::V07).then_some((0, 0))))
    };

    let (admin_port, app_port) = conductor_ports.ok_or("Conductor not running")?;
    let signing_app_id = crate::dna::make_app_id("signing", crate::dna::BUNDLED_SIGNING_VERSION);

    let admin_ws = AdminWebsocket::connect(
        format!("localhost:{}", admin_port),
        Some(crate::conductor::node_origin()),
    ).await.map_err(|e| format!("Admin WS: {}", e))?;

    crate::dna::ensure_apps_enabled(&admin_ws, state).await;

    let apps = admin_ws.list_apps(None).await.map_err(|e| format!("list_apps: {}", e))?;
    let signing_app = apps.iter().find(|a| a.installed_app_id == signing_app_id)
        .ok_or("Signing DNA not installed")?;

    let role_name = signing_app.cell_info.keys()
        .find(|k| k.starts_with("flowsta_signing"))
        .ok_or("No signing role")?.clone();

    let cell_id = signing_app.cell_info[&role_name].iter()
        .find_map(|c| match c {
            CellInfo::Provisioned(p) => Some(p.cell_id.clone()),
            _ => None,
        })
        .ok_or("No provisioned signing cell")?;

    let credentials = cell_signer(state, &admin_ws, &signing_app_id, &cell_id).await?;

    let issued = admin_ws.issue_app_auth_token(
        IssueAppAuthenticationTokenPayload::for_installed_app_id(signing_app_id),
    ).await.map_err(|e| format!("auth token: {}", e))?;

    let signer = credentials;
    let app_ws = AppWebsocket::connect_with_config(
        format!("localhost:{}", app_port),
        long_request_ws_config(),
        issued.token, signer,
        Some(crate::conductor::node_origin()),
    ).await.map_err(|e| format!("App WS: {}", e))?;

    // Build the RevokeInput payload - must use ActionHash type (not raw bytes)
    #[derive(serde::Serialize)]
    struct RevokeInput {
        signature_action: holochain_types::prelude::ActionHash,
        reason: Option<String>,
    }

    let action_bytes = hex::decode(&action_hash_hex)
        .map_err(|_| "Invalid action hash hex".to_string())?;

    let action_hash = holochain_types::prelude::ActionHash::from_raw_39(action_bytes.clone());

    let payload = RevokeInput {
        signature_action: action_hash,
        reason,
    };

    let payload_mp = rmp_serde::to_vec_named(&payload)
        .map_err(|e| format!("MessagePack: {}", e))?;

    let _calling = flowsta_hc_lines::calling(crate::hc::Line::V06);
    let result = app_ws.call_zome(
        ZomeCallTarget::RoleName(role_name.into()),
        "signing".into(),
        "revoke_signature".into(),
        ExternIO::from(payload_mp),
    ).await.map_err(|e| format!("revoke_signature zome call: {}", e))?;

    let revocation_hash = hex::encode(result.as_bytes());
    log::info!("Signature revoked, revocation_hash: {}", revocation_hash);

    Ok(revocation_hash)
}

/// Store a thumbnail for a signature on the local signing DNA.
/// Always targets v1.3 which has the set_thumbnail zome function.
/// The v1.3 coordinator doesn't require the signature to exist locally,
/// so thumbnails can be set for signatures from any DNA version.
#[tauri::command]
pub async fn set_thumbnail(
    action_hash_hex: String,
    thumbnail: String,
    state: State<'_, Arc<AppState>>,
) -> Result<String, String> {
    set_thumbnail_inner(state.inner(), action_hash_hex, thumbnail).await
}

/// Commit a thumbnail against a signature record on the device signing
/// cell. Shared by the in-app flow and web-delegated publishing.
pub(crate) async fn set_thumbnail_inner(
    state: &Arc<AppState>,
    action_hash_hex: String,
    thumbnail: String,
) -> Result<String, String> {
    use holochain_client::{AdminWebsocket, AppWebsocket,
        CellInfo, IssueAppAuthenticationTokenPayload, ZomeCallTarget};
    use holochain_types::prelude::ExternIO;

    if crate::hc::active_line(state) == crate::hc::Line::V07 {
        let bytes = hex::decode(&action_hash_hex).map_err(|e| format!("Invalid action hash hex: {}", e))?;
        return crate::signing_07::set_thumbnail(state, bytes, thumbnail).await;
    }

    let conductor_ports = {
        let sup = crate::conductor::supervisor();
        // The 0.6 line's ports; an identity whose records are on 0.7 alone
        // takes the 0.7 branch of the call below and never reads them.
        sup.session().and_then(|_| sup.ports(crate::hc::Line::V06).or_else(|| (crate::hc::active_line(&state) == crate::hc::Line::V07).then_some((0, 0))))
    };

    let (admin_port, app_port) = conductor_ports.ok_or("Conductor not running")?;
    let signing_app_id = crate::dna::make_app_id("signing", crate::dna::BUNDLED_SIGNING_VERSION);

    let admin_ws = AdminWebsocket::connect(
        format!("localhost:{}", admin_port),
        Some(crate::conductor::node_origin()),
    ).await.map_err(|e| format!("Admin WS: {}", e))?;

    crate::dna::ensure_apps_enabled(&admin_ws, state).await;

    let apps = admin_ws.list_apps(None).await.map_err(|e| format!("list_apps: {}", e))?;
    let signing_app = apps.iter().find(|a| a.installed_app_id == signing_app_id)
        .ok_or("Signing DNA not installed")?;

    let role_name = signing_app.cell_info.keys()
        .find(|k| k.starts_with("flowsta_signing"))
        .ok_or("No signing role")?.clone();

    let cell_id = signing_app.cell_info[&role_name].iter()
        .find_map(|c| match c {
            CellInfo::Provisioned(p) => Some(p.cell_id.clone()),
            _ => None,
        })
        .ok_or("No provisioned signing cell")?;

    let credentials = cell_signer(state, &admin_ws, &signing_app_id, &cell_id).await?;

    let issued = admin_ws.issue_app_auth_token(
        IssueAppAuthenticationTokenPayload::for_installed_app_id(signing_app_id),
    ).await.map_err(|e| format!("auth token: {}", e))?;

    let signer = credentials;
    let app_ws = AppWebsocket::connect_with_config(
        format!("localhost:{}", app_port),
        retryable_request_ws_config(),
        issued.token, signer,
        Some(crate::conductor::node_origin()),
    ).await.map_err(|e| format!("App WS: {}", e))?;

    let action_hash_bytes = hex::decode(&action_hash_hex)
        .map_err(|e| format!("Invalid action hash hex: {}", e))?;
    let action_hash = holochain_types::prelude::ActionHash::from_raw_39(action_hash_bytes);

    #[derive(serde::Serialize)]
    struct SetThumbnailInput {
        signature_action: holochain_types::prelude::ActionHash,
        thumbnail: String,
    }

    let payload = SetThumbnailInput {
        signature_action: action_hash,
        thumbnail,
    };

    let payload_mp = rmp_serde::to_vec_named(&payload)
        .map_err(|e| format!("MessagePack: {}", e))?;

    // The zome opens with a NETWORK link lookup on the signature's DHT
    // neighborhood; on a cold vault that query can time out ("response
    // channel dropped"). The first attempt warms the path, so retry the
    // transient network timeouts a couple of times before giving up.
    // (Durable fix is zome-side: that lookup only ever finds self-authored
    // links and should read locally - rides the next signing-DNA rev.)
    let mut last_err = String::new();
    for attempt in 1..=3u32 {
        let started = std::time::Instant::now();
        let _calling = flowsta_hc_lines::calling(crate::hc::Line::V06);
        match app_ws
            .call_zome(
                ZomeCallTarget::RoleName(role_name.clone().into()),
                "signing".into(),
                "set_thumbnail".into(),
                ExternIO::from(payload_mp.clone()),
            )
            .await
        {
            Ok(result) => {
                let thumb_hash = hex::encode(result.as_bytes());
                log::info!(
                    "Thumbnail set on DHT in {:?} (attempt {}), hash: {}",
                    started.elapsed(),
                    attempt,
                    thumb_hash
                );
                return Ok(thumb_hash);
            }
            Err(e) => {
                use crate::hc::ZomeErrorKind as K;
                let kind = flowsta_hc_lines::client::kind_06(&e);
                last_err = format!("{}", e);
                if kind == K::Unauthorized {
                    // Stale cached grant - invalidate so the NEXT call (this
                    // connection's signer is already built) re-authorizes.
                    invalidate_cell_credentials(state);
                }
                // Only failures that wrote nothing: the conductor's own
                // network timeout, or a chain head that moved.
                let transient = matches!(kind, K::Timeout | K::ChainHeadMoved);
                log::warn!(
                    "set_thumbnail attempt {}/3 failed after {:?}: {}",
                    attempt,
                    started.elapsed(),
                    last_err
                );
                if !transient || attempt == 3 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            }
        }
    }
    Err(format!("set_thumbnail zome call: {}", last_err))
}

/// Commit a SignatureRecord to the signing DNA via the local conductor.
/// Returns the ActionHash as a base64-encoded string.
pub(crate) async fn commit_signature_to_dht(
    state: &Arc<AppState>,
    admin_port: u16,
    app_port: u16,
    file_hash: &[u8],
    signed_at: i64,
    intent: Option<&str>,
    ai_generation: Option<&str>,
    content_rights: Option<&serde_json::Value>,
    integrity_report: Option<&serde_json::Value>,
    perceptual_hash: Option<&serde_json::Value>,
    // v1.3+ optional fields. supersedes is the raw 39-byte action_hash
    // of the signature this one replaces (chain backpointer). Older DNA
    // versions ignore unknown fields, so passing None on v1.0-v1.2 is safe.
    comment: Option<&str>,
    supersedes: Option<&[u8]>,
) -> Result<String, String> {
    use holochain_client::{AdminWebsocket, AppWebsocket,
        CellInfo, IssueAppAuthenticationTokenPayload, ZomeCallTarget};
    use holochain_types::prelude::ExternIO;

    // An identity whose records have moved signs on the 0.7 line.
    if crate::hc::active_line(state) == crate::hc::Line::V07 {
        return commit_signature_07(state, file_hash, signed_at, intent, ai_generation, content_rights, integrity_report, perceptual_hash, comment, supersedes).await;
    }

    let signing_app_id = crate::dna::make_app_id("signing", crate::dna::BUNDLED_SIGNING_VERSION);

    // Connect to admin WS
    let admin_ws = AdminWebsocket::connect(
        format!("localhost:{}", admin_port),
        Some(crate::conductor::node_origin()),
    )
    .await
    .map_err(|e| format!("Admin WS connect failed: {}", e))?;

    // Ensure all apps are enabled - conductor may disable cells on restart
    crate::dna::ensure_apps_enabled(&admin_ws, state).await;

    // Find the signing app and its provisioned cell
    let apps = admin_ws
        .list_apps(None)
        .await
        .map_err(|e| format!("list_apps failed: {}", e))?;

    let signing_app = apps
        .iter()
        .find(|a| a.installed_app_id == signing_app_id)
        .ok_or_else(|| format!("Signing DNA not installed ({})", signing_app_id))?;

    let role_name = signing_app
        .cell_info
        .keys()
        .find(|k| k.starts_with("flowsta_signing"))
        .ok_or("No flowsta_signing role found")?
        .clone();

    let cell_info_list = &signing_app.cell_info[&role_name];
    let cell_id = cell_info_list
        .iter()
        .find_map(|c| match c {
            CellInfo::Provisioned(p) => Some(p.cell_id.clone()),
            _ => None,
        })
        .ok_or("No provisioned signing cell")?;

    let credentials = cell_signer(state, &admin_ws, &signing_app_id, &cell_id).await?;

    // Issue auth token
    let issued = admin_ws
        .issue_app_auth_token(
            IssueAppAuthenticationTokenPayload::for_installed_app_id(signing_app_id),
        )
        .await
        .map_err(|e| format!("issue_app_auth_token failed: {}", e))?;

    let signer = credentials;
    let app_ws = AppWebsocket::connect_with_config(
        format!("localhost:{}", app_port),
        long_request_ws_config(),
        issued.token,
        signer,
        Some(crate::conductor::node_origin()),
    )
    .await
    .map_err(|e| format!("App WS connect failed: {}", e))?;

    // Build the SignatureRecord payload.
    // Must match the DNA's Rust struct exactly for MessagePack deserialization.
    // We use holochain_types::prelude::SerializedBytes to properly encode
    // the AgentPubKey and other Holochain types.
    let agent_key = signing_app.agent_pub_key.clone();

    // The published signature is made here, by the key the conductor runs
    // as - the record's signer must be the agent that commits it. (On an
    // install whose conductor runs the identity seed this is the identity's
    // own signature, as it always was.)
    let signature = {
        let config = state.vault_config.lock().unwrap();
        let config = config.as_ref().ok_or("Vault is locked")?;
        let seed = config.conductor_seed_bytes().ok_or("No device seed available")?;
        if crate::key_derivation::public_key_of_seed(&seed)[..] != agent_key.get_raw_32()[..] {
            return Err("The signing cell runs as a different key than this device's conductor key".to_string());
        }
        crate::key_derivation::sign_with_device_seed(&seed, file_hash)
    };

    let payload_mp = signature_payload_mp(agent_key, &signature[..], file_hash, signed_at, intent, ai_generation, content_rights, integrity_report, perceptual_hash, comment, supersedes)?;

    // Retry ONLY the definitively-not-committed failures: a "chain head
    // has moved" bundle was rejected outright (a concurrent write won the
    // head - rebuild on the new head and try again), and CellDisabled never
    // executed. Timeouts are deliberately NOT retried here - an ambiguous
    // commit retried blindly could publish the signature twice.
    let mut result = None;
    let mut last_err = String::new();
    for attempt in 1..=3u32 {
        let _calling = flowsta_hc_lines::calling(crate::hc::Line::V06);
        match app_ws
            .call_zome(
                ZomeCallTarget::RoleName(role_name.clone().into()),
                "signing".into(),
                "create_signature".into(),
                ExternIO::from(payload_mp.clone()),
            )
            .await
        {
            Ok(r) => {
                result = Some(r);
                break;
            }
            Err(e) => {
                use crate::hc::ZomeErrorKind as K;
                let kind = flowsta_hc_lines::client::kind_06(&e);
                last_err = format!("Zome call create_signature failed: {}", e);
                let retriable = matches!(kind, K::ChainHeadMoved | K::CellNotRunning);
                log::warn!("create_signature attempt {}/3 failed: {}", attempt, last_err);
                if !retriable || attempt == 3 {
                    return Err(last_err);
                }
                // Cell re-enable (conductor restarted underneath us) takes
                // seconds; a lost head race resolves immediately.
                let gap = if kind == K::CellNotRunning { 5 } else { 2 };
                tokio::time::sleep(std::time::Duration::from_secs(gap)).await;
            }
        }
    }
    let result = result.ok_or(last_err)?;

    // Result is MessagePack-encoded ActionHash - deserialize to get raw 39 bytes
    let action_hash: holochain_types::prelude::ActionHash =
        rmp_serde::from_slice(result.as_bytes())
            .map_err(|e| format!("Failed to decode ActionHash from zome result: {}", e))?;
    let action_hash_hex = hex::encode(action_hash.get_raw_39());
    log::info!("Signature committed to DHT, action_hash: {}", action_hash_hex);

    Ok(action_hash_hex)
}


/// The msgpack of a `SignatureRecord` as the signing DNA (v1.4 and v1.5)
/// reads it: the mirror structs below match the DNA's types exactly
/// (PascalCase enum variants). Shared by the write on either line.
pub(crate) fn signature_payload_mp(
    agent_key: holochain_types::prelude::AgentPubKey,
    signature: &[u8],
    file_hash: &[u8],
    signed_at: i64,
    intent: Option<&str>,
    ai_generation: Option<&str>,
    content_rights: Option<&serde_json::Value>,
    integrity_report: Option<&serde_json::Value>,
    perceptual_hash: Option<&serde_json::Value>,
    comment: Option<&str>,
    supersedes: Option<&[u8]>,
) -> Result<Vec<u8>, String> {
    // Build a struct that mirrors the DNA's SignatureRecord
    // Mirror structs matching the signing DNA's types exactly (PascalCase enum variants)
    #[derive(serde::Serialize)]
    struct SignaturePayload {
        file_hash: Vec<u8>,
        signature: Vec<u8>,
        signer: holochain_types::prelude::AgentPubKey,
        signed_at: i64,
        intent: Option<String>,
        ai_generation: Option<String>,
        content_rights: Option<ContentRightsPayload>,
        integrity_report: Option<IntegrityReportPayload>,
        perceptual_hash: Option<PerceptualHashPayload>,
        // v1.3+ SignatureRecord extensions. Field order doesn't matter
        // for MessagePack named-field encoding (rmp_serde::to_vec_named).
        supersedes: Option<holochain_types::prelude::ActionHash>,
        expires_at: Option<i64>,
        tags: Option<Vec<String>>,
        comment: Option<String>,
    }

    #[derive(serde::Serialize)]
    struct PerceptualHashPayload {
        hash_type: String,
        hash_value: Vec<u8>,
        bands: Vec<Vec<u8>>,
    }

    #[derive(serde::Serialize)]
    struct ContentRightsPayload {
        license: Option<String>,
        commercial_licensing: Option<String>,
        ai_training: Option<String>,
        contact_preference: Option<String>,
    }

    #[derive(serde::Serialize)]
    struct IntegrityReportPayload {
        checks_performed: Vec<String>,
        issues_found: Vec<IntegrityIssuePayload>,
        checked_at: i64,
    }

    #[derive(serde::Serialize)]
    struct IntegrityIssuePayload {
        check_type: String,
        severity: String,
        description: String,
    }

    // Map frontend kebab/snake_case values to DNA PascalCase enum variants
    fn map_license(v: &str) -> String {
        match v {
            "all-rights-reserved" => "AllRightsReserved",
            "cc0" => "CC0",
            "cc-by" => "CCBY",
            "cc-by-sa" => "CCBYSA",
            "cc-by-nc" => "CCBYNC",
            "cc-by-nc-sa" => "CCBYNCSA",
            "mit" => "MIT",
            "apache-2" => "Apache2",
            "gpl-3" => "GPL3",
            other => other,
        }.to_string()
    }

    fn map_commercial(v: &str) -> String {
        match v {
            "not_available" => "NotAvailable",
            "open_to_licensing" => "OpenToLicensing",
            other => other,
        }.to_string()
    }

    fn map_ai_training(v: &str) -> String {
        match v {
            "allowed" => "Allowed",
            "allowed_with_attribution" => "AllowedWithAttribution",
            "requires_license" => "RequiresLicense",
            "not_allowed" => "NotAllowed",
            other => other,
        }.to_string()
    }

    fn map_contact(v: &str) -> String {
        match v {
            "no_contact" => "NoContact",
            "allow_contact_requests" => "AllowContactRequests",
            other => other,
        }.to_string()
    }

    // Parse content_rights from the frontend JSON value
    let cr_payload = content_rights.and_then(|cr| {
        let obj = cr.as_object()?;
        Some(ContentRightsPayload {
            license: obj.get("license").and_then(|v| v.as_str()).map(map_license),
            commercial_licensing: obj.get("commercial_licensing").and_then(|v| v.as_str()).map(map_commercial),
            ai_training: obj.get("ai_training").and_then(|v| v.as_str()).map(map_ai_training),
            contact_preference: obj.get("contact_preference").and_then(|v| v.as_str()).map(map_contact),
        })
    });

    // Parse integrity_report from the frontend JSON value
    let ir_payload = integrity_report.and_then(|ir| {
        let obj = ir.as_object()?;
        Some(IntegrityReportPayload {
            checks_performed: obj.get("checks_performed")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                .unwrap_or_default(),
            issues_found: obj.get("issues_found")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|v| {
                    let o = v.as_object()?;
                    Some(IntegrityIssuePayload {
                        check_type: o.get("check_type")?.as_str()?.to_string(),
                        severity: o.get("severity")?.as_str()?.to_string(),
                        description: o.get("description")?.as_str()?.to_string(),
                    })
                }).collect())
                .unwrap_or_default(),
            checked_at: obj.get("checked_at").and_then(|v| v.as_i64()).unwrap_or(0),
        })
    });

    let payload = SignaturePayload {
        file_hash: file_hash.to_vec(),
        signature: signature.to_vec(),
        signer: agent_key,
        signed_at,
        intent: intent.map(|i| match i {
            "authorship" => "Authorship",
            "approval" => "Approval",
            "witness" => "Witness",
            "receipt" => "Receipt",
            "agreement" => "Agreement",
            other => other,
        }.to_string()),
        ai_generation: ai_generation.map(|a| match a {
            "none" => "None",
            "assisted" => "Assisted",
            "generated" => "Generated",
            other => other,
        }.to_string()),
        content_rights: cr_payload,
        integrity_report: ir_payload,
        perceptual_hash: perceptual_hash.and_then(|ph| {
            let obj = ph.as_object()?;
            Some(PerceptualHashPayload {
                hash_type: obj.get("hash_type")?.as_str()?.to_string(),
                hash_value: obj.get("hash_value")?.as_array()?
                    .iter().filter_map(|v| v.as_u64().map(|n| n as u8)).collect(),
                bands: obj.get("bands")?.as_array()?
                    .iter().filter_map(|band| {
                        Some(band.as_array()?.iter()
                            .filter_map(|v| v.as_u64().map(|n| n as u8))
                            .collect())
                    }).collect(),
            })
        }),
        supersedes: supersedes.map(|b| holochain_types::prelude::ActionHash::from_raw_39(b.to_vec())),
        expires_at: None,
        tags: None,
        comment: comment.map(|s| s.to_string()),
    };

    // Encode with MessagePack using the same encoder Holochain uses
    let payload_mp = rmp_serde::to_vec_named(&payload)
        .map_err(|e| format!("MessagePack serialization failed: {}", e))?;
    Ok(payload_mp)
}

/// The Sign It write on the 0.7 line: the same record, signed by the same
/// key, committed to the signing v1.5 cell.
async fn commit_signature_07(
    state: &Arc<AppState>,
    file_hash: &[u8],
    signed_at: i64,
    intent: Option<&str>,
    ai_generation: Option<&str>,
    content_rights: Option<&serde_json::Value>,
    integrity_report: Option<&serde_json::Value>,
    perceptual_hash: Option<&serde_json::Value>,
    comment: Option<&str>,
    supersedes: Option<&[u8]>,
) -> Result<String, String> {
    let (agent_key, signature) = {
        let config = state.vault_config.lock().unwrap();
        let config = config.as_ref().ok_or("Vault is locked")?;
        let seed = config.conductor_seed_bytes().ok_or("No device seed available")?;
        let pub_key = crate::key_derivation::public_key_of_seed(&seed);
        (
            holochain_types::prelude::AgentPubKey::from_raw_32(pub_key.to_vec()),
            crate::key_derivation::sign_with_device_seed(&seed, file_hash),
        )
    };
    let payload_mp = signature_payload_mp(agent_key, &signature[..], file_hash, signed_at, intent, ai_generation, content_rights, integrity_report, perceptual_hash, comment, supersedes)?;
    crate::signing_07::create_signature(state, payload_mp).await
}

// ============================================
// Sign quota cache (HMAC-signed local persistence)
// ============================================

/// Claim or change the account's username. The username registrar is
/// Tier-3 territory - uniqueness, login lookup (hash), the public
/// flowsta.com/<u> URL and billing tiers all live server-side - so this
/// authenticates with a vault-grant and calls the same endpoint the web
/// dashboard uses. On success the plaintext is mirrored on-device:
/// VaultConfig (instant UI) and the sealed user_profile record (the
/// device-sovereign copy, same field migration preserves).
/// Remember the account's email in the vault config. Used after a phrase
/// restore, where the server can't supply it back (it stores only a hash)
/// - the user re-enters it, the API verifies it against the hash on use,
/// and from then on the vault knows it again.
#[tauri::command(async)]
pub fn set_web_email(state: State<'_, Arc<AppState>>, email: String) -> Result<(), String> {
    let email = normalize_email(&email)?;
    let mut config = state.vault_config.lock().unwrap();
    let passphrase = live_passphrase(state.inner()); // under the config lock - see check_dna_updates
    let cfg = config.as_mut().ok_or("Vault is locked")?;
    cfg.web_email = Some(email);
    if let Some(pw) = passphrase {
        let vault_path = state.vault_path.lock().unwrap().clone();
        match crate::vault::encrypt_vault(cfg, &pw) {
            Ok(mut encrypted) => {
                encrypted.display_email = cfg.name_at_the_door();
                if let Err(e) = crate::vault::save_vault(&vault_path, &encrypted) {
                    log::warn!("Email config persist failed (non-fatal): {}", e);
                }
            }
            Err(e) => log::warn!("Email config encrypt failed (non-fatal): {}", e),
        }
    }
    Ok(())
}

/// A restored vault holds no email (Flowsta keeps only its hash). The
/// person re-enters the address; the server confirms it matches; the vault
/// stores it (and whether it is verified) so apps can be offered it.
pub(crate) async fn confirm_account_email_inner(state: &Arc<AppState>, api_url: &str, email: &str) -> Result<bool, String> {
    let email = normalize_email(email)?;
    let token = cached_grant_token(state, api_url).await?;
    let resp = reqwest::Client::new()
        .post(format!("{}/auth/confirm-email", api_url.trim_end_matches('/')))
        .bearer_auth(&token)
        .json(&serde_json::json!({ "email": email }))
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("Failed to reach Flowsta: {}", e))?;
    let status = resp.status();
    let data: serde_json::Value = resp.json().await.unwrap_or_default();
    if status.as_u16() == 403 {
        // An account made without an email has none to compare it with.
        let none = data.get("error").and_then(|e| e.as_str()) == Some("no_email");
        return Err(if none { "no_email" } else { "email_mismatch" }.into());
    }
    if status.as_u16() == 429 {
        return Err("rate_limited".into());
    }
    if !status.is_success() || data.get("match").and_then(|v| v.as_bool()) != Some(true) {
        return Err(format!("Could not confirm the email ({})", status.as_u16()));
    }
    let verified = data.get("emailVerified").and_then(|v| v.as_bool()).unwrap_or(false);
    {
        let mut config = state.vault_config.lock().unwrap();
        if let Some(cfg) = config.as_mut() {
            cfg.web_email = Some(email.clone());
            cfg.email_verified = Some(verified);
        }
    }
    persist_config_now(state)?;
    state.activity.record("email_added", "Added your email on this device", Some("Confirmed against the account - nothing changed at Flowsta".into()), None, None);
    let sealed_state = state.clone();
    let sealed_email = email.clone();
    tokio::spawn(async move {
        if let Err(e) = mirror_email_into_sealed_profile(&sealed_state, &sealed_email).await {
            log::warn!("Sealed email mirror failed (non-fatal): {}", e);
        }
    });
    Ok(verified)
}

#[tauri::command(async)]
pub async fn confirm_account_email(api_url: String, email: String, state: State<'_, Arc<AppState>>) -> Result<bool, String> {
    confirm_account_email_inner(state.inner(), &api_url, &email).await
}

/// The person types their email on Home. The account has one already (this
/// device was set up from the phrase, and Flowsta keeps only its hash): it
/// is compared, "confirmed". The account has none: a link goes to the
/// address and nothing changes until it is opened, "sent".
#[tauri::command(async)]
pub async fn add_account_email(api_url: String, email: String, app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> Result<String, String> {
    let done = match confirm_account_email_inner(state.inner(), &api_url, &email).await {
        Ok(_) => "confirmed",
        Err(why) if why == "no_email" => request_email_change(api_url, email, state).await.map(|_| "sent")?,
        Err(why) => return Err(why),
    };
    // Home may be open behind the window that asked: it reads this again.
    let _ = app.emit("profile-updated", serde_json::json!({}));
    Ok(done.into())
}

/// One vault-grant token for the account endpoints the Overview calls
/// directly (contact preference). Same material as the username claim.
pub(crate) async fn account_grant_token(api_url: &str, state: &Arc<AppState>) -> Result<String, String> {
    let (seed, agent_b64, _) = device_hosted_grant_material(state)?;
    let grant = crate::device_identity::vault_grant_with_seed(api_url, &seed, &agent_b64)
        .await
        .map_err(|e| format!("Sign-in for the account service failed: {}", e))?;
    cache_email_verified(state, grant.email_verified);
    Ok(grant.token)
}

#[derive(Serialize)]
pub struct ContactPreference {
    pub enabled: bool,
    /// Flowsta holds an address it can relay to (an email grant to flowsta.com).
    pub deliverable: bool,
}

/// "Let people contact me through Flowsta" - read.
#[tauri::command]
pub async fn get_contact_preference(api_url: String, state: State<'_, Arc<AppState>>) -> Result<ContactPreference, String> {
    let state = state.inner().clone();
    let token = account_grant_token(&api_url, &state).await?;
    let resp = reqwest::Client::new()
        .get(format!("{}/auth/contact-preference", api_url.trim_end_matches('/')))
        .bearer_auth(&token)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("Failed to reach the API: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("Could not read the contact setting ({})", resp.status().as_u16()));
    }
    let body: serde_json::Value = resp.json().await.map_err(|e| format!("Invalid response: {}", e))?;
    Ok(ContactPreference {
        enabled: body.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false),
        deliverable: body.get("deliverable").and_then(|v| v.as_bool()).unwrap_or(false),
    })
}

/// "Let people contact me through Flowsta" - write. The API refuses to turn
/// it on without a deliverable address (`email_not_shared`).
#[tauri::command]
pub async fn set_contact_preference(api_url: String, enabled: bool, state: State<'_, Arc<AppState>>) -> Result<ContactPreference, String> {
    let state = state.inner().clone();
    let token = account_grant_token(&api_url, &state).await?;
    let resp = reqwest::Client::new()
        .put(format!("{}/auth/contact-preference", api_url.trim_end_matches('/')))
        .bearer_auth(&token)
        .json(&serde_json::json!({ "enabled": enabled }))
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("Failed to reach the API: {}", e))?;
    let status = resp.status();
    let body: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
    if !status.is_success() {
        let msg = body.get("message").or(body.get("error")).and_then(|e| e.as_str()).unwrap_or("Could not update the contact setting").to_string();
        return Err(msg);
    }
    state.activity.record(
        if enabled { "contact_enabled" } else { "contact_disabled" },
        if enabled { "Turned on messages through your profile page" } else { "Turned off messages through your profile page" },
        None, None, None,
    );
    Ok(ContactPreference {
        enabled: body.get("enabled").and_then(|v| v.as_bool()).unwrap_or(enabled),
        deliverable: body.get("deliverable").and_then(|v| v.as_bool()).unwrap_or(false),
    })
}

#[tauri::command]
pub async fn claim_web_username(
    api_url: String,
    username: String,
    state: State<'_, Arc<AppState>>,
) -> Result<String, String> {
    claim_web_username_inner(state.inner(), api_url, username).await
}

pub(crate) async fn claim_web_username_inner(state: &Arc<AppState>, api_url: String, username: String) -> Result<String, String> {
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
    if seed_vec.len() != 32 {
        return Err("Invalid device seed length".into());
    }
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&seed_vec);

    let grant = crate::device_identity::vault_grant_with_seed(&api_url, &seed, &agent_b64)
        .await
        .map_err(|e| format!("Sign-in for the username service failed: {}", e))?;

    let resp = reqwest::Client::new()
        .put(format!("{}/auth/username", api_url))
        .bearer_auth(&grant.token)
        .json(&serde_json::json!({ "username": username }))
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("Failed to reach the API: {}", e))?;

    let status = resp.status();
    let body: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
    if !status.is_success() {
        // Surface the server's human-readable refusal (taken / reserved /
        // needs a plan for short names) verbatim.
        let msg = body
            .get("error")
            .and_then(|e| e.as_str())
            .unwrap_or("Username update failed")
            .to_string();
        return Err(msg);
    }

    // Mirror on-device: config (instant UI) + persisted vault file.
    {
        let mut config = state.vault_config.lock().unwrap();
        let passphrase = live_passphrase(state); // under the config lock - see check_dna_updates
        if let Some(cfg) = config.as_mut() {
            cfg.web_username = Some(username.clone());
            if let Some(pw) = passphrase {
                let vault_path = state.vault_path.lock().unwrap().clone();
                match crate::vault::encrypt_vault(cfg, &pw) {
                    Ok(mut encrypted) => {
                        encrypted.display_email = cfg.name_at_the_door();
                        if let Err(e) = crate::vault::save_vault(&vault_path, &encrypted) {
                            log::warn!("Username config persist failed (non-fatal): {}", e);
                        }
                    }
                    Err(e) => log::warn!("Username config encrypt failed (non-fatal): {}", e),
                }
            }
        }
    }

    // Sealed user_profile mirror - best-effort; the server registrar and
    // the config copy above are what the UIs read.
    let sealed_state = state.clone();
    let sealed_username = username.clone();
    tokio::spawn(async move {
        if let Err(e) = mirror_username_into_sealed_profile(&sealed_state, &sealed_username).await
        {
            log::warn!("Sealed username mirror failed (non-fatal): {}", e);
        }
    });

    Ok(username)
}

/// Persist the in-memory config under the live passphrase, restamping the
/// display_email sidecar. Shared by the email-change commands.
pub(crate) fn persist_config_now(state: &Arc<AppState>) -> Result<(), String> {
    let vault_path = state.vault_path.lock().unwrap().clone();
    let config = state.vault_config.lock().unwrap();
    let pw = live_passphrase(state).ok_or("Vault is locked")?; // under the config lock
    let cfg = config.as_ref().ok_or("Vault is locked")?;
    let mut encrypted = crate::vault::encrypt_vault(cfg, &pw).map_err(|e| e.to_string())?;
    encrypted.display_email = cfg.name_at_the_door();
    crate::vault::save_vault(&vault_path, &encrypted).map_err(|e| e.to_string())
}

/// Device-hosted vaults only: the vault-grant is the account's login, and
/// verifying a change clears the custodial password-reset material, which
/// a custodial-linked vault's web account still relies on.
fn device_hosted_grant_material(state: &Arc<AppState>) -> Result<([u8; 32], String, Option<String>), String> {
    let config = state.vault_config.lock().unwrap();
    let cfg = config.as_ref().ok_or("Vault is locked")?;
    if cfg.hosting_model.as_deref() != Some("device-hosted") {
        return Err("Email changes from the Vault are available for identities created in the Vault. Change it from your account on flowsta.com instead.".into());
    }
    let seed_vec = cfg.device_seed.clone().ok_or("No device seed in vault")?;
    if seed_vec.len() != 32 {
        return Err("Invalid device seed length".into());
    }
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&seed_vec);
    let agent_b64 = cfg.agent_pub_key_raw_b64.clone().ok_or("No raw agent key in vault")?;
    Ok((seed, agent_b64, cfg.web_email.clone()))
}

/// A vault-grant token for API calls that only need a session: reused for
/// 20 minutes so polling does not burn the per-IP challenge budget. Callers
/// that need the grant's `emailVerified` flag do a fresh grant instead.
async fn cached_grant_token(state: &Arc<AppState>, api_url: &str) -> Result<String, String> {
    let (seed, agent_b64, _) = device_hosted_grant_material(state)?;
    if let Some((tok, at, for_agent)) = state.grant_token_cache.lock().unwrap().clone() {
        // Only a token issued for THIS identity counts. Seen 2026-09-28:
        // Reset Vault, then restore another account within 20 minutes -
        // the old token confirmed the new account's email against the old
        // account and the import + the email card both reported a mismatch.
        if for_agent == agent_b64 && at.elapsed() < std::time::Duration::from_secs(20 * 60) {
            return Ok(tok);
        }
    }
    let grant = crate::device_identity::vault_grant_with_seed(api_url, &seed, &agent_b64)
        .await
        .map_err(|e| format!("Sign-in failed: {}", e))?;
    cache_email_verified(state, grant.email_verified);
    *state.grant_token_cache.lock().unwrap() = Some((grant.token.clone(), std::time::Instant::now(), agent_b64));
    Ok(grant.token)
}

/// Store the server's verified flag when it changed.
fn cache_email_verified(state: &Arc<AppState>, verified: Option<bool>) {
    let Some(v) = verified else { return };
    let changed = {
        let mut config = state.vault_config.lock().unwrap();
        match config.as_mut() {
            Some(cfg) if cfg.email_verified != Some(v) => {
                cfg.email_verified = Some(v);
                true
            }
            _ => false,
        }
    };
    if changed {
        let _ = persist_config_now(state);
    }
}

/// The Overview asks this while the card shows an unverified email: the
/// person may have clicked the verification link since the last grant, so
/// anything but a cached `true` is re-learned with one vault-grant.
/// Device-hosted only; the cached value when offline or not applicable.
#[tauri::command]
pub async fn refresh_email_verified(state: State<'_, Arc<AppState>>) -> Result<Option<bool>, String> {
    let state = state.inner().clone();
    let known = state.vault_config.lock().unwrap().as_ref().and_then(|c| c.email_verified);
    if known == Some(true) {
        return Ok(known);
    }
    let Ok((seed, agent_b64, _)) = device_hosted_grant_material(&state) else { return Ok(known) };
    let api_url = option_env!("FLOWSTA_API_URL").unwrap_or("https://auth-api.flowsta.com");
    let Ok(grant) = crate::device_identity::vault_grant_with_seed(api_url, &seed, &agent_b64).await else { return Ok(known) };
    cache_email_verified(&state, grant.email_verified);
    *state.grant_token_cache.lock().unwrap() = Some((grant.token, std::time::Instant::now(), agent_b64));
    Ok(grant.email_verified.or(known))
}

/// Learn whether the email is verified when the Vault does not know yet
/// (a fresh identity that has not relocked since setup). One vault-grant;
/// returns the cached value when already known. Device-hosted only.
pub(crate) async fn ensure_email_verified_known(state: &Arc<AppState>) -> Option<bool> {
    let known = state.vault_config.lock().unwrap().as_ref().and_then(|c| c.email_verified);
    if known.is_some() {
        return known;
    }
    let (seed, agent_b64, _) = device_hosted_grant_material(state).ok()?;
    let api_url = option_env!("FLOWSTA_API_URL").unwrap_or("https://auth-api.flowsta.com");
    let grant = crate::device_identity::vault_grant_with_seed(api_url, &seed, &agent_b64).await.ok()?;
    cache_email_verified(state, grant.email_verified);
    *state.grant_token_cache.lock().unwrap() = Some((grant.token, std::time::Instant::now(), agent_b64));
    grant.email_verified
}

#[derive(Serialize)]
pub struct EmailChangeState {
    /// "pending" (link not clicked yet) · "applied" (this call wrote the new
    /// address) · "current" (nothing to do) · "expired" · "cancelled"
    pub status: String,
    /// Masked while pending; the address actually applied on "applied".
    pub email: Option<String>,
    pub expires_at: Option<String>,
}

/// Ask Flowsta to change the account email. Nothing is written locally
/// except the pending marker: the server has to see the user click the link
/// in the NEW inbox first (and it answers success even for an address it
/// will silently refuse, to keep addresses unenumerable).
#[tauri::command]
pub async fn request_email_change(
    api_url: String,
    new_email: String,
    state: State<'_, Arc<AppState>>,
) -> Result<EmailChangeState, String> {
    let new_email = normalize_email(&new_email)?;
    let (seed, agent_b64, current_email) = device_hosted_grant_material(state.inner())?;
    if current_email.as_deref() == Some(new_email.as_str()) {
        return Err("That is already the email on this account.".into());
    }

    let grant = crate::device_identity::vault_grant_with_seed(&api_url, &seed, &agent_b64)
        .await
        .map_err(|e| format!("Sign-in for the email change failed: {}", e))?;

    let mut body = serde_json::json!({ "newEmail": new_email, "source": "vault" });
    // The Vault holds the plaintext the server only has a hash of - sending
    // it lets the server verify it and warn the OLD inbox about the change.
    if let Some(cur) = &current_email {
        body["currentEmail"] = serde_json::json!(cur);
    }
    let resp = reqwest::Client::new()
        .post(format!("{}/auth/request-email-change", api_url.trim_end_matches('/')))
        .bearer_auth(&grant.token)
        .json(&body)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("Failed to reach Flowsta: {}", e))?;
    let status = resp.status();
    let data: serde_json::Value = resp.json().await.unwrap_or(serde_json::Value::Null);
    if !status.is_success() {
        let msg = data
            .get("message")
            .or_else(|| data.get("error"))
            .and_then(|e| e.as_str())
            .unwrap_or("The email change could not be started.")
            .to_string();
        return Err(msg);
    }

    {
        let mut config = state.vault_config.lock().unwrap();
        if let Some(cfg) = config.as_mut() {
            cfg.pending_email = Some(new_email.clone());
        }
    }
    if let Err(e) = persist_config_now(state.inner()) {
        log::warn!("pending email marker not persisted (non-fatal): {}", e);
    }
    Ok(EmailChangeState {
        status: "pending".into(),
        email: data.get("pendingEmail").and_then(|v| v.as_str()).map(str::to_string),
        expires_at: None,
    })
}

/// Poll the server for the outcome of an email change and apply it when
/// verified. Also catches changes made from the web dashboard: whenever the
/// account's latest verified address differs from what the Vault holds,
/// the Vault follows the account. Idempotent - safe on every unlock.
#[tauri::command]
pub async fn check_email_change(
    api_url: String,
    app_handle: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<EmailChangeState, String> {
    check_email_change_inner(&api_url, &app_handle, state.inner()).await
}

/// An app asks for the email and none is confirmed here: the person may
/// have opened the link a moment ago, on any device. A few seconds at most;
/// what is known stands when Flowsta cannot be reached.
pub(crate) async fn learn_of_email(state: &Arc<AppState>, app: &tauri::AppHandle) {
    let (held, pending, verified) = match state.vault_config.lock().unwrap().as_ref() {
        Some(cfg) => (cfg.web_email.is_some(), cfg.pending_email.is_some(), cfg.email_verified),
        None => return,
    };
    let api_url = option_env!("FLOWSTA_API_URL").unwrap_or("https://auth-api.flowsta.com");
    let look = async {
        if pending {
            if let Err(why) = check_email_change_inner(api_url, app, state).await {
                log::info!("[email] whether the link was opened is not known: {why}");
            }
        } else if held && verified == Some(false) {
            if let Ok((seed, agent_b64, _)) = device_hosted_grant_material(state) {
                if let Ok(grant) = crate::device_identity::vault_grant_with_seed(api_url, &seed, &agent_b64).await {
                    cache_email_verified(state, grant.email_verified);
                }
            }
        }
    };
    let _ = tokio::time::timeout(std::time::Duration::from_secs(8), look).await;
}

async fn check_email_change_inner(api_url: &str, app_handle: &tauri::AppHandle, state: &Arc<AppState>) -> Result<EmailChangeState, String> {
    let (_, _, current_email) = device_hosted_grant_material(state)?;
    // A fresh grant every ~20 min (cached_grant_token) keeps the verified
    // flag current; also the moment to file any offline email grants.
    let token = cached_grant_token(state, api_url).await?;
    sync_unsynced_email_grants(state).await;
    let resp = reqwest::Client::new()
        .get(format!("{}/auth/pending-email-change", api_url.trim_end_matches('/')))
        .bearer_auth(&token)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("Failed to reach Flowsta: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("Could not check the email change ({})", resp.status().as_u16()));
    }
    let data: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let flag = |k: &str| data.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    let masked = data.get("newEmail").and_then(|v| v.as_str()).map(str::to_string);

    if flag("verified") {
        let verified_email = data
            .get("newEmail")
            .and_then(|v| v.as_str())
            .map(|e| normalize_email(e))
            .transpose()?
            .ok_or("Server reported a verified change without the address")?;
        if current_email.as_deref() == Some(verified_email.as_str()) {
            // Already applied (or nothing changed) - just clear a stale marker.
            let stale = {
                let mut config = state.vault_config.lock().unwrap();
                match config.as_mut() {
                    Some(cfg) if cfg.pending_email.is_some() => {
                        cfg.pending_email = None;
                        true
                    }
                    _ => false,
                }
            };
            if stale {
                let _ = persist_config_now(state);
            }
            return Ok(EmailChangeState { status: "current".into(), email: current_email, expires_at: None });
        }
        // Apply: config + vault file, then the sealed profile, then the UI.
        {
            let mut config = state.vault_config.lock().unwrap();
            if let Some(cfg) = config.as_mut() {
                cfg.web_email = Some(verified_email.clone());
                // Its link was opened: that is what confirms an address.
                cfg.email_verified = Some(true);
                cfg.pending_email = None;
            }
        }
        persist_config_now(state)?;
        if current_email.is_some() {
            state.activity.record("email_changed", "Changed your email", None, None, None);
        } else {
            state.activity.record("email_added", "Added your email", None, None, None);
        }
        // The address is stored here now: the server can drop the plaintext
        // from its request row (best effort; the daily sweep covers a miss).
        {
            let api = api_url.trim_end_matches('/').to_string();
            let tok = token.clone();
            tokio::spawn(async move {
                let _ = reqwest::Client::new()
                    .post(format!("{}/auth/pending-email-change/collected", api))
                    .bearer_auth(&tok)
                    .timeout(std::time::Duration::from_secs(15))
                    .send()
                    .await;
            });
        }
        let sealed_state = state.clone();
        let sealed_email = verified_email.clone();
        tokio::spawn(async move {
            if let Err(e) = mirror_email_into_sealed_profile(&sealed_state, &sealed_email).await {
                log::warn!("Sealed email mirror failed (non-fatal): {}", e);
            }
        });
        let _ = app_handle.emit("profile-updated", serde_json::json!({}));
        log::info!("Account email change applied in the Vault");
        return Ok(EmailChangeState { status: "applied".into(), email: Some(verified_email), expires_at: None });
    }

    if flag("pending") {
        return Ok(EmailChangeState {
            status: "pending".into(),
            email: masked,
            expires_at: data.get("expiresAt").and_then(|v| v.as_str()).map(str::to_string),
        });
    }

    // Not pending, not verified: expired or cancelled (or never requested).
    let had_marker = {
        let mut config = state.vault_config.lock().unwrap();
        match config.as_mut() {
            Some(cfg) if cfg.pending_email.is_some() => {
                cfg.pending_email = None;
                true
            }
            _ => false,
        }
    };
    if had_marker {
        let _ = persist_config_now(state);
    }
    let status = if flag("cancelled") {
        "cancelled"
    } else if flag("expired") {
        "expired"
    } else {
        "current"
    };
    Ok(EmailChangeState { status: status.into(), email: masked, expires_at: None })
}

/// Cancel a pending email change.
#[tauri::command]
pub async fn cancel_email_change(
    api_url: String,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let token = cached_grant_token(state.inner(), &api_url).await?;
    let resp = reqwest::Client::new()
        .delete(format!("{}/auth/cancel-email-change", api_url.trim_end_matches('/')))
        .bearer_auth(&token)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("Failed to reach Flowsta: {}", e))?;
    // 404 = nothing pending any more - same end state.
    if !resp.status().is_success() && resp.status().as_u16() != 404 {
        return Err(format!("Could not cancel the email change ({})", resp.status().as_u16()));
    }
    {
        let mut config = state.vault_config.lock().unwrap();
        if let Some(cfg) = config.as_mut() {
            cfg.pending_email = None;
        }
    }
    let _ = persist_config_now(state.inner());
    Ok(())
}

/// Replace the email in the sealed user_profile record (the on-device copy
/// that outlives the server). Write-once until now: nothing else updates it.
async fn mirror_email_into_sealed_profile(state: &Arc<AppState>, email: &str) -> Result<(), String> {
    let existing = crate::sealed::sealed_list_inner(state).await?;
    let now_us = (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_micros() as i64)
        .unwrap_or(0)) as i64;
    let Some(record) = existing.iter().find(|r| r.entry_type == "user_profile") else {
        // No profile record yet: this device writes it, so the identity's
        // other devices learn the email from the record (a device that
        // joined receives it in its first round).
        let (username, display_name) = {
            let config = state.vault_config.lock().unwrap();
            let cfg = config.as_ref();
            (cfg.and_then(|c| c.web_username.clone()), cfg.and_then(|c| c.display_name.clone()))
        };
        let body = profile_record_body(Some(email), username.as_deref(), display_name.as_deref(), now_us).expect("the email alone is a profile");
        return crate::sealed::sealed_store_inner(state, "user_profile".into(), body, Vec::new(), (now_us / 1000) as u64)
            .await
            .map(|_| ());
    };
    let mut body = record.body.clone();
    body["email"] = serde_json::json!(email);
    body["updated_at"] = serde_json::json!(now_us);
    crate::sealed::sealed_replace_inner(
        state,
        &record.action_hash,
        "user_profile".into(),
        body,
        record.refs.clone(),
        record.created_at,
    )
    .await
    .map(|_| ())
}

/// Write the username into the sealed user_profile record (replace-or-create),
/// so the on-device identity stays complete without the server.
async fn mirror_username_into_sealed_profile(
    state: &Arc<AppState>,
    username: &str,
) -> Result<(), String> {
    let existing = crate::sealed::sealed_list_inner(state).await?;
    let now_us = (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_micros() as i64)
        .unwrap_or(0)) as i64;
    match existing.iter().find(|r| r.entry_type == "user_profile") {
        Some(record) => {
            let mut body = record.body.clone();
            body["username"] = serde_json::json!(username);
            body["updated_at"] = serde_json::json!(now_us);
            crate::sealed::sealed_replace_inner(
                state,
                &record.action_hash,
                "user_profile".into(),
                body,
                record.refs.clone(),
                record.created_at,
            )
            .await?;
        }
        None => {
            let (email, display_name) = {
                let config = state.vault_config.lock().unwrap();
                let cfg = config.as_ref();
                (
                    cfg.and_then(|c| c.web_email.clone()).unwrap_or_default(),
                    cfg.and_then(|c| c.display_name.clone()),
                )
            };
            let now_ms = (now_us / 1000) as u64;
            let body = profile_record_body(Some(&email), Some(username), display_name.as_deref(), now_us).expect("the username alone is a profile");
            crate::sealed::sealed_store_inner(state, "user_profile".into(), body, Vec::new(), now_ms).await?;
        }
    }
    Ok(())
}

#[tauri::command]
pub fn read_quota_cache(state: State<'_, Arc<AppState>>) -> Result<Option<crate::quota_cache::QuotaCache>, String> {
    crate::quota_cache::read(&state.identity_root())
}

/// POST to the API's /quota/sync-by-agent with an Ed25519 signature, after
/// each published signature, so the server's count stays right.
pub(crate) async fn sync_quota_to_server_inner(
    state: &Arc<AppState>,
    api_url: String,
    count: u32,
    client_id: Option<String>,
) -> Result<bool, String> {
    if count == 0 { return Ok(false); }

    log::info!("[quota-sync] starting, count={}", count);

    // Pull everything we need from the vault config. Uses the same auth shape
    // as /auth/link-desktop-agent: sign with device_seed, identify user via
    // recovery_lookup_hash.
    let (desktop_agent_key, recovery_lookup_hash, device_seed) = {
        let config = state.vault_config.lock().unwrap();
        let config = config.as_ref().ok_or("Vault is locked")?;

        let agent_b64 = config.agent_pub_key_raw_b64.clone()
            .ok_or("No desktop agent pub key in config")?;
        let hash = config.recovery_lookup_hash.clone()
            .ok_or("No recovery lookup hash in config")?;
        let seed_bytes = config.device_seed.as_ref()
            .ok_or("No device seed in config")?;
        if seed_bytes.len() != 32 {
            return Err("Device seed has wrong length".into());
        }
        let mut seed = [0u8; 32];
        seed.copy_from_slice(seed_bytes);
        (agent_b64, hash, seed)
    };

    let timestamp_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    // Canonical payload matches the API's verification string. v2 includes
    // the client_id so a sponsored sign's attribution is inside the signature.
    let canonical = match &client_id {
        Some(cid) => format!(
            "flowsta-quota-sync:{}:{}:{}:{}",
            desktop_agent_key, timestamp_ms, count, cid
        ),
        None => format!("flowsta-quota-sync:{}:{}:{}", desktop_agent_key, timestamp_ms, count),
    };
    let signature = crate::key_derivation::sign_with_device_seed(&device_seed, canonical.as_bytes());
    let sig_hex = hex::encode(signature);

    let client = reqwest::Client::new();
    let resp = client
        .post(format!("{}/api/v1/sign-it/quota/sync-by-agent", api_url))
        .json(&serde_json::json!({
            "desktop_agent_key": desktop_agent_key,
            "recovery_lookup_hash": recovery_lookup_hash,
            "count": count,
            "timestamp": timestamp_ms,
            "signature": sig_hex,
            "client_id": client_id,
        }))
        .send()
        .await
        .map_err(|e| format!("Failed to reach API: {}", e))?;

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        log::error!("[quota-sync] failed ({}): {}", status, body);
        return Err(format!("Sync failed ({}): {}", status, body));
    }

    log::info!("[quota-sync] success: synced {} signatures", count);
    Ok(true)
}

/// Best-known sign-quota state for gating a publish: refresh from the API
/// (writing through to the HMAC-signed cache, exactly like the in-app
/// meter), falling back to the local cache when offline. `None` means no
/// quota state is knowable - the caller should allow the sign, since the
/// server still meters via quota sync.
/// Sponsorship state for an app-initiated sign: which app's org pool pays,
/// or that the pool is dry and the personal quota pays instead.
pub(crate) struct SponsorState {
    pub app_name: String,
    pub exhausted: bool,
}

pub(crate) async fn current_sign_quota(
    state: &Arc<AppState>,
    api_url: &str,
    client_id: Option<&str>,
) -> Option<(crate::quota_cache::QuotaCache, Option<SponsorState>)> {
    // Prefer the linked web account's key (the one a subscription is
    // attached to) over the local device key - same rule as the in-app UI.
    let agent_key = {
        let config = state.vault_config.lock().unwrap();
        // Device-hosted identities are known to the server by the device
        // key; the web key kept from a migration is history (the flip moved
        // it to custodial_agent_pub_key), and asking with it 404s.
        config.as_ref().map(|c| {
            if c.hosting_model.as_deref() == Some("device-hosted") {
                c.agent_pub_key.clone()
            } else {
                c.web_agent_pub_key.clone().unwrap_or_else(|| c.agent_pub_key.clone())
            }
        })
    };

    if let Some(key) = agent_key {
        let mut url = format!(
            "{}/api/v1/sign-it/quota/by-agent?agent_pub_key={}",
            api_url,
            urlencoding_encode(&key)
        );
        if let Some(cid) = client_id {
            url.push_str(&format!("&client_id={}", urlencoding_encode(cid)));
        }
        let fresh = async {
            let resp = reqwest::Client::new()
                .get(&url)
                .timeout(std::time::Duration::from_secs(10))
                .send()
                .await
                .ok()?;
            if !resp.status().is_success() {
                return None;
            }
            resp.json::<serde_json::Value>().await.ok()
        }
        .await;

        if let Some(v) = fresh {
            let sponsor = v.get("sponsor").map(|sp| SponsorState {
                app_name: sp
                    .get("app_name")
                    .and_then(|n| n.as_str())
                    .unwrap_or("the app")
                    .to_string(),
                exhausted: sp
                    .get("exhausted")
                    .and_then(|e| e.as_bool())
                    .unwrap_or(false),
            });
            let sponsored_active = sponsor.as_ref().map(|s| !s.exhausted).unwrap_or(false);
            let cache = crate::quota_cache::QuotaCache {
                tier: v
                    .get("tier")
                    .and_then(|t| t.as_str())
                    .unwrap_or("free")
                    .to_string(),
                used: v.get("used").and_then(|u| u.as_u64()).unwrap_or(0) as u32,
                limit: v.get("limit").and_then(|l| l.as_u64()).unwrap_or(0) as u32,
                period_end: v
                    .get("resets_at")
                    .and_then(|r| r.as_str())
                    .map(String::from),
                last_synced_at: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0),
                write_counter: 0,
            };
            if sponsored_active {
                // Org-pool numbers - NOT the user's personal meter. Never
                // write them into the personal quota cache.
                return Some((cache, sponsor));
            }
            match crate::quota_cache::write(&state.identity_root(), cache) {
                Ok(written) => return Some((written, sponsor)),
                Err(e) => log::warn!("Quota cache write failed (non-fatal): {}", e),
            }
        }
    }

    // Offline / lookup failed: trust the HMAC-signed local cache. Sponsor
    // state is unknowable offline - sync settles attribution later.
    crate::quota_cache::read(&state.identity_root())
        .ok()
        .flatten()
        .map(|c| (c, None))
}

/// Minimal percent-encoding for a URL query value (avoids a new dep).
fn urlencoding_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{:02X}", b),
        })
        .collect()
}

fn default_api_url() -> String {
    option_env!("FLOWSTA_API_URL")
        .unwrap_or("https://auth-api.flowsta.com")
        .to_string()
}

/// The allowance as the window shows it.
fn allowance_view(kept: &crate::quota_cache::QuotaCache, fresh: bool) -> serde_json::Value {
    serde_json::json!({
        "tier": kept.tier,
        "used": kept.used,
        "limit": kept.limit,
        "period_end": kept.period_end,
        "left": crate::quota_cache::left(kept),
        "source": if fresh { "online" } else { "cache" },
    })
}

/// The signature allowance, refreshed from the server when it answers and
/// read from the kept copy when it does not, with the answer to "do
/// `wanted` more fit". `null` when nothing is known yet (signing is then
/// allowed; the server still counts).
#[tauri::command]
pub async fn sign_allowance(
    wanted: Option<u32>,
    api_url: Option<String>,
    state: State<'_, Arc<AppState>>,
) -> Result<serde_json::Value, String> {
    let api_url = api_url.unwrap_or_else(default_api_url);
    let asked_at = crate::devices::now_ms() as i64;
    let Some((kept, _)) = current_sign_quota(state.inner(), &api_url, None).await else {
        return Ok(serde_json::Value::Null);
    };
    let fresh = kept.last_synced_at >= asked_at;
    let mut view = allowance_view(&kept, fresh);
    let refused = crate::quota_cache::room(&kept, wanted.unwrap_or(0)).err();
    view["enough"] = serde_json::json!(refused.is_none());
    view["refusal"] = serde_json::json!(refused.map(|short| short.message()));
    Ok(view)
}


// ── Shared profile write (sealed store + config mirror) ────────────────────

pub(crate) enum ProfileWriteError {
    /// Conductor not ready yet - retryable.
    NotReady(String),
    /// The write itself failed.
    Failed(String),
}

/// Write display name / picture into the sealed store (canonical) and
/// mirror into the vault config. Shared by the IPC /profile-update route
/// (web-delegated, post-approval) and the in-app editor command below.
/// `reset_picture` clears the picture record (an empty picture, the
/// custom flag off) so every device goes back to the Vault's default face.
pub(crate) async fn write_profile_records(
    state: &Arc<AppState>,
    display_name: Option<String>,
    picture: Option<String>,
    reset_picture: bool,
) -> Result<(), ProfileWriteError> {
    fn unix_now() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64
    }
    let _commit_guard = state.commit_serial.lock().await;

    // Write the sealed record(s): display name lives on "user_profile",
    // the picture on "profile_picture" (v1.11 shapes, sealed in v2).
    let now_us = (unix_now() as i64) * 1_000_000;
    let now_ms = (unix_now() as u64) * 1000;
    let existing = crate::sealed::sealed_list_inner(state)
        .await
        .map_err(ProfileWriteError::NotReady)?;

    let store_err = ProfileWriteError::Failed;

    if let Some(ref name) = display_name {
        // Newest-first ordering from sealed_list - the first match is live.
        let current = existing.iter().find(|r| r.entry_type == "user_profile");
        match current {
            Some(record) => {
                let mut body = record.body.clone();
                body["display_name"] = serde_json::json!(name);
                body["updated_at"] = serde_json::json!(now_us);
                crate::sealed::sealed_replace_inner(
                    state,
                    &record.action_hash,
                    "user_profile".into(),
                    body,
                    record.refs.clone(),
                    record.created_at,
                )
                .await
                .map_err(store_err)?;
            }
            None => {
                // No profile record on this device yet. The person is
                // making an edit, so it is written as one - with everything
                // this device knows of the profile, so that it is complete
                // wherever it wins.
                let (email, username) = profile_fields_from_config(state);
                crate::sealed::sealed_store_inner(
                    state,
                    "user_profile".into(),
                    serde_json::json!({
                        "email": email,
                        "username": username,
                        "display_name": name,
                        "created_at": now_us,
                        "updated_at": now_us,
                    }),
                    Vec::new(),
                    now_ms,
                )
                .await
                .map_err(store_err)?;
            }
        }
    }

    if picture.is_some() || reset_picture {
        let body = serde_json::json!({
            "profile_picture": picture.clone().unwrap_or_default(),
            "has_custom_picture": picture.is_some(),
            "updated_at": now_us,
        });
        let current = existing.iter().find(|r| r.entry_type == "profile_picture");
        match current {
            Some(record) => {
                crate::sealed::sealed_replace_inner(
                    state,
                    &record.action_hash,
                    "profile_picture".into(),
                    body,
                    record.refs.clone(),
                    record.created_at,
                )
                .await
                .map_err(store_err)?;
            }
            None => {
                crate::sealed::sealed_store_inner(
                    state,
                    "profile_picture".into(),
                    body,
                    Vec::new(),
                    now_ms,
                )
                .await
                .map_err(store_err)?;
            }
        }
    }

    // Mirror into the vault config so the app's own UI shows the change
    // immediately; persist with the cached unlock passphrase (best-effort -
    // the sealed records above are the canonical store).
    {
        let mut config = state.vault_config.lock().unwrap();
        let passphrase = live_passphrase(state); // under the config lock - see check_dna_updates
        if let Some(cfg) = config.as_mut() {
            if let Some(ref name) = display_name {
                cfg.display_name = Some(name.clone());
            }
            if reset_picture {
                cfg.profile_picture = None;
            } else if let Some(ref pic) = picture {
                cfg.profile_picture = Some(pic.clone());
            }
            if let Some(pw) = passphrase {
                let vault_path = state.vault_path.lock().unwrap().clone();
                match crate::vault::encrypt_vault(cfg, &pw) {
                    Ok(mut encrypted) => {
                        encrypted.display_email = cfg.name_at_the_door();
                        if let Err(e) = crate::vault::save_vault(&vault_path, &encrypted) {
                            log::warn!("Profile config persist failed (non-fatal): {}", e);
                        }
                    }
                    Err(e) => log::warn!("Profile config encrypt failed (non-fatal): {}", e),
                }
            }
        }
    }


    Ok(())
}

/// The email and username this device's config holds, for a profile record
/// written here.
fn profile_fields_from_config(state: &AppState) -> (String, Option<String>) {
    let config = state.vault_config.lock().unwrap();
    let cfg = config.as_ref();
    (
        cfg.and_then(|c| c.web_email.clone()).unwrap_or_default(),
        cfg.and_then(|c| c.web_username.clone()),
    )
}

/// Copy a profile edit made on ANOTHER of the identity's devices into this
/// device's config, so its own screens and its label show it. Returns
/// whether anything changed. The records are the truth; the config is this
/// device's working copy.
/// The identity's picture as a record, when this device holds one (the
/// identicon made at account creation, or one the person set before 1.6.0)
/// and no device has written one yet. A device added to the identity does
/// not write its own: the picture comes to it.
pub(crate) async fn ensure_profile_picture_record(state: &Arc<AppState>) -> Result<bool, String> {
    let picture = {
        let config = state.vault_config.lock().unwrap();
        let cfg = config.as_ref().ok_or("vault_locked")?;
        if cfg.joined_existing {
            return Ok(false);
        }
        cfg.profile_picture.clone().filter(|p| !p.is_empty())
    };
    let Some(picture) = picture else {
        return Ok(false);
    };
    let records = crate::sealed::sealed_list_inner(state).await?;
    if records.iter().any(|r| r.entry_type == "profile_picture") {
        return Ok(false);
    }
    let now = crate::ipc_server::unix_now() as u64 * 1000;
    crate::sealed::sealed_store_inner(state, "profile_picture".into(), serde_json::json!({ "profile_picture": picture }), Vec::new(), now)
        .await
        .map(|_| true)
}

/// The identity's profile (email, username, display name) as a record, when
/// this device holds any of them and no device has written one yet. Until
/// now only a username claim or an email change wrote it, so an identity
/// born in the Vault with its email had no profile record, and a device
/// added to it never learned the email (Billz, 10-27). A device added to
/// the identity does not write its own: the profile comes to it.
pub(crate) async fn ensure_profile_record(state: &Arc<AppState>) -> Result<bool, String> {
    let now_us = unix_now_us();
    let body = {
        let config = state.vault_config.lock().unwrap();
        let cfg = config.as_ref().ok_or("vault_locked")?;
        if cfg.joined_existing {
            return Ok(false);
        }
        profile_record_body(cfg.web_email.as_deref(), cfg.web_username.as_deref(), cfg.display_name.as_deref(), now_us)
    };
    let Some(body) = body else {
        return Ok(false);
    };
    let records = crate::sealed::sealed_list_inner(state).await?;
    if records.iter().any(|r| r.entry_type == "user_profile") {
        return Ok(false);
    }
    crate::sealed::sealed_store_inner(state, "user_profile".into(), body, Vec::new(), (now_us / 1000) as u64)
        .await
        .map(|_| true)
}

fn unix_now_us() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_micros() as i64)
        .unwrap_or(0)
}

/// The body of a new user_profile record from what the config holds, or
/// None when it holds nothing worth a record. The shape the username claim
/// has always written: `email` a string (empty when unknown), the others
/// optional; readers skip empty values either way.
pub(crate) fn profile_record_body(email: Option<&str>, username: Option<&str>, display_name: Option<&str>, now_us: i64) -> Option<serde_json::Value> {
    fn some(s: Option<&str>) -> Option<&str> {
        s.map(str::trim).filter(|s| !s.is_empty())
    }
    let (email, username, display_name) = (some(email), some(username), some(display_name));
    if email.is_none() && username.is_none() && display_name.is_none() {
        return None;
    }
    Some(serde_json::json!({
        "email": email.unwrap_or(""),
        "username": username,
        "display_name": display_name,
        "created_at": now_us,
        "updated_at": now_us,
    }))
}

pub(crate) async fn apply_profile_from_other_devices(state: &Arc<AppState>) -> Result<bool, String> {
    let records = crate::sealed::sealed_list_inner(state).await?;
    let mine = crate::paths::install_id(&state.data_dir);
    // A record written before devices were named carries no device. On a
    // device that joined the identity it can only have come from another one.
    let joined = state.vault_config.lock().unwrap().as_ref().map(|c| c.joined_existing).unwrap_or(false);
    let from_elsewhere = |entry_type: &str| {
        records
            .iter()
            .find(|r| r.entry_type == entry_type)
            .filter(|r| r.device != mine && (r.device.is_some() || joined))
    };
    let profile = from_elsewhere("user_profile");
    let picture = from_elsewhere("profile_picture");
    let newest = profile.map(|r| r.updated_at).max(picture.map(|r| r.updated_at));
    let Some(newest) = newest else {
        return Ok(false);
    };

    let label = {
        let mut config = state.vault_config.lock().unwrap();
        let passphrase = live_passphrase(state); // under the config lock - see check_dna_updates
        let Some(cfg) = config.as_mut() else {
            return Ok(false);
        };
        if cfg.profile_applied_at.map(|t| t >= newest).unwrap_or(false) {
            return Ok(false);
        }
        let text = |body: &serde_json::Value, key: &str| {
            body.get(key).and_then(|v| v.as_str()).map(str::to_string).filter(|s| !s.is_empty())
        };
        if let Some(record) = profile {
            if let Some(name) = text(&record.body, "display_name") {
                cfg.display_name = Some(name);
            }
            if let Some(username) = text(&record.body, "username") {
                cfg.web_username = Some(username);
            }
            if let Some(email) = text(&record.body, "email") {
                cfg.web_email = Some(email);
            }
        }
        if let Some(record) = picture {
            // An empty picture is a reset made on another device: back to
            // the default face here too.
            cfg.profile_picture = text(&record.body, "profile_picture");
        }
        cfg.profile_applied_at = Some(newest);
        if let Some(pw) = passphrase {
            let vault_path = state.vault_path.lock().unwrap().clone();
            match crate::vault::encrypt_vault(cfg, &pw) {
                Ok(mut encrypted) => {
                    encrypted.display_email = cfg.name_at_the_door();
                    if let Err(e) = crate::vault::save_vault(&vault_path, &encrypted) {
                        log::warn!("Profile config persist failed (non-fatal): {}", e);
                    }
                }
                Err(e) => log::warn!("Profile config encrypt failed (non-fatal): {}", e),
            }
        }
        crate::identities::IdentityLabel {
            agent_pub_key: cfg.agent_pub_key.clone(),
            display_name: cfg.display_name.clone(),
            username: cfg.web_username.clone(),
            profile_picture: cfg.profile_picture.clone(),
            email: cfg.web_email.clone(),
        }
    };
    crate::identities::write_label(&state.identity_root(), &label);
    Ok(true)
}

/// In-app profile edit: display name and/or picture. Same writes as the
/// web-delegated /profile-update bridge route, but no approval dialog -
/// the user is acting directly inside their own Vault. The frontend
/// refreshes the server's public-profile cache afterwards (best-effort,
/// via a vault-grant).
#[tauri::command]
pub async fn update_local_profile(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    display_name: Option<String>,
    profile_picture: Option<String>,
) -> Result<(), String> {
    let display_name = display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    if let Some(ref name) = display_name {
        if name.len() > 80 {
            return Err("Display name must be 80 characters or fewer.".into());
        }
    }
    let picture = profile_picture.filter(|p| !p.is_empty());
    if let Some(ref p) = picture {
        let ok_scheme = p.starts_with("data:image/") || p.starts_with("https://");
        if !ok_scheme || p.len() > 800_000 {
            return Err(
                "Profile picture must be a data:image/... URI or https URL under 800 KB.".into(),
            );
        }
    }
    if display_name.is_none() && picture.is_none() {
        return Err("Nothing to update.".into());
    }
    if state.vault_config.lock().unwrap().is_none() {
        return Err("Vault is locked.".into());
    }
    write_profile_records(state.inner(), display_name, picture, false)
        .await
        .map_err(|e| match e {
            ProfileWriteError::NotReady(m) => {
                format!("Your Vault is still starting up ({}) - try again in a moment.", m)
            }
            ProfileWriteError::Failed(m) => format!("Profile write failed: {}", m),
        })?;
    use tauri::Emitter;
    let _ = app.emit("profile-updated", serde_json::json!({}));
    Ok(())
}

#[cfg(test)]
mod db_key_rekey_tests {
    use super::rekey_conductor_db_key;
    use base64::Engine as _;
    use lair_keystore_api::dependencies::sodoken;

    const NONCE: usize = sodoken::secretbox::XSALSA_NONCEBYTES;
    const MAC: usize = sodoken::secretbox::XSALSA_MACBYTES;
    const SALT: usize = sodoken::argon2::ARGON2_ID_SALTBYTES;

    fn derive(pw: &str, salt: &[u8; SALT]) -> sodoken::SizedLockedArray<32> {
        let mut secret = sodoken::SizedLockedArray::<32>::new().unwrap();
        sodoken::argon2::blocking_argon2id(
            &mut *secret.lock(),
            pw.as_bytes(),
            salt,
            sodoken::argon2::ARGON2_ID_OPSLIMIT_MODERATE,
            sodoken::argon2::ARGON2_ID_MEMLIMIT_MODERATE,
        )
        .unwrap();
        secret
    }

    /// Build a db.key exactly as holochain writes it: nonce || box(key) || salt.
    fn write_db_key(path: &std::path::Path, pw: &str, key: &[u8; 32], salt: &[u8; SALT]) {
        let mut nonce = [0u8; NONCE];
        sodoken::random::randombytes_buf(&mut nonce).unwrap();
        let mut secret = derive(pw, salt);
        let mut cipher = vec![0u8; 32 + MAC];
        sodoken::secretbox::xsalsa_easy(&mut cipher, &nonce, key, &secret.lock()).unwrap();
        let mut out = Vec::new();
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&cipher);
        out.extend_from_slice(salt);
        std::fs::write(path, base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(out)).unwrap();
    }

    fn open_db_key(path: &std::path::Path, pw: &str) -> Option<([u8; 32], [u8; SALT])> {
        let buf = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(std::fs::read_to_string(path).unwrap().trim())
            .unwrap();
        let mut salt = [0u8; SALT];
        salt.copy_from_slice(&buf[NONCE + 32 + MAC..]);
        let nonce: [u8; NONCE] = buf[..NONCE].try_into().unwrap();
        let mut secret = derive(pw, &salt);
        let mut key = [0u8; 32];
        let opened =
            sodoken::secretbox::xsalsa_open_easy(&mut key, &buf[NONCE..NONCE + 32 + MAC], &nonce, &secret.lock())
                .is_ok();
        if opened { Some((key, salt)) } else { None }
    }

    #[test]
    fn rewraps_under_new_password_preserving_key_and_salt() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db.key");
        let key = [7u8; 32];
        let salt = [3u8; SALT];
        write_db_key(&path, "old-password-1", &key, &salt);

        rekey_conductor_db_key(&path, crate::hc::Line::V06, "old-password-1", "new-password-2").unwrap();

        assert!(open_db_key(&path, "old-password-1").is_none(), "old password must no longer open it");
        let (k, s) = open_db_key(&path, "new-password-2").expect("new password opens it");
        assert_eq!(k, key, "the database key itself must not change");
        assert_eq!(s, salt, "the SQLCipher salt must be preserved");
    }

    #[test]
    fn repair_is_idempotent_and_wrong_password_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db.key");
        write_db_key(&path, "old-password-1", &[9u8; 32], &[1u8; SALT]);
        rekey_conductor_db_key(&path, crate::hc::Line::V06, "old-password-1", "new-password-2").unwrap();
        // Re-running a change that was cut off midway must succeed (already wrapped with NEW).
        rekey_conductor_db_key(&path, crate::hc::Line::V06, "old-password-1", "new-password-2").unwrap();
        // A rollback (NEW → OLD) is the same operation in reverse.
        rekey_conductor_db_key(&path, crate::hc::Line::V06, "new-password-2", "old-password-1").unwrap();
        assert!(open_db_key(&path, "old-password-1").is_some());
        // Neither password matching is an error, not a silent rewrap.
        assert!(rekey_conductor_db_key(&path, crate::hc::Line::V06, "nope", "new-password-2").is_err());
    }
}

#[cfg(test)]
mod email_normalization_tests {
    use super::normalize_email;

    #[test]
    fn trims_and_lowercases() {
        assert_eq!(normalize_email("  Bob@Example.COM ").unwrap(), "bob@example.com");
    }

    #[test]
    fn rejects_malformed() {
        for bad in ["", "   ", "bob", "@example.com", "bob@", "bob@example", "bob@@example.com", "bo b@example.com", "bob@.com", "bob@example."] {
            assert!(normalize_email(bad).is_err(), "accepted {:?}", bad);
        }
    }

    #[test]
    fn same_address_different_case_normalizes_equal() {
        assert_eq!(normalize_email("Ada@Example.com").unwrap(), normalize_email("ada@example.com").unwrap());
    }
}

#[cfg(test)]
mod password_policy_tests {
    use super::validate_vault_password;

    #[test]
    fn rejects_too_short() {
        assert!(validate_vault_password("Ab1!xyz").is_err()); // 7 chars
    }

    #[test]
    fn rejects_common_and_patterns() {
        assert!(validate_vault_password("password123").is_err());
        assert!(validate_vault_password("1234567890").is_err()); // sequential
        assert!(validate_vault_password("aaaaaaaaaa").is_err()); // all same
    }

    #[test]
    fn rejects_low_variety_short() {
        // 12 lowercase-only letters: 1 class, under 16 → rejected.
        assert!(validate_vault_password("abcdxefghmkq").is_err());
    }

    #[test]
    fn accepts_three_classes_min_length() {
        assert!(validate_vault_password("Tr4ilMix_ok").is_ok()); // upper+lower+digit+symbol, 11
    }

    #[test]
    fn accepts_long_passphrase_without_symbols() {
        // 3+ words, 16+ chars, only lower+space → space is a symbol class here,
        // but even as low-variety the length gate carries it.
        assert!(validate_vault_password("correcthorsebatterystaple").is_ok());
    }

    #[test]
    fn rejects_two_class_under_sixteen() {
        assert!(validate_vault_password("lowerUPPERlow").is_err()); // 2 classes, 13 chars
    }
}

#[cfg(test)]
mod backups_retry_tests {
    use super::{backups_retry_due, note_backups_waiting, BACKUPS_WAITING_SINCE};

    /// Copies still to come are asked for each minute while they make
    /// progress or have waited only a little; a device out of reach for long
    /// goes back to the five-minute rounds.
    #[test]
    fn backups_are_retried_each_minute_while_they_wait() {
        note_backups_waiting(0, 0);
        assert!(!backups_retry_due(), "nothing waiting");
        note_backups_waiting(1, 0);
        assert!(backups_retry_due(), "a fetch missed: try again next minute");
        *BACKUPS_WAITING_SINCE.lock().unwrap() = std::time::Instant::now().checked_sub(std::time::Duration::from_secs(11 * 60));
        assert!(!backups_retry_due(), "out of reach for long: the five-minute rounds");
        note_backups_waiting(1, 0);
        assert!(!backups_retry_due(), "still no progress: the wait keeps its start");
        note_backups_waiting(3, 1);
        assert!(backups_retry_due(), "progress: each minute again");
        note_backups_waiting(0, 2);
        assert!(!backups_retry_due(), "all here");
    }
}

#[cfg(test)]
mod superseded_by_tests {
    use super::apply_superseded_by;

    fn sig(hash: &str, supersedes: Option<&str>, original: Option<&str>) -> serde_json::Value {
        let mut v = serde_json::json!({ "action_hash": hash, "supersedes": supersedes });
        if let Some(o) = original {
            v["original_action_hash"] = serde_json::json!(o);
        }
        v
    }

    #[test]
    fn an_amendment_folds_its_original_on_one_line() {
        let mut sigs = vec![sig("aa", None, None), sig("bb", Some("aa"), None)];
        apply_superseded_by(&mut sigs);
        assert_eq!(sigs[0]["superseded_by"], "bb");
        assert!(sigs[1].get("superseded_by").is_none());
    }

    #[test]
    fn a_carried_amendment_folds_its_carried_original() {
        // Both carried from the old line: the amendment's supersedes still
        // names the original's OLD hash.
        let mut sigs = vec![sig("a7", None, Some("aa")), sig("b7", Some("aa"), Some("bb"))];
        apply_superseded_by(&mut sigs);
        assert_eq!(sigs[1]["supersedes"], "a7");
        assert_eq!(sigs[0]["superseded_by"], "b7");
        assert!(sigs[1].get("superseded_by").is_none());
    }
}

#[cfg(test)]
mod profile_record_tests {
    use super::profile_record_body;

    #[test]
    fn an_identity_with_an_email_gets_a_profile_record_carrying_it() {
        let body = profile_record_body(Some(" billz@example.com "), None, Some("Billz"), 7).unwrap();
        assert_eq!(body["email"], "billz@example.com");
        assert_eq!(body["username"], serde_json::Value::Null);
        assert_eq!(body["display_name"], "Billz");
        assert_eq!(body["created_at"], 7);
        assert_eq!(body["updated_at"], 7);
    }

    #[test]
    fn a_username_alone_is_a_profile_with_an_empty_email() {
        let body = profile_record_body(None, Some("billz"), None, 7).unwrap();
        assert_eq!(body["email"], "");
        assert_eq!(body["username"], "billz");
    }

    #[test]
    fn nothing_known_writes_no_record() {
        assert!(profile_record_body(None, None, None, 7).is_none());
        assert!(profile_record_body(Some(""), Some("  "), None, 7).is_none());
    }
}

/// Something that went wrong on the page, written to this device's log so
/// a fault can be found afterwards. One short line, with nothing in it
/// that can pass for another log line, and a few a minute at most.
#[tauri::command]
pub fn page_problem(says: String) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static WINDOW: AtomicU64 = AtomicU64::new(0);
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let minute = crate::agreements::now_ms() / 60_000;
    if WINDOW.swap(minute, Ordering::Relaxed) != minute {
        COUNT.store(0, Ordering::Relaxed);
    }
    if COUNT.fetch_add(1, Ordering::Relaxed) >= 20 {
        return;
    }
    log::warn!("[page] {}", page_problem_line(&says));
}

pub(crate) fn page_problem_line(says: &str) -> String {
    says.chars().filter(|c| !c.is_control()).take(600).collect()
}

#[cfg(test)]
mod page_problem_tests {
    #[test]
    fn a_page_problem_is_one_short_line() {
        let line = super::page_problem_line(&format!("broke\n[2026-01-01][INFO] forged{}", "x".repeat(2000)));
        assert!(!line.contains('\n') && line.chars().count() == 600);
    }
}

#[cfg(test)]
mod settings_tests {
    #[test]
    fn the_vault_is_hidden_from_screenshots_until_the_person_says_otherwise() {
        let read = |text: &str| super::hidden_from_capture(&serde_json::from_str(text).unwrap());
        assert!(read("{}"));
        assert!(read(r#"{"auto_lock_minutes":5}"#));
        assert!(!read(r#"{"hide_from_capture":false}"#));
        assert!(read(r#"{"hide_from_capture":true}"#));
    }
}

#[cfg(test)]
mod connection_tests {
    use super::*;

    #[test]
    fn an_address_allowed_to_sign_in_without_asking_is_listed_before_it_has_been_seen() {
        let site = |origin: &str| ConnectedSite { origin: origin.into(), first_seen: 1, last_request: 9, request_count: 1, last_action: "status".into(), has_authenticated: false, last_sign_in: None, trusted: false, client_id: None };
        let seen = HashMap::from([("https://a".to_string(), site("https://a")), ("https://b".to_string(), site("https://b"))]);
        let list = sites_with_approved(&seen, &["https://b".into(), "https://kept".into()]);
        assert_eq!(list.iter().map(|s| (s.origin.as_str(), s.trusted)).collect::<Vec<_>>(), vec![("https://a", false), ("https://b", true), ("https://kept", true)]);
        assert_eq!(list[2].last_request, 0, "nothing is claimed about when it was last used");
    }

    #[test]
    fn an_email_stop_is_owed_until_it_is_told_and_each_app_once() {
        let dir = tempfile::tempdir().unwrap();
        crate::at_rest::open_for_test(dir.path());
        owe_email_stop(dir.path(), "a", true);
        owe_email_stop(dir.path(), "b", true);
        owe_email_stop(dir.path(), "a", true);
        assert_eq!(email_stops_owed(dir.path()), vec!["a".to_string(), "b".to_string()]);
        owe_email_stop(dir.path(), "a", false);
        owe_email_stop(dir.path(), "never", false);
        assert_eq!(email_stops_owed(dir.path()), vec!["b".to_string()]);
    }
}
