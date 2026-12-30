// How someone else comes into a team through its link, read in the window
// of the one who runs it: they ask and are turned down, ask again and are
// let in, are said to be unable to take part and cancel that, leave, and
// come back once the team lets anyone with the link join by themselves.
import { byId, click, copyProblems, pick, PORT_B, shot, stopSecondDevice } from "../_helpers";
import { ag, menu, row, rowText, startClub, teamOn, text, there, two, twoPeople, until } from "../_two-people";

const problems: string[] = [];
const note = async (where: string) => { problems.push(...(await copyProblems(where))); };
const TITLE = `Allotments ${Date.now()}`;
const part = async (label: string) => {
  for (const tab of await $$('[data-testid="team-tabs"] button')) {
    if ((await tab.getText()) === label) return tab.click();
  }
  throw new Error(`the team's page has no part named ${label}`);
};
const code = async () => (await (await byId("team-link-code")).getText()).trim();
/** B, through its port: what it asked, or the words it was refused with. */
const asB = async (body: Record<string, unknown>) => {
  const r = await ag(PORT_B, body);
  if (!r.ok) throw new Error(`the other person's Vault refused ${body.do}: ${r.why}`);
  return r.data;
};
const askedB = async () => ((await ag(PORT_B, { do: "team-joins-asked" })).data ?? []).find((x: any) => x.team === two.team);
let link = "";

describe("coming into a team by its link: asking, joining, leaving and coming back", () => {
  before(async function () {
    this.timeout(1_200_000);
    await twoPeople("Allotment");
    await startClub(TITLE);
  });
  after(() => stopSecondDevice());

  it("someone asks with the link, and is turned down: they are told", async () => {
    await click("team-invite-open", 300_000);
    await click("team-link-make", 300_000);
    await (await byId("team-link-code")).waitForDisplayed({ timeout: 300_000, timeoutMsg: "no code was shown after Make a link" });
    link = await code();
    await click("team-invite-back");
    expect((await asB({ do: "team-join-look", code: link })).title).toBe(TITLE);
    await asB({ do: "team-join-ask", code: link });
    await until("the ask shows on the page", async () => there("team-join-asker"));
    await shot("join-asks");
    await note("someone asks to join");
    await click("team-join-decline");
    await (await byId("team-join-asks")).waitForDisplayed({ reverse: true, timeout: 60_000, timeoutMsg: "the ask is still shown after Decline" });
    await until("the other person is told they were declined", async () => (await askedB())?.state === "declined");
  });

  it("asked again, they are let in with one press", async () => {
    await asB({ do: "team-join-ask", code: link });
    await until("the second ask shows on the page", async () => there("team-join-asker"));
    await click("team-join-let-in");
    await until("they are in the team on both", async () => (await teamOn(PORT_B))?.in_team && !!(await row(false)), 900);
    expect(await rowText(false)).toContain("member");
    expect(await rowText(false)).not.toContain("Joined with the link");
    await shot("join-let-in");
    await note("let in");
  });

  it("Connections lists them with the team they are both in, and opens it", async () => {
    await (await $('a[href="/identities/"]')).click();
    const person = async () => $('[data-testid="connection-person"]');
    await browser.waitUntil(async () => (await (await person()).isExisting()) && (await (await person()).getText()).includes(TITLE), { timeout: 120_000, timeoutMsg: "nobody is listed on Connections with the team" });
    expect((await $$('[data-testid="connection-person"]')).length).toBe(1);
    await (await (await person()).$("button")).click();
    const team = await (await person()).$('[data-testid="connection-team"]');
    await team.waitForDisplayed({ timeout: 10_000 });
    await shot("connections-person");
    await note("someone on Connections");
    await team.click();
    await (await byId("team-page")).waitForDisplayed({ timeout: 120_000, timeoutMsg: "the team did not open from Connections" });
    await until("their row is on the team's page", async () => !!(await row(false)), 120);
  });

  it("said to be unable to take part, they are told and cancel it", async () => {
    await menu(false, "team-replace-open");
    await (await byId("team-replace-confirm")).waitForDisplayed({ timeout: 15_000 });
    await shot("join-cannot-ask");
    await note("they can no longer take part");
    await click("team-replace-start");
    await (await byId("team-replacing")).waitForDisplayed({ timeout: 300_000, timeoutMsg: "the wait does not show on the page" });
    expect(await text("team-replacing")).toMatch(/^You say .+ can no longer take part/);
    expect(await there("team-replace-cancel")).toBe(false);
    await shot("join-cannot-waits");
    await note("the wait");
    let start = "";
    await until("the other person can cancel it", async () => { const wait = (await teamOn(PORT_B))?.replacing?.[0]; start = wait?.i_may_cancel ? wait.start : ""; return !!start; });
    await asB({ do: "team-change", team: two.team, change: { act: "replace_cancel", start } });
    await until("the wait is gone from the page", async () => !(await there("team-replacing")));
    expect(await row(false)).not.toBe(null);
  });

  it("they leave: the page shows one person again", async () => {
    await asB({ do: "team-change", team: two.team, change: { act: "leave" } });
    await until("their row is gone", async () => !!(await row(true)) && !(await row(false)), 900);
    expect((await teamOn(PORT_B))?.in_team).toBe(false);
    await shot("join-left");
  });

  it("anyone with the link joins: chosen on How it works, and the link says so", async () => {
    await part("How it works");
    await (await byId("team-rules")).waitForDisplayed({ timeout: 120_000 });
    if (!(await (await byId("team-rule-change-join")).isDisplayed())) await click("team-rules-more");
    await click("team-rule-change-join");
    await pick("team-rule-pick", "anyone");
    await browser.waitUntil(async () => (await there("team-rule-preview")) && (await text("team-rule-preview")).includes("joins by themselves"), { timeout: 60_000, timeoutMsg: "open joining was not shown before signing" });
    await shot("join-open-preview");
    await note("open joining, preview");
    await click("team-rule-sign");
    await browser.waitUntil(async () => !(await there("team-rule-sign")) && (await there("team-rule-join")) && (await text("team-rule-join")).includes("joins by themselves"), { timeout: 300_000, timeoutMsg: "the agreement does not say anyone with the link joins" });
    await part("People");
    await click("team-invite-open", 300_000);
    // The link made before is for the agreement as it was: a new one is made.
    await click((await there("team-link-new")) ? "team-link-new" : "team-link-make", 60_000);
    await browser.waitUntil(async () => (await there("team-link-code")) && (await code()) !== link, { timeout: 300_000, timeoutMsg: "no new code was shown" });
    link = await code();
    expect(await text("team-join-link-says")).toContain("joins by themselves");
    await shot("join-open-link");
    await note("open link");
    await click("team-invite-back");
  });

  it("the one who left comes back with it, with nobody pressing anything here", async () => {
    let look: any;
    await until("the new link opens for them", async () => { look = (await ag(PORT_B, { do: "team-join-look", code: link })).data; return look?.anyone; });
    // They left, so they are not in it: the link offers to join.
    expect(look.state).toBe("open");
    await asB({ do: "team-join-now", code: link });
    await until("they are in the team again on both", async () => (await teamOn(PORT_B))?.in_team && !!(await row(false)), 1500);
    expect(await rowText(false)).toContain("Joined with the link");
    await shot("join-came-back");
    await note("joined with the link");
  });

  it("ending the link stops it, and leaves them in the team", async () => {
    await click("team-invite-open", 60_000);
    await click("team-link-end", 60_000);
    await (await byId("team-link-code")).waitForDisplayed({ reverse: true, timeout: 300_000, timeoutMsg: "the code is still shown after ending the link" });
    await until("the link opens nothing", async () => !(await ag(PORT_B, { do: "team-join-look", code: link })).ok);
    await click("team-invite-back");
    await browser.waitUntil(async () => !!(await row(false)), { timeout: 30_000, timeoutMsg: "they left the page with the link" });
  });

  it("no screen showed wording the app must never show", async () => {
    if (problems.length) console.log("WORDING PROBLEMS:\n  " + [...new Set(problems)].join("\n  "));
    expect([...new Set(problems)]).toEqual([]);
  });
});
