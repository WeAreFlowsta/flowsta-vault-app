// The ways through making an agreement, in the real window: straight
// through on what each step starts with, Back from every step, each
// template opening with its blocks, a Definitions row that is not
// finished, Cancel, and the menu's Agreements pressed on every step. The
// other person is never named, so nothing is sent to anybody.
import { byId, chip, click, copyProblems, createIdentityInWizard, fill, PASSWORD, PORT_A, shot, vault, visibleText } from "../_helpers";

const problems: string[] = [];
const note = async (where: string) => { problems.push(...(await copyProblems(where))); };
const STAMP = Date.now();

/** How many blocks each template opens step 3 with. */
const TEMPLATES: [string, number][] = [
  ["loan", 2],
  ["contractor", 3],
  ["confidentiality", 3],
  ["consent", 2],
];

async function ensureIdentity() {
  await browser.waitUntil(async () => (await (await byId("wizard-welcome")).isExisting()) || (await (await byId("unlock-password")).isExisting()) || (await (await byId("menu-status")).isExisting()), { timeout: 120_000, timeoutMsg: "no welcome, lock or overview screen" });
  if (await (await byId("wizard-welcome")).isExisting()) {
    await createIdentityInWizard("UI Agreement Paths", `ui-agreement-paths-${STAMP}@example.com`);
    await click("wizard-finish");
  } else if (!(await vault(PORT_A, "/status")).data?.unlocked) {
    const row = await $('[data-testid="identity-row"]');
    if (await row.isExisting()) await row.click();
    await fill('[data-testid="unlock-password"]', PASSWORD);
    await click("unlock-submit");
  }
  await chip(300_000);
}
/** The menu's Agreements. True when the driver's own click brought the list back. */
const menuAgreements = async () => {
  const link = await $('a[href="/agreements/"]');
  await link.waitForDisplayed({ timeout: 30_000 });
  await link.click();
  const list = await byId("agreements-page");
  try {
    await list.waitForDisplayed({ timeout: 20_000 });
    return true;
  } catch {
    await browser.execute(() => window.dispatchEvent(new CustomEvent("vault-menu-home", { detail: "/agreements/" })));
    await list.waitForDisplayed({ timeout: 60_000 });
    return false;
  }
};
const type = async (id: string, text: string, last = false) => {
  const all = await $$(`[data-testid="${id}"]`);
  const el = all[last ? all.length - 1 : 0];
  await el.scrollIntoView({ block: "center" });
  await el.click();
  await el.addValue(text);
};
const valueOf = async (id: string) => (await byId(id)).getValue();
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
  await browser.execute((el: HTMLElement) => el.focus(), button);
  await browser.keys(["Enter"]);
  await browser.waitUntil(async () => (await sections()) === before + 1, { timeout: 15_000, timeoutMsg: `pressing the ${kind} block added nothing` });
};
const press = async (id: string) => {
  const button = await byId(id);
  await button.scrollIntoView({ block: "center" });
  await button.click();
};
const rowTitled = async (title: string) => {
  for (const row of await $$('[data-testid="agreement-row"]')) if ((await row.getText()).includes(title)) return row;
  return null;
};
/** From the list: New agreement, a title, a template if one is named, Next, and the builder is open on step 2. */
const start = async (title: string, template?: string) => {
  await click("agreement-new-open");
  await (await byId("agreement-new-title")).waitForDisplayed({ timeout: 30_000 });
  await type("agreement-new-title", title);
  if (template) await press(`agreement-template-${template}`);
  await click("agreement-new-next");
  await (await byId("agreement-builder")).waitForDisplayed({ timeout: 400_000, timeoutMsg: "the builder never opened after Next" });
  await (await byId("builder-people")).waitForDisplayed({ timeout: 30_000 });
};

describe("the ways through making an agreement", () => {
  before(async function () {
    this.timeout(900_000);
    await ensureIdentity();
    await menuAgreements();
  });

  it("straight through: Next on every step lands on the last one, with nothing but a title typed", async () => {
    const title = `Straight through ${STAMP}`;
    await start(title);
    expect(await valueOf("builder-title")).toBe(title);
    await click("builder-next");
    await (await byId("builder-blocks")).waitForDisplayed({ timeout: 30_000 });
    expect(await sections()).toBe(0);
    await press("builder-save");
    await (await byId("agreement-reading")).waitForDisplayed({ timeout: 300_000, timeoutMsg: "the last step never showed" });
    expect(await (await byId("builder-failed")).isExisting()).toBe(false);
    expect(await visibleText()).toContain(title);
    expect(await visibleText()).not.toMatch(/made_by|cover needs|open_until|made_at/);
    await note("straight through, last step");
  });

  it("back from each step returns to the one before, and what was typed is still there", async () => {
    await click("agreement-step-3");
    await (await byId("builder-blocks")).waitForDisplayed({ timeout: 30_000 });
    await add("promise");
    await type("builder-promise-what", "Send the files");
    await press("builder-back");
    await (await byId("builder-people")).waitForDisplayed({ timeout: 30_000 });
    expect(await valueOf("builder-title")).toBe(`Straight through ${STAMP}`);
    await click("builder-next");
    await (await byId("builder-blocks")).waitForDisplayed({ timeout: 30_000 });
    expect(await sections()).toBe(1);
    await openBlock(0);
    expect(await valueOf("builder-promise-what")).toBe("Send the files");
  });

  it("a Definitions row with a word and no meaning stops Next, with a line under that row", async () => {
    await add("definitions");
    await type("builder-definition-term", "Fee");
    await press("builder-save");
    await (await byId("builder-definition-problem")).waitForDisplayed({ timeout: 30_000, timeoutMsg: "no line under the unfinished row" });
    expect(await (await byId("builder-definition-problem")).getText()).toMatch(/Say what "Fee" means/);
    expect(await (await byId("agreement-reading")).isExisting()).toBe(false);
    expect(await (await byId("builder-blocks")).isDisplayed()).toBe(true);
    await shot("ag-definition-unfinished");
    await note("definitions, unfinished row");
    await type("builder-definition-means", "what is paid for the work");
    await press("builder-save");
    // The last step is long by now and opens scrolled: it is there once it exists and says the meaning.
    const pressedAt = Date.now();
    await browser.waitUntil(async () => (await (await byId("agreement-reading")).isExisting()) && (await visibleText()).includes("what is paid for the work"), {
      timeout: 300_000,
      interval: 1000,
      timeoutMsg: "the last step never showed once the row was finished",
    });
    console.log(`e2e: the last step showed ${Math.round((Date.now() - pressedAt) / 1000)} s after Next; displayed by the driver's measure: ${await (await byId("agreement-reading")).isDisplayed()}`);
  });

  it("the menu's Agreements returns to the list from the last step, and the saved draft is in it", async () => {
    const clicked = await menuAgreements();
    if (!clicked) console.log("NOTE: on the last step the driver's click on the menu's Agreements did not return to the list");
    expect(clicked).toBe(true);
    await browser.waitUntil(async () => !!(await rowTitled(`Straight through ${STAMP}`)), { timeout: 60_000, timeoutMsg: "the saved draft is not in the list" });
  });

  for (const [template, blocks] of TEMPLATES) {
    it(`the ${template} template opens step 3 with its ${blocks} blocks, under the title typed on step 1`, async () => {
      const title = `From ${template} ${STAMP}`;
      await start(title, template);
      expect(await valueOf("builder-title")).toBe(title);
      await click("builder-next");
      await (await byId("builder-blocks")).waitForDisplayed({ timeout: 30_000 });
      expect(await sections()).toBe(blocks);
      await shot(`ag-template-${template}`);
      await note(`template ${template}, step 3`);
      // Left from step 3 by the menu, never saved: it is not kept.
      const clicked = await menuAgreements();
      if (!clicked) console.log(`NOTE: on step 3 (${template}) the driver's click on the menu's Agreements did not return to the list`);
      expect(clicked).toBe(true);
      expect(await rowTitled(title)).toBe(null);
    });
  }

  it("the Agreements link on step 2 leaves no draft, and the menu returns to the list from steps 1 and 2", async () => {
    const title = `Canceled ${STAMP}`;
    await start(title);
    await press("builder-agreements");
    await (await byId("agreements-page")).waitForDisplayed({ timeout: 60_000, timeoutMsg: "the Agreements link did not return to the list" });
    expect(await rowTitled(title)).toBe(null);
    // Step 1.
    await click("agreement-new-open");
    await (await byId("agreement-new-title")).waitForDisplayed({ timeout: 30_000 });
    expect(await menuAgreements()).toBe(true);
    // Step 2.
    await start(`Left on step 2 ${STAMP}`);
    expect(await menuAgreements()).toBe(true);
    expect(await rowTitled(`Left on step 2 ${STAMP}`)).toBe(null);
  });

  it("Back on step 2 returns to how to start", async () => {
    await start(`Back to the start ${STAMP}`);
    await press("builder-back-start");
    await (await byId("agreement-new-title")).waitForDisplayed({ timeout: 60_000, timeoutMsg: "Back on step 2 did not return to step 1" });
    await press("agreement-new-cancel");
    await (await byId("agreements-page")).waitForDisplayed({ timeout: 60_000 });
    expect(await rowTitled(`Back to the start ${STAMP}`)).toBe(null);
  });

  it("no screen showed wording the app must never show", async () => {
    if (problems.length) console.log("WORDING PROBLEMS:\n  " + [...new Set(problems)].join("\n  "));
    expect([...new Set(problems)]).toEqual([]);
  });
});
