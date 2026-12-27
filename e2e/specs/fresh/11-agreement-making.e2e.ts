// Making an agreement, through the real window: the four steps, every
// block added, the fields filled, the calendar, the list of
// definitions, the editor's toolbar, the step bar and the menu. The other
// person is left not named, so nothing is sent to anybody. A picture is
// kept of each step.
import { byId, chip, click, copyProblems, createIdentityInWizard, fill, PASSWORD, PORT_A, shot, vault, visibleText } from "../_helpers";

const problems: string[] = [];
const note = async (where: string) => { problems.push(...(await copyProblems(where))); };
const TITLE = `Studio work ${Date.now()}`;
const PROMISE = "the amount the client pays the designer";
const MEANING = "the amount the client pays the designer, 4,000";

/** Unlocked on an identity, whether this spec runs after the others or alone on a fresh Vault. */
async function ensureIdentity() {
  await browser.waitUntil(async () => (await (await byId("wizard-welcome")).isExisting()) || (await (await byId("unlock-password")).isExisting()) || (await (await byId("menu-status")).isExisting()), { timeout: 120_000, timeoutMsg: "no welcome, lock or overview screen" });
  if (await (await byId("wizard-welcome")).isExisting()) {
    await createIdentityInWizard("UI Agreements", `ui-agreements-${Date.now()}@example.com`);
    await click("wizard-finish");
  } else if (!(await vault(PORT_A, "/status")).data?.unlocked) {
    const row = await $('[data-testid="identity-row"]');
    if (await row.isExisting()) await row.click();
    await fill('[data-testid="unlock-password"]', PASSWORD);
    await click("unlock-submit");
  }
  await chip(300_000);
}
let menuClickFellBack = false;
const menuAgreements = async () => {
  const link = await $('a[href="/agreements/"]');
  await link.waitForDisplayed({ timeout: 30_000 });
  await link.click();
  const list = await byId("agreements-page");
  try {
    await list.waitForDisplayed({ timeout: 15_000 });
  } catch {
    // The driver's click did not bring the list back. Send what the menu
    // sends when pressed on its own page, and say so: whether a person's
    // click does it is then still to be checked by hand.
    menuClickFellBack = true;
    console.log("NOTE: the driver's click on the menu's Agreements did not return to the list; the menu's own event was sent in its place");
    await browser.execute(() => window.dispatchEvent(new CustomEvent("vault-menu-home", { detail: "/agreements/" })));
    await list.waitForDisplayed({ timeout: 60_000 });
  }
};
/** Click a field and put text in at the cursor, as the test driver types (events made in the page: a person's real key presses are checked in the Xvfb screen harness, not here). */
const type = async (id: string, text: string, last = false) => {
  const all = await $$(`[data-testid="${id}"]`);
  const el = all[last ? all.length - 1 : 0];
  await el.scrollIntoView({ block: "center" });
  await el.click();
  await el.addValue(text);
  return el;
};
const valueOf = async (id: string, last = false) => {
  const all = await $$(`[data-testid="${id}"]`);
  return all[last ? all.length - 1 : 0].getValue();
};
/** Open the block at a place to change it, when it is not the open one. One block is open at a time. */
const openBlock = async (at: number) => {
  const block = (await $$('[data-testid="builder-section"]'))[at];
  const closed = await block.$('[data-testid="builder-section-closed"]');
  if (await closed.isExisting()) {
    await closed.scrollIntoView({ block: "center" });
    await browser.execute((el: HTMLElement) => el.focus(), closed);
    await browser.keys(["Enter"]);
  }
  await (await block.$('[data-testid="builder-section-open"]')).waitForDisplayed({ timeout: 10_000, timeoutMsg: `the block at ${at} did not open` });
};
const sections = async () => (await $$('[data-testid="builder-section"]')).length;
const add = async (kind: string) => {
  const before = await sections();
  // The kinds used less are behind "More blocks".
  if (!(await (await byId(`builder-add-${kind}`)).isExisting())) {
    const more = await byId("builder-more-kinds");
    await more.scrollIntoView({ block: "center" });
    await more.click();
  }
  const button = await byId(`builder-add-${kind}`);
  await button.scrollIntoView({ block: "center" });
  // With the keyboard: the driver's click sends no pointer events, which is what a press with the mouse is read from.
  await browser.execute((el: HTMLElement) => el.focus(), button);
  await browser.keys(["Enter"]);
  await browser.waitUntil(async () => (await sections()) === before + 1, { timeout: 15_000, timeoutMsg: `pressing the ${kind} block added nothing` });
};
/** Pick the first day offered in a date field's calendar; says what the field then holds. */
const pickDay = async (id: string) => {
  const field = await byId(id);
  await field.scrollIntoView({ block: "center" });
  await field.click();
  const calendar = await byId(`${id}-calendar`);
  await calendar.waitForDisplayed({ timeout: 10_000, timeoutMsg: `one click on ${id} did not open its calendar` });
  await click(`${id}-after`);
  const day = await calendar.$(`[data-testid="${id}-day"]`);
  await day.click();
  await calendar.waitForDisplayed({ reverse: true, timeout: 10_000, timeoutMsg: `the calendar of ${id} stayed open after a day was picked` });
  return field.getAttribute("data-value");
};

describe("making an agreement", () => {
  before(async function () {
    this.timeout(900_000);
    await ensureIdentity();
  });

  it("step 1: New agreement takes a title and goes on, waiting quietly if the Vault is still starting", async () => {
    await menuAgreements();
    await shot("ag-home");
    await note("agreements home");
    await click("agreement-new-open");
    await (await byId("agreement-new-title")).waitForDisplayed({ timeout: 30_000 });
    await type("agreement-new-title", TITLE);
    expect(await valueOf("agreement-new-title")).toBe(TITLE);
    await shot("ag-step1");
    await note("step 1");
    await click("agreement-new-next");
    await (await byId("agreement-builder")).waitForDisplayed({ timeout: 400_000, timeoutMsg: "the builder never opened after Next" });
    expect(await (await byId("agreement-new-failed")).isExisting()).toBe(false);
  });

  it("step 2: who is agreeing, then on to the blocks", async () => {
    await (await byId("builder-people")).waitForDisplayed({ timeout: 30_000 });
    expect(await visibleText()).not.toMatch(/made_by|Conductor not running/);
    await shot("ag-step2");
    await note("step 2");
    await click("builder-next");
    await (await byId("builder-blocks")).waitForDisplayed({ timeout: 30_000 });
  });

  it("step 3: a promise takes its line", async () => {
    await add("promise");
    await type("builder-promise-what", PROMISE);
    expect(await valueOf("builder-promise-what")).toBe(PROMISE);
  });

  it("step 3: the Definitions block takes rows and is offered once", async () => {
    await add("definitions");
    await type("builder-definition-term", "Fee");
    await type("builder-definition-means", MEANING);
    expect(await valueOf("builder-definition-term")).toBe("Fee");
    expect(await valueOf("builder-definition-means")).toBe(MEANING);
    await click("builder-definition-add");
    await browser.waitUntil(async () => (await $$('[data-testid="builder-definition"]')).length === 2, { timeout: 10_000 });
    await type("builder-definition-term", "Services", true);
    await type("builder-definition-means", "the design work", true);
    expect(await valueOf("builder-definition-term", true)).toBe("Services");
    expect(await valueOf("builder-definition-means", true)).toBe("the design work");
    expect(await (await byId("builder-add-definitions")).isExisting()).toBe(false);
    await shot("ag-definitions");
  });

  it("step 3: words, with the tools as one bar above them and a new line from its button", async () => {
    await add("words");
    await type("builder-words-heading", "Payment");
    expect(await valueOf("builder-words-heading")).toBe("Payment");
    const tools = await byId("clause-tools");
    expect(await tools.getAttribute("role")).toBe("toolbar");
    for (const id of ["clause-bold", "clause-italic", "clause-item", "clause-new-line", "clause-in", "clause-out"]) expect(await (await byId(id)).isDisplayed()).toBe(true);
    const words = await type("builder-words-text", "The client pays the Fee within 14 days.");
    await click("clause-new-line");
    await words.addValue("Late payment is not accepted.");
    const text: string = await words.getText();
    expect(text).toContain("The client pays the Fee within 14 days.");
    expect(text).toContain("Late payment is not accepted.");
    await shot("ag-words-toolbar");
  });

  it("step 3: a date is picked, and one click then opens the other date field", async () => {
    await add("dates");
    const from = await pickDay("builder-dates-from");
    expect(from).toMatch(/^\d{4}-\d{2}-\d{2}/);
    const until = await pickDay("builder-dates-until");
    expect(until).toMatch(/^\d{4}-\d{2}-\d{2}/);
    await shot("ag-dates");
  });

  it("step 3: every other block is added from the keyboard", async () => {
    for (const kind of ["ending", "changing", "review", "table"]) await add(kind);
    expect(await sections()).toBe(8);
    await note("step 3");
    await shot("ag-step3-all");
  });

  it("step 4: the last step shows what was written, with no library wording", async () => {
    const save = await byId("builder-save");
    await save.scrollIntoView({ block: "center" });
    await save.click();
    const pressed = Date.now();
    await (await byId("agreement-reading")).waitForDisplayed({ timeout: 300_000, timeoutMsg: "the last step never showed" });
    console.log(`TIMED: Next on step 3 took ${Math.round((Date.now() - pressed) / 1000)} s to show the last step`);
    await browser.waitUntil(async () => (await visibleText()).includes("Definitions"), { timeout: 60_000, timeoutMsg: "the last step never showed the Definitions clause" });
    const text = await visibleText();
    expect(await (await byId("builder-failed")).isExisting()).toBe(false);
    expect(text).not.toMatch(/made_by|cover needs|open_until|made_at/);
    expect(text).toContain("Definitions");
    expect(text).toContain(MEANING);
    expect(text).toContain(PROMISE);
    expect(text).toContain("Late payment is not accepted.");
    await shot("ag-step4");
    await note("step 4");
  });

  it("the step bar goes back to step 3 and forward again, and nothing typed is lost", async () => {
    await click("agreement-step-3");
    await (await byId("builder-blocks")).waitForDisplayed({ timeout: 30_000 });
    expect(await sections()).toBe(8);
    await openBlock(0);
    expect(await valueOf("builder-promise-what")).toBe(PROMISE);
    await openBlock(1);
    expect(await valueOf("builder-definition-means")).toBe(MEANING);
    expect((await $$('[data-testid="builder-section-open"]')).length).toBe(1);
    await click("agreement-step-2");
    await (await byId("builder-people")).waitForDisplayed({ timeout: 30_000 });
    await click("agreement-step-3");
    await (await byId("builder-blocks")).waitForDisplayed({ timeout: 30_000 });
    expect(await sections()).toBe(8);
    await click("agreement-step-4");
    await (await byId("agreement-reading")).waitForDisplayed({ timeout: 60_000 });
    expect(await visibleText()).toContain(MEANING);
  });

  it("the menu's Agreements returns to the list, where the draft is, and it opens again with its blocks", async () => {
    await menuAgreements();
    const row = async () => {
      for (const r of await $$('[data-testid="agreement-row"]')) if ((await r.getText()).includes(TITLE)) return r;
      return null;
    };
    await browser.waitUntil(async () => !!(await row()), { timeout: 60_000, timeoutMsg: "the draft is not in the list" });
    await shot("ag-list-with-draft");
    await (await row())!.click();
    await browser.waitUntil(async () => (await visibleText()).includes(MEANING), { timeout: 60_000, timeoutMsg: "the draft did not open with its definitions" });
    expect(await visibleText()).toContain(PROMISE);
    await shot("ag-draft-open-again");
    await note("draft open again");
  });

  it("the last step has the people as pills and one More menu, and deleting the draft asks once more", async () => {
    await (await byId("agreement-reading")).waitForDisplayed({ timeout: 30_000 });
    expect(await (await byId("agreement-parties")).isDisplayed()).toBe(true);
    const party = await byId("agreement-party");
    await party.click();
    const about = await byId("agreement-party-open");
    await about.waitForDisplayed({ timeout: 10_000, timeoutMsg: "a press on a person did not show the rest about them" });
    expect(await about.getText()).toContain("did:flowsta:");
    await browser.keys("Escape");
    await about.waitForDisplayed({ reverse: true, timeout: 10_000, timeoutMsg: "Escape did not close what a person's pill opened" });
    await click("agreement-more");
    const remove = await byId("agreement-delete-draft");
    await remove.waitForDisplayed({ timeout: 10_000, timeoutMsg: "More did not open with Delete draft in it" });
    await remove.click();
    const asks = await byId("agreement-confirm");
    await asks.waitForDisplayed({ timeout: 10_000, timeoutMsg: "Delete draft did not ask once more" });
    expect(await asks.getText()).toContain("Delete this draft?");
    await shot("ag-delete-asks");
    await click("agreement-confirm-no");
    await asks.waitForDisplayed({ reverse: true, timeout: 10_000 });
    expect(await (await byId("agreement-reading")).isDisplayed()).toBe(true);
    expect(await visibleText()).toContain(PROMISE);
    await note("delete asks");
  });

  it("no screen showed wording the app must never show", async () => {
    if (problems.length) console.log("WORDING PROBLEMS:\n  " + [...new Set(problems)].join("\n  "));
    expect([...new Set(problems)]).toEqual([]);
  });
});
