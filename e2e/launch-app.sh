#!/usr/bin/env bash
# Launches the e2e build of Flowsta Vault on an ISOLATED data folder for the
# UI tests (see e2e/README.md). @wdio/tauri-service runs this instead of the
# binary, so the app never sees the person's own Vault: its data lives in
# e2e/profile (wiped per run), it talks to STAGING, and it runs in a session
# bus of its own so the single-instance guard never hands it to a Vault that
# is already open.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
export FLOWSTA_VAULT_DATA_DIR="${VAULT_E2E_DATA_DIR:-$HERE/profile/a}"
mkdir -p "$FLOWSTA_VAULT_DATA_DIR"
# The webview's storage (localStorage, caches) and the app's log follow the
# XDG dirs, not the data dir: point them into the profile too, or the test
# app shares the installed Vault's localStorage and log file. Each instance
# then has its own log: <profile>/xdg/com.flowsta.vault/logs/.
export XDG_DATA_HOME="$FLOWSTA_VAULT_DATA_DIR/xdg"
export XDG_CACHE_HOME="$FLOWSTA_VAULT_DATA_DIR/xdg-cache"
mkdir -p "$XDG_DATA_HOME" "$XDG_CACHE_HOME"
# The dev endpoints, so a spec can drive a second device without a window.
export FLOWSTA_VAULT_AUTO_APPROVE=1
# On a Wayland desktop the window is an XWayland window, which xdotool and
# screen recorders can see. VAULT_E2E_NATIVE_WAYLAND=1 keeps the native one.
if [ "${XDG_SESSION_TYPE:-}" = "wayland" ] && [ -z "${VAULT_E2E_NATIVE_WAYLAND:-}" ]; then export GDK_BACKEND=x11; fi
APP="$(cd "$HERE/../src-tauri/target/debug" && pwd)/flowsta-vault"
# What the app writes to its error output (a panic, an abort) is kept in the
# profile as well as passed on: a failed test copies it beside its picture.
exec dbus-run-session -- "$APP" "$@" 2> >(tee -a "$FLOWSTA_VAULT_DATA_DIR/stderr.log" >&2)
