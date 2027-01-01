// Shared helpers for the UI specs.
import { resolve } from "node:path";
import { spawn, execFileSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { remote } from "webdriverio";
import { SHOTS } from "../wdio.conf";
import { senseProblems, type Shown } from "../../src/lib/sense";

let step = 0;
/** A numbered picture of the window as it is now. */
export const shot = (name: string) => browser.saveScreenshot(resolve(SHOTS, `${String(++step).padStart(2, "0")}-${name}.png`));

export const byId = (id: string) => $(`[data-testid="${id}"]`);

/** Type into an input the way a person's typing reaches the page: set the
 *  value and send the input event the front end listens for. */
export async function fill(selector: string, text: string) {
  const el = await $(selector);
  await el.waitForDisplayed({ timeout: 30_000 });
  await browser.execute((sel: string, t: string) => {
    const input = document.querySelector(sel) as HTMLInputElement;
    const setter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(input), "value")?.set;
    input.focus();
    setter ? setter.call(input, t) : (input.value = t);
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new Event("change", { bubbles: true }));
  }, selector, text);
}

export async function click(id: string, timeout = 30_000) {
  const el = await byId(id);
  await el.waitForDisplayed({ timeout });
  await el.waitForEnabled({ timeout });
  // A yes is not taken in the moment after one request takes the screen
  // from another: a person reads first, and so does the test.
  if (/-(allow|approve)$/.test(id)) await browser.pause(800);
  await el.click();
}

/** On the lock screen: the identity by this name, or without one always the
 *  same of them (the first by its folder), so one spec after another works
 *  on the same identity. The one chosen already stands as the heading. */
export async function chooseIdentity(name?: string) {
  const now = await $('[data-testid="identity-now"][data-key]');
  await now.waitForDisplayed({ timeout: 90_000 });
  // With more than fit beside the password, all of them are in a list.
  const rows = (await (await byId("identity-all")).isExisting()) ? "identity-listed" : "identity-row";
  if (rows === "identity-listed") await click("identity-all");
  const all: { key: string; name: string }[] = await browser.execute(
    (id: string) => [...document.querySelectorAll<HTMLElement>(`[data-testid="identity-now"], [data-testid="${id}"]`)].map((el) => ({ key: el.dataset.key ?? "", name: el.dataset.name ?? "" })),
    rows,
  );
  const named = [...new Set(all.filter((e) => name === undefined || e.name === name).map((e) => e.key))].sort();
  if (named.length === 0) throw new Error(`no identity called "${name}" on the lock screen`);
  if (name !== undefined && named.length > 1) throw new Error(`${named.length} identities called "${name}" on the lock screen`);
  if (named[0] !== (await now.getAttribute("data-key"))) {
    await (await $(`[data-testid="${rows}"][data-key="${named[0]}"]`)).click();
    await browser.waitUntil(async () => (await (await byId("identity-now")).getAttribute("data-key")) === named[0], { timeout: 30_000, timeoutMsg: "the identity was not chosen" });
  } else if (rows === "identity-listed") await click("unlock-ask-cancel");
  // Choosing takes a moment; a field that is off takes no text.
  await browser.waitUntil(async () => (await (await byId("unlock-password")).isEnabled()) || (await (await byId("unlock-removed")).isExisting()), { timeout: 60_000, timeoutMsg: "the password could not be typed" });
}

/** The devices light. It sits behind the menu's one status line, so the
 *  line is pressed open first (it closes again whenever the menu is drawn
 *  anew: after an unlock, say). The long wait is for the unlocked Vault. */
export async function chip(timeout = 300_000) {
  const line = await byId("menu-status");
  await line.waitForDisplayed({ timeout, timeoutMsg: "the menu's status line never showed" });
  if ((await line.getAttribute("aria-expanded")) !== "true") await line.click();
  const light = await byId("devices-chip");
  await light.waitForDisplayed({ timeout: 15_000, timeoutMsg: "the devices light did not show behind the status line" });
  return light;
}

/** Pick one answer by its value, as a person does: press it where the
 *  choices are all shown, or open the drop-down and press it there. */
export async function pick(id: string, value: string) {
  const shown = await $(`[data-testid="${id}-${value}"]`);
  if (await shown.isExisting()) {
    await shown.waitForEnabled({ timeout: 15_000 });
    await shown.click();
    return;
  }
  await click(id, 15_000);
  const choice = await $(`[data-testid="${id}-choice"][data-value="${value}"]`);
  await choice.waitForDisplayed({ timeout: 10_000, timeoutMsg: `"${value}" was not among the choices of ${id}` });
  await choice.click();
}

/** Everything a person can read in the window right now. */
export const visibleText = () => browser.execute(() => document.body.innerText);

/** Wording the app must never show (the list grows with what testing finds). */
const BANNED: [RegExp, string][] = [
  [/\bcomputer\b/i, 'says "computer" (the word is "device")'],
  [/\bhandle\b/i, 'says "handle" (the word is "username")'],
  [/web sign-in/i, 'says "web sign-in"'],
  [/—/, "has an em dash"],
  [/\b1 devices\b/, 'says "1 devices"'],
  [/\bSign It\b/, 'says "Sign It" (the page is "Creations")'],
  [/\bOverview\b/, 'says "Overview" (the page is "Home")'],
  [/\b[a-z]+(?:_[a-z]+){1,}\b(?: \[\d{3}\])?/, "shows a raw code"],
  [/\[\d{3}\]/, "shows an HTTP status"],
  [/undefined|NaN|\[object Object\]/, "shows a programming leftover"],
];

/** The wording problems in a screen's text, each with where it was seen. */
export function copyProblemsIn(text: string, where: string): string[] {
  return BANNED.filter(([re]) => re.test(text)).map(([re, what]) => `${where}: ${what}: "${(text.match(re) || [""])[0]}"`);
}
/** The wording problems on the screen as it is now, each with where it was seen. */
export async function copyProblems(where: string): Promise<string[]> {
  return copyProblemsIn(await visibleText(), where);
}

/** Anything still spinning or still saying it is loading. */
export const stillBusy = () =>
  browser.execute(() => {
    const spinning = [...document.querySelectorAll(".animate-spin")].filter((e) => (e as HTMLElement).offsetParent !== null).length;
    const words = (document.body.innerText.match(/\b(Loading|Syncing|Starting|Preparing|One moment)[^\n]{0,60}/g) || []);
    return { spinning, words };
  });

// ── A second device, and the doors the harness uses without a window ──


/** The test identity's Vault password (the same in every spec of a run). */
export const PASSWORD = "Ui-journey-password-1!";
const ORIGIN = "https://ourtest.flowsta.com";
export const API = "https://auth-api-staging.flowsta.com";
/** Where 01 keeps the identity's phrase for the specs that restore it (the
 *  scratch profile, wiped per run). */
export const PHRASE_FILE = resolve(import.meta.dirname ?? ".", "..", "profile", "phrase.txt");
/** The window's Vault answers on the first port; a second device on the next. */
/** A conductor that already holds data rebuilds its DHT model at every start,
 *  one hash sector at a time over the whole database - minutes on staging,
 *  longer as the network grows. Steps that need the cells after a restart
 *  wait this long, and timed() prints what it actually took. */
export const COLD_START_MS = 15 * 60_000;
export async function timed<T>(what: string, run: () => Promise<T>): Promise<T> {
  const t0 = Date.now();
  const out = await run();
  console.log(`[timed] ${what}: ${Math.round((Date.now() - t0) / 1000)}s`);
  return out;
}
/** The Vault locks itself after 15 minutes without input. A person waiting
 *  through a cold start moves the mouse now and then; a long wait does too. */
export const nudge = () => browser.execute(() => { document.dispatchEvent(new MouseEvent("mousemove", { bubbles: true })); });
export const waitAwake = (cond: () => Promise<boolean>, opts: Parameters<typeof browser.waitUntil>[1]) =>
  browser.waitUntil(async () => { await nudge(); return cond(); }, opts);
export const PORT_A = 27777;
export const PORT_B = 27778;
/** A third person's, for a team that needs three (startThirdDevice). */
export const PORT_C = 27779;
const TINY_PNG = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';

export async function vault(port: number, path: string, body?: unknown, more: Record<string, string> = {}) {
  const resp = await fetch(`http://127.0.0.1:${port}${path}`, {
    method: body === undefined ? "GET" : "POST",
    headers: { "content-type": "application/json", origin: ORIGIN, ...more },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  return { status: resp.status, data: (await resp.json().catch(() => null)) as any };
}
export const devOp = async (port: number, body: Record<string, unknown>) => (await vault(port, "/dev/devices", body)).data || {};

export const randomHash = () => randomBytes(32).toString("hex");

/** Sign a file the way a Flowsta page asks for it; returns the finished job.
 *  `dialog` asks the test build for its real approval dialog, which the
 *  test then answers in the window; without it the request is approved
 *  with no dialog. */
export async function signOn(port: number, fileHash: string, dialog = false) {
  const sub = await vault(port, "/sign-document", { file_hash: fileHash, label: "ui-test.txt", app_name: "UI tests", comment: "automated UI run", thumbnail: TINY_PNG, commit: true, job: true }, dialog ? { "x-flowsta-test-dialog": "1" } : {});
  if (sub.status !== 200 || !sub.data?.job_id) return { stage: "failed", error: `${sub.status} ${JSON.stringify(sub.data)}` };
  const deadline = Date.now() + 300_000;
  let last: any = {};
  while (Date.now() < deadline) {
    last = (await vault(port, `/op-status/${sub.data.job_id}`)).data || {};
    if (last.stage === "done" || last.stage === "failed") break;
    await new Promise((r) => setTimeout(r, 1000));
  }
  return last;
}

/** Start a second copy of the test build on its own data folder: device B. */
export const startSecondDevice = (dataDir: string) => startCopy(dataDir, PORT_B, "4470");
/** And a third, once the second has answered: the ports are taken in order. */
export const startThirdDevice = (dataDir: string) => startCopy(dataDir, PORT_C, "4480");
async function startCopy(dataDir: string, port: number, webdriver: string) {
  spawn(resolve(import.meta.dirname ?? ".", "..", "launch-app.sh"), [], {
    env: { ...process.env, VAULT_E2E_DATA_DIR: dataDir, TAURI_WEBDRIVER_PORT: webdriver },
    stdio: "ignore",
    detached: true,
  });
  const deadline = Date.now() + 120_000;
  while (Date.now() < deadline) {
    const st = await vault(port, "/status").catch(() => null);
    if (st?.status === 200) return;
    await new Promise((r) => setTimeout(r, 2000));
  }
  throw new Error(`the copy for port ${port} never answered on it`);
}
/** The e2e build of device B serves WebDriver on this port (startSecondDevice sets it). */
export const WEBDRIVER_PORT_B = 4470;
/** Device B's own window, driven like the first one. */
export async function secondWindow(): Promise<WebdriverIO.Browser> {
  const deadline = Date.now() + 120_000;
  while (Date.now() < deadline) {
    try {
      const r = await fetch(`http://127.0.0.1:${WEBDRIVER_PORT_B}/status`, { signal: AbortSignal.timeout(3_000) });
      if (r.ok && (await r.json())?.value?.ready === true) break;
    } catch { /* not up yet */ }
    await new Promise((r) => setTimeout(r, 2_000));
  }
  return remote({ hostname: "127.0.0.1", port: WEBDRIVER_PORT_B, path: "/", capabilities: { browserName: "tauri" } as WebdriverIO.Capabilities, logLevel: "warn", waitforTimeout: 30_000 });
}
/** Bring device B's window to the front: a webview draws, and runs its
 *  visible tasks, only while its window is active (see wdio.conf). */
export function activateSecondWindow() {
  if (process.platform !== "linux" || !process.env.DISPLAY) return;
  try {
    const out = execFileSync("ss", ["-ltnpH", "sport", "=", `:${PORT_B}`], { encoding: "utf8" });
    const pid = out.match(/pid=(\d+)/)?.[1];
    if (!pid) return;
    const ids = execFileSync("xdotool", ["search", "--onlyvisible", "--pid", pid], { encoding: "utf8", timeout: 5_000 }).trim().split("\n").filter(Boolean);
    if (ids.length) execFileSync("xdotool", ["windowactivate", "--sync", ids[ids.length - 1]], { timeout: 10_000, stdio: "ignore" });
  } catch { /* not mapped yet */ }
}
/** Stop device B: every copy of the test build that listens on B's port. */
export const stopSecondDevice = () => stopCopy(PORT_B);
export const stopThirdDevice = () => stopCopy(PORT_C);
function stopCopy(port: number) {
  try {
    const out = execFileSync("ss", ["-ltnpH", "sport", "=", `:${port}`], { encoding: "utf8" });
    for (const m of out.matchAll(/pid=(\d+)/g)) {
      const pid = Number(m[1]);
      try { process.kill(pid, "SIGTERM"); } catch { /* gone */ }
      execFileSync("sleep", ["3"]);
      try { process.kill(pid, 0); process.kill(pid, "SIGKILL"); } catch { /* it left */ }
    }
  } catch { /* nothing listening */ }
}

/** An open identity, whatever this window starts with: a welcome, a locked
 *  Vault, or one that an earlier test left open. */
export async function ensureIdentity(name: string, email: string) {
  const there = async (id: string) => (await byId(id)).isExisting();
  await browser.waitUntil(async () => (await there("wizard-welcome")) || (await there("unlock-password")) || (await there("menu-status")), { timeout: 120_000, timeoutMsg: "no welcome, lock or home screen" });
  if (await there("wizard-welcome")) {
    await createIdentityInWizard(name, email);
    await click("wizard-finish");
  } else if (!(await vault(PORT_A, "/status")).data?.unlocked) {
    await chooseIdentity();
    await fill('[data-testid="unlock-password"]', PASSWORD);
    await click("unlock-submit");
  }
  await chip(300_000);
}

/** Setting up a new identity, from the first screen to its own picture and name. No email: "Not now". */
export async function createIdentityInWizard(name: string, email?: string) {
  await click("wizard-create");
  await fill('[data-testid="create-name"]', name);
  await fill('[data-testid="create-password"]', PASSWORD);
  await click("create-continue");
  if (email) {
    await fill('[data-testid="create-email"]', email);
    await click("email-add");
  } else {
    await click("email-skip");
  }
  await browser.waitUntil(async () => (await $$('[data-testid="phrase-word"]')).length === 24, { timeout: 60_000, timeoutMsg: "the phrase never appeared" });
  const words: string[] = await browser.execute(() => [...document.querySelectorAll('[data-testid="phrase-word"]')].map((e) => (e as HTMLElement).innerText.trim()));
  await click("phrase-saved");
  await browser.waitUntil(async () => (await $$('[data-testid="verify-word"]')).length > 0, { timeout: 30_000 });
  const asked: number[] = await browser.execute(() => [...document.querySelectorAll('[data-testid="verify-word"]')].map((e) => Number((e as HTMLElement).dataset.word)));
  for (const i of asked) await fill(`[data-testid="verify-word"][data-word="${i}"]`, words[i]);
  await click("create-finish");
  await (await byId("wizard-done")).waitForDisplayed({ timeout: 300_000, timeoutMsg: "the identity was not ready within 5 minutes" });
}


// ── Does what is on the screen make sense? ──────────────────────────────
// The rulebook is src/lib/sense.ts (the same one the unit sweep runs over
// every combination of facts). Here it reads the real window: the Overview
// card, the rows of Settings > Devices and the sidebar's count are drawn
// from separate reads, so they can disagree where the rules alone cannot.

/** What the window shows of the identity's devices right now. */
export async function shownNow(b: WebdriverIO.Browser = browser): Promise<Shown> {
  return (await b.execute(() => {
    const text = (el: Element | null | undefined) => ((el as HTMLElement | null)?.innerText || "").replace(/\s+/g, " ").trim();
    const q = (root: ParentNode, id: string) => root.querySelector(`[data-testid="${id}"]`);
    const out: { card?: unknown; rows?: unknown[]; chipLabel?: string } = {};
    const chip = q(document, "devices-chip");
    const cardEl = q(document, "setup-card");
    // The Overview is the page that can show the card: none there is "no card".
    if (cardEl) {
      const line = text(q(cardEl, "setup-line")) || text(q(cardEl, "other-device-hint"));
      const bars = Array.from(q(cardEl, "setup-progress")?.children || []).map((row) => {
        const spans = row.querySelectorAll("span");
        const label = text(spans[0]);
        const said = text(spans[1]);
        const m = /^(.*) of (.*)$/.exec(said);
        const num = (v: string) => Number(v.replace(/[^\d.]/g, ""));
        // Records are counts; backups are sizes, compared as written.
        if (m && label === "Records") return { label, done: num(m[1]), of: num(m[2]) };
        return { label, done: m && m[1] === m[2] ? 1 : 0, of: 1 };
      });
      const whole = text(cardEl);
      const title = line && whole.includes(line) ? whole.slice(0, whole.indexOf(line)).trim() : whole.split(/ (?=Records |App backups )/)[0];
      out.card = { title, line, bars, canContinue: !!q(cardEl, "continue-without"), lostHint: !!q(cardEl, "continue-hint") };
    } else if (location.pathname === "/" && chip) {
      out.card = null;
    }
    const SYNC = /(In sync|Finishing setup|Receiving your private data.*|Setup not finished.*|Getting \d.*|Missing \d.*|This device is getting.*|Holds \d.*)$/;
    // Settings, Devices: one mark for each device, and what more is said of it.
    const listed = Array.from(document.querySelectorAll<HTMLElement>('[data-testid="device-state"]'));
    if (listed.length > 0) {
      out.rows = listed
        .filter((el) => el.dataset.mine === undefined)
        .map((el) => {
          const says = text(el);
          const on = /^(In sync|On now|Syncing)$/.test(says);
          return { name: (el.dataset.name || "").trim(), presence: on ? "Online" : says, sync: says === "In sync" ? says : el.dataset.more || null };
        });
    } else if (chip) {
      // No list on this page: the sidebar's tooltip holds the same rows.
      const lines = (chip.getAttribute("title") || "").split("\n").filter((l) => /^[^:]+: /.test(l));
      if (lines.length > 0 || /^\d+ devices?$/.test(text(chip))) {
        out.rows = lines.map((l) => {
          const name = l.slice(0, l.indexOf(": "));
          const rest = l.slice(l.indexOf(": ") + 2);
          const m = SYNC.exec(rest);
          return { name, presence: m ? rest.slice(0, m.index).trim() : rest, sync: m ? m[1] : null };
        });
        if (lines.length === 0 && text(chip) !== "1 device") delete out.rows;
      }
    }
    if (chip) out.chipLabel = text(chip);
    return out;
  })) as Shown;
}

/** What does not make sense on the screen and stays that way: a problem
 *  counts only when every look over the next while still shows it (the card
 *  and the rows refresh on their own clocks, up to half a minute apart). */
export async function senseProblemsOn(where: string, b: WebdriverIO.Browser = browser): Promise<string[]> {
  const first = await shownNow(b);
  // Said in the run's log, so a run shows that the check read the screen.
  console.log(`e2e: sense check ${where}: ${"card" in first ? (first.card ? `card "${first.card.title}"` : "no card") : "not the Overview"}, ${first.rows ? `${first.rows.length} other device(s)` : "no list"}, sidebar "${first.chipLabel ?? ""}"`);
  let standing = senseProblems(first);
  for (let look = 0; look < 8 && standing.length > 0; look++) {
    await b.pause(5_000);
    await b.execute(() => { document.dispatchEvent(new MouseEvent("mousemove", { bubbles: true })); });
    const now = senseProblems(await shownNow(b));
    standing = standing.filter((p) => now.includes(p));
  }
  return standing.map((p) => `${where}: ${p}`);
}

// After every test of every spec, the first window is checked where the
// test left it; the spec fails at its end if anything did not make sense.
const senseSeen: string[] = [];
if (typeof afterEach === "function" && typeof after === "function") {
  afterEach(async function () {
    try {
      senseSeen.push(...(await senseProblemsOn(`after "${this.currentTest?.title ?? "a test"}"`)));
    } catch {
      /* the window is gone or mid-navigation: nothing to read */
    }
  });
  after(function () {
    // VAULT_E2E_SENSE_SELFTEST=1 proves the spec fails when something is found.
    if (process.env.VAULT_E2E_SENSE_SELFTEST) senseSeen.push("self-test: a made-up problem");
    if (senseSeen.length > 0) throw new Error(`The screen showed things that do not make sense:\n  ${[...new Set(senseSeen)].join("\n  ")}`);
  });
}
