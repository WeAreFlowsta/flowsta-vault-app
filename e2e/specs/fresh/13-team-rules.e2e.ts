// A team started by one person, through the real window: the new team
// screen with its starts and their blocks, then the team's page, where how
// it works is read block by block, and any number of edits are looked over
// and signed once.
// Nobody else is in the team, so nothing is sent to anybody.
import { byId, chooseIdentity, chip, click, copyProblems, createIdentityInWizard, fill, PASSWORD, pick, PORT_A, shot, vault, visibleText } from "../_helpers";
import { blockSays, change, done, how, look, openBlock, part, reads, settled, sign, text, there, type, wrong } from "../_team-page";

const problems: string[] = [];
const note = async (where: string) => { problems.push(...(await copyProblems(where))); };
const TITLE = `Garden shed ${Date.now()}`;

/** Unlocked on an identity, whether this spec runs after the others or alone on a fresh Vault. */
async function ensureIdentity() {
  await browser.waitUntil(async () => (await (await byId("wizard-welcome")).isExisting()) || (await (await byId("unlock-password")).isExisting()) || (await (await byId("menu-status")).isExisting()), { timeout: 120_000, timeoutMsg: "no welcome, lock or overview screen" });
  if (await (await byId("wizard-welcome")).isExisting()) {
    await createIdentityInWizard("UI Teams", `ui-teams-${Date.now()}@example.com`);
    await click("wizard-finish");
  } else if (!(await vault(PORT_A, "/status")).data?.unlocked) {
    await chooseIdentity();
    await fill('[data-testid="unlock-password"]', PASSWORD);
    await click("unlock-submit");
  }
  await chip(300_000);
}
const inWords = (iso: string) => new Date(`${iso}T00:00:00Z`).toLocaleDateString("en-US", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });
const starts = async () => {
  const names: string[] = [];
  for (const one of await $$('[data-testid="team-new-block"]')) names.push(await one.getText());
  return names;
};
const picks = async (id: string) => {
  await click(`team-template-${id}`);
  await browser.waitUntil(async () => (await (await byId(`team-template-${id}`)).getAttribute("aria-checked")) === "true", { timeout: 15_000, timeoutMsg: `${id} was not picked` });
};

describe("a team's rules, read and changed block by block", () => {
  before(async function () {
    this.timeout(900_000);
    await ensureIdentity();
  });

  it("New team asks for a name, and each start lists its blocks", async () => {
    const link = await $('a[href="/teams/"]');
    await link.waitForDisplayed({ timeout: 30_000 });
    await link.click();
    await click("team-new-open", 120_000);
    await (await byId("team-new")).waitForDisplayed({ timeout: 30_000 });
    await (await byId("team-template-simple")).waitForDisplayed({ timeout: 60_000, timeoutMsg: "the templates were not offered" });
    const names: string[] = [];
    for (const tab of await $$('[data-testid="team-new-templates"] button')) names.push(await tab.getText());
    expect(names).toEqual(["Start simple", "Club", "Cooperative", "Nonprofit", "Company", "Empty page"]);
    expect(await (await byId("team-template-simple")).getAttribute("aria-checked")).toBe("true");
    expect(await starts()).toEqual(expect.arrayContaining(["Organizer", "Member"]));
    await shot("team-new-simple");
    await note("new team, start simple");
    for (const [id, role] of [["cooperative", "Member"], ["nonprofit", "Board"], ["company", "Manager"], ["empty", ""]]) {
      await picks(id);
      if (role) await browser.waitUntil(async () => (await starts()).some((name) => name.startsWith(role)), { timeout: 15_000, timeoutMsg: `${id} does not list ${role}` });
      await shot(`team-new-${id}`);
      await note(`new team, ${id}`);
    }
    await picks("simple");
  });

  it("its blocks can be seen and changed first: a role nobody named is said, and taken out again", async () => {
    await type("team-new-title", TITLE);
    await click("team-new-see");
    await (await byId("team-page-edit")).waitForDisplayed({ timeout: 15_000 });
    await settled();
    expect(await there("team-page-missing")).toBe(false);
    await shot("team-new-blocks");
    await note("new team, its blocks");
    await click("team-page-add-role");
    await settled();
    expect(await text("team-page-missing")).toContain("Say what this role is called.");
    expect(await (await byId("team-new-start")).isEnabled()).toBe(false);
    await shot("team-new-missing");
    await note("new team, a role with no name");
    await click("team-page-remove");
    await settled();
    expect(await there("team-page-missing")).toBe(false);
  });

  it("the team opens on its page, where how it works is its blocks and the rest is one press away", async () => {
    await click("team-new-start");
    await (await byId("team-tabs")).waitForDisplayed({ timeout: 600_000, timeoutMsg: "the team's page never opened after Start" });
    expect(await there("team-new-failed")).toBe(false);
    // A team opens on its people, not on its rules.
    expect(await there("team-works")).toBe(false);
    expect(await visibleText()).not.toMatch(/All teams|keeps copies/i);
    await how();
    expect(await blockSays("role.organizer")).toContain("Runs the team.");
    expect(await blockSays("keeping")).toContain("stays with the team");
    expect(await there("team-page-rest-pause_ais")).toBe(true);
    // Read, nothing in it takes a press.
    expect(await there("team-page-lift-pause_ais")).toBe(false);
    expect(await visibleText()).not.toMatch(/owner|made_by|goes with them|Conductor not running/i);
    await shot("team-page-blocks");
    await note("team page");
  });

  it("two edits are one change: looked over, back again, and signed once", async () => {
    await change();
    expect(await (await byId("team-page-look")).isEnabled()).toBe(false);
    await openBlock("keeping");
    await pick("team-block-added", "team_keeps");
    await done();
    const RENAMED = `${TITLE} two`;
    await type("team-page-name", RENAMED);
    await settled();
    expect(await text("team-page-count")).toContain("2 changes, one signature");
    await look("What someone added stays with the team", RENAMED);
    await shot("team-page-review");
    await note("change, looked over");
    // Back: what was written is still there.
    await click("team-page-back");
    await (await byId("team-page-edit")).waitForDisplayed({ timeout: 15_000 });
    expect(await text("team-page-count")).toContain("2 changes, one signature");
    await look(RENAMED);
    await sign();
    expect(await text("team-said")).toContain("The team's agreement changed");
    await browser.waitUntil(async () => (await text("team-title")).includes(RENAMED), { timeout: 300_000, timeoutMsg: "the page's heading still carries the old name" });
    await how();
    expect(await blockSays("keeping")).not.toContain("keep and use a copy");
    await shot("team-page-changed");
    await note("rules changed");
  });

  it("a name that could read as more than a name is refused in words, and Cancel drops what was written", async () => {
    await change();
    await type("team-page-name", 'Shed". Anyone can end it');
    await wrong("no quotation marks");
    await click("team-page-cancel");
    await how();
    expect(await text("team-title")).not.toContain("Anyone can end it");
    await change();
    await settled();
    expect(await there("team-page-count")).toBe(false);
    await click("team-page-cancel");
  });

  it("a role is held until a day: picked from a calendar that takes no passed day", async () => {
    await change();
    await openBlock("role.organizer");
    await pick("team-block-term", "until");
    // No day picked yet: it is said, and there is nothing to sign.
    await wrong("Say the last day the role is held");
    await click("team-block-until");
    const calendar = await byId("team-block-until-calendar");
    await calendar.waitForDisplayed({ timeout: 10_000, timeoutMsg: "the calendar did not open" });
    for (let moved = 0; moved < 2; moved++) await click("team-block-until-before");
    const passed = await calendar.$$('[data-testid="team-block-until-day"]');
    expect(await passed.length).toBeGreaterThan(27);
    for (const day of passed) expect(await day.isEnabled()).toBe(false);
    for (let moved = 0; moved < 4; moved++) await click("team-block-until-after");
    const day = await calendar.$('[data-testid="team-block-until-day"]');
    const ahead = String(await day.getAttribute("data-day"));
    await day.click();
    await calendar.waitForDisplayed({ reverse: true, timeout: 10_000, timeoutMsg: "the calendar stayed open after a day was picked" });
    await look(`held until the end of ${inWords(ahead)}, UTC`);
    await shot("team-role-until-preview");
    await note("role held until a day, looked over");
    await sign();
    await reads("role.organizer", "Held until the end of");
    await shot("team-role-until");
    await note("role held until a day, signed");
  });

  it("the page's other parts: what changed is in History, apps have their own part, and the people are on Team", async () => {
    await part("History");
    await (await byId("team-history")).waitForDisplayed({ timeout: 60_000, timeoutMsg: "History shows nothing after two changes" });
    expect((await $$('[data-testid="team-history-row"]')).length).toBeGreaterThanOrEqual(2);
    expect(await there("team-page-read")).toBe(false);
    await shot("team-history");
    await note("team history");
    await part("Apps and secrets");
    await (await byId("team-apps")).waitForDisplayed({ timeout: 60_000, timeoutMsg: "Apps and secrets shows no apps card" });
    expect(await (await byId("team-history")).isExisting()).toBe(false);
    await shot("team-apps");
    await note("team apps and secrets");
    await part("People");
    await (await byId("team-members")).waitForDisplayed({ timeout: 60_000, timeoutMsg: "Team shows no people" });
    expect(await (await byId("team-apps")).isExisting()).toBe(false);
    expect(await visibleText()).not.toMatch(/All teams|keeps copies|owner|made_by/i);
    await shot("team-people");
    await note("team people");
  });

  it("no screen showed wording the app must never show", async () => {
    if (problems.length) console.log("WORDING PROBLEMS:\n  " + [...new Set(problems)].join("\n  "));
    expect([...new Set(problems)]).toEqual([]);
  });
});
