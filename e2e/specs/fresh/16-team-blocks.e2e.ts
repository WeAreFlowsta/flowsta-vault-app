// The rules a team can add to its agreement, changed one by one through
// the real window by a club of one: when the team ends by itself, notice
// before a removal and before leaving, who settles a tie, and how many
// people a role needs. Each is shown before it is signed, and read back
// from the agreement after. Nobody else is in the club, so nothing is
// sent to anybody.
import { byId, chooseIdentity, chip, click, copyProblems, createIdentityInWizard, fill, PASSWORD, pick, PORT_A, shot, vault, visibleText } from "../_helpers";
import { blockSays, change, done, look, openBlock, part, reads, settled, sign, startWith, text, there, type, wrong } from "../_team-page";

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
describe("the rules a team can add: an end of its own, notice, a tie, and places in a role", () => {
  before(async function () {
    this.timeout(900_000);
    await ensureIdentity();
  });

  it("a club is started from its name", async () => {
    const link = await $('a[href="/teams/"]');
    await link.waitForDisplayed({ timeout: 30_000 });
    await link.click();
    await startWith("club", "A committee looks after it");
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
    await change();
    await openBlock("end_team");
    await pick("team-block-ends", "people");
    // Where a number goes missing, this says after which step.
    const held = async () => `${await (await byId("team-block-ends-people")).getValue()}/${await (await byId("team-block-ends-days")).getValue()} says "${await text("team-page-says")}" settled ${await (await byId("team-page-edit")).getAttribute("data-settled")}`;
    const steps = [`picked ${await held()}`];
    await type("team-block-ends-people", "3");
    steps.push(`people ${await held()}`);
    await type("team-block-ends-days", "10");
    steps.push(`days ${await held()}`);
    await settled();
    steps.push(`read ${await held()}`);
    console.log(`ENDS: ${steps.join(" | ")}`);
    await look("fewer than 3 people for 10 days");
    await shot("blocks-ends-preview");
    await note("team ends, looked over");
    await sign();
    await reads("end_team", "fewer than 3 people for 10 days");
    await part("People");
    await (await byId("team-ends-soon")).waitForDisplayed({ timeout: 120_000, timeoutMsg: "a club of one, below 3 people, does not say it ends by itself" });
    expect(await text("team-ends-soon")).toContain("The team has fewer than 3 people.");
    await shot("blocks-ends");
    await note("team ends");
  });

  it("taken out again, the block is gone and the team no longer says it ends", async () => {
    await change();
    await openBlock("end_team");
    await click("team-page-remove");
    await look("The team goes on until the people who can end it do.");
    await sign();
    expect(await blockSays("end_team")).toBe("");
    await part("People");
    await (await byId("team-ends-soon")).waitForDisplayed({ reverse: true, timeout: 300_000, timeoutMsg: "the team still says it ends by itself" });
  });

  it("notice before a removal, before leaving, and who settles a tie: three blocks, one signature", async () => {
    await change();
    await openBlock("remove_member");
    await pick("team-block-notice", "days");
    await type("team-block-notice-days", "5");
    await openBlock("keeping");
    // A number that does not read can't be looked over.
    await type("team-block-notice", "soon");
    await browser.waitUntil(async () => !(await (await byId("team-page-look")).isEnabled()), { timeout: 15_000, timeoutMsg: "days that are no number could be looked over" });
    await type("team-block-notice", "7");
    await openBlock("tie_breaker");
    const mine = (await vault(PORT_A, "/status")).data?.did ?? "";
    const choices = await $$('[data-testid^="team-block-who-did:"]');
    if (await choices.length) await choices[0].click();
    else {
      await click("team-block-who");
      await (await $('[data-testid="team-block-who-choice"][data-value^="did:"]')).click();
    }
    await type("team-block-days", "4");
    await look("shown to the team with the reason for 5 days", "7 days before they do", "exactly half have signed it 4 days after it was shown to the team");
    // The one making the change can be named, as anyone in the team can; never as a key.
    const shown = await text("team-page-review");
    expect(shown).not.toMatch(/did:key|z6Mk/);
    if (mine) expect(shown).not.toContain(mine);
    expect(await text("team-changed-lines")).toMatch(/would settle a tie/);
    await shot("blocks-three-preview");
    await note("three blocks, looked over");
    await sign();
    await reads("remove_member", "for 5 days");
    await reads("keeping", "7 days before they do");
    await reads("tie_breaker", "4 days");
    await note("three blocks, signed");
  });

  it("a role needs people: the People part says how many more", async () => {
    await change();
    await openBlock("role.member");
    await type("team-block-least", "2");
    await type("team-block-most", "5");
    await look("The team needs at least 2 in it. It has room for 5.");
    await shot("blocks-seats-preview");
    await sign();
    await reads("role.member", "There are 2 to 5.");
    await part("People");
    await (await byId("team-short")).waitForDisplayed({ timeout: 120_000, timeoutMsg: "a role with nobody in it that needs 2 is not said to be short" });
    expect(await text("team-short")).toContain("The role member needs 2 more people.");
    expect(await visibleText()).not.toMatch(/made_by|team_ends|leave_notice|tie_breaker|removal_notice/i);
    await shot("blocks-short");
    await note("a role is short");
  });

  it("the club says who can be a member, in its own words", async () => {
    await change();
    await click("team-page-add-who_can_be");
    await type("team-block-who", 'People who "row"');
    await wrong("no quotation marks");
    await type("team-block-who", "People who row on the lake");
    await type("team-block-months", "12");
    await look("People who row on the lake", "The team looks at who meets this again every year.");
    await shot("blocks-who-preview");
    await sign();
    await reads("who_can_be", "People who row on the lake");
    await note("who can be a member");
    await part("People");
    await click("team-invite-open");
    await (await byId("team-invite")).waitForDisplayed({ timeout: 30_000 });
    expect(await text("team-invite-who-can-be")).toContain("People who row on the lake");
    await shot("blocks-who-invite");
    await click("team-invite-back");
  });

  it("the club makes a role of its own, calls it something else, and takes it away", async () => {
    await change();
    await click("team-page-add-role");
    await type("team-block-name", "Boat keeper");
    await type("team-block-about", "Looks after the boats.");
    await done();
    // The boat keeper alone signs: then nobody else could ever make someone the first.
    await openBlock("sign");
    await pick("team-block-needed-0", "1");
    const pill = async (name: string) => {
      for (const one of await $$('[data-testid="team-block-of"] button')) if ((await one.getText()) === name) return one.click();
      throw new Error(`no role named ${name} to pick`);
    };
    await pill("Boat keeper");
    await pill("Committee");
    await wrong("where boat keeper decides");
    await shot("blocks-role-refused");
    await note("a role nobody could give");
    await pill("Committee");
    await look("Boat keeper", "Looks after the boats.");
    await shot("blocks-role-new");
    await note("a new role");
    await sign();
    await reads("role.boat_keeper", "Looks after the boats.");
    await reads("sign", "boat keeper");

    await change();
    await openBlock("role.boat_keeper");
    await type("team-block-name", "Boat house");
    await look("The version before called this role boat keeper.");
    await sign();
    await reads("role.boat_house", "Boat house");
    await reads("sign", "boat house");
    expect(await blockSays("role.boat_keeper")).toBe("");

    // Taken away, it is in no decision any more.
    await change();
    await openBlock("role.boat_house");
    await click("team-page-remove");
    await look();
    await shot("blocks-role-gone");
    await sign();
    expect(await blockSays("role.boat_house")).toBe("");
    expect(await blockSays("sign")).not.toMatch(/boat/i);
    expect(await there("team-page-failed")).toBe(false);
    await note("a role taken away");
  });

  it("no screen showed wording the app must never show", async () => {
    if (problems.length) console.log("WORDING PROBLEMS:\n  " + [...new Set(problems)].join("\n  "));
    expect([...new Set(problems)]).toEqual([]);
  });
});
