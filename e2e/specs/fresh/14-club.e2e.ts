// A club started by one person, through the real window: the Club
// template from its name alone, the link people ask to join by, asking
// for another look at the agreement and answering it, and a rule changed
// until a day, then kept. Nobody else is in the club, so nothing is sent
// to anybody.
import { byId, chip, click, copyProblems, createIdentityInWizard, fill, PASSWORD, pick, PORT_A, shot, vault, visibleText } from "../_helpers";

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
    const row = await $('[data-testid="identity-row"]');
    if (await row.isExisting()) await row.click();
    await fill('[data-testid="unlock-password"]', PASSWORD);
    await click("unlock-submit");
  }
  await chip(300_000);
}
const says = async (id: string) => String((await (await $(`[data-testid="team-rule-${id}"] span`)).getProperty("textContent")) ?? "");
const text = async (id: string) => String((await (await byId(id)).getProperty("textContent")) ?? "");
const part = async (label: string) => {
  for (const tab of await $$('[data-testid="team-tabs"] button')) {
    if ((await tab.getText()) === label) return tab.click();
  }
  throw new Error(`the team's page has no part named ${label}`);
};
const inWords = (iso: string) => new Date(`${iso}T00:00:00Z`).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });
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
    await click("team-new-open", 120_000);
    await (await byId("team-new")).waitForDisplayed({ timeout: 30_000 });
    await browser.waitUntil(async () => (await $$('[data-testid="team-new-templates"] button')).length === 4, { timeout: 60_000, timeoutMsg: "the templates were not offered" });
    const club = (await $$('[data-testid="team-new-templates"] button'))[1];
    expect(await club.getText()).toBe("Club");
    await club.click();
    await browser.waitUntil(async () => (await text("rule-fact-run")).includes("committee"), { timeout: 15_000, timeoutMsg: "the rows did not change to the club's" });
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

  it("a count is changed until a day: the agreement says the day and what comes after", async () => {
    await part("How it works");
    await (await byId("team-rules")).waitForDisplayed({ timeout: 120_000, timeoutMsg: "the Agreement part shows no rows" });
    await click("team-rules-more");
    expect(await says("another_look")).toContain("look at it again");
    // The sentence about another look is read here, not changed here.
    expect(await (await byId("team-rule-change-another_look")).isExisting()).toBe(false);
    await click("team-rule-change-needed.remove_member");
    const answer = await byId("team-rule-pick");
    await answer.waitForDisplayed({ timeout: 15_000 });
    // No day is asked for until there is an answer.
    expect(await (await byId("team-rule-ends")).isExisting()).toBe(false);
    await pick("team-rule-pick", "all");
    await (await byId("team-rule-preview")).waitForDisplayed({ timeout: 60_000, timeoutMsg: "the change was not shown before signing" });
    await click("team-rule-ends");
    const calendar = await byId("team-rule-ends-calendar");
    await calendar.waitForDisplayed({ timeout: 10_000, timeoutMsg: "the calendar did not open" });
    // The 15th of the month after: the first cell of a month's grid is a
    // day of the month before, which is past in a month's last days.
    const first = await calendar.$('[data-testid="team-rule-ends-day"]');
    const shown = String(await first.getAttribute("data-day"));
    await click("team-rule-ends-after");
    await browser.waitUntil(async () => String(await (await calendar.$('[data-testid="team-rule-ends-day"]')).getAttribute("data-day")) !== shown, { timeout: 10_000, timeoutMsg: "the calendar did not move a month on" });
    const day = await calendar.$('[data-testid="team-rule-ends-day"][data-day$="-15"]');
    until = String(await day.getAttribute("data-day"));
    await day.click();
    await browser
      .waitUntil(async () => (await text("team-rule-preview")).includes(`Until the end of ${inWords(until)}, UTC, this holds:`), { timeout: 60_000 })
      .catch(async () => {
        // Say what the page showed in its place: the reason is the finding.
        const problem = await byId("team-rule-problem");
        throw new Error(`the day ${until} was not shown before signing: ${(await problem.isExisting()) ? await problem.getText() : "no reason on the page"}`);
      });
    expect(await text("team-rule-preview")).toContain("After that:");
    await shot("club-rule-until-preview");
    await note("rule until a day, preview");
    await click("team-rule-sign");
    await browser.waitUntil(async () => (await says("ends.needed.remove_member")).includes(`Until the end of ${inWords(until)}, UTC`), { timeout: 300_000, timeoutMsg: "the agreement does not say the day" });
    expect(String((await (await byId("team-rule-change-ends.needed.remove_member")).getProperty("textContent")) ?? "").trim()).toBe("Keep it");
    await shot("club-rule-until");
    await note("rule until a day");
  });

  it("Keep it: the day goes and the rule stays as changed", async () => {
    const soon = Date.parse(`${until}T00:00:00Z`) + DAY - Date.now() <= 14 * DAY;
    if (soon) {
      // Within 14 days: How it works shows it under Coming up, to those who can change the agreement.
      await (await byId("team-life-soon")).waitForDisplayed({ timeout: 60_000, timeoutMsg: "a rule whose day comes within 14 days is not under Coming up" });
      expect(await text("team-life-end")).toContain(`Until the end of ${inWords(until)}, UTC`);
      await shot("club-coming-up");
      await note("coming up");
      await click("team-life-keep");
      await (await byId("team-life-soon")).waitForDisplayed({ reverse: true, timeout: 300_000, timeoutMsg: "the rule was still coming up after Keep it" });
      await part("How it works");
      await (await byId("team-rules")).waitForDisplayed({ timeout: 120_000 });
    } else {
      // Further off: its line is with the rest, under "Show everything".
      if (!(await (await byId("team-rule-change-ends.needed.remove_member")).isDisplayed())) await click("team-rules-more");
      await click("team-rule-change-ends.needed.remove_member");
      await (await byId("team-rule-preview")).waitForDisplayed({ timeout: 60_000, timeoutMsg: "keeping it was not shown before signing" });
      await click("team-rule-sign");
    }
    await browser.waitUntil(async () => !(await (await byId("team-rule-ends.needed.remove_member")).isExisting()), { timeout: 300_000, timeoutMsg: "the agreement still says the day" });
    expect(await says("needed.remove_member")).toContain("Everyone with the role committee");
    expect(await visibleText()).not.toMatch(/owner|made_by|ask_again|one_in/i);
    await shot("club-rule-kept");
    await note("rule kept");
  });

  it("no screen showed wording the app must never show", async () => {
    if (problems.length) console.log("WORDING PROBLEMS:\n  " + [...new Set(problems)].join("\n  "));
    expect([...new Set(problems)]).toEqual([]);
  });
});
