// Settings, through the real window: the switches and the choices that act
// at once are still there after leaving the page, an email and a password
// that cannot be are refused in words, the password is changed and changed
// back, this device is renamed, a code nobody has shown is refused, and
// About says which versions run.
import { byId, chip, click, copyProblems, createIdentityInWizard, fill, PASSWORD, PORT_A, shot, vault } from "../_helpers";

const problems: string[] = [];
const note = async (where: string) => { problems.push(...(await copyProblems(where))); };
const NEXT = "Another-long-one-47";
const go = async (href: string) => {
  const link = await $(`a[href="${href}"]`);
  await link.waitForDisplayed({ timeout: 30_000 });
  await link.click();
  await browser.waitUntil(async () => (await browser.execute(() => location.pathname)) === href, { timeout: 30_000, timeoutMsg: `never reached ${href}` });
};
const tab = async (name: string) => {
  for (const one of await $$('[data-testid="settings-tabs"] button')) if ((await one.getText()) === name) return one.click();
  throw new Error(`no part called ${name}`);
};
const shows = async (id: string, match: RegExp, timeout = 30_000) => {
  let last = "";
  await browser.waitUntil(async () => {
    const el = await byId(id);
    last = (await el.isExisting()) ? await el.getText() : "";
    return match.test(last);
  }, { timeout, interval: 500 }).catch(() => { throw new Error(`"${id}" never said ${match}; it said "${last}"`); });
};
/** Opens a row, or closes it: its first button is the row itself. */
const row = async (id: string) => (await (await byId(id)).$("button")).click();
const on = async (id: string) => (await (await byId(id)).getAttribute("aria-checked")) === "true";
const changePassword = async (from: string, to: string) => {
  await fill('[data-testid="settings-password-now"]', from);
  await fill('[data-testid="settings-password-new"]', to);
  await click("settings-password-change");
};

describe("Settings", () => {
  before(async function () {
    this.timeout(900_000);
    await browser.waitUntil(async () => (await (await byId("wizard-welcome")).isExisting()) || (await (await byId("unlock-password")).isExisting()) || (await (await byId("menu-status")).isExisting()), { timeout: 120_000, timeoutMsg: "no welcome, lock or home screen" });
    if (await (await byId("wizard-welcome")).isExisting()) {
      await createIdentityInWizard("UI Settings", `ui-settings-${Date.now()}@example.com`);
      await click("wizard-finish");
    } else if (!(await vault(PORT_A, "/status")).data?.unlocked) {
      const identity = await $('[data-testid="identity-row"]');
      if (await identity.isExisting()) await identity.click();
      await fill('[data-testid="unlock-password"]', PASSWORD);
      await click("unlock-submit");
    }
    await chip(180_000);
  });

  it("what is switched or picked is kept", async () => {
    await go("/settings/");
    await shows("settings-tabs", /General/);
    await shows("settings-privacy", /Lock by itself/);
    await shot("set-general");
    await note("general");
    // Linux cannot keep a window out of screenshots, so nothing is offered.
    if (process.platform === "linux") expect(await (await byId("settings-hidden")).isExisting()).toBe(false);
    const before = await on("settings-updates");
    await click("settings-updates");
    await browser.waitUntil(async () => (await on("settings-updates")) !== before, { timeout: 15_000, timeoutMsg: "the updates switch did not move" });
    for (const one of await $$('[data-testid="theme-choice"] button')) if ((await one.getText()) === "Light") await one.click();
    expect(await browser.execute(() => document.documentElement.dataset.theme)).toBe("light");
    await shot("set-light");
    await go("/activity/");
    await go("/settings/");
    await browser.waitUntil(async () => (await (await byId("settings-updates")).isExisting()) && (await on("settings-updates")) !== before, { timeout: 15_000, timeoutMsg: "the updates switch was not kept" });
    await click("settings-updates");
    for (const one of await $$('[data-testid="theme-choice"] button')) if ((await one.getText()) === "Dark") await one.click();
    expect(await browser.execute(() => document.documentElement.dataset.theme)).toBe("dark");
  });

  it("an address that cannot be is refused where it was typed", async () => {
    await row("settings-email");
    await fill('[data-testid="settings-email-new"]', "not an address");
    await click("settings-email-send");
    await shows("settings-email", /Check the email address\./);
    await shot("set-email");
    await note("email");
    await row("settings-email");
  });

  it("the password is changed with the one in use, and back", async function () {
    this.timeout(600_000);
    await row("settings-password");
    await changePassword("not-my-password-1", NEXT);
    await shows("settings-password", /That is not the password you use now\./, 60_000);
    await shot("set-password-wrong");
    await note("password refused");
    await changePassword(PASSWORD, NEXT);
    await shows("settings-said", /Your password is changed on this device/, 240_000);
    await shot("set-password-changed");
    await row("settings-password");
    await changePassword(NEXT, PASSWORD);
    await browser.waitUntil(async () => (await (await byId("settings-password")).getAttribute("data-open")) === null, { timeout: 240_000, interval: 1_000, timeoutMsg: "the password was not changed back" });
    await shows("settings-said", /Your password is changed on this device/);
  });

  it("erasing asks first, and Cancel leaves everything", async () => {
    await click("settings-erase");
    await shows("settings-ask", /This cannot be undone/);
    await shot("set-erase");
    await note("erase");
    await click("settings-ask-cancel");
    await (await byId("settings-ask")).waitForExist({ timeout: 10_000, reverse: true });
  });

  it("this device takes a new name, and a code nobody has shown is refused", async function () {
    this.timeout(600_000);
    await tab("Devices");
    // Its records start with the Vault: minutes, right after a password change.
    await shows("devices-list", /Open now/, 420_000);
    await shot("set-devices");
    await note("devices");
    await click("device-menu");
    await click("device-rename");
    await fill('[data-testid="device-rename-input"]', "Kitchen laptop");
    await click("device-rename-save");
    await shows("devices-list", /Kitchen laptop/);
    await click("device-add");
    await (await byId("device-code")).waitForDisplayed({ timeout: 30_000 });
    expect(await (await byId("device-code-submit")).isEnabled()).toBe(false);
    await fill('[data-testid="device-code"]', "ABCD-EFGH-JKLM");
    await click("device-code-submit");
    await shows("devices-wrong", /code/i, 90_000);
    await shot("set-code-refused");
    await note("code refused");
    await (await (await byId("device-add-ask")).$("button=Cancel")).click();
  });

  it("About says which versions run", async () => {
    await tab("About");
    await shows("settings-about", /Vault \d+\.\d+\.\d+/);
    await row("about-developers");
    await shows("about-developers", /did:flowsta:[\s\S]*Holochain\s+0\.7\.\d/);
    await shot("set-about");
    await note("about");
  });

  it("every screen read like it was written for a person", () => {
    expect(problems).toEqual([]);
  });
});
