// Creations, through the real window: a file handed to the page as a drop,
// the questions answered and taken back, signing, the creation's own page,
// changing what it says, withdrawing it, and the list. The file is a small
// picture made here; nothing but its fingerprint leaves the device. A
// picture is kept of each step.
import { mkdirSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { byId, chooseIdentity, chip, click, copyProblems, createIdentityInWizard, devOp, fill, PASSWORD, PORT_A, shot, vault, visibleText } from "../_helpers";

const problems: string[] = [];
const note = async (where: string) => { problems.push(...(await copyProblems(where))); };
const NAME = `harbor-${Date.now()}.png`;
const FOLDER = resolve(import.meta.dirname ?? ".", "..", "..", "profile", "creations");
const FILE = resolve(FOLDER, NAME);
// A one-pixel PNG, with the time in a text part so each run signs a new file.
const PNG = Buffer.concat([
  Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==", "base64"),
  Buffer.from(`made ${Date.now()}`),
]);

async function ensureIdentity() {
  await browser.waitUntil(async () => (await (await byId("wizard-welcome")).isExisting()) || (await (await byId("unlock-password")).isExisting()) || (await (await byId("menu-status")).isExisting()), { timeout: 120_000, timeoutMsg: "no welcome, lock or overview screen" });
  if (await (await byId("wizard-welcome")).isExisting()) {
    await createIdentityInWizard("UI Creations", `ui-creations-${Date.now()}@example.com`);
    await click("wizard-finish");
  } else if (!(await vault(PORT_A, "/status")).data?.unlocked) {
    await chooseIdentity();
    await fill('[data-testid="unlock-password"]', PASSWORD);
    await click("unlock-submit");
  }
  await chip(300_000);
}
/** What the system sends the window when files are dropped on it. */
const drop = (paths: string[]) =>
  browser.execute(
    (p: string[]) => (window as any).__TAURI_INTERNALS__.invoke("plugin:event|emit", { event: "tauri://drag-drop", payload: { paths: p, position: { x: 300, y: 300 } } }),
    paths,
  );
const view = async () => (await byId("creations-page")).getAttribute("data-view");
const standing = async () => {
  const count = await byId("signatures-count");
  await browser.waitUntil(async () => (await count.getAttribute("data-loaded")) === "1", { timeout: 900_000, interval: 3_000, timeoutMsg: "the count of creations never finished loading" });
  return Number((await count.getText()).trim());
};
const pressed = async (id: string) => (await byId(id)).getAttribute("aria-pressed");
const more = async (item: string) => {
  await click("creation-more");
  await (await byId(item)).waitForDisplayed({ timeout: 10_000, timeoutMsg: `More did not show ${item}` });
  await click(item);
};

describe("creations", () => {
  let stood = 0;
  before(async function () {
    this.timeout(900_000);
    mkdirSync(FOLDER, { recursive: true });
    writeFileSync(FILE, PNG);
    await ensureIdentity();
  });

  it("the page is Creations: the drop card, and the count of what stands", async () => {
    const link = await $('a[href="/sign-it/"]');
    expect(await link.getText()).toContain("Creations");
    await link.click();
    await (await byId("creations-page")).waitForDisplayed({ timeout: 60_000 });
    await (await byId("creations-drop")).waitForDisplayed({ timeout: 30_000 });
    stood = await standing();
    expect(await visibleText()).not.toMatch(/Revoke|Amend|Thumbnail|Content Rights/);
    await shot("cr-list");
    await note("creations");
  });

  it("a dropped file opens the signing page with the file and what the check found", async () => {
    await drop([FILE]);
    await browser.waitUntil(async () => (await view()) === "sign", { timeout: 120_000, timeoutMsg: "the signing page never opened for the dropped file" });
    expect(await (await byId("sign-title")).getText()).toBe("Sign this file");
    expect(await (await byId("sign-file")).getText()).toContain(NAME);
    expect((await (await byId("sign-file-check")).getText()).length).toBeGreaterThan(3);
    await shot("cr-sign");
    await note("signing a file");
  });

  it("nothing is answered to begin with, an answer is picked, and pressing it again takes it back", async () => {
    for (const id of ["rights-aiGeneration-none", "rights-aiTraining-not_allowed", "rights-commercialLicensing-open_to_licensing", "rights-contactPreference-no_contact"]) expect(await pressed(id)).toBe("false");
    await click("rights-aiGeneration-none");
    expect(await pressed("rights-aiGeneration-none")).toBe("true");
    await click("rights-aiGeneration-none");
    expect(await pressed("rights-aiGeneration-none")).toBe("false");
    await click("rights-aiGeneration-none");
    // Being open to a license means people can write.
    await click("rights-commercialLicensing-open_to_licensing");
    expect(await pressed("rights-contactPreference-allow_contact_requests")).toBe("true");
    const noteField = await byId("rights-note");
    await noteField.scrollIntoView({ block: "center" });
    await noteField.click();
    await noteField.addValue("From the ferry.");
    await shot("cr-sign-answered");
  });

  it("Sign goes to the creation's own page, which says what was said", async function () {
    this.timeout(600_000);
    expect((await (await byId("sign-do")).getText())).toMatch(/Anyone can check that you signed it/);
    await click("sign-go");
    await browser.waitUntil(async () => ["creation", "list"].includes((await view()) || ""), { timeout: 420_000, interval: 2_000, timeoutMsg: `signing never finished: ${await (await byId("sign-do")).getText().catch(() => "")}` });
    expect(await view()).toBe("creation");
    expect(await (await byId("creation-name")).getText()).toBe(NAME);
    expect(await (await byId("creation-state")).getText()).toBe("Signed");
    const said: string = await (await byId("creation-said")).getText();
    expect(said).toContain("Made without AI");
    expect(said).toContain("People can ask");
    expect(said).toContain("From the ferry.");
    expect(await (await byId("creation-happened")).getText()).toContain("You signed it");
    await shot("cr-creation");
    await note("one creation");
  });

  it("Change what you say opens with the answers as they stand, and Save adds a line to what has happened", async function () {
    this.timeout(600_000);
    await more("creation-change");
    await browser.waitUntil(async () => (await view()) === "change", { timeout: 30_000 });
    expect(await (await byId("sign-title")).getText()).toBe("Change what you say");
    expect(await pressed("rights-aiGeneration-none")).toBe("true");
    expect(await (await byId("sign-files")).isExisting()).toBe(false);
    await click("rights-aiTraining-not_allowed");
    await shot("cr-change");
    await note("changing what is said");
    await click("sign-go");
    await browser.waitUntil(async () => (await view()) === "creation", { timeout: 420_000, interval: 2_000, timeoutMsg: `the change never saved: ${await (await byId("sign-do")).getText().catch(() => "")}` });
    expect(await (await byId("creation-name")).getText()).toBe(NAME);
    expect(await (await byId("creation-said")).getText()).toContain("Do not use it");
    const happened: string = await (await byId("creation-happened")).getText();
    expect(happened).toContain("You changed what you say");
    expect(happened).toContain("You signed it");
  });

  it("the list shows it once, with its name, and counts it once", async () => {
    await click("creation-back");
    await browser.waitUntil(async () => (await view()) === "list", { timeout: 30_000 });
    expect(await standing()).toBe(stood + 1);
    const rows: string[] = await browser.execute(() => [...document.querySelectorAll('[data-testid="signature-row"]')].map((e) => (e as HTMLElement).innerText));
    expect(rows.filter((text) => text.includes(NAME)).length).toBe(1);
    await shot("cr-list-one");
  });

  it("the file's name is kept in the person's private data: with this device's own note of it gone, the list still names it", async function () {
    this.timeout(900_000);
    await browser.waitUntil(
      async () => {
        const kept: Record<string, string> = await browser.execute(() => (window as any).__TAURI_INTERNALS__.invoke("creation_names"));
        return Object.values(kept || {}).includes(NAME);
      },
      { timeout: 240_000, interval: 3_000, timeoutMsg: "the name was never kept in the private data" },
    );
    // What this device remembers of its signatures is thrown away and the window loaded again, as a device that never saw the file.
    const { agent_pub_key: agent } = await devOp(PORT_A, { op: "status" });
    await browser.execute(async (agent: string) => {
      await (window as any).__TAURI_INTERNALS__.invoke("keep_signature_list", { agent, signatures: [] });
      // After this has answered: a page that goes away in the middle never does.
      setTimeout(() => location.reload(), 200);
    }, agent);
    const link = await $('a[href="/sign-it/"]');
    await link.waitForDisplayed({ timeout: 180_000, timeoutMsg: "the menu never came back after the window was loaded again" });
    await link.click();
    await (await byId("creations-page")).waitForDisplayed({ timeout: 60_000 });
    expect(await standing()).toBe(stood + 1);
    await browser.waitUntil(
      async () => {
        const rows: string[] = await browser.execute(() => [...document.querySelectorAll('[data-testid="signature-row"]')].map((e) => (e as HTMLElement).innerText));
        return rows.some((text) => text.includes(NAME));
      },
      { timeout: 240_000, interval: 3_000, timeoutMsg: "the list never showed the file's name from the private data" },
    );
    await shot("cr-list-name-from-private-data");
  });

  it("Withdraw asks once more, and a withdrawn creation stays in the list and says so", async function () {
    this.timeout(600_000);
    const row = await $(`[data-testid="signature-row"]`);
    await row.click();
    await browser.waitUntil(async () => (await view()) === "creation", { timeout: 30_000 });
    await more("creation-withdraw");
    await (await byId("creation-withdraw-ask")).waitForDisplayed({ timeout: 10_000 });
    await click("creation-withdraw-no");
    expect(await (await byId("creation-state")).getText()).toBe("Signed");
    await more("creation-withdraw");
    await fill('[data-testid="creation-withdraw-why"]', "Replaced by a newer one");
    await shot("cr-withdraw-ask");
    await click("creation-withdraw-yes");
    await browser.waitUntil(async () => (await (await byId("creation-state")).getText()) === "Withdrawn", { timeout: 420_000, interval: 2_000, timeoutMsg: "it was never shown as withdrawn" });
    expect(await (await byId("creation-happened")).getText()).toContain("You withdrew it");
    await shot("cr-withdrawn");
    await click("creation-back");
    await browser.waitUntil(async () => (await view()) === "list", { timeout: 30_000 });
    expect(await standing()).toBe(stood);
    const withdrawn = await $('[data-testid="signature-row"][data-withdrawn="1"]');
    expect(await withdrawn.getText()).toContain("Withdrawn");
    await shot("cr-list-withdrawn");
    await note("creations, one withdrawn");
  });

  it("nothing on these pages breaks the rules for words", () => {
    expect(problems).toEqual([]);
  });
});
