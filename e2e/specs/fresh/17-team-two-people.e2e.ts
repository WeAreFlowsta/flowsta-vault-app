// A team of two, read in the window of the one who runs it: the other
// person is invited until a day and then kept, each of them says they will
// leave and takes it back, and a removal is shown to the team with its
// reason before it is made. The second person is a second copy of the test
// build on its own data folder, driven through its port, not its window.
import { resolve } from "node:path";
import { API, byId, chip, click, copyProblems, createIdentityInWizard, fill, nudge, PASSWORD, PORT_A, PORT_B, shot, startSecondDevice, stopSecondDevice, vault } from "../_helpers";

const problems: string[] = [];
const note = async (where: string) => { problems.push(...(await copyProblems(where))); };
const TITLE = `Choir ${Date.now()}`;
const REASON = "Has not come for a year.";
let other = "";
let team = "";

const ag = async (port: number, body: Record<string, unknown>) => {
  const r = await vault(port, "/dev/agreement", body);
  return { ok: r.status === 200, data: r.data?.data, why: String(r.data?.description ?? "") };
};
const teamOn = async (port: number) => ((await ag(port, { do: "teams" })).data ?? []).find((t: any) => t.team === team);
/** Both Vaults send and fetch, until this holds. */
const until = async (what: string, test: () => Promise<unknown>, secs = 600) => {
  const from = Date.now();
  while (Date.now() - from < secs * 1000) {
    await nudge();
    await Promise.all([ag(PORT_A, { do: "round" }), ag(PORT_B, { do: "round" })]);
    if (await test()) {
      console.log(`[timed] ${what}: ${Math.round((Date.now() - from) / 1000)}s`);
      return;
    }
    await browser.pause(3000);
  }
  throw new Error(`not within ${secs} s: ${what}`);
};
const text = async (id: string) => String((await (await byId(id)).getProperty("textContent")) ?? "");
const there = async (id: string) => (await byId(id)).isExisting();
/** The row of the other person, or of this one, on the People part. */
const row = async (mine: boolean) => {
  for (const one of await $$('[data-testid="team-member"]')) {
    if (String(await one.getProperty("textContent")).startsWith("You") === mine) return one;
  }
  return null;
};
const rowText = async (mine: boolean) => String((await (await row(mine))?.getProperty("textContent")) ?? "");
const menu = async (mine: boolean, action: string) => {
  const one = await row(mine);
  if (!one) throw new Error("that person has no row on the People part");
  await one.$('[data-testid="team-member-more"]').click();
  await click(action);
};

describe("a team of two: a last day, notice before leaving, and a removal shown first", () => {
  before(async function () {
    this.timeout(1_200_000);
    await browser.waitUntil(async () => there("wizard-welcome"), { timeout: 120_000, timeoutMsg: "no welcome screen" });
    await createIdentityInWizard("UI Choir A", `ui-two-a-${Date.now()}@example.com`);
    await click("wizard-finish");
    await chip(300_000);
    await startSecondDevice(resolve(import.meta.dirname ?? ".", "..", "..", "profile", "two-b"));
    const made = await vault(PORT_B, "/dev/setup-identity", { api_url: API, password: PASSWORD, email: `ui-two-b-${Date.now()}@example.com`, display_name: "UI Choir B" });
    if (made.status !== 200) throw new Error(`the second person was not made: ${made.status} ${JSON.stringify(made.data)}`);
    other = String(made.data.did);
  });
  after(() => stopSecondDevice());

  it("a club is started, and asks for notice before leaving and before a removal", async () => {
    await (await $('a[href="/teams/"]')).click();
    await click("team-new-open", 120_000);
    await browser.waitUntil(async () => (await $$('[data-testid="team-new-templates"] button')).length === 4, { timeout: 60_000, timeoutMsg: "the templates were not offered" });
    await (await $$('[data-testid="team-new-templates"] button'))[1].click();
    await browser.waitUntil(async () => (await text("rule-fact-run")).includes("committee"), { timeout: 15_000, timeoutMsg: "the rows did not change to the club's" });
    await fill('[data-testid="team-new-title"]', TITLE);
    await click("team-new-start");
    await (await byId("team-page")).waitForDisplayed({ timeout: 600_000, timeoutMsg: "the club's page never opened after Create" });
    team = ((await ag(PORT_A, { do: "teams" })).data ?? []).find((t: any) => t.title === TITLE)?.team ?? "";
    expect(team).toMatch(/^[0-9a-f]{64}$/);
    // Spec 16 changes these two in the window; here they are only needed.
    const rules = (await ag(PORT_A, { do: "team-rules", team })).data;
    const set = await ag(PORT_A, { do: "team-rule-change", team, version: rules?.version, edits: [{ rule: "removal_notice", value: 5 }, { rule: "leave_notice", value: { days: 7 } }] });
    if (!set.ok) throw new Error(`the two rules were not set: ${set.why}`);
    // Alone in the team, nobody is asked for notice: that shows once the other person is in.
    await until("the club asks for both", async () => { const a = (await ag(PORT_A, { do: "team-rules", team })).data?.answers; return a?.removal_notice === 5 && a?.leave_notice?.days === 7; }, 120);
  });

  it("an invite is taken back: it leaves this page, and closes for the person invited", async () => {
    await click("team-invite-open", 300_000);
    await fill('[data-testid="team-invite-who"]', other);
    await click("team-invite-add-one");
    await click("team-invite-send", 60_000);
    await (await byId("team-change-back")).waitForDisplayed({ timeout: 300_000, timeoutMsg: "a waiting invite does not offer to take it back" });
    await shot("two-invite-waits");
    await note("an invite waits");
    const invited = async () => ((await ag(PORT_B, { do: "team-invites" })).data ?? []).find((i: any) => i.team === team);
    await until("the first invite reaches the other person", async () => (await invited()) && !(await invited()).problem);
    await click("team-change-back");
    await (await byId("team-change-card")).waitForDisplayed({ reverse: true, timeout: 300_000, timeoutMsg: "the invite is still on the page after it was taken back" });
    expect(await text("team-said")).toContain("The invite no longer works.");
    await shot("two-invite-back");
    await note("an invite taken back");
    await until("the invite closes for the other person", async () => /took the invite back/.test(String((await invited())?.problem ?? "")));
  });

  it("someone is invited until a day, and their row says the day", async () => {
    await click("team-invite-open", 300_000);
    await fill('[data-testid="team-invite-who"]', other);
    await click("team-invite-add-one");
    await click("team-invite-until-day", 60_000);
    await click("team-invite-until-day-after");
    await browser.pause(500);
    await (await $('[data-testid="team-invite-until-day-day"][data-day$="-15"]')).click();
    await shot("two-invite-until");
    await note("invite until a day");
    await click("team-invite-send");
    await (await byId("team-page")).waitForDisplayed({ timeout: 120_000, timeoutMsg: "the team did not come back after the invite was sent" });
    await shot("two-invite-sent");
    let proposal = "";
    await until("the invite reaches the other person", async () => {
      proposal = ((await ag(PORT_B, { do: "team-invites" })).data ?? []).find((i: any) => i.team === team && !i.problem)?.proposal ?? "";
      return !!proposal;
    });
    const yes = await ag(PORT_B, { do: "team-accept", proposal });
    if (!yes.ok) throw new Error(`the invite was not accepted: ${yes.why}`);
    await until("the other person is in the team on both", async () => (await teamOn(PORT_B))?.in_team && (await teamOn(PORT_A))?.people?.some((p: any) => p.did === other), 900);
    await browser.waitUntil(async () => /In the team until 15 /.test(await rowText(false)), { timeout: 120_000, timeoutMsg: `their row does not say their last day: ${await rowText(false)}` });
    await shot("two-until");
    await note("in the team until a day");
  });

  it("kept with no last day, the row no longer says one", async () => {
    await menu(false, "team-keep-open");
    await (await byId("team-keep")).waitForDisplayed({ timeout: 15_000 });
    await shot("two-keep");
    await note("keep longer");
    await click("team-keep-go");
    // A club shows this to the team for its days first, or everyone signs it: the card says so, and the other person signs.
    await (await byId("team-change-shown")).waitForDisplayed({ timeout: 300_000, timeoutMsg: "keeping someone longer does not say it is shown to the team first" });
    expect(await text("team-said")).toContain("under On its way");
    await shot("two-keep-waits");
    await note("keeping someone waits");
    let proposal = "";
    await until("the other person sees they would be kept", async () => { proposal = (await teamOn(PORT_B))?.changes?.find((c: any) => c.act === "renew_member")?.proposal ?? ""; return !!proposal; });
    const signs = await ag(PORT_B, { do: "team-sign", team, proposal });
    if (!signs.ok) throw new Error(`the other person could not sign being kept: ${signs.why}`);
    await until("they are in the team with no last day", async () => (await teamOn(PORT_A))?.people?.some((p: any) => p.did === other && p.until == null));
    await browser.waitUntil(async () => !!(await row(false)) && !(await rowText(false)).includes("until"), { timeout: 300_000, timeoutMsg: "their row still says a last day" });
    await shot("two-kept");
  });

  it("this person says they will leave, reads it back, and takes it back", async () => {
    await menu(true, "team-member-leave");
    await (await byId("team-leave-notice-asked")).waitForDisplayed({ timeout: 15_000, timeoutMsg: "leaving does not say the notice the team asks for" });
    expect(await text("team-leave-notice-asked")).toContain("7 days of notice");
    expect(await there("team-leave")).toBe(false);
    await shot("two-leave-asked");
    await note("leaving asks for notice");
    await click("team-notice");
    await (await byId("team-notices")).waitForDisplayed({ timeout: 300_000, timeoutMsg: "the page does not show this person's notice" });
    expect(await text("team-notices")).toContain("You said you will leave.");
    await shot("two-notice-mine");
    await menu(true, "team-member-leave");
    await (await byId("team-leave-notice-given")).waitForDisplayed({ timeout: 15_000 });
    await shot("two-notice-mine-open");
    await note("own notice");
    await click("team-notice-back");
    await (await byId("team-notices")).waitForDisplayed({ reverse: true, timeout: 300_000, timeoutMsg: "the notice still shows after it was taken back" });
  });

  it("the other person says they will leave: the page says so, and from which day", async () => {
    const says = await ag(PORT_B, { do: "team-change", team, change: { act: "notice" } });
    if (!says.ok) throw new Error(`the notice was refused: ${says.why}`);
    await until("the page says who will leave and from when", async () => (await there("team-notices")) && /said they will leave\. They can leave from \d+ [A-Z][a-z]+ \d{4}\./.test(await text("team-notices")), 900);
    await shot("two-notice-theirs");
    await note("their notice");
    const back = await ag(PORT_B, { do: "team-change", team, change: { act: "notice_back" } });
    if (!back.ok) throw new Error(`taking the notice back was refused: ${back.why}`);
    await until("the page no longer says it", async () => !(await there("team-notices")));
  });

  it("a removal needs a reason, and waits where everyone can read it", async () => {
    await menu(false, "team-remove-open");
    await (await byId("team-remove-notice")).waitForDisplayed({ timeout: 15_000 });
    expect(await text("team-remove-notice")).toContain("The team is shown this for 5 days first");
    expect(await (await byId("team-remove")).isEnabled()).toBe(false);
    await fill('[data-testid="team-remove-reason"]', REASON);
    await shot("two-remove-ask");
    await note("removing asks for a reason");
    await click("team-remove");
    await (await byId("team-change-reason")).waitForDisplayed({ timeout: 300_000, timeoutMsg: "the removal does not wait on the page with its reason" });
    expect(await text("team-change-reason")).toBe(`Reason: ${REASON}`);
    // What it waits for is its days, not anybody's signature.
    expect(await text("team-said")).toContain("The team is shown this first, with your reason.");
    expect(await there("team-change-waits")).toBe(false);
    expect(await row(false)).not.toBe(null);
    await shot("two-remove-waits");
    await note("a removal waits");
  });

  it("thought better of, the removal is taken back; then it is proposed again", async () => {
    await click("team-change-back", 60_000);
    await (await byId("team-change-reason")).waitForDisplayed({ reverse: true, timeout: 300_000, timeoutMsg: "the removal still waits after it was taken back" });
    expect(await row(false)).not.toBe(null);
    await menu(false, "team-remove-open");
    await fill('[data-testid="team-remove-reason"]', REASON);
    await click("team-remove");
    await (await byId("team-change-reason")).waitForDisplayed({ timeout: 300_000, timeoutMsg: "a removal could not be proposed again" });
  });

  it("signed by everyone, the one removed included, it is made at once", async () => {
    let proposal = "";
    await until("the removal reaches the other person", async () => {
      const change = (await teamOn(PORT_B))?.changes?.find((c: any) => c.act === "remove");
      proposal = change?.shown?.state === "shown" && change.note === REASON ? change.proposal : "";
      return !!proposal;
    });
    const signs = await ag(PORT_B, { do: "team-sign", team, proposal });
    if (!signs.ok) throw new Error(`the other person could not sign it: ${signs.why}`);
    await until("their row is gone from the page", async () => !!(await row(true)) && !(await row(false)));
    await shot("two-removed");
    await note("removed");
  });

  it("no screen showed wording the app must never show", async () => {
    if (problems.length) console.log("WORDING PROBLEMS:\n  " + [...new Set(problems)].join("\n  "));
    expect([...new Set(problems)]).toEqual([]);
  });
});
