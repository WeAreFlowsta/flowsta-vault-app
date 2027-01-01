// A club started by one person, through the real window: the Club
// template from its name alone, the link people ask to join by, asking
// for another look at the agreement and answering it, and a count that
// holds until a day, then kept. Nobody else is in the club, so nothing is
// sent to anybody.
import { byId, chooseIdentity, chip, click, copyProblems, createIdentityInWizard, fill, PASSWORD, PORT_A, shot, vault, visibleText } from "../_helpers";
import { blockSays, change, how, look, openBlock, part, reads, settled, sign, startWith, text, there } from "../_team-page";

const problems: string[] = [];
const note = async (where: string) => { problems.push(...(await copyProblems(where))); };
const TITLE = `Hill walkers ${Date.now()}`;
const DAY = 24 * 60 * 60 * 1000;

async function ensureIdentity() {
  await browser.waitUntil(async () => (await (await byId("wizard-welcome")).isExisting()) || (await (await byId("unlock-password")).isExisting()) || (await (await byId("menu-status")).isExisting()), { timeout: 120_000, timeoutMsg: "no welcome, lock or overview screen" });
  if (await (await byId("wizard-welcome")).isExisting()) {
    await createIdentityInWizard("UI Club", `ui-club-${Date.now()}@example.com`);
    await click("wizard-finish");
  } else if (!(await vault(PORT_A, "/status")).data?.unlocked) {
    await chooseIdentity();
    await fill('[data-testid="unlock-password"]', PASSWORD);
    await click("unlock-submit");
  }
  await chip(300_000);
}
const inWords = (iso: string) => new Date(`${iso}T00:00:00Z`).toLocaleDateString("en-US", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });
let until = "";

describe("a club: its link, another look, and a rule that holds until a day", () => {
  before(async function () {
    this.timeout(900_000);
    await ensureIdentity();
  });

  it("Club asks for a name only, and the club opens with its committee", async () => {
    const link = await $('a[href="/teams/"]');
    await link.waitForDisplayed({ timeout: 30_000 });
    await link.click();
    await startWith("club", "A committee looks after it");
    // What it starts with is listed by name; a place to fill in is left out until it is written.
    const starts = await text("team-new-blocks");
    for (const name of ["Committee", "Member", "Joining", "When someone leaves"]) expect(starts).toContain(name);
    expect(await text("team-new-gaps")).toContain("Purpose");
    await shot("club-new");
    await note("new team, club");
    await fill('[data-testid="team-new-title"]', TITLE);
    await click("team-new-start");
    await (await byId("team-page")).waitForDisplayed({ timeout: 600_000, timeoutMsg: "the club's page never opened after Create" });
    expect(await (await byId("team-new-failed")).isExisting()).toBe(false);
    await (await byId("team-members")).waitForDisplayed({ timeout: 120_000, timeoutMsg: "Team shows no people" });
    expect((await text("team-members")).toLowerCase()).toContain("committee");
  });

  it("the club has a link to make: a code in four groups, and a way to end it", async () => {
    // The link is on the page for inviting people.
    await click("team-invite-open", 300_000);
    await click("team-link-make", 300_000);
    const code = await byId("team-link-code");
    await code.waitForDisplayed({ timeout: 300_000, timeoutMsg: "no code was shown after Make a link" });
    expect((await code.getText()).trim()).toMatch(/^[A-HJ-NP-Z2-9]{5}([ -][A-HJ-NP-Z2-9]{5}){3}$/);
    expect(await (await byId("team-join-asks")).isExisting()).toBe(false);
    await shot("club-link");
    await note("club link");
    await (await byId("team-link-end")).waitForDisplayed({ timeout: 15_000, timeoutMsg: "the invite page shows no way to end the link" });
    expect(await (await byId("team-link-new")).isDisplayed()).toBe(true);
    await click("team-invite-back");
    await (await byId("team-page")).waitForDisplayed({ timeout: 30_000, timeoutMsg: "the way back from inviting did not open the team" });
  });

  it("another look: asked with one press, shown with the name and the count, answered by the committee", async () => {
    // Another look sits under the rules, on How it works.
    await part("How it works");
    const card = await byId("team-look");
    await card.waitForDisplayed({ timeout: 120_000, timeoutMsg: "the club's page has no Another look" });
    expect(await text("team-look-line")).toContain("0 of 1 ask for another look at the agreement.");
    expect(await (await byId("team-looked")).isExisting()).toBe(false);
    await click("team-look-ask");
    await browser.waitUntil(async () => (await text("team-look-line")).includes("1 of 1 ask"), { timeout: 300_000, timeoutMsg: "the ask was not counted" });
    expect(await text("team-look-names")).toContain("Asked by You");
    expect(await (await byId("team-look-ask")).isExisting()).toBe(false);
    expect(await text("team-said")).toContain("You asked for another look");
    await shot("club-look-asked");
    await note("another look asked");
    await click("team-looked", 60_000);
    await browser.waitUntil(async () => (await text("team-look-line")).includes("0 of 1 ask"), { timeout: 300_000, timeoutMsg: "the asks were not cleared by the answer" });
    expect(await text("team-said")).toContain("The agreement was looked at again");
    expect(await (await byId("team-look-ask")).isDisplayed()).toBe(true);
    await shot("club-looked");
    await note("another look answered");
  });

  it("a count that holds until a day: the page says the day", async () => {
    // Set through the Vault's own port: a day on a count is not set from the page.
    const ag = async (body: Record<string, unknown>) => (await vault(PORT_A, "/dev/agreement", body)).data;
    const team = ((await ag({ do: "teams" }))?.data ?? []).find((one: any) => one.title === TITLE)?.team;
    const rules = (await ag({ do: "team-rules", team }))?.data;
    // Ten days ahead: near enough to be under Coming up.
    until = new Date(Date.now() + 10 * DAY).toISOString().slice(0, 10);
    const set = await ag({ do: "team-rule-change", team, version: rules?.version, edits: [{ rule: "needed.add_member", value: "all", until }] });
    expect(set?.data?.placed).toBe(true);
    await how();
    await reads("add_member", `Until the end of ${inWords(until)}, UTC`);
    await shot("club-rule-until");
    await note("rule until a day");
    // Opened and closed again, the day is still there and nothing is changed.
    await change();
    await openBlock("add_member");
    await settled();
    expect(await there("team-page-count")).toBe(false);
    expect(await (await byId("team-page-look")).isEnabled()).toBe(false);
    await click("team-page-cancel");
    await how();
  });

  it("Keep it: the day goes and the rule stays as changed", async () => {
    await (await byId("team-life-soon")).waitForDisplayed({ timeout: 60_000, timeoutMsg: "a rule whose day comes within 14 days is not under Coming up" });
    expect(await text("team-life-end")).toContain(`Until the end of ${inWords(until)}, UTC`);
    await shot("club-coming-up");
    await note("coming up");
    await click("team-life-keep");
    await (await byId("team-life-soon")).waitForDisplayed({ reverse: true, timeout: 300_000, timeoutMsg: "the rule was still coming up after Keep it" });
    await how();
    await browser.waitUntil(async () => !(await blockSays("add_member")).includes("Until the end of"), { timeout: 300_000, timeoutMsg: "the agreement still says the day" });
    expect(await blockSays("add_member")).toMatch(/everyone with the role committee|all of those who hold the role committee/i);
    expect(await visibleText()).not.toMatch(/owner|made_by|ask_again|one_in/i);
    await shot("club-rule-kept");
    await note("rule kept");
  });

  it("the committee's place to fill in: a purpose is written from words ready to use", async () => {
    await change();
    await click("team-page-add-words").catch(async () => {
      for (const tab of await $$('[data-testid="team-page-tabs"] button')) if ((await tab.getText()) === "Words") await tab.click();
      await click("team-page-add-words");
    });
    await fill('[data-testid="team-block-heading"]', "Purpose");
    await fill('[data-testid="team-block-text"]', "We come together to walk the hills.");
    await look("We come together to walk the hills.", "Words only");
    await shot("club-words-preview");
    await note("words, preview");
    await sign();
    await reads("words", "We come together to walk the hills.");
  });

  it("no screen showed wording the app must never show", async () => {
    if (problems.length) console.log("WORDING PROBLEMS:\n  " + [...new Set(problems)].join("\n  "));
    expect([...new Set(problems)]).toEqual([]);
  });
});
