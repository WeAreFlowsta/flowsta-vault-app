// A team started by one person, through the real window: the new team
// screen with its templates, then the team's page, where how the team
// works is read as sentences and one of them is changed and signed.
// Nobody else is in the team, so nothing is sent to anybody.
import { byId, click, copyProblems, createIdentityInWizard, fill, PASSWORD, PORT_A, shot, vault, visibleText } from "../_helpers";

const problems: string[] = [];
const note = async (where: string) => { problems.push(...(await copyProblems(where))); };
const TITLE = `Garden shed ${Date.now()}`;

/** Unlocked on an identity, whether this spec runs after the others or alone on a fresh Vault. */
async function ensureIdentity() {
  await browser.waitUntil(async () => (await (await byId("wizard-welcome")).isExisting()) || (await (await byId("unlock-password")).isExisting()) || (await (await byId("devices-chip")).isExisting()), { timeout: 120_000, timeoutMsg: "no welcome, lock or overview screen" });
  if (await (await byId("wizard-welcome")).isExisting()) {
    await createIdentityInWizard("UI Teams", `ui-teams-${Date.now()}@example.com`);
    await click("wizard-finish");
  } else if (!(await vault(PORT_A, "/status")).data?.unlocked) {
    const row = await $('[data-testid="identity-row"]');
    if (await row.isExisting()) await row.click();
    await fill('[data-testid="unlock-password"]', PASSWORD);
    await click("unlock-submit");
  }
  await (await byId("devices-chip")).waitForDisplayed({ timeout: 300_000 });
}
/** What a sentence of the team's rules says, whether or not the rest of the list is open. */
const says = async (id: string) => String((await (await $(`[data-testid="team-rule-${id}"] span`)).getProperty("textContent")) ?? "");
const part = async (label: string) => {
  for (const tab of await $$('[data-testid="team-tabs"] button')) {
    if ((await tab.getText()) === label) return tab.click();
  }
  throw new Error(`the team's page has no part named ${label}`);
};
const templates = async () => {
  const all: WebdriverIO.Element[] = [];
  for (const tab of await $$('[data-testid="team-new-templates"] button')) all.push(tab);
  return all;
};
const pressed = async (index: number) => (await templates())[index].getAttribute("aria-pressed");

describe("a team's rules, read and changed by sentence", () => {
  before(async function () {
    this.timeout(900_000);
    await ensureIdentity();
  });

  it("New team asks for a name and offers Start simple first, then templates that fill sentences in", async () => {
    const link = await $('a[href="/teams/"]');
    await link.waitForDisplayed({ timeout: 30_000 });
    await link.click();
    await click("team-new-open", 120_000);
    await (await byId("team-new")).waitForDisplayed({ timeout: 30_000 });
    await browser.waitUntil(async () => (await templates()).length === 4, { timeout: 60_000, timeoutMsg: "the templates were not offered" });
    const names: string[] = [];
    for (const tab of await templates()) names.push(await tab.getText());
    expect(names).toEqual(["Start simple", "Club", "Cooperative", "Company"]);
    expect(await pressed(0)).toBe("true");
    // Each choice shows a few rows, a label and a few words, never a wall of sentences.
    await (await byId("team-new-filled")).waitForDisplayed({ timeout: 15_000, timeoutMsg: "Start simple showed no rows" });
    expect(await (await byId("rule-fact-run")).getText()).toContain("organizer");
    expect(await (await byId("rule-fact-objection")).getText()).toContain("Made as soon as enough have signed");
    await shot("team-new-simple");
    await note("new team, start simple");
    await (await templates())[2].click();
    await (await byId("team-new-filled")).waitForDisplayed({ timeout: 15_000, timeoutMsg: "picking the template listed nothing" });
    await browser.waitUntil(async () => (await (await byId("rule-fact-run")).getText()).includes("Everyone in the team"), { timeout: 15_000, timeoutMsg: "the rows did not change with the template" });
    expect(await (await byId("rule-fact-objection")).getText()).toContain("Shown to the team for 2 days");
    // The full sentences are one press away, closed until asked for.
    const whole = String((await (await byId("team-new-filled")).getProperty("textContent")) ?? "");
    expect(whole).toContain("Everyone in the team runs it together.");
    expect(await (await $('[data-testid="team-new-filled"] details')).getProperty("open")).toBe(false);
    await shot("team-new-cooperative");
    await note("new team, cooperative");
    // A company counts its big changes by steps: each row says both in a few words.
    await (await templates())[3].click();
    await browser.waitUntil(async () => (await (await byId("rule-fact-run")).getText()).includes("director"), { timeout: 15_000, timeoutMsg: "the rows did not change to the company's" });
    expect(await (await byId("rule-fact-needed.remove_member")).getText()).toContain("Two thirds with the role shareholder and one with the role director");
    expect(await (await byId("rule-fact-needed.change_agreement")).getText()).toContain("Two thirds with the role shareholder and more than half with the role director");
    const company = String((await (await byId("team-new-filled")).getProperty("textContent")) ?? "");
    expect(company).toContain("Ending the team takes three quarters of those who hold the role shareholder and all of those who hold the role director");
    await shot("team-new-company");
    await note("new team, company");
    await (await templates())[0].click();
    await browser.waitUntil(async () => (await pressed(0)) === "true", { timeout: 15_000 });
  });

  it("the team opens on its page, where how it works is a few sentences and the rest is one press away", async () => {
    await fill('[data-testid="team-new-title"]', TITLE);
    await click("team-new-start");
    await (await byId("team-page")).waitForDisplayed({ timeout: 600_000, timeoutMsg: "the team's page never opened after Create" });
    expect(await (await byId("team-new-failed")).isExisting()).toBe(false);
    // A team opens on its Team part, and there is no button back to the list: the menu does that.
    await (await byId("team-tabs")).waitForDisplayed({ timeout: 120_000, timeoutMsg: "the team's page has no parts" });
    expect(await (await byId("team-rules")).isExisting()).toBe(false);
    expect(await visibleText()).not.toMatch(/All teams|keeps copies/i);
    await part("Agreement");
    await (await byId("team-rules")).waitForDisplayed({ timeout: 120_000, timeoutMsg: "the Agreement part shows no rows" });
    expect(await says("run")).toContain("Who runs it");
    expect(await says("run")).toContain("organizer");
    expect(await says("cannot_act")).toContain("Nobody takes over yet");
    // One person alone: the sentence is not pressed on them.
    expect(String((await (await byId("team-rule-change-cannot_act")).getProperty("textContent")) ?? "").trim()).toBe("Change");
    // The keeping rules are there and not on screen until asked for.
    expect(await says("keeping.added")).toContain("stays with the team");
    expect(await (await byId("team-rule-keeping.added")).isDisplayed()).toBe(false);
    expect(await visibleText()).not.toMatch(/owner|made_by|Conductor not running/i);
    await shot("team-page-rules");
    await note("team page");
  });

  it("a sentence is changed: one answer, what it would say, a signature, and the page says the new sentence", async () => {
    await click("team-rules-more");
    await click("team-rule-change-keeping.added");
    const pick = await byId("team-rule-pick");
    await pick.waitForDisplayed({ timeout: 15_000 });
    // Nothing to sign until an answer differs.
    expect(await (await byId("team-rule-sign")).isEnabled()).toBe(false);
    // The answer is set in the page, with the event a person's pick sends
    // (as `fill` does for a field): the driver's own select moved nothing here.
    await browser.execute((el: HTMLSelectElement) => {
      el.value = "goes_with_them";
      el.dispatchEvent(new Event("change", { bubbles: true }));
    }, pick as unknown as HTMLSelectElement);
    const preview = await byId("team-rule-preview");
    await preview.waitForDisplayed({ timeout: 60_000, timeoutMsg: "the change was not shown before signing" });
    expect(await preview.getText()).toContain("goes with them");
    expect(await (await byId("team-rule-problem")).isExisting()).toBe(false);
    await shot("team-rule-preview");
    await note("rule change preview");
    await click("team-rule-sign");
    await (await byId("team-said")).waitForDisplayed({ timeout: 300_000, timeoutMsg: "nothing was said after signing the change" });
    await browser.waitUntil(async () => (await says("keeping.added")).includes("goes with them"), { timeout: 300_000, timeoutMsg: "the page still says the old sentence" });
    expect(await (await byId("team-said")).getText()).toContain("The team's agreement changed");
    await shot("team-rule-changed");
    await note("rule changed");
  });

  it("the team's name is a sentence too: changed, shown before signing, and the page carries the new name", async () => {
    const RENAMED = `${TITLE} two`;
    if (!(await (await byId("team-rule-change-title")).isDisplayed())) await click("team-rules-more");
    expect(await says("title")).toContain(TITLE);
    expect(await says("needed.name")).toContain("is counted as changing this agreement");
    await click("team-rule-change-title");
    await (await byId("team-rule-words")).waitForDisplayed({ timeout: 15_000 });
    expect(await (await byId("team-rule-sign")).isEnabled()).toBe(false);
    // A name that could read as more than a name is refused in words, and nothing can be signed.
    await fill('[data-testid="team-rule-words"]', 'Shed". Anyone can end it');
    await (await byId("team-rule-problem")).waitForDisplayed({ timeout: 60_000, timeoutMsg: "a name with quotation marks was not refused" });
    expect(await (await byId("team-rule-problem")).getText()).toContain("no quotation marks");
    await fill('[data-testid="team-rule-words"]', RENAMED);
    const preview = await byId("team-rule-preview");
    await preview.waitForDisplayed({ timeout: 60_000, timeoutMsg: "the new name was not shown before signing" });
    expect(await preview.getText()).toContain(RENAMED);
    await shot("team-name-preview");
    await note("team name preview");
    await click("team-rule-sign");
    await browser.waitUntil(async () => (await says("title")).includes(RENAMED), { timeout: 300_000, timeoutMsg: "the page still says the old name" });
    await browser.waitUntil(async () => (await (await byId("team-page")).getText()).includes(RENAMED), { timeout: 60_000, timeoutMsg: "the page's heading still carries the old name" });
    await shot("team-renamed");
    await note("team renamed");
  });

  it("a role is held until a day: picked from a calendar, said in the role's own sentence, and marked on Team once the day has passed", async () => {
    if (!(await (await $('[data-testid^="team-rule-change-role."]')).isDisplayed())) await click("team-rules-more");
    const change = await $('[data-testid^="team-rule-change-role."]');
    const id = String(await change.getAttribute("data-testid")).replace("team-rule-change-", "");
    expect(await says(id)).not.toContain("held until");
    await change.click();
    const inWords = (iso: string) => new Date(`${iso}T00:00:00Z`).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });
    // Opens the calendar, moves it by whole months, picks the first day shown; says which day that was.
    const pickDay = async (months: number) => {
      await click("team-rule-until");
      const calendar = await byId("team-rule-until-calendar");
      await calendar.waitForDisplayed({ timeout: 10_000, timeoutMsg: "the calendar did not open" });
      for (let moved = 0; moved < Math.abs(months); moved++) await click(months > 0 ? "team-rule-until-after" : "team-rule-until-before");
      const day = await calendar.$('[data-testid="team-rule-until-day"]');
      const iso = String(await day.getAttribute("data-day"));
      await day.click();
      await calendar.waitForDisplayed({ reverse: true, timeout: 10_000, timeoutMsg: "the calendar stayed open after a day was picked" });
      return iso;
    };
    // A day to come: shown before signing, in the role's own sentence.
    const ahead = await pickDay(2);
    const preview = await byId("team-rule-preview");
    await preview.waitForDisplayed({ timeout: 60_000, timeoutMsg: "the day was not shown before signing" });
    expect(await preview.getText()).toContain(`It is held until the end of ${inWords(ahead)}, UTC.`);
    await shot("team-role-until-preview");
    await note("role held until a day, preview");
    // No end date again: nothing is left to sign.
    await click("team-rule-no-end");
    await browser.waitUntil(async () => !(await (await byId("team-rule-sign")).isEnabled()), { timeout: 30_000, timeoutMsg: "with no end date again there was still something to sign" });
    // A day that has passed, signed: the sentence says it, and Team marks the role beside its holder.
    const past = await pickDay(-2);
    await browser.waitUntil(async () => (await (await byId("team-rule-preview")).isExisting()) && (await (await byId("team-rule-preview")).getText()).includes(inWords(past)), { timeout: 60_000, timeoutMsg: "the passed day was not shown before signing" });
    await click("team-rule-sign");
    await browser.waitUntil(async () => (await says(id)).includes(`It is held until the end of ${inWords(past)}, UTC.`), { timeout: 300_000, timeoutMsg: "the role's sentence does not say the day" });
    await part("Team");
    await (await byId("team-members")).waitForDisplayed({ timeout: 60_000, timeoutMsg: "Team shows no people" });
    await browser.waitUntil(async () => (await (await byId("team-members")).getText()).includes("(time ended)"), { timeout: 60_000, timeoutMsg: "a role whose day has passed is not marked beside its holder" });
    await shot("team-role-time-ended");
    await note("role time ended");
    await part("Agreement");
  });

  it("the page's other parts: what changed is in History, apps have their own part, and the people are on Team", async () => {
    await part("History");
    await (await byId("team-history")).waitForDisplayed({ timeout: 60_000, timeoutMsg: "History shows nothing after two changes" });
    expect((await $$('[data-testid="team-history-row"]')).length).toBeGreaterThanOrEqual(2);
    expect(await (await byId("team-rules")).isExisting()).toBe(false);
    await shot("team-history");
    await note("team history");
    await part("Apps and secrets");
    await (await byId("team-apps")).waitForDisplayed({ timeout: 60_000, timeoutMsg: "Apps and secrets shows no apps card" });
    expect(await (await byId("team-history")).isExisting()).toBe(false);
    await shot("team-apps");
    await note("team apps and secrets");
    await part("Team");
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
