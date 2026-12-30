// A team of three, read in the window of the one who runs it: someone is
// suspended and takes no part, the suspension is lifted, and someone comes
// back by invite after both others have left. Of two people one is always
// named to take over from the other and cannot be suspended, so this takes
// three: the other two are copies of the test build driven through their ports.
import { byId, click, copyProblems, fill, PORT_A, PORT_B, PORT_C, shot, stopSecondDevice, stopThirdDevice } from "../_helpers";
import { ag, others, startClub, teamOn, text, there, thirdPerson, two, twoPeople, until } from "../_two-people";

const problems: string[] = [];
const note = async (where: string) => { problems.push(...(await copyProblems(where))); };
const TITLE = `Orchard ${Date.now()}`;
const asked = async (port: number, body: Record<string, unknown>) => {
  const r = await ag(port, body);
  if (!r.ok) throw new Error(`the Vault on ${port} refused ${body.do}: ${r.why}`);
  return r.data;
};
const personOn = async (port: number, did: string) => (await teamOn(port))?.people?.find((p: any) => p.did === did);
const inOn = async (port: number, did: string) => !!(await personOn(port, did));
/** The one row that says someone is suspended. */
const suspendedRow = async () => {
  for (const one of await others()) if (await one.$('[data-testid="team-suspended"]').isExisting()) return one;
  return null;
};
/**
 * Presses this in one person's menu: the page lists people in the order the
 * team holds them. Looked for in their own row, as a closed menu keeps its
 * actions on the page, hidden, and the first one found is someone else's.
 */
const pressFor = async (did: string, action: string) => {
  const at = ((await teamOn(PORT_A))?.people ?? []).filter((p: any) => [two.other, two.third].includes(p.did)).findIndex((p: any) => p.did === did);
  const one = (await others())[at];
  if (!one) throw new Error("that person has no row on the People part");
  await one.$('[data-testid="team-member-more"]').click();
  const press = await one.$(`[data-testid="${action}"]`);
  await press.waitForDisplayed({ timeout: 30_000 });
  await press.click();
};
const invite = async (did: string) => {
  await click("team-invite-open", 300_000);
  await fill('[data-testid="team-invite-who"]', did);
  await click("team-invite-add-one");
  await click("team-invite-send", 60_000);
  await (await byId("team-page")).waitForDisplayed({ timeout: 300_000, timeoutMsg: "the team did not come back after the invite was sent" });
};
const accepts = async (port: number, did: string) => {
  let proposal = "";
  await until("the invite reaches them", async () => {
    proposal = ((await ag(port, { do: "team-invites" })).data ?? []).find((i: any) => i.team === two.team && i.state === "waiting" && !i.problem)?.proposal ?? "";
    return !!proposal;
  });
  await asked(port, { do: "team-accept", proposal });
  await until("they are in the team on both", async () => (await teamOn(port))?.in_team && (await inOn(PORT_A, did)), 900);
};

describe("a team of three: a suspension, and coming back after everyone else left", () => {
  before(async function () {
    this.timeout(1_800_000);
    await twoPeople("Orchard");
    await thirdPerson("Orchard");
    await startClub(TITLE);
    // Shown to the team first is covered by the test before; here a change is made once it is signed.
    const rules = (await ag(PORT_A, { do: "team-rules", team: two.team })).data;
    await asked(PORT_A, { do: "team-rule-change", team: two.team, version: rules?.version, edits: [{ rule: "objection", value: "said" }] });
    await until("the club makes a change once it is signed", async () => (await ag(PORT_A, { do: "team-rules", team: two.team })).data?.answers?.objection === "said", 120);
  });
  after(() => { stopThirdDevice(); stopSecondDevice(); });

  it("two people are invited and join", async () => {
    await invite(two.other);
    await accepts(PORT_B, two.other);
    await invite(two.third);
    await accepts(PORT_C, two.third);
    await browser.waitUntil(async () => (await others()).length === 2, { timeout: 120_000, timeoutMsg: "the page does not show both others" });
    await until("the second person sees the third", () => inOn(PORT_B, two.third), 900);
    expect(await there("team-said")).toBe(false);
    await shot("three-in");
    await note("three people");
  });

  it("one of them is suspended: the page says so, and so do all three Vaults", async () => {
    await pressFor(two.third, "team-suspend-open");
    await (await byId("team-suspend-confirm")).waitForDisplayed({ timeout: 15_000 });
    await shot("three-suspend-ask");
    await note("suspending someone");
    await click("team-suspend");
    await browser.waitUntil(async () => !!(await suspendedRow()), { timeout: 300_000, timeoutMsg: "nobody on the page is suspended" });
    expect(await text("team-said")).toContain("is suspended");
    expect(String(await (await suspendedRow())!.getProperty("textContent"))).toContain("Takes no part until the team lifts it");
    expect((await personOn(PORT_A, two.third))?.suspended).toBe(true);
    expect((await personOn(PORT_A, two.other))?.suspended).toBe(false);
    await shot("three-suspended");
    await note("someone is suspended");
    await until("both others know", async () => (await personOn(PORT_B, two.third))?.suspended && (await personOn(PORT_C, two.third))?.suspended, 900);
  });

  it("suspended, they still read the team and take no part in it", async () => {
    const team = await teamOn(PORT_C);
    expect(team?.in_team).toBe(true);
    expect(team?.title).toBe(TITLE);
    // They may read, and nothing more.
    expect(team?.i_may ?? []).toEqual(["read"]);
    const tried = await ag(PORT_C, { do: "team-change", team: two.team, change: { act: "remove", member: two.other } });
    expect(tried.ok).toBe(false);
    expect(tried.why).toContain("The team suspended you");
  });

  it("the suspension is lifted: their row is as before, on all three", async () => {
    await pressFor(two.third, "team-unsuspend-open");
    await (await byId("team-suspend-confirm")).waitForDisplayed({ timeout: 15_000 });
    await shot("three-lift-ask");
    await note("lifting a suspension");
    await click("team-suspend");
    await browser.waitUntil(async () => !(await suspendedRow()), { timeout: 300_000, timeoutMsg: "they are still suspended on the page" });
    expect((await others()).length).toBe(2);
    await until("both others know it is lifted", async () => (await personOn(PORT_B, two.third))?.suspended === false && (await personOn(PORT_C, two.third))?.suspended === false, 900);
    await shot("three-lifted");
    await note("lifted");
  });

  it("both others leave: the page shows one person", async () => {
    await asked(PORT_C, { do: "team-change", team: two.team, change: { act: "leave" } });
    await until("the third is out on every Vault", async () => !(await inOn(PORT_A, two.third)) && !(await inOn(PORT_B, two.third)) && (await teamOn(PORT_C))?.in_team === false, 900);
    await asked(PORT_B, { do: "team-change", team: two.team, change: { act: "leave" } });
    await until("the second is out", async () => !(await inOn(PORT_A, two.other)) && (await teamOn(PORT_B))?.in_team === false && (await others()).length === 0, 900);
    await shot("three-alone");
  });

  it("the first to leave is invited again, and comes back", async () => {
    await invite(two.third);
    await accepts(PORT_C, two.third);
    await browser.waitUntil(async () => (await others()).length === 1, { timeout: 120_000, timeoutMsg: "their row is not back on the page" });
    expect(await there("team-suspended")).toBe(false);
    await until("they see who is in the team now", async () => (await inOn(PORT_C, two.third)) && !(await inOn(PORT_C, two.other)), 600);
    await shot("three-came-back");
    await note("came back by invite");
  });

  it("no screen showed wording the app must never show", async () => {
    if (problems.length) console.log("WORDING PROBLEMS:\n  " + [...new Set(problems)].join("\n  "));
    expect([...new Set(problems)]).toEqual([]);
  });
});
