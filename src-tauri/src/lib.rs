mod activity;
mod activity_sync;
mod backup;
mod backup_lane;
mod backup_sync;
mod bundles;
mod agreement_days;
mod agreements;
mod at_rest;
mod logged;
mod promises;
mod allowance;
mod words;
mod delivery;
mod direct_delivery;
mod direct_mail;
mod news;
mod notice;
mod email_invites;
mod pause_asks;
mod phrase_keys;
mod team_join;
mod team_keeper;
mod team_home;
mod team_page;
mod team_apps;
mod team_past;
mod team_left;
mod team_rules;
mod secret_check;
mod team_secrets;
mod team_words;
mod seals;
mod node_time;
mod certificate;
mod commands;
mod conductor;
mod device_identity;
mod connections_sync;
mod device_registry;
mod pairing;
mod devices;
mod dna;
mod dna_updater;
mod hc;
mod identity_07;
pub mod file_analyzer;
mod ipc_server;
mod key_derivation;
mod kits;
mod lair;
mod mau;
mod own_key;
mod page_process;
mod paths;
mod migration;
mod move_07;
mod names;
mod creation_names;
mod caller;
mod peer_owner;
mod programs;
mod process_ext;
mod quota_cache;
mod relocate;
mod identities;
mod instance_guard;
#[cfg(test)]
mod spawn_guard;
mod relay_login;
#[allow(dead_code)] // moved onto one request kind at a time; see requests.rs
mod requests;
mod sealed;
mod signing_07;
mod signing_v16;
mod signing_v17;
mod updater;
mod vault;

use commands::AppState;
use std::path::PathBuf;
use std::sync::Arc;

/// Resolve a sidecar binary path.
///
/// In production (bundled app), binaries are next to the main executable
/// (e.g. Contents/MacOS/vault-holochain on macOS). In development, look
/// inside `src-tauri/binaries/` first (matching how CI populates that
/// directory) so devs don't need a `vault-`-prefixed binary on PATH.
pub fn resolve_sidecar_bin(name: &str) -> PathBuf {
    flowsta_hc_lines::resolve_sidecar(name, &sidecar_source()).unwrap_or_else(|_| PathBuf::from(name))
}

/// Where the Vault's sidecars are: the dev binaries folder in a debug
/// build, else beside the executable.
pub fn sidecar_source() -> flowsta_hc_lines::SidecarSource {
    flowsta_hc_lines::SidecarSource {
        dev_dir: cfg!(debug_assertions).then(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("binaries")),
        exe_dir: None,
        kit_dirs: Vec::new(),
        allow_path_lookup: true,
    }
}
use tauri::{
    image::Image,
    menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem},
    tray::TrayIconBuilder,
    Emitter, Listener, Manager, WindowEvent,
};

/// Push files queued by the OS file-explorer integration into AppState
/// and notify the frontend. Used by:
///   - the initial CLI-arg parser at startup
///   - the single-instance plugin callback (Vault already running)
///   - `RunEvent::Opened` (macOS Apple Events, file-association handlers)
fn enqueue_sign_paths(app: &tauri::AppHandle, paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    let state = app.state::<Arc<AppState>>();
    // An agreement opens in Agreements; any other file is offered for signing.
    let (agreements, paths) = commands::part_agreement_paths(paths);
    if !agreements.is_empty() {
        log::info!("Queued {} agreement file(s) opened from outside", agreements.len());
        state.pending_agreement_paths.lock().unwrap().extend(agreements);
        let _ = app.emit("agreement-files-requested", ());
    }
    if !paths.is_empty() {
        log::info!("Queued {} file(s) from OS file-explorer integration", paths.len());
        state.pending_sign_paths.lock().unwrap().extend(paths);
        let _ = app.emit("sign-files-requested", ());
    }
    // Bring the window to the front so the user sees the new flow.
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_always_on_top(true);
        let _ = window.set_focus();
        let _ = window.set_always_on_top(false);
    }
}

/// Show, unminimize and focus the main window: the tray's Open item, the
/// macOS dock click while hidden, and anything else that brings the Vault
/// back from the tray.
fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        // On Linux, set_focus alone may not raise the window.
        // Briefly setting always-on-top forces it to the foreground.
        let _ = window.set_always_on_top(true);
        let _ = window.set_focus();
        let _ = window.set_always_on_top(false);
    }
}

/// What the webview's platform fix did at startup; logged once the logger is up.
static WEBVIEW_FIX: std::sync::OnceLock<flowsta_hc_lines::webview::Outcome> = std::sync::OnceLock::new();

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Started as the library's stop helper (`--hc-lines-interrupt <pid>`,
    // Windows): raise Ctrl-C in that sidecar's console and exit, before
    // anything of the Vault starts. Otherwise this notes that the
    // executable can be that helper, and a conductor is asked to shut down
    // before it is ended on Windows too.
    flowsta_hc_lines::process::interrupt_helper_or_continue();
    // A test run that wants to read this process's stacks when it stops
    // answering (debug builds only): a debugger that is not its parent may attach.
    #[cfg(all(debug_assertions, target_os = "linux"))]
    if std::env::var_os("VAULT_TEST_ALLOW_STACKS").is_some() {
        unsafe {
            libc::prctl(libc::PR_SET_PTRACER, libc::PR_SET_PTRACER_ANY, 0, 0, 0);
        }
    }
    // Started as a sidecar's watcher (`--watch-sidecar <app pid> <sidecar
    // pid>`, macOS): wait for either to end, stop the sidecar if the Vault
    // went first, and exit, before anything of the Vault starts. Otherwise
    // this turns the watchers on: on a Mac nothing else ends the conductor
    // and the key store when the Vault is force-quit or crashes.
    flowsta_hc_lines::sidecar_watcher::run_as_sidecar_watcher_if_asked();
    // First, before anything starts a thread: on Linux with the NVIDIA driver
    // loaded, WebKitGTK 2.52 segfaults on a page change when NVIDIA's EGL
    // draws the window. The fix sets two environment variables for the
    // webview only (the sidecars never inherit them).
    let _ = WEBVIEW_FIX.set(flowsta_hc_lines::webview::apply());
    let builder = tauri::Builder::default();
    // UI test harness (e2e/README.md): the embedded WebDriver server that
    // @wdio/tauri-service drives. Compiled in ONLY with the `e2e` feature -
    // never in a release build.
    #[cfg(feature = "e2e")]
    let builder = builder.plugin(tauri_plugin_wdio_webdriver::init());
    builder
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        // ⚠️ ORDER MATTERS: single-instance MUST be registered before deep-link
        // on Linux/Windows - deep-link forwards flowsta:// URLs through the
        // single-instance callback. Registering deep-link first wedges startup.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // Another instance tried to launch. flowsta:// URLs MUST be
            // routed before sign-file extraction - an auth deep link misread
            // as a file path would silently do nothing.
            let (urls, rest): (Vec<&String>, Vec<&String>) = args
                .iter()
                .skip(1)
                .partition(|a| relay_login::is_flowsta_url(a));
            for url in &urls {
                relay_login::handle_flowsta_url(app, url);
            }
            // Skip the binary-name arg, then queue any file paths and bring
            // the existing window to front.
            let paths = commands::extract_sign_paths_from_args(rest.into_iter());
            if !paths.is_empty() {
                enqueue_sign_paths(app, paths);
            } else if urls.is_empty() {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_always_on_top(true);
                    let _ = window.set_focus();
                    let _ = window.set_always_on_top(false);
                }
            }
        }))
        // flowsta:// scheme - registered AFTER single-instance so URL
        // forwarding works. Lets a browser wake a closed-but-installed Vault
        // for "Sign in with your Vault"; the single-instance callback above
        // focuses the window on wake. macOS delivers via RunEvent::Opened.
        .plugin(tauri_plugin_deep_link::init())
        // Start Flowsta Vault at login so its local bridge is always
        // available to Flowsta pages and apps. When launched at login the
        // plugin passes `--autostart-hidden`; the setup hook below starts
        // the app in the tray (locked, conductor not yet running) instead
        // of popping the unlock window on every boot.
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--autostart-hidden"]),
        ))
        .setup(|app| {
            app.handle().plugin(
                tauri_plugin_log::Builder::default()
                    .level(log::LevelFilter::Info)
                    // The default keeps ONE 40 KB file - a few minutes of a
                    // session. A support log has to cover a whole day.
                    .max_file_size(5_000_000)
                    .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepAll)
                    .build(),
            )?;
            if let Some(fix) = WEBVIEW_FIX.get() {
                log::info!("[webview] Linux NVIDIA fix: {fix:?}");
            }

            // Set up data directory for vault storage.
            // Debug builds honor FLOWSTA_VAULT_DATA_DIR so test instances
            // (e.g. the two-device restore harness) can run beside a dev
            // vault without sharing its data. Never active in release.
            let data_dir = {
                let override_dir = if cfg!(debug_assertions) {
                    std::env::var("FLOWSTA_VAULT_DATA_DIR").ok().map(std::path::PathBuf::from)
                } else {
                    None
                };
                override_dir.unwrap_or_else(|| {
                    app.path()
                        .app_data_dir()
                        .expect("Failed to get app data directory")
                })
            };
            std::fs::create_dir_all(&data_dir).expect("Failed to create data directory");

            if let Ok(logs) = app.path().app_log_dir() {
                logged::clear_from_before(&logs);
            }
            log::info!("Flowsta Vault starting up (v{})", env!("CARGO_PKG_VERSION"));
            log::info!("Data dir: {:?}", data_dir);
            if let Ok(log_dir) = app.path().app_log_dir() {
                log::info!("Log dir: {:?}", log_dir);
            }

            // A Vault of this same data directory is already running and the
            // single-instance plugin missed it (Windows: three Vaults on
            // 27777-27779 by 10-25, one from login plus manual launches).
            // Show that one and leave; another account's Vault, or a
            // staging one, has another data directory and is not this.
            if let Some(port) = instance_guard::running_vault_of(&data_dir) {
                log::warn!("[instance] this Vault is already running (port {}) - showing it and exiting", port);
                instance_guard::show_running_vault(port);
                std::process::exit(0);
            }

            // Sidecars a dead earlier launch left behind (macOS kills a
            // running app whose bundle was replaced; crashes; forced quits)
            // would make this launch take the next admin port and run a
            // SECOND conductor on the same agent key. Stop them first; a
            // staging Vault beside this one keeps its own.
            process_ext::register_title_markers(&["vault-holochain", "vault-lair-keystore"]);
            let reaped = instance_guard::reap_orphaned_sidecars();
            if reaped > 0 {
                log::warn!("[instance] {} orphaned sidecar(s) from an earlier launch stopped", reaped);
            }

            // Initialize app state (shared between Tauri commands and IPC server)
            let app_state = Arc::new(AppState::new(data_dir));
            app_state.activity.attach(app.handle().clone());

            // Share state with Tauri commands
            app.manage(app_state.clone());

            // Its own updates: on start and every few hours, unless turned off.
            updater::spawn(app.handle().clone(), app_state.data_dir.clone());

            // If we were launched from a file-explorer "Sign with Flowsta
            // Vault" action, the OS passed the file path(s) as positional
            // CLI args. A flowsta:// deep link cold-launching a closed Vault
            // ALSO arrives here - route those first (same rule as the
            // single-instance callback). The relay code is
            // queued in AppState and drained by the frontend after mount.
            let (startup_urls, startup_rest): (Vec<String>, Vec<String>) =
                std::env::args_os()
                    .skip(1)
                    .map(|a| a.to_string_lossy().into_owned())
                    .partition(|a| relay_login::is_flowsta_url(a));
            for u in &startup_urls {
                if email_invites::hold_link(u) {
                    log::info!("flowsta:// invite link received via launch args");
                    continue;
                }
                if team_home::hold_link(u) {
                    log::info!("flowsta:// teams link received via launch args");
                    continue;
                }
                if let Some(nonce) = relay_login::parse_claim_nonce(u) {
                    log::info!("flowsta:// claim received via launch args");
                    relay_login::record_claim(&app_state, nonce);
                    continue;
                }
                match relay_login::parse_relay_code(u) {
                    Some(code) => {
                        log::info!("flowsta:// relay code received via launch args");
                        let mut pending = app_state.pending_relay_code.lock().unwrap();
                        *pending = Some(code);
                    }
                    None => log::warn!("Unrecognized flowsta:// URL in launch args"),
                }
            }
            let startup_paths = commands::extract_sign_paths_from_args(startup_rest);
            if !startup_paths.is_empty() {
                let count = startup_paths.len();
                let (agreements, to_sign) = commands::part_agreement_paths(startup_paths);
                app_state.pending_agreement_paths.lock().unwrap().extend(agreements);
                app_state.pending_sign_paths.lock().unwrap().extend(to_sign);
                log::info!("Queued {} file(s) from launch args", count);
            }

            // Start the IPC server on its OWN dedicated thread + tokio
            // runtime, isolated from the main async runtime that the
            // Holochain conductor runs on. Rationale: in 0.6.1 the IPC
            // server shared the conductor's runtime, so heavy post-unlock
            // conductor work (cell enablement, agent-link queries) could
            // starve the IPC accept loop until it permanently wedged
            // (connections piled in the accept queue; /status went dark).
            // A separate runtime means conductor churn can never block the
            // IPC accept loop. (Surfaced building Your Own AI's Vault
            // sign-in.)
            let ipc_state = app_state.clone();
            let app_handle = app.handle().clone();
            std::thread::Builder::new()
                .name("flowsta-ipc".into())
                .spawn(move || {
                    let rt = match tokio::runtime::Builder::new_multi_thread()
                        .worker_threads(4)
                        // The calls served here reach deep (a team's whole
                        // history is read inside one of them): room for it.
                        .thread_stack_size(8 * 1024 * 1024)
                        .enable_all()
                        .build()
                    {
                        Ok(rt) => rt,
                        Err(e) => {
                            log::error!("Failed to build IPC runtime: {}", e);
                            return;
                        }
                    };
                    rt.block_on(async move {
                        match ipc_server::start_ipc_server(ipc_state, app_handle).await {
                            Ok(port) => log::info!("IPC server started on port {} (dedicated runtime)", port),
                            Err(e) => log::error!("Failed to start IPC server: {}", e),
                        }
                        // start_ipc_server spawns the serve task and returns
                        // the port; keep this runtime alive so that task runs.
                        std::future::pending::<()>().await;
                    });
                })
                .expect("failed to spawn IPC server thread");

            // Catch SIGTERM / SIGINT (Ctrl+C, system shutdown, dpkg postinst kill,
            // `kill <pid>`) and route them through app.exit() so RunEvent::Exit
            // fires and conductor::stop_all_lines() stops the holochain conductor
            // and lair-keystore children cleanly.
            let signal_app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                #[cfg(unix)]
                {
                    use tokio::signal::unix::{signal, SignalKind};
                    let mut sigterm = match signal(SignalKind::terminate()) {
                        Ok(s) => s,
                        Err(e) => {
                            log::error!("Failed to register SIGTERM handler: {}", e);
                            return;
                        }
                    };
                    tokio::select! {
                        _ = sigterm.recv() => log::info!("SIGTERM received, exiting"),
                        _ = tokio::signal::ctrl_c() => log::info!("SIGINT received, exiting"),
                    }
                }
                #[cfg(not(unix))]
                {
                    if tokio::signal::ctrl_c().await.is_err() {
                        log::error!("Failed to register Ctrl+C handler");
                        return;
                    }
                    log::info!("Ctrl+C received, exiting");
                }
                signal_app_handle.exit(0);
            });

            // --- System tray ---
            // The first line says which state the Vault is in (not clickable).
            let state_item = MenuItemBuilder::with_id("state", "Locked").enabled(false).build(app)?;
            let open_item = MenuItemBuilder::with_id("open", "Open Flowsta Vault").build(app)?;
            let lock_item = MenuItemBuilder::with_id("lock", "Lock Vault").build(app)?;
            let lock_stop_item = MenuItemBuilder::with_id("lock-stop", "Lock and stop syncing").build(app)?;
            let separator = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItemBuilder::with_id("quit", "Quit").build(app)?;

            let tray_menu = MenuBuilder::new(app)
                .item(&state_item)
                .item(&open_item)
                .item(&lock_item)
                .item(&lock_stop_item)
                .item(&separator)
                .item(&quit_item)
                .build()?;

            // Shown as the second line only while something is new in Agreements.
            let news_item = MenuItemBuilder::with_id("news", "").build(app)?;
            let tray_icon = Image::from_path("icons/32x32.png")
                .or_else(|_| Image::from_path("src-tauri/icons/32x32.png"))
                .unwrap_or_else(|_| Image::from_bytes(include_bytes!("../icons/32x32.png")).expect("Failed to load tray icon"));

            let plain_icon = tray_icon.clone();
            let marked_icon = Image::new_owned(crate::news::marked(tray_icon.rgba(), tray_icon.width(), tray_icon.height()), tray_icon.width(), tray_icon.height());
            let _tray = TrayIconBuilder::new()
                .icon(tray_icon)
                .tooltip("Flowsta Vault")
                .menu(&tray_menu)
                .on_menu_event(move |app, event| match event.id().as_ref() {
                    "open" => show_main_window(app),
                    "news" => {
                        show_main_window(app);
                        let _ = app.emit("agreement-files-requested", ());
                    }
                    "lock" => {
                        // Emit lock event to frontend - it handles the actual lock logic
                        let _ = app.emit("vault-lock-requested", ());
                    }
                    "lock-stop" => {
                        let state: Arc<AppState> = app.state::<Arc<AppState>>().inner().clone();
                        if state.vault_config.lock().unwrap().is_some() {
                            let _ = app.emit("vault-lock-requested", serde_json::json!({ "stopSyncing": true }));
                        } else {
                            commands::stop_syncing_while_locked(&state);
                        }
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let tauri::tray::TrayIconEvent::Click { button: tauri::tray::MouseButton::Left, .. } = event {
                        if let Some(window) = tray.app_handle().get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_always_on_top(true);
                            let _ = window.set_focus();
                            let _ = window.set_always_on_top(false);
                        }
                    }
                })
                .build(app)?;

            // Keep this device listed on the rendezvous when the conductor's own
            // registration stalls: flowsta-hc-lines' keeper, one per line, run
            // by the supervisor (on Tauri's runtime: setup is not inside it).
            tauri::async_runtime::spawn(async {
                crate::conductor::supervisor().start_keeper([crate::conductor::rendezvous_servers(), crate::conductor::rendezvous_servers_07()]);
            });

            // While locked: an invite sent by email that someone has opened
            // is finished with the invite's own key (email_invites.rs). It
            // holds nothing of the identity, and does nothing while unlocked.
            {
                let state: Arc<AppState> = app.state::<Arc<AppState>>().inner().clone();
                tauri::async_runtime::spawn(async move {
                    loop {
                        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                        if crate::agreements::me(&state).is_none() {
                            let sent = crate::email_invites::locked_round().await;
                            if sent > 0 {
                                log::info!("[email invites] locked: {} opened invite(s) finished and sent", sent);
                            }
                        }
                    }
                });
            }

            // Keep the tray's first line and tooltip saying the state.
            {
                let tray = _tray.clone();
                let state: Arc<AppState> = app.state::<Arc<AppState>>().inner().clone();
                tauri::async_runtime::spawn(async move {
                    let mut shown = "";
                    let mut counted = 0usize;
                    let mut open: Option<std::path::PathBuf> = None;
                    loop {
                        // Something new in Agreements: a mark on the picture and a line that opens them.
                        // Read again whenever another identity is the one open; nothing is counted while locked.
                        // The key is held only for that one read, never across the wait.
                        let mut now_open = crate::agreements::me(&state).map(|_| state.identity_root());
                        match &now_open {
                            Some(root) if open.as_ref() != Some(root) => match crate::news::place(&state).filter(|place| &place.root == root) {
                                Some(place) => {
                                    crate::news::read(&place);
                                }
                                // Not readable yet: tried again on the next pass.
                                None => now_open = None,
                            },
                            None => crate::news::closed(),
                            _ => {}
                        }
                        open = now_open;
                        let count = crate::news::NEW.load(std::sync::atomic::Ordering::Relaxed);
                        if count != counted {
                            let _ = news_item.set_text(crate::news::tray_line(count));
                            if counted == 0 {
                                let _ = tray_menu.insert(&news_item, 1);
                            } else if count == 0 {
                                let _ = tray_menu.remove(&news_item);
                            }
                            let _ = tray.set_icon(Some(if count > 0 { marked_icon.clone() } else { plain_icon.clone() }));
                            counted = count;
                        }
                        let label = commands::tray_state_label(&state);
                        if label != shown {
                            let _ = state_item.set_text(label);
                            let _ = lock_stop_item.set_enabled(label != "Locked");
                            let _ = lock_item.set_enabled(label == "Unlocked");
                            let _ = tray.set_tooltip(Some(format!("Flowsta Vault - {}", label)));
                            shown = label;
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    }
                });
            }

            // Window starts visible (required for Tauri #11856 - decoration buttons
            // are unresponsive on Linux Wayland when starting with visible:false).
            // The dark bg-gray-900 body style in global.css prevents white flash.

            // Autostart is DEFAULT ON for new installs: enable it once, gated
            // by a marker so a user who later turns it off in Settings stays
            // off. Best-effort - a failure here never blocks startup. Release
            // only: a debug build would register the dev binary / cargo runner
            // into the user's login items, polluting a developer's machine.
            #[cfg(not(debug_assertions))]
            {
                use tauri_plugin_autostart::ManagerExt;
                let marker = crate::paths::autostart_marker_path(&app_state.data_dir);
                if !marker.exists() {
                    match app.autolaunch().enable() {
                        Ok(_) => log::info!("Autostart enabled (default-on, first run)"),
                        Err(e) => log::warn!("Could not enable autostart (non-fatal): {}", e),
                    }
                    let _ = std::fs::write(&marker, b"1");
                }
            }

            // Launched at login (`--autostart-hidden`): stay in the tray
            // rather than showing the unlock window. The window was created
            // visible (the Wayland caveat above is about STARTING hidden, not
            // hiding after creation), so hide it now. Anything that needs the
            // user - a page asking to sign, a relay code - already raises the
            // window through the existing bridge/deep-link paths.
            // "Restart to update" starts the new version with this process's
            // arguments, the login one included: a restart the person asked
            // for shows the window.
            commands::apply_hide_from_capture(app.handle(), &app_state);
            let restarted_to_update = updater::take_show_after_restart(&app_state.data_dir);
            if restarted_to_update {
                show_main_window(app.handle());
                log::info!("Restarted to update - showing the window");
            } else if std::env::args_os().any(|a| a == "--autostart-hidden") {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.hide();
                }
                log::info!("Launched at login - starting hidden to the tray");
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            // Close to tray instead of quitting
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler({
            let handler: Box<dyn Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync> = Box::new(tauri::generate_handler![
            commands::get_conductor_status,
            commands::get_vault_status,
            commands::update_local_profile,
            commands::setup_vault,
            device_identity::generate_new_mnemonic,
            device_identity::register_device_identity,
            device_identity::vault_grant_login,
            device_identity::restore_device_identity,
            pairing::pair_begin,
            pairing::pair_cancel,
            pairing::pair_confirm_begin,
            pairing::pair_claim,
            pairing::pair_approve,
            pairing::pair_decline,
            devices::devices_list,
            devices::devices_checking,
            devices::devices_progress,
            devices::devices_known_count,
            commands::my_signing_keys,
            commands::kept_signature_list,
            commands::keep_signature_list,
            commands::cells_ready,
            commands::can_hand_over,
            commands::joined_setup_pending,
            commands::reaches_network,
            commands::set_has_other_device,
            commands::continue_without_other_device,
            devices::device_remove,
            devices::sibling_sync,
            devices::rename_this_device,
            move_07::move_status,
            device_registry::device_standing,
            device_registry::use_recovery_phrase_once,
            backup_sync::backups_kept_from_devices,
            connections_sync::connection_known_elsewhere,
            agreements::agreements_list,
            agreements::agreement_open,
            agreements::agreement_check,
            agreements::agreement_save_draft,
            agreements::agreement_bring_in,
            agreements::agreement_signatures,
            agreements::agreements_activity,
            email_invites::invites_waiting,
            email_invites::agreement_email_places,
            email_invites::agreement_email_note,
            email_invites::agreement_email_send,
            email_invites::agreement_email_take_back,
            email_invites::team_email_take_back,
            agreements::agreement_delete_draft,
            agreements::agreement_make_final,
            agreements::agreement_act,
            agreements::agreement_ask_name,
            agreements::agreement_comment,
            agreements::agreements_news_count,
            agreements::agreement_attach,
            agreements::agreement_suggest_change,
            delivery::agreements_deliver_now,
            delivery::agreement_link,
            delivery::find_person,
            agreements::people_known,
            agreements::people_names,
            team_home::teams_list,
            team_home::team_rules,
            team_home::team_rule_preview,
            team_home::team_page_templates,
            team_home::team_page_look,
            team_home::team_page_start,
            team_home::team_page,
            team_home::team_page_preview,
            team_home::team_page_change,
            team_home::team_rule_change,
            team_home::team_invite,
            team_home::team_member_change,
            team_home::team_replace,
            team_home::team_change_open,
            team_home::team_change_preview,
            team_home::team_change_agreement,
            team_home::team_ai_renew,
            team_home::team_member_keep,
            team_home::team_stage_happened,
            pause_asks::team_ask_pause,
            team_join::team_link_make,
            team_join::team_link_end,
            team_join::team_joining,
            team_join::team_join_look,
            team_join::team_join_ask,
            team_join::team_join_now,
            team_join::team_join_let_in,
            team_join::team_join_decline,
            team_join::team_joins_asked,
            team_join::team_join_asked_dismiss,
            pause_asks::team_pause_ask_dismiss,
            team_keeper::team_kept,
            team_keeper::team_keep_answer,
            team_keeper::team_add_keeper,
            team_keeper::team_keeper_send_again,
            team_secrets::team_secrets_list,
            team_secrets::team_secret_preview,
            team_secrets::team_secret_name,
            team_secrets::team_secret_set,
            team_secrets::team_secret_file,
            team_secrets::team_secret_uses,
            team_secrets::team_secret_standing,
            team_secrets::team_secret_standing_stop,
            team_home::teams_starting,
            team_home::team_invites_list,
            team_home::team_invite_accept,
            team_home::team_invite_decline,
            team_home::team_invite_clear,
            team_home::team_change_sign,
            team_home::team_look_ask,
            team_home::team_members_looked,
            team_home::team_looked,
            team_home::team_remove_now,
            team_home::team_keep_everything,
            team_home::team_rule_keep,
            team_home::team_change_clear,
            team_home::team_change_object,
            team_home::team_change_take_back,
            team_home::team_change_signal,
            team_home::team_app_preview,
            team_home::team_app_add,
            team_home::team_who_runs,
            team_home::team_apps_offered,
            team_home::team_apps_news,
            team_home::team_link_take,
            team_home::team_link_waiting,
            team_home::team_pause,
            names::name_findable,
            names::name_set_findable,
            creation_names::creation_names,
            creation_names::creation_names_keep,
            delivery::agreement_file_name,
            delivery::agreement_save_file,
            delivery::agreement_save_proof,
            delivery::blocked_identities,
            delivery::agreement_block_sender,
            delivery::unblock_identity,
            agreements::agreement_templates,
            agreements::agreement_new,
            device_identity::attempt_account_reconcile,
            device_identity::update_pending_registration_email,
            relay_login::relay_claim,
            relay_login::relay_approve,
            relay_login::relay_deny,
            relay_login::relay_step_back,
            relay_login::take_pending_relay_code,
            sealed::sealed_store,
            sealed::sealed_list,
            migration::migration_new_phrase,
            migration::phrase_migration_login,
            migration::migrate_custodial_account,
            commands::respond_profile_update_request,
            commands::respond_cell_op_request,
            commands::unlock_vault,
            identities::list_identities,
            identities::select_identity,
            commands::lock_vault,
            commands::stop_syncing,
            commands::reset_vault,
            commands::erase_device,
            commands::get_identity,
            commands::validate_recovery_phrase,
            commands::phrase_matches_vault,
            own_key::same_key_status,
            own_key::give_this_computer_its_own_key,
            commands::check_account_hosting,
            commands::authenticate_web_account,
            commands::authenticate_2fa,
            commands::check_recovery_phrase_status,
            commands::fetch_web_profile,
            commands::refresh_cached_profile,
            commands::verify_phrase_matches_web_key,
            commands::get_vault_display_info,
            commands::check_api_connectivity,
            commands::get_auto_lock_minutes,
            commands::set_auto_lock_minutes,
            commands::get_hide_from_capture,
            commands::set_hide_from_capture,
            commands::holochain_version,
            commands::get_autostart_enabled,
            commands::set_autostart_enabled,
            commands::change_vault_password,
            commands::link_web_account,
            commands::get_linked_agents,
            commands::get_connected_sites,
            commands::revoke_site,
            commands::get_pending_auth,
            commands::show_requests_waiting,
            commands::get_requests,
            commands::answer_request,
            commands::respond_auth_request,
            commands::toggle_site_trust,
            commands::get_approved_apps,
            commands::revoke_approved_app,
            commands::get_pending_link_identity,
            commands::respond_link_identity_request,
            commands::get_pending_team_access,
            commands::respond_team_access_request,
            commands::get_pending_seal_access,
            commands::respond_seal_access_request,
            commands::get_pending_secret_use,
            commands::respond_secret_use_request,
            commands::get_pending_secret_set,
            commands::respond_secret_set_request,
            commands::respond_document_sign_request,
            commands::respond_raw_sign_request,
            commands::respond_manifest_sign_request,
            commands::get_pending_document_sign,
            commands::hash_file,
            commands::cancel_hash,
            commands::get_file_size,
            commands::take_pending_sign_paths,
            allowance::agreement_can_cover_everyone,
            agreements::agreement_check_attachment,
            commands::page_problem,
            promises::agreement_promise_done,
            promises::agreement_promise_answer,
            promises::agreement_promise_check_file,
            agreements::agreement_print,
            agreements::agreement_seal_now,
            agreements::agreement_bring_in_document,
            commands::has_pending_agreement_files,
            commands::take_pending_agreement_files,
            commands::agreement_files_dropped,
            commands::analyze_file,
            commands::generate_perceptual_hash,
            commands::generate_thumbnail,
            commands::set_thumbnail,
            commands::sign_file,
            commands::read_quota_cache,
            commands::sign_allowance,
            commands::claim_web_username,
            commands::refresh_email_verified,
            commands::get_contact_preference,
            commands::set_contact_preference,
            agreement_days::agreement_days,
            agreement_days::set_agreement_days,
            commands::set_web_email,
            commands::get_email_grants,
            commands::get_activity,
            commands::last_export,
            commands::confirm_account_email,
            commands::add_account_email,
            commands::revoke_email_grant_command,
            commands::request_email_change,
            commands::check_email_change,
            commands::cancel_email_change,
            commands::get_my_signatures,
            commands::get_signatures_for_hash,
            commands::get_my_own_signatures,
            commands::get_my_linked_signatures,
            commands::revoke_signature,
            commands::get_linked_third_party_apps,
            commands::pause_program,
            commands::prove_it_is_me,
            commands::get_all_linked_app_scopes,
            commands::revoke_linked_third_party_app,
            commands::get_backup_stats,
            commands::delete_app_backup,
            commands::export_all_data,
            commands::export_all_data_to_file,
            commands::export_skip_signatures,
            commands::import_vault_export,
            commands::restore_choice_pending,
            commands::resolve_restore_choice,
            commands::list_app_backup_details,
            commands::export_single_backup,
            commands::export_single_backup_to_file,
            commands::delete_single_backup,
            commands::write_json_file,
            updater::update_status,
            updater::set_update_prefs,
            updater::dismiss_updated,
            updater::restart_to_update,
            ]);
            // Work on a team or an agreement holds off a restart for memory.
            move |invoke| {
                if commands::is_persons_work(invoke.message.command()) {
                    commands::person_acted();
                }
                handler(invoke)
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| {
            // Only the macOS arms below read it.
            #[cfg(not(any(target_os = "macos", target_os = "ios")))]
            let _ = &app_handle;
            match event {
                // Linux: the page's processes end as the quit begins, not
                // in their own clean-up (see `page_process`).
                tauri::RunEvent::ExitRequested { .. } => {
                    crate::page_process::end_all();
                }
                tauri::RunEvent::Exit => {
                    crate::page_process::end_all();
                    crate::conductor::begin_closing();
                    crate::conductor::stop_all_lines();
                    // A downloaded, checked update installs now where that
                    // needs no one (Windows, macOS).
                    if let Some(state) = app_handle.try_state::<Arc<AppState>>() {
                        updater::install_on_quit(&state.data_dir);
                    }
                }
                // Triggered on macOS / iOS when the OS opens files with our
                // app via Apple Events (Services menu, Open With, drag onto
                // dock icon). Linux + Windows route through CLI args instead,
                // handled in the setup hook + single-instance callback.
                // macOS: the dock icon was clicked while the window was
                // hidden to the tray (close button, Lock, launch at login).
                // Without this the click does nothing and only the tray's
                // Open item brings the Vault back.
                #[cfg(target_os = "macos")]
                tauri::RunEvent::Reopen { has_visible_windows, .. } => {
                    if !has_visible_windows {
                        show_main_window(app_handle);
                    }
                }
                #[cfg(any(target_os = "macos", target_os = "ios"))]
                tauri::RunEvent::Opened { urls } => {
                    // flowsta:// first - see the single-instance
                    // callback for why the order is load-bearing.
                    let (deep_links, rest): (Vec<String>, Vec<String>) = urls
                        .iter()
                        .map(|u| u.as_str().to_string())
                        .partition(|s| relay_login::is_flowsta_url(s));
                    for url in &deep_links {
                        relay_login::handle_flowsta_url(app_handle, url);
                    }
                    let paths = commands::extract_sign_paths_from_args(rest);
                    enqueue_sign_paths(app_handle, paths);
                }
                _ => {}
            }
        });
}
