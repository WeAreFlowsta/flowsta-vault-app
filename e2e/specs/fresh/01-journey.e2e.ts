// One person's first hour, through the real window: a fresh Vault, a new
// identity made in the wizard, then every page looked at for things that
// are stuck, asked twice, or worded wrongly. A picture is kept of each step.
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { byId, chip, click, copyProblems, fill, PASSWORD, PHRASE_FILE, shot, stillBusy, visibleText } from "../_helpers";

const email = `ui-journey-${Date.now()}@example.com`;
const password = PASSWORD;
const problems: string[] = [];
const note = async (where: string) => { problems.push(...(await copyProblems(where))); };

describe("a new identity", () => {
  it("a fresh Vault opens on the welcome screen", async () => {
    await (await byId("wizard-welcome")).waitForDisplayed({ timeout: 90_000 });
    await shot("welcome");
    await note("welcome");
  });

  it("asks for a name and a password, each once", async () => {
    await click("wizard-create");
    await fill('[data-testid="create-name"]', "UI Journey");
    await fill('[data-testid="create-password"]', password);
    await shot("details");
    await note("details");
    await click("create-continue");
  });

  it("asks for an email, and says a person can do without", async () => {
    await (await byId("create-email")).waitForDisplayed({ timeout: 30_000 });
    expect(await (await byId("email-skip")).getText()).toBe("Not now");
    // A mistyped address stays here and says so.
    await fill('[data-testid="create-email"]', "ui-journey@");
    await click("email-add");
    await (await byId("setup-problem")).waitForDisplayed({ timeout: 10_000 });
    await fill('[data-testid="create-email"]', email);
    await shot("email");
    await note("email");
    await click("email-add");
  });

  let words: string[] = [];
  it("shows a 24-word recovery phrase", async () => {
    await browser.waitUntil(async () => (await $$('[data-testid="phrase-word"]')).length === 24, { timeout: 60_000, timeoutMsg: "the phrase never appeared" });
    words = await browser.execute(() => [...document.querySelectorAll('[data-testid="phrase-word"]')].map((e) => (e as HTMLElement).innerText.trim()));
    expect(words.length).toBe(24);
    expect(words.every((w) => /^[a-z]+$/.test(w))).toBe(true);
    await note("phrase");
    // No picture here: the phrase is a secret even for a test identity. It
    // is kept in the scratch profile (wiped per run) for 08, which restores
    // this identity on a second device from it.
    mkdirSync(dirname(PHRASE_FILE), { recursive: true });
    writeFileSync(PHRASE_FILE, words.join(" "), { mode: 0o600 });
  });

  it("checks the phrase was written down, then creates the identity", async () => {
    await click("phrase-saved");
    await browser.waitUntil(async () => (await $$('[data-testid="verify-word"]')).length > 0, { timeout: 30_000 });
    const asked: number[] = await browser.execute(() => [...document.querySelectorAll('[data-testid="verify-word"]')].map((e) => Number((e as HTMLElement).dataset.word)));
    for (const i of asked) await fill(`[data-testid="verify-word"][data-word="${i}"]`, words[i]);
    await shot("phrase-check");
    await note("phrase check");
    await click("create-finish");
    const done = await byId("wizard-done");
    // While it works, the screen must say what it is doing.
    await browser.waitUntil(async () => (await done.isDisplayed()) || (await visibleText()).length > 40, { timeout: 30_000 });
    await shot("creating");
    await note("creating");
    await done.waitForDisplayed({ timeout: 300_000, timeoutMsg: "the identity was not ready within 5 minutes" });
    expect(await done.getText()).toBe("UI Journey");
    await shot("ready");
    await note("ready");
  });

  it("lands on the Overview with one device and nothing stuck", async () => {
    await click("wizard-finish");
    const light = await chip(60_000);
    await shot("overview-first-paint");
    expect(await light.getText()).toBe("1 device");
    // Give the page its settling time, then nothing may still be spinning.
    await browser.waitUntil(async () => { const b = await stillBusy(); return b.spinning === 0 && b.words.length === 0; }, {
      timeout: 240_000, interval: 3_000,
      timeoutMsg: `still busy after 4 minutes: ${JSON.stringify(await stillBusy())}`,
    });
    await shot("overview-settled");
    await note("overview");
    const text = await visibleText();
    expect(text).toContain("UI Journey");
    // The Holochain row says it is starting until the cells answer, then "Holochain" with "Running" beside it.
    const hc = await byId("holochain-status");
    await browser.waitUntil(async () => (await hc.getAttribute("data-cells-ready")) === "1", { timeout: 120_000, timeoutMsg: "the Holochain row never reported its cells ready" });
    expect((await hc.getText()).replace(/\s+/g, "")).toBe("HolochainRunning");
  });
});

describe("every page", () => {
  const pages: [string, string][] = [["sign-it", "/sign-it/"], ["connections", "/identities/"], ["your-data", "/your-data/"], ["activity", "/activity/"], ["settings", "/settings/"], ["overview", "/"]];
  for (const [name, href] of pages) {
    it(`${name}: opens, settles, and reads right`, async () => {
      const link = await $(`a[href="${href}"]`);
      await link.waitForDisplayed({ timeout: 30_000 });
      await link.click();
      await browser.waitUntil(async () => (await browser.execute(() => location.pathname)) === href, { timeout: 30_000, timeoutMsg: `never reached ${href}` });
      await shot(`${name}-first-paint`);
      await browser.waitUntil(async () => { const b = await stillBusy(); return b.spinning === 0 && b.words.length === 0; }, {
        timeout: 180_000, interval: 3_000,
        timeoutMsg: `${name} still busy after 3 minutes: ${JSON.stringify(await stillBusy())}`,
      });
      await shot(`${name}-settled`);
      await note(name);
      // The window must never offer the wizard to someone who has an identity.
      expect(await (await byId("wizard-welcome")).isExisting()).toBe(false);
    });
  }

  it("the plan stands above the page and opens Your plan, with prices from the server", async () => {
    const plan = await byId("plan-button");
    await plan.waitForDisplayed({ timeout: 90_000, timeoutMsg: "the plan never showed in the row above the page" });
    expect(await plan.getText()).toMatch(/Free plan\s*2 signatures left\s*Upgrade/);
    await plan.click();
    await browser.waitUntil(async () => (await browser.execute(() => location.pathname)) === "/plan/", { timeout: 30_000, timeoutMsg: "never reached Your plan" });
    expect(await (await byId("plan-line")).getText()).toContain("Free · 0 of 2 signatures used this month");
    const premium = await byId("plan-premium");
    await browser.waitUntil(async () => (await premium.getText()).includes("$10"), { timeout: 60_000, timeoutMsg: `Premium never showed its price: "${await premium.getText()}"` });
    expect(await (await byId("plan-free")).getText()).toContain("Your plan");
    expect(await (await byId("plan-premium_plus")).getText()).toContain("1,000 signatures a month");
    await shot("your-plan");
    await note("your plan");
  });

  it("Home: the name opens the profile, and the two cards and the band are there", async () => {
    const home = await $('a[href="/"]');
    await home.click();
    await (await byId("home-band")).waitForDisplayed({ timeout: 30_000 });
    expect(await (await byId("home-sign")).getText()).toContain("Sign your creations");
    expect(await (await byId("home-agree")).getText()).toContain("Create and sign agreements");
    // A new person has no username: the band asks, in one of its three ways.
    const asks = await $('[data-testid="home-ask-username"], [data-testid="home-ask-confirm"], [data-testid="home-ask-email"]');
    expect(await asks.isExisting()).toBe(true);
    await click("home-name");
    const profile = await byId("home-profile");
    await profile.waitForDisplayed({ timeout: 15_000 });
    expect(await profile.getText()).toContain("Permanent ID");
    expect(await profile.getText()).toContain("did:flowsta:");
    // The name is in its field, and Save waits for a change.
    expect(await (await byId("home-name-field")).getValue()).toBe("UI Journey");
    expect(await (await byId("home-name-save")).isEnabled()).toBe(false);
    await shot("home-profile");
    await click("home-profile-done");
    await profile.waitForDisplayed({ timeout: 15_000, reverse: true });
    await click("home-agree");
    await browser.waitUntil(async () => (await browser.execute(() => location.pathname)) === "/agreements/", { timeout: 30_000, timeoutMsg: "the card never opened Agreements" });
    await shot("home-new-agreement");
    await note("home to a new agreement");
  });

  it("the Devices tab lists this device", async () => {
    await (await chip()).click();
    await (await $('[data-testid="device-state"][data-mine]')).waitForDisplayed({ timeout: 60_000, timeoutMsg: "the Devices tab never listed this device" });
    await shot("devices-tab");
    await note("devices tab");
    expect(await visibleText()).not.toMatch(/Waiting for .* to start/);
  });
});

describe("wording", () => {
  it("no screen showed wording the app must never show", async () => {
    if (problems.length) console.log("WORDING PROBLEMS:\n  " + [...new Set(problems)].join("\n  "));
    expect([...new Set(problems)]).toEqual([]);
  });
});
