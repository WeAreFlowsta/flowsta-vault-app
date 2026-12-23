#!/usr/bin/env bash
# A device set up from the recovery phrase learns from the identity's other
# device that the identity is on the newest bundles alone: it sets the older
# apps aside at its conductor's next start and its conductor gives the
# memory back. Two FRESH test instances: A (mem-a) makes the identity, B
# (mem-b) is set up from the phrase. Passes when B's log says the three
# older apps were set aside and B's conductor ends under MAX_MB.
# Usage: scripts/matrix-learn.sh [log dir]   (SKIP_BUILD=1 skips the build)
# Needs the installed Vault CLOSED (see matrix-devices.sh).
set -uo pipefail
cd "$(dirname "$0")/.."
L="${1:-$(mktemp -d)}"; mkdir -p "$L"
MAX_MB="${MAX_MB:-1300}"
API="${VAULT_MATRIX_API:-https://auth-api-staging.flowsta.com}"
SHARE="${XDG_DATA_HOME:-$HOME/.local/share}"
if [ -z "${SKIP_BUILD:-}" ]; then scripts/build-test-binary.sh > "$L/build.log" 2>&1 || { echo "RESULT: the build failed" | tee "$L/result.log"; exit 9; }; fi
answering() { for p in 27777 27778 27779; do curl -s -m 2 "http://127.0.0.1:$p/dev/status" | grep -q '"harness":true' && echo "$p"; done; }
waitnew() { for _ in $(seq 1 36); do for p in $(answering); do [ "$p" != "${1:-}" ] && { echo "$p"; return 0; }; done; sleep 5; done; return 1; }
killtests() {
  for pid in $(pgrep -x flowsta-vault); do case "$(readlink "/proc/$pid/exe" 2>/dev/null)" in *target/debug*) kill "$pid" 2>/dev/null;; esac; done
  sleep 3
  for pid in $(pgrep -f "flowsta-vault-mem-[ab]/"); do [ "$pid" != "$$" ] && kill -9 "$pid" 2>/dev/null; done
}
ended() { killtests; sleep 3; killtests; rm -rf "$SHARE/flowsta-vault-mem-a" "$SHARE/flowsta-vault-mem-b"; }
stop() { echo "RESULT: 0/3 checks passed — $1" | tee "$L/result.log"; ended; exit 1; }
rm -rf "$SHARE/flowsta-vault-mem-a" "$SHARE/flowsta-vault-mem-b"
dbus-run-session -- scripts/run-test-instance.sh mem-a > "$L/a.log" 2>&1 &
A=$(waitnew) || stop "A never answered"
stamp=$(date +%s)
curl -s -m 300 -H 'content-type: application/json' -H 'origin: tauri://localhost' -d "{\"api_url\":\"$API\",\"password\":\"mem-pass-$stamp\",\"email\":\"mem-$stamp@example.com\",\"display_name\":\"Mem\"}" "http://127.0.0.1:$A/dev/setup-identity" > "$L/created.json"
phrase=$(python3 -c "import json,sys; d=json.load(open(sys.argv[1])); print(d.get('recovery_phrase') or d.get('phrase') or '')" "$L/created.json")
[ -n "$phrase" ] || stop "no phrase from create"
sleep 120   # A's cells and first writes
VAULT_TEST_MEMORY_RESTART="1024,300,21600" dbus-run-session -- scripts/run-test-instance.sh mem-b > "$L/b.log" 2>&1 &
B=$(waitnew "$A") || stop "B never answered"
python3 - "$phrase" "$stamp" "$API" > "$L/restore-body.json" <<'PY'
import json,sys
print(json.dumps({"api_url":sys.argv[3],"password":"mem-pass-"+sys.argv[2],"phrase":sys.argv[1],"restore":True}))
PY
curl -s -m 300 -H 'content-type: application/json' -H 'origin: tauri://localhost' -d @"$L/restore-body.json" "http://127.0.0.1:$B/dev/setup-identity" | cut -c1-200 > "$L/restored.json"
rm -f "$L/restore-body.json" "$L/created.json"
for _ in $(seq 1 54); do
  echo "$(date -u +%H:%M:%S) $(for pid in $(pgrep -f 'vault-holochain'); do c=$(tr '\0' ' ' < "/proc/$pid/cmdline" 2>/dev/null); case "$c" in *mem-a*) n=A;; *mem-b*) n=B;; *) n=other;; esac; echo -n "$n:$(( $(awk '/VmRSS/{print $2}' "/proc/$pid/status" 2>/dev/null || echo 0) / 1024 ))MB "; done)" >> "$L/rss.log"
  sleep 20
done
killtests; sleep 3; killtests
for s in a b; do cat "$SHARE/flowsta-vault-mem-$s"/xdg/*/logs/*.log > "$L/$s-app.log" 2>/dev/null; done
rm -rf "$SHARE/flowsta-vault-mem-a" "$SHARE/flowsta-vault-mem-b"
passed=0
check() { if [ "$2" = yes ]; then passed=$((passed+1)); echo "  ✓ $1" | tee -a "$L/checks.log"; else echo "  ✗ FAIL $1 — $3" | tee -a "$L/checks.log"; fi; }
aside=$(grep -c "set aside: this identity has no records on it" "$L/b-app.log" 2>/dev/null || true)
check "the device set up from the phrase sets the three older apps aside" "$([ "${aside:-0}" -ge 3 ] && echo yes)" "${aside:-0} set aside"
restarted=$(grep -c "older app(s) set aside: the line restarts once" "$L/b-app.log" 2>/dev/null || true)
check "its conductor restarts once to give the memory back" "$([ "${restarted:-0}" -ge 1 ] && echo yes)" "no restart line"
last=$(tail -6 "$L/rss.log" | grep -o "B:[0-9]*MB" | grep -o "[0-9]*" | sort -n | tail -1)
check "its conductor ends under $MAX_MB MB" "$([ -n "$last" ] && [ "$last" -gt 0 ] && [ "$last" -lt "$MAX_MB" ] && echo yes)" "${last:-none} MB at the end"
if [ "$passed" -eq 3 ]; then echo "RESULT: 3/3 checks passed — ALL GREEN (B ends at ${last} MB)" | tee "$L/result.log"; exit 0; fi
echo "RESULT: $passed/3 checks passed — $((3-passed)) FAILED" | tee "$L/result.log"; exit 1
