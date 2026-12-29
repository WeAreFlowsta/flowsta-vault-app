// WebdriverIO against the REAL app (see e2e/README.md).
// `npm run e2e:build` builds the app with the `e2e` cargo feature (the
// embedded WebDriver server, never in a release build) against staging;
// `npm run e2e` wipes the scratch data folder and runs the specs.
// Screenshots land in e2e/shots.
import { execFileSync, spawn, type ChildProcess } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { request } from "node:https";
import { homedir } from "node:os";
import { resolve } from "node:path";
import { SevereServiceError } from "webdriverio";

const here = resolve(import.meta.dirname ?? ".");
/** The look the run is made in: VAULT_E2E_THEME=light (or system) for the
 *  light one; anything else leaves the app's own choice (dark). The light
 *  run's pictures go to their own folder so the two can be laid side by side. */
const THEME = ["light", "system"].includes(process.env.VAULT_E2E_THEME ?? "") ? (process.env.VAULT_E2E_THEME as string) : "";
export const SHOTS = resolve(here, THEME ? `shots-${THEME}` : "shots");
/** Put the app in the run's look. The choice lives in the window's own
 *  storage, so it is set again before each test (a spec may start a fresh
 *  profile); setting it twice changes nothing. */
async function applyTheme() {
  if (!THEME) return;
  await browser.execute((theme: string) => {
    try { localStorage.setItem("vault-theme", theme); } catch { /* no storage */ }
    (window as unknown as { __vaultApplyTheme?: () => void }).__vaultApplyTheme?.();
  }, THEME);
}
const PROFILE = resolve(here, "profile");
const launcher = resolve(here, "launch-app.sh");

/**
 * The service ends the app between spec files but not its sidecars (the key
 * store and the conductor). Stop, by pid, every sidecar of the test build
 * whose parent is not a live test app.
 */
function reapSidecars() {
  if (process.platform === "win32") return;
  try {
    const bin = resolve(here, "..", "src-tauri", "binaries") + "/";
    const appBin = resolve(here, "..", "src-tauri", "target", "debug", "flowsta-vault");
    const rows = execFileSync("ps", ["-eo", "pid=,ppid=,args="], { encoding: "utf8" }).split("\n");
    const parsed = rows.map((r) => r.trim().match(/^(\d+)\s+(\d+)\s+(.*)$/)).filter(Boolean) as RegExpMatchArray[];
    const liveApps = new Set(parsed.filter((m) => m[3] === appBin || m[3].startsWith(appBin + " ")).map((m) => m[1]));
    for (const m of parsed) {
      const [, pid, ppid, args] = m;
      if (args.startsWith(bin) && !liveApps.has(ppid)) {
        try { process.kill(Number(pid), "SIGTERM"); console.log(`e2e: stopped a leftover sidecar ${pid}`); } catch { /* gone */ }
      }
    }
  } catch (e) {
    console.warn("e2e: sidecar check skipped:", (e as Error).message);
  }
}

/**
 * The launcher starts the app inside a session bus of its own, so ending the
 * launcher does not end the app. Stop, by pid, every running copy of the
 * TEST build (never an installed Vault: that is a different program) before
 * a run and after each session, or the next session drives the last one's
 * window.
 */
function stopTestApps() {
  if (process.platform === "win32") return;
  try {
    const appBin = resolve(here, "..", "src-tauri", "target", "debug", "flowsta-vault");
    const rows = execFileSync("ps", ["-eo", "pid=,args="], { encoding: "utf8" }).split("\n");
    for (const row of rows) {
      const m = row.trim().match(/^(\d+)\s+(.*)$/);
      if (m && (m[2] === appBin || m[2].startsWith(appBin + " "))) {
        const pid = Number(m[1]);
        try { process.kill(pid, "SIGTERM"); } catch { /* gone */ }
        execFileSync("sleep", ["3"]);
        // The test build does not always leave on the polite signal.
        try { process.kill(pid, 0); process.kill(pid, "SIGKILL"); } catch { /* it left */ }
        console.log(`e2e: stopped a running test app ${pid}`);
      }
    }
  } catch (e) {
    console.warn("e2e: test app check skipped:", (e as Error).message);
  }
}

/** Whether the display has a window manager (it names itself on the root window). */
let windowManager: boolean | undefined;
function hasWindowManager(): boolean {
  if (windowManager === undefined) {
    try {
      windowManager = /window id/.test(execFileSync("xprop", ["-root", "_NET_SUPPORTING_WM_CHECK"], { encoding: "utf8", timeout: 5_000 }));
    } catch {
      // Not known: behave as on a desktop.
      windowManager = true;
    }
  }
  return windowManager;
}

/**
 * The window must be ACTIVE on the desktop, or the compositor withholds
 * frame callbacks: the webview then produces no frames and Qwik's visible
 * tasks never run. xdotool's activation is honored where the app's own
 * set_focus is not. Linux desktop only.
 */
function activateWindow() {
  if (process.platform !== "linux" || !process.env.DISPLAY) return;
  // A display with no window manager (a virtual one, `xvfb-run`) has nothing
  // that withholds frames and nothing to honor an activation: each try
  // would wait out its full minute.
  if (!hasWindowManager()) return;
  const deadline = Date.now() + 60_000;
  while (Date.now() < deadline) {
    try {
      const ids = execFileSync("xdotool", ["search", "--onlyvisible", "--name", "^Flowsta Vault$"], { encoding: "utf8", timeout: 5_000 }).trim().split("\n").filter(Boolean);
      if (ids.length) {
        execFileSync("xdotool", ["windowactivate", "--sync", ids[ids.length - 1]], { timeout: 10_000, stdio: "ignore" });
        return;
      }
    } catch { /* not mapped yet */ }
    execFileSync("sleep", ["1"]);
  }
  console.warn("e2e: could not activate the app window (no visible 'Flowsta Vault' window in 60 s)");
}

/** A locked screen gives the app no frames either: refuse to start on one,
 *  and hold off the idle lock while the run lasts. GNOME only. */
let idleInhibitor: ChildProcess | null = null;

function screenLocked(): boolean {
  if (process.platform !== "linux") return false;
  // Under a virtual display (xvfb-run, VAULT_E2E_VIRTUAL_DISPLAY=1) the app
  // draws into that display whatever the session's lock state. 2026-10-27
  // on the Linux dev box: WebKitGTK 2.46 segfaulted at one instruction in
  // libwebkit2gtk in four of seven specs under Xvfb (the short specs passed);
  // the real display is the reliable run. Kept for a try with software
  // rendering (WEBKIT_DISABLE_COMPOSITING_MODE=1, LIBGL_ALWAYS_SOFTWARE=1).
  if (process.env.VAULT_E2E_VIRTUAL_DISPLAY === "1") {
    // The setting only says so; xvfb-run makes the display. Without it the
    // windows open on the person's own screen and take their keystrokes.
    if (!/xvfb-run/.test(process.env.XAUTHORITY ?? "")) throw new SevereServiceError("VAULT_E2E_VIRTUAL_DISPLAY=1 without xvfb-run: start this under `xvfb-run -a`, or leave the setting out to run on the real screen.");
    return false;
  }
  try {
    const out = execFileSync("gdbus", ["call", "--session", "--dest", "org.gnome.ScreenSaver", "--object-path", "/org/gnome/ScreenSaver", "--method", "org.gnome.ScreenSaver.GetActive"], { encoding: "utf8", timeout: 5_000 });
    return out.includes("true");
  } catch {
    return false;
  }
}

function holdIdleLock() {
  if (process.platform !== "linux") return;
  try {
    idleInhibitor = spawn("gnome-session-inhibit", ["--inhibit", "idle", "--reason", "Flowsta Vault UI tests", "sleep", "infinity"], { stdio: "ignore" });
    idleInhibitor.on("error", () => { idleInhibitor = null; });
  } catch { /* not GNOME */ }
}

/** The suite restores and signs in many times in a few minutes; several runs
 *  in an evening tripped staging's rate limits and the Vault's reattach of
 *  the account was refused (429, 2026-11-18). With the staging test key (the
 *  one the matrix scripts present: VAULT_MATRIX_TEST_KEY or
 *  ~/.config/flowsta/staging-test-key) staging leaves this address out of its
 *  limits for two hours. Without a key the limits apply, as for anyone. */
async function askForRateLimitExemption() {
  let key = process.env.VAULT_MATRIX_TEST_KEY || "";
  if (!key) {
    try { key = readFileSync(resolve(homedir(), ".config/flowsta/staging-test-key"), "utf8").trim(); } catch { /* none */ }
  }
  if (!key) { console.log("e2e: no staging test key - staging's rate limits apply"); return; }
  // The test Vaults may reach the API over IPv4 or IPv6: ask from both.
  const ask = (family: 4 | 6) => new Promise<{ status: number | null; until: string | null }>((done) => {
    const req = request("https://auth-api-staging.flowsta.com/api/v1/test/rate-limit-exemption", { method: "POST", family, headers: { "x-flowsta-test-key": key, "content-length": 0 }, timeout: 15_000 }, (res) => {
      let body = "";
      res.on("data", (c) => { body += c; });
      res.on("end", () => { let until: string | null = null; try { until = JSON.parse(body).exempt_until ?? null; } catch { /* not JSON */ } done({ status: res.statusCode ?? null, until }); });
    });
    req.on("error", () => done({ status: null, until: null }));
    req.on("timeout", () => { req.destroy(); done({ status: null, until: null }); });
    req.end();
  });
  for (const family of [4, 6] as const) {
    const r = await ask(family);
    console.log(r.status === 200 ? `e2e: IPv${family} left out of staging's rate limits until ${r.until}` : `e2e: IPv${family} no exemption (${r.status ?? "unreachable"}) - the limits apply on that route`);
  }
}

export const config: WebdriverIO.Config = {
  runner: "local",
  specs: [`./specs/${process.env.VAULT_E2E_MODE || "fresh"}/**/*.e2e.ts`],
  maxInstances: 1,
  capabilities: [
    {
      browserName: "tauri",
      "tauri:options": { application: launcher },
    },
  ],
  services: [
    [
      "@wdio/tauri-service",
      {
        driverProvider: "embedded",
        appBinaryPath: launcher,
        captureBackendLogs: true,
        captureFrontendLogs: true,
        startTimeout: 120_000,
      },
    ],
  ],
  framework: "mocha",
  // A first start installs the networks; joining waits on another device;
  // a restart rebuilds the DHT model (COLD_START_MS in _helpers).
  mochaOpts: { ui: "bdd", timeout: 1_500_000, bail: true },
  reporters: ["spec"],
  logLevel: "warn",
  waitforTimeout: 30_000,
  async onPrepare() {
    await askForRateLimitExemption();
    if (screenLocked()) throw new SevereServiceError("e2e: the screen is locked - the app gets no frames while it is. Unlock it and run again.");
    holdIdleLock();
    stopTestApps();
    reapSidecars();
    // Another Vault on the port (the installed one, a dev run) would answer
    // every spec's IPC call instead of the test app - silently testing the
    // wrong Vault (2026-10-15). Refuse to start.
    const holder = (() => {
      try { return execFileSync("ss", ["-ltnpH", "sport = :27777"], { encoding: "utf8" }).trim(); } catch { return ""; }
    })();
    if (holder) throw new SevereServiceError(`e2e: port 27777 is held by another Vault (${holder.replace(/\s+/g, " ").slice(0, 120)}). Quit the installed Vault and any dev run, then run again.`);
    // A probe run keeps what the last run left (VAULT_E2E_KEEP_PROFILE=1).
    if (!process.env.VAULT_E2E_KEEP_PROFILE) rmSync(PROFILE, { recursive: true, force: true });
    // A run in several parts (run.mjs) keeps the earlier parts' screenshots.
    if (!process.env.VAULT_E2E_KEEP_SHOTS) rmSync(SHOTS, { recursive: true, force: true });
    mkdirSync(SHOTS, { recursive: true });
  },
  before: async function () {
    activateWindow();
    await applyTheme();
  },
  beforeTest: async function () {
    activateWindow();
    await applyTheme();
  },
  onComplete() {
    idleInhibitor?.kill();
  },
  afterSession() {
    stopTestApps();
    reapSidecars();
  },
  afterTest: async function (test, _context, { passed }) {
    // One picture of where it ended, pass or fail.
    const name = `${test.parent} - ${test.title}`.replace(/[^a-z0-9]+/gi, "_").slice(0, 80);
    await browser.saveScreenshot(resolve(SHOTS, `${passed ? "ok" : "FAIL"}_${name}.png`));
    // A failure keeps each test Vault's own log beside the picture: a
    // later spec starts the app again and the log begins anew.
    if (!passed) {
      for (const device of existsSync(PROFILE) ? readdirSync(PROFILE) : []) {
        try {
          copyFileSync(resolve(PROFILE, device, "stderr.log"), resolve(SHOTS, `FAIL_${name}_${device}_stderr.log`));
        } catch {
          // Not a device's folder, or it wrote nothing.
        }
        for (const app of ["com.flowsta.vault", "com.flowsta.vault.staging"]) {
          const logs = resolve(PROFILE, device, "xdg", app, "logs");
          for (const file of existsSync(logs) ? readdirSync(logs) : []) {
            try {
              copyFileSync(resolve(logs, file), resolve(SHOTS, `FAIL_${name}_${device}_${file.replace(/[^a-z0-9.]+/gi, "_")}`));
            } catch {
              // The picture is kept either way.
            }
          }
        }
      }
    }
  },
};
