// A team someone left, read in the window of the one who left: what stays
// and what comes off is said before they leave, the page then says what it
// waits for, the other person's Vault confirms it, and "Remove now" ends
// the wait. The other person is a second copy of the test build, driven
// through its port; no app is connected, so only the Vault's own part is here.
import { byId, click, copyProblems, fill, PORT_A, PORT_B, shot, stopSecondDevice } from "../_helpers";
import { ag, startTeam, teamOn, text, there, two, twoPeople, until } from "../_two-people";

const problems: string[] = [];
const note = async (where: string) => { problems.push(...(await copyProblems(where))); };
const TITLE = `Workshop ${Date.now()}`;
const asked = async (port: number, body: Record<string, unknown>) => {
  const r = await ag(port, body);
  if (!r.ok) throw new Error(`the Vault on ${port} refused ${body.do}: ${r.why}`);
  return r.data;
};
const leftOn = async (port: number) => (await teamOn(port))?.left;

describe("a team someone left", () => {
  before(async function () {
    this.timeout(1_200_000);
    await twoPeople("Workshop");
  });
  after(() => stopSecondDevice());

  it("a company is started, and the other person joins and runs it too", async () => {
    await startTeam("company", "Just its people for now", TITLE);
    await click("team-invite-open", 300_000);
    await fill('[data-testid="team-invite-who"]', two.other);
    await click("team-invite-add-one");
    await click("team-invite-send", 60_000);
    let proposal = "";
    await until("the invite reaches the other person", async () => {
      proposal = ((await ag(PORT_B, { do: "team-invites" })).data ?? []).find((i: any) => i.team === two.team && !i.problem)?.proposal ?? "";
      return !!proposal;
    });
    await asked(PORT_B, { do: "team-accept", proposal });
    const other = async (port: number) => (await teamOn(port))?.people?.find((p: any) => p.did === two.other);
    await until("the other person is in the team on both", async () => (await teamOn(PORT_B))?.in_team && (await other(PORT_A)), 900);
    await asked(PORT_A, { do: "team-change", team: two.team, change: { act: "give_role", member: two.other, role: "manager" } });
    await until("they run it too, on both", async () => (await other(PORT_A))?.roles?.includes("manager") && (await other(PORT_B))?.roles?.includes("manager"), 900);
  });

  it("before leaving, it is said what stays with the team and what comes off", async () => {
    await click("team-more");
    await click("team-leave-open");
    await (await byId("team-leave-ask")).waitForDisplayed({ timeout: 15_000 });
    const says = await text("team-leave-ask");
    for (const one of ["You take", "Nothing of the team\u2019s.", "Stays with the team", "Comes off your devices", "What others shared with you", "someone has to invite you again"]) expect(says).toContain(one);
    expect(says).not.toContain("last person");
    await shot("left-before");
    await note("before leaving");
  });

  it("once they left, the page says so and what it waits for", async () => {
    await click("team-leave");
    // Leaving goes back to Teams, where the team is under Past teams from then on.
    await (await byId("teams-past")).waitForDisplayed({ timeout: 300_000, timeoutMsg: "the team is not among the past teams once they left" });
    expect(await text("teams-past")).toMatch(/You left Workshop \d+ on /);
    await shot("left-back-on-teams");
    await (await $('[data-testid="teams-past"] [data-testid="team-row"]')).click();
    await (await byId("past-team")).waitForDisplayed({ timeout: 60_000, timeoutMsg: "the page of a team someone left never showed" });
    expect(await text("team-line")).toMatch(/^You left Workshop \d+ on /);
    expect(await text("past-boxes")).toContain("You keep");
    await browser.waitUntil(async () => (await text("past-wait")).includes("Nothing comes off until the Vault of someone there confirms it."), { timeout: 60_000, timeoutMsg: `the page does not say what it waits for: ${await text("past-wait")}` });
    // It was said here, so there is nothing to say no to.
    expect(await there("past-keep")).toBe(false);
    await shot("left-waits");
    await note("left, and waits");
  });

  it("the other person's Vault confirms it, and a day is left for what was added last", async () => {
    await until("the other person's Vault has the leaving", async () => (await teamOn(PORT_B))?.people?.length === 1, 900);
    await until("it is confirmed", async () => (await leftOn(PORT_A))?.wait?.state === "due", 900);
    // A Vault that was just opened hears for ten minutes first.
    await until("the page says from when", async () => /Nothing comes off before .+ at .+, so that what you added last reaches the team/.test(await text("past-wait")), 900);
    await shot("left-confirmed");
    await note("left, and confirmed");
  });

  it("Remove now says what goes, and then it is done", async () => {
    await click("past-now");
    await (await byId("past-now-ask")).waitForDisplayed({ timeout: 15_000 });
    const says = await text("past-now-ask");
    for (const one of ["None of your devices can open the team after that.", "This can\u2019t be taken back."]) expect(says).toContain(one);
    await shot("left-now-ask");
    await note("remove now");
    await click("past-now-yes");
    await until("the Vault did its part", async () => (await leftOn(PORT_A))?.gone != null, 900);
    await until("the page says it", async () => (await there("past-vault")) && !(await there("past-now")) && !(await there("past-wait")));
    expect(await text("past-vault")).toMatch(/Since .+ it can no longer open this team\./);
    await shot("left-done");
    await note("left, and done");
  });

  it("the team goes on without them, and stands among their past teams", async () => {
    expect((await teamOn(PORT_B))?.in_team).toBe(true);
    expect(await leftOn(PORT_B)).toBeFalsy();
    await (await $('a[href="/teams/"]')).click();
    await (await byId("teams-past")).waitForDisplayed({ timeout: 60_000, timeoutMsg: "the team is not among the past teams" });
    expect(await text("teams-past")).toContain(TITLE);
    await shot("left-list");
    await note("past teams");
  });

  it("no screen showed wording the app must never show", () => {
    if (problems.length) console.log("WORDING PROBLEMS:\n  " + [...new Set(problems)].join("\n  "));
    expect([...new Set(problems)]).toEqual([]);
  });
});
