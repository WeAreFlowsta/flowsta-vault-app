// The rules a team can add to its agreement, changed one by one through
// the real window by a club of one: when the team ends by itself, notice
// before a removal and before leaving, who settles a tie, and how many
// people a role needs. Each is shown before it is signed, and read back
// from the agreement after. Nobody else is in the club, so nothing is
// sent to anybody.
import { byId, chooseIdentity, chip, click, copyProblems, createIdentityInWizard, fill, PASSWORD, pick, PORT_A, shot, vault, visibleText } from "../_helpers";

const problems: string[] = [];
const note = async (where: string) => { problems.push(...(await copyProblems(where))); };
const TITLE = `Lake rowers ${Date.now()}`;

async function ensureIdentity() {
  await browser.waitUntil(async () => (await (await byId("wizard-welcome")).isExisting()) || (await (await byId("unlock-password")).isExisting()) || (await (await byId("menu-status")).isExisting()), { timeout: 120_000, timeoutMsg: "no welcome, lock or overview screen" });
  if (await (await byId("wizard-welcome")).isExisting()) {
    await createIdentityInWizard("UI Blocks", `ui-blocks-${Date.now()}@example.com`);
    await click("wizard-finish");
  } else if (!(await vault(PORT_A, "/status")).data?.unlocked) {
    await chooseIdentity();
    await fill('[data-testid="unlock-password"]', PASSWORD);
    await click("unlock-submit");
  }
  await chip(300_000);
}
const text = async (id: string) => String((await (await byId(id)).getProperty("textContent")) ?? "");
const part = async (label: string) => {
  // The page may still be on its way back from another one.
  await browser.waitUntil(async () => {
    for (const tab of await $$('[data-testid="team-tabs"] button')) {
      if ((await tab.getText()) !== label) continue;
      await tab.click();
      return true;
    }
    return false;
  }, { timeout: 15_000, timeoutMsg: `the team's page has no part named ${label}` });
};
/** Opens a rule to change it: the first few are on the page, the rest under "Show everything". */
const change = async (rule: string) => {
  await part("How it works");
  // Looked up afresh each time: a change that was just signed draws the page again.
  await browser.waitUntil(async () => (await byId("team-rules")).isDisplayed().catch(() => false), { timeout: 120_000, timeoutMsg: "How it works shows no rules" });
  const button = `team-rule-change-${rule}`;
  if (!(await (await byId(button)).isDisplayed())) await click("team-rules-more");
  await click(button);
};
const type = (id: string, value: string) => fill(`[data-testid="${id}"]`, value);
/** Waits for the change to be shown with these words, or says what the page gave instead. */
const shown = async (words: string) => {
  await browser
    .waitUntil(async () => (await (await byId("team-rule-preview")).isExisting()) && (await text("team-rule-preview")).includes(words), { timeout: 60_000 })
    .catch(async () => {
      const [problem, preview] = [await byId("team-rule-problem"), await byId("team-rule-preview")];
      const instead = (await problem.isExisting()) ? await problem.getText() : (await preview.isExisting()) ? await preview.getText() : "nothing";
      throw new Error(`"${words}" was not shown before signing; the page showed: ${instead}`);
    });
};
/** Signs the open change, and waits until the rule's row reads this way. */
const signed = async (rule: string, words: string) => {
  await click("team-rule-sign");
  await browser.waitUntil(async () => {
    const row = await byId(`team-rule-${rule}`);
    return !(await (await byId("team-rule-sign")).isExisting()) && (await row.isExisting()) && (await text(`team-rule-${rule}`)).includes(words);
  }, { timeout: 300_000, timeoutMsg: `the agreement does not read "${words}" after signing` });
};

describe("the rules a team can add: an end of its own, notice, a tie, and places in a role", () => {
  before(async function () {
    this.timeout(900_000);
    await ensureIdentity();
  });

  it("a club is started from its name", async () => {
    const link = await $('a[href="/teams/"]');
    await link.waitForDisplayed({ timeout: 30_000 });
    await link.click();
    await click("team-new-open", 120_000);
    await (await byId("team-new")).waitForDisplayed({ timeout: 30_000 });
    await browser.waitUntil(async () => (await $$('[data-testid="team-new-templates"] button')).length === 4, { timeout: 60_000, timeoutMsg: "the templates were not offered" });
    await (await $$('[data-testid="team-new-templates"] button'))[1].click();
    await browser.waitUntil(async () => (await text("rule-fact-run")).includes("committee"), { timeout: 15_000, timeoutMsg: "the rows did not change to the club's" });
    await fill('[data-testid="team-new-title"]', TITLE);
    await click("team-new-start");
    // What the window shows while the team is made, each time it changes: a
    // Create that ends anywhere but on the team's page is the finding.
    const seen: string[] = [];
    const from = Date.now();
    await browser
      .waitUntil(async () => {
        const now = await browser.execute(() => {
          const has = (id: string) => !!document.querySelector(`[data-testid="${id}"]`);
          return `${location.pathname} loaded ${new Date(performance.timeOrigin).toISOString().slice(11, 19)}${has("team-new") ? " form" : ""}${has("team-new-starting") ? " starting" : ""}${has("team-new-failed") ? " failed" : ""}${has("team-page") ? " team" : ""}`;
        });
        if (!seen.at(-1)?.endsWith(now)) seen.push(`${Math.round((Date.now() - from) / 1000)} s: ${now}`);
        return now.endsWith(" team") || (!now.startsWith("/teams/") && Date.now() - from > 120_000);
      }, { timeout: 600_000, interval: 500 })
      .catch(() => undefined);
    console.log("CREATE: " + seen.join(" | "));
    if (!(await (await byId("team-page")).isDisplayed())) throw new Error(`the club's page never opened after Create: ${seen.join(" | ")}`);
  });

  it("the team ends with too few people: shown before signing, then said on the People part", async () => {
    await change("team_ends");
    await pick("team-rule-pick", "people");
    await type("team-rule-people", "3");
    await type("team-rule-days", "10");
    await shown("fewer than 3 people for 10 days");
    await shot("blocks-ends-preview");
    await note("team ends, preview");
    await signed("team_ends", "With fewer than 3 people");
    await part("People");
    await (await byId("team-ends-soon")).waitForDisplayed({ timeout: 120_000, timeoutMsg: "a club of one, below 3 people, does not say it ends by itself" });
    expect(await text("team-ends-soon")).toContain("The team has fewer than 3 people.");
    await shot("blocks-ends");
    await note("team ends");
  });

  it("taken out again, the team no longer says it ends", async () => {
    await change("team_ends");
    await pick("team-rule-pick", "none");
    await shown("The team goes on until the people who can end it do.");
    // Off the short list, so its row is under "Show everything"; the page
    // is drawn anew for the new version, so wait for that before leaving.
    await click("team-rule-sign");
    await browser.waitUntil(async () => {
      const row = await byId("team-rule-team_ends");
      return !(await (await byId("team-rule-sign")).isExisting()) && (await row.isExisting()) && (await text("team-rule-team_ends")).includes("The team goes on until");
    }, { timeout: 300_000, timeoutMsg: "the agreement still says the team ends by itself" });
    await part("People");
    await (await byId("team-ends-soon")).waitForDisplayed({ reverse: true, timeout: 300_000, timeoutMsg: "the team still says it ends by itself" });
  });

  it("a removal is shown to the team first", async () => {
    await change("removal_notice");
    await pick("team-rule-pick", "days");
    await type("team-rule-days", "5");
    await shown("shown to the team with the reason for 5 days");
    await signed("removal_notice", "Shown to the team for 5 days");
    await shot("blocks-removal-notice");
    await note("removal notice");
  });

  it("notice before leaving: a number that does not read cannot be signed", async () => {
    await change("leave_notice");
    await pick("team-rule-pick", "everyone");
    await type("team-rule-days", "soon");
    await browser.waitUntil(async () => !(await (await byId("team-rule-sign")).isEnabled()), { timeout: 15_000, timeoutMsg: "days that are no number could be signed" });
    await type("team-rule-days", "7");
    await shown("A person says they will leave 7 days before they do.");
    await shot("blocks-leave-notice-preview");
    await signed("leave_notice", "7 days of notice");
    await note("notice before leaving");
  });

  it("someone in the team settles a tie", async () => {
    await change("tie_breaker");
    await pick("team-rule-pick", "named");
    await type("team-rule-days", "4");
    await shown("exactly half have signed it 4 days after it was shown to the team");
    // The one making the change can be named, as anyone in the team can.
    expect(await text("team-rule-preview")).toContain("That is you.");
    await shot("blocks-tie-preview");
    await note("tie, preview");
    await signed("tie_breaker", "Settled by one person after 4 days");
  });

  it("a role needs people: the People part says how many more", async () => {
    await change("role.member");
    await type("team-rule-least", "2");
    await type("team-rule-most", "5");
    await shown("The team needs at least 2 in it. It has room for 5.");
    await shot("blocks-seats-preview");
    await signed("role.member", "It has room for 5.");
    await part("People");
    await (await byId("team-short")).waitForDisplayed({ timeout: 120_000, timeoutMsg: "a role with nobody in it that needs 2 is not said to be short" });
    expect(await text("team-short")).toContain("The role member needs 2 more people.");
    expect(await visibleText()).not.toMatch(/made_by|team_ends|leave_notice|tie_breaker|removal_notice/i);
    await shot("blocks-short");
    await note("a role is short");
  });

  it("the club says who can be a member, in its own words", async () => {
    await change("who_can_be");
    await type("team-rule-words", 'People who "row"');
    await browser.waitUntil(async () => (await (await byId("team-rule-problem")).isExisting()) && (await text("team-rule-problem")).includes("no quotation marks"), { timeout: 60_000, timeoutMsg: "quotation marks were not refused in words" });
    expect(await (await byId("team-rule-sign")).isEnabled()).toBe(false);
    await type("team-rule-words", "People who row on the lake");
    await type("team-rule-months", "12");
    await shown("The team looks at who meets this again every year.");
    await shot("blocks-who-preview");
    await signed("who_can_be", "People who row on the lake (looked at again every year)");
    await note("who can be a member");
    await part("People");
    await click("team-invite-open");
    await (await byId("team-invite")).waitForDisplayed({ timeout: 30_000 });
    expect(await text("team-invite-who-can-be")).toContain("People who row on the lake");
    await shot("blocks-who-invite");
    await click("team-invite-back");
  });

  it("the club makes a role of its own, calls it something else, and takes it away", async () => {
    await part("How it works");
    if (!(await (await byId("team-rule-role-add")).isDisplayed())) await click("team-rules-more");
    await click("team-rule-role-add");
    await type("team-rule-role-name", "Boat keeper");
    await click("team-rule-power-sign");
    await shown("Whoever holds the role boat keeper can read what the team shares, add to it and sign for the team.");
    await shot("blocks-role-new");
    await note("a new role");
    await signed("role.boat_keeper", "sign for the team");

    // More than anyone who removes people can do: refused before it is signed.
    await change("role.boat_keeper");
    await click("team-rule-powers-more");
    await click("team-rule-power-delete");
    await browser.waitUntil(async () => (await (await byId("team-rule-problem")).isExisting()) && (await text("team-rule-problem")).includes("nobody could remove someone"), { timeout: 60_000, timeoutMsg: "a role beyond removal was not refused in words" });
    expect(await (await byId("team-rule-sign")).isEnabled()).toBe(false);
    await shot("blocks-role-refused");
    await click("team-rule-power-delete");
    await type("team-rule-role-name", "Boat house");
    await shown("The version before called this role boat keeper.");
    await signed("role.boat_house", "sign for the team");
    expect(await (await byId("team-rule-role.boat_keeper")).isExisting()).toBe(false);

    await change("role.boat_house");
    await click("team-rule-role-gone");
    await browser.waitUntil(async () => (await (await byId("team-rule-preview")).isExisting()) && (await text("team-rule-preview")).includes("It would no longer say"), { timeout: 60_000, timeoutMsg: "taking the role away was not shown before signing" });
    await shot("blocks-role-gone");
    await click("team-rule-sign");
    await browser.waitUntil(async () => !(await (await byId("team-rule-sign")).isExisting()) && !(await (await byId("team-rule-role.boat_house")).isExisting()), { timeout: 300_000, timeoutMsg: "the role is still there after it was taken away" });
    await note("a role taken away");
  });

  it("no screen showed wording the app must never show", async () => {
    if (problems.length) console.log("WORDING PROBLEMS:\n  " + [...new Set(problems)].join("\n  "));
    expect([...new Set(problems)]).toEqual([]);
  });
});
