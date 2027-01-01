// What changes later, on the page of a team of one: a change that waits
// for something to happen, written on the page as it is from then on,
// signed with the rest, seen in the page and the diagram, and then made by
// saying that it happened. And one that is asked about first, with words.
// Nobody else is in the team, so nothing is sent to anybody.
import { byId, chooseIdentity, chip, click, copyProblems, createIdentityInWizard, fill, PASSWORD, pick, PORT_A, shot, vault } from "../_helpers";
import { addLater, blockSays, change, done, how, inside, look, openBlock, outside, reads, reviewed, settled, sign, startWith, text, there, type, wrong } from "../_team-page";

const problems: string[] = [];
const note = async (where: string) => { problems.push(...(await copyProblems(where))); };
const TITLE = `Harbor tools ${Date.now()}`;
// Managers and staff are all the roles there are, so a block both are picked in says this.
const EVERYONE = "any one person in the team";

async function ensureIdentity() {
  await browser.waitUntil(async () => (await (await byId("wizard-welcome")).isExisting()) || (await (await byId("unlock-password")).isExisting()) || (await (await byId("menu-status")).isExisting()), { timeout: 120_000, timeoutMsg: "no welcome, lock or overview screen" });
  if (await (await byId("wizard-welcome")).isExisting()) {
    await createIdentityInWizard("UI Later", `ui-later-${Date.now()}@example.com`);
    await click("wizard-finish");
  } else if (!(await vault(PORT_A, "/status")).data?.unlocked) {
    await chooseIdentity();
    await fill('[data-testid="unlock-password"]', PASSWORD);
    await click("unlock-submit");
  }
  await chip(300_000);
}
const gone = (name: string) => browser.waitUntil(async () => (await blockSays(name)) === "", { timeout: 300_000, timeoutMsg: `the block ${name} is still on the page` });

describe("what changes later in a team", () => {
  before(async function () {
    this.timeout(900_000);
    await ensureIdentity();
  });

  it("a company is started", async () => {
    const link = await $('a[href="/teams/"]');
    await link.waitForDisplayed({ timeout: 30_000 });
    await link.click();
    await startWith("company", "Just its people for now");
    await fill('[data-testid="team-new-title"]', TITLE);
    await click("team-new-start");
    await (await byId("team-tabs")).waitForDisplayed({ timeout: 600_000, timeoutMsg: "the team's page never opened after Start" });
  });

  it("a change that comes later says what is missing, and is written on the page from then on", async () => {
    await change();
    await addLater("own");
    await settled();
    await wrong("Say what has to happen.");
    await type("team-block-event", "we open a second shop");
    await settled();
    await wrong("Say what changes then.");
    await shot("later-empty");
    await note("a change that comes later, nothing in it");
    await inside();
    expect(await text("team-page-inside-count")).toContain("Nothing changes yet");
    expect(await there("team-page-fixed")).toBe(true);
    await openBlock("add_member");
    await click("team-block-of-staff");
    await settled("team-page-inside");
    expect(await text("team-page-inside-count")).toContain("1 block changes then");
    await done();
    await shot("later-inside");
    await note("the page from then on");
    await outside();
    expect(await text("team-block-changes")).toContain("Letting someone in");
    await shot("later-fields");
    await note("a change that comes later, its fields");
    await done();
    await shot("later-page");
    await look("When this has happened: \u201cwe open a second shop\u201d", "From then on:", "these rules change");
    await shot("later-look");
    await note("a change that comes later, looked over");
    await sign();
    await reads("later.step_1", "we open a second shop");
    expect(await blockSays("add_member")).not.toContain(EVERYONE);
  });

  it("it can be seen from then on, as a page and as a diagram", async () => {
    await how();
    await shot("later-read");
    await note("what changes later, read");
    await click("team-page-step-see");
    await (await byId("team-page-then")).waitForDisplayed({ timeout: 15_000 });
    await reads("add_member", EVERYONE);
    await shot("later-then");
    await note("the page from then on, read");
    await click("team-page-then-back");
    await reads("later.step_1", "we open a second shop");
    await (await $$('[data-testid="team-page-view"] button'))[1].click();
    await click("team-diagram-when-1");
    await browser.waitUntil(async () => (await text("team-diagram")).includes("Changed"), { timeout: 15_000, timeoutMsg: "the diagram from then on marks nothing as changed" });
    await shot("later-diagram");
    await note("the diagram from then on");
    await click("team-diagram-when-0");
    await browser.waitUntil(async () => !(await text("team-diagram")).includes("Changed"), { timeout: 15_000, timeoutMsg: "the diagram as it is now marks something as changed" });
    await (await $$('[data-testid="team-page-view"] button'))[0].click();
  });

  it("saying that it happened makes the change, and it is gone from what is still to come", async () => {
    await how();
    await click("team-page-step-happened");
    await shot("later-sure");
    await click("team-page-step-yes");
    await reads("add_member", EVERYONE);
    await gone("later.step_1");
    expect(await there("team-later")).toBe(false);
    await shot("later-came");
    await note("the page once it came");
  });

  it("one that gives the rules to others waits for people to be there", async () => {
    await change();
    await addLater("people");
    await wrong("Say how many people");
    await type("team-block-people", "50");
    await inside();
    await openBlock("change_agreement");
    await click("team-block-of-staff");
    await click("team-block-of-manager");
    await settled("team-page-inside");
    await outside();
    expect(await (await byId("team-block-first")).getValue()).toBe("5");
    await shot("later-first");
    await note("a change that gives the rules to others");
    await click("team-page-remove");
    await settled();
    expect(await (await byId("team-page-look")).isEnabled()).toBe(false);
  });

  it("one that is asked about is written out when it happened, with its words, and signed then", async () => {
    await addLater("revenue");
    await type("team-block-event", "$1,000,000");
    await pick("team-block-then", "ask");
    await inside();
    await (await $$('[data-testid="team-page-tabs"] button'))[1].click();
    await click("team-page-add-words");
    await type("team-block-heading", "Profit");
    await type("team-block-text", "We share a tenth of the profit.");
    await outside();
    await done();
    await look("yearly revenue passes $1,000,000", "We share a tenth of the profit.", "Not part of the agreement yet");
    await shot("later-asks-look");
    await note("a change that is asked about, looked over");
    await sign();
    await reads("later.step_1", "We share a tenth of the profit.");
    await click("team-page-step-happened");
    await click("team-page-step-yes");
    await (await byId("team-page-step-write")).waitForDisplayed({ timeout: 300_000, timeoutMsg: "nobody is asked to make the change once it happened" });
    await shot("later-due");
    await note("a change that waits for an answer");
    await click("team-page-step-write");
    await reviewed("We share a tenth of the profit.");
    await shot("later-due-look");
    await sign();
    await gone("later.step_1");
    await reads("words", "We share a tenth of the profit.");
    await shot("later-due-made");
  });

  it("no screen showed wording the app must never show", () => {
    expect(problems).toEqual([]);
  });
});
