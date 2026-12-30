// Your Data and Activity, through the real window: what the apps saved is
// opened and one save deleted, everything is exported, the saves are deleted
// and come back from the file, a file of another kind is refused, and
// Activity says what was done and leads back to it. The system's own file
// picker is the one thing not pressed: the page is handed the path it
// would have answered with.
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { byId, chip, click, copyProblems, createIdentityInWizard, devOp, fill, PASSWORD, PORT_A, shot, vault } from "../_helpers";

const problems: string[] = [];
const note = async (where: string) => { problems.push(...(await copyProblems(where))); };
const FOLDER = resolve(import.meta.dirname ?? ".", "..", "..", "profile", "your-data");
const EXPORT = resolve(FOLDER, "export.json");
const OTHER = resolve(FOLDER, "other.json");
const CLIENT = "data_test_app";
const APPS = ["one", "two", "three", "four"].map((n) => ({ client_id: `data_list_${n}`, app_name: `List ${n}` }));

/** The next time the page asks the system for a file, this is the answer. */
const picker = (path: string) =>
  browser.execute((answer: string) => {
    const w = window as any;
    w.__pickerAnswer = answer;
    if (w.__pickerSet) return;
    w.__pickerSet = true;
    const real = window.fetch.bind(window);
    window.fetch = (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input instanceof Request ? input.url : input);
      if (/plugin(%3A|:)dialog(%7C|\|)(save|open)/i.test(url)) return Promise.resolve(new Response(JSON.stringify(w.__pickerAnswer), { headers: { "Tauri-Response": "ok", "content-type": "application/json" } }));
      return real(input, init);
    };
  }, path);
const go = async (href: string) => {
  const link = await $(`a[href="${href}"]`);
  await link.waitForDisplayed({ timeout: 30_000 });
  await link.click();
  await browser.waitUntil(async () => (await browser.execute(() => location.pathname)) === href, { timeout: 30_000, timeoutMsg: `never reached ${href}` });
};
const said = async (match: RegExp, timeout: number) => {
  let last = "";
  await browser.waitUntil(async () => {
    const box = await byId("your-data-said");
    last = (await box.isExisting()) ? await box.getText() : "";
    // The wait for signatures may be cut short; what is tested here is the rest.
    const skip = await byId("your-data-skip");
    if (await skip.isExisting()) await skip.click().catch(() => null);
    return match.test(last);
  }, { timeout, interval: 1_000 }).catch(() => { throw new Error(`the page never said ${match}; it said "${last}"`); });
  return last;
};
const savedApp = async () => {
  for (const row of await $$('[data-testid="saved-app"]')) if ((await row.getText()).includes("Harness App")) return row;
  return null;
};
const openSaved = async () => {
  await browser.waitUntil(async () => !!(await savedApp()), { timeout: 60_000, timeoutMsg: "what the app saved is not listed" });
  await (await (await savedApp())!.$("button")).click();
  await (await byId("saved-one")).waitForDisplayed({ timeout: 15_000, timeoutMsg: "the app's saves did not show" });
};
const saves = async () => (await $$('[data-testid="saved-one"]')).length;
const rows = async () => {
  const out: string[] = [];
  for (const row of await $$('[data-testid="activity-row"]')) out.push((await row.getText()).replace(/\s+/g, " ").trim());
  return out;
};

describe("Your Data and Activity", () => {
  before(async function () {
    this.timeout(900_000);
    mkdirSync(FOLDER, { recursive: true });
    rmSync(EXPORT, { force: true });
    writeFileSync(OTHER, JSON.stringify({ hello: "not an export" }));
    await browser.waitUntil(async () => (await (await byId("wizard-welcome")).isExisting()) || (await (await byId("unlock-password")).isExisting()) || (await (await byId("menu-status")).isExisting()), { timeout: 120_000, timeoutMsg: "no welcome, lock or home screen" });
    if (await (await byId("wizard-welcome")).isExisting()) {
      await createIdentityInWizard("UI Data", `ui-data-${Date.now()}@example.com`);
      await click("wizard-finish");
    } else if (!(await vault(PORT_A, "/status")).data?.unlocked) {
      const row = await $('[data-testid="identity-row"]');
      if (await row.isExisting()) await row.click();
      await fill('[data-testid="unlock-password"]', PASSWORD);
      await click("unlock-submit");
    }
    await chip(300_000);
    for (const label of ["first", "second"]) expect((await devOp(PORT_A, { op: "backup", client_id: CLIENT, label, text: `kept ${label}` })).saved).toBe(label);
    for (const app of APPS) expect((await devOp(PORT_A, { op: "connect", ...app })).connected).toBe(true);
  });
  after(async () => {
    for (const app of APPS) await devOp(PORT_A, { op: "disconnect", client_id: app.client_id }).catch(() => null);
    for (const label of ["first", "second"]) await devOp(PORT_A, { op: "backup-delete", client_id: CLIENT, label }).catch(() => null);
  });

  it("says where the data is kept and who can see each part", async function () {
    this.timeout(120_000);
    await go("/your-data/");
    await (await byId("your-data-band")).waitForDisplayed({ timeout: 30_000 });
    expect(await (await byId("your-data-kept")).getText()).toMatch(/^Kept (only on this device|on your (\d+ )?devices)$/);
    expect((await $$('[data-testid="your-data-row"]')).length).toBe(7);
    await shot("your-data");
    await note("your data");
  });

  it("opens what an app saved, and deletes one save after asking", async function () {
    this.timeout(180_000);
    await openSaved();
    expect(await saves()).toBe(2);
    await click("saved-more");
    await click("saved-delete");
    await (await byId("your-data-ask")).waitForDisplayed({ timeout: 10_000 });
    await shot("delete-one-asks");
    await click("your-data-cancel");
    expect(await saves()).toBe(2);
    await click("saved-more");
    await click("saved-delete");
    await click("your-data-yes");
    await said(/^Deleted\./, 30_000);
    await browser.waitUntil(async () => (await saves()) === 1, { timeout: 15_000, timeoutMsg: "the deleted save is still listed" });
    await note("a save deleted");
  });

  it("exports everything to a file that has the keys' warning before it", async function () {
    this.timeout(900_000);
    await picker(EXPORT);
    await click("your-data-export");
    expect(await (await byId("your-data-ask")).getText()).toContain("Anyone who has it can sign as you.");
    await shot("export-asks");
    await click("your-data-yes");
    const words = await said(/^Exported/, 600_000);
    expect(words).toMatch(/^Exported, [\d.]+ (KB|MB)\. Keep it somewhere safe\./);
    expect(existsSync(EXPORT)).toBe(true);
    expect(readFileSync(EXPORT, "utf8")).toContain(CLIENT);
    expect(await (await byId("your-data-last")).getText()).toMatch(/^Last exported today/i);
    await shot("exported");
    await note("exported");
  });

  it("one save alone warns about the keys too, and its file is written", async function () {
    this.timeout(60_000);
    const one = resolve(FOLDER, "one.json");
    rmSync(one, { force: true });
    await picker(one);
    await click("saved-more");
    await click("saved-export");
    expect(await (await byId("your-data-ask")).getText()).toContain("Anyone who has it can sign as you.");
    await click("your-data-yes");
    await said(/^Exported\./, 30_000);
    expect(existsSync(one)).toBe(true);
  });

  it("deletes all an app saved, and the file brings it back", async function () {
    this.timeout(600_000);
    if (!(await (await byId("saved-delete-all")).isExisting())) await openSaved();
    await click("saved-delete-all");
    expect(await (await byId("your-data-ask")).getText()).toContain("Harness App keeps its own data.");
    await click("your-data-yes");
    await browser.waitUntil(async () => !(await savedApp()), { timeout: 30_000, timeoutMsg: "the app's saves are still listed" });
    await picker(EXPORT);
    await click("your-data-import");
    await shot("import-asks");
    await click("your-data-yes");
    expect(await said(/came back|already here|could not|did not/, 300_000)).toMatch(/^1 thing came back\./);
    await openSaved();
    expect(await saves()).toBe(1);
    await shot("imported");
    await note("imported");
  });

  it("refuses a file that is not an export, and changes nothing", async function () {
    this.timeout(120_000);
    await picker(OTHER);
    await click("your-data-import");
    await click("your-data-yes");
    expect(await said(/file/, 60_000)).toContain("That is not a file exported from a Vault");
    expect(await saves()).toBe(1);
    await note("another file");
  });

  it("Activity says what was done, finds it, and leads back to it", async function () {
    this.timeout(180_000);
    await go("/activity/");
    await browser.waitUntil(async () => (await rows()).some((row) => row.includes("You exported everything")), { timeout: 90_000, timeoutMsg: "the export is not in Activity" });
    const all = await rows();
    for (const app of APPS) expect(all.filter((row) => row.includes(`You connected ${app.app_name}`)).length).toBe(1);
    await shot("activity");
    await note("activity");
    const choices = await $$('[data-testid="activity-choices"] button');
    expect(choices.length).toBe(4);
    await choices[3].click();
    await browser.waitUntil(async () => !(await rows()).some((row) => row.includes("You exported everything")), { timeout: 10_000, timeoutMsg: "Apps still shows the export" });
    expect((await rows()).some((row) => row.includes("You connected List one"))).toBe(true);
    await choices[0].click();
    const field = await byId("activity-find");
    const input = (await field.getTagName()) === "input" ? field : await field.$("input");
    await input.setValue("exported");
    await browser.waitUntil(async () => { const now = await rows(); return now.length > 0 && now.every((row) => /exported/i.test(row)); }, { timeout: 10_000, timeoutMsg: "Find did not narrow the list" });
    await (await $('[data-testid="activity-row"]')).click();
    await browser.waitUntil(async () => (await browser.execute(() => location.pathname)) === "/your-data/", { timeout: 15_000, timeoutMsg: "the export's line did not open Your Data" });
  });

  it("nothing on the way read wrong", () => {
    expect(problems).toEqual([]);
  });
});
