// A team with two people in it, for the specs that need one: the window's
// Vault is the first person, and a second copy of the test build on its
// own data folder is the second, driven through its port, not its window.
import { resolve } from "node:path";
import { API, byId, chip, click, createIdentityInWizard, fill, nudge, PASSWORD, PORT_A, PORT_B, startSecondDevice, vault } from "./_helpers";

/** The team the page and both Vaults are asked about, and the second person's identity. */
export const two = { team: "", other: "" };

export const ag = async (port: number, body: Record<string, unknown>) => {
  const r = await vault(port, "/dev/agreement", body);
  return { ok: r.status === 200, data: r.data?.data, why: String(r.data?.description ?? "") };
};
export const teamOn = async (port: number) => ((await ag(port, { do: "teams" })).data ?? []).find((t: any) => t.team === two.team);
/** Both Vaults send and fetch, until this holds. */
export const until = async (what: string, test: () => Promise<unknown>, secs = 600) => {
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
export const text = async (id: string) => String((await (await byId(id)).getProperty("textContent")) ?? "");
export const there = async (id: string) => (await byId(id)).isExisting();
/** The row of the other person, or of this one, on the People part. */
export const row = async (mine: boolean) => {
  for (const one of await $$('[data-testid="team-member"]')) {
    if (String(await one.getProperty("textContent")).startsWith("You") === mine) return one;
  }
  return null;
};
export const rowText = async (mine: boolean) => String((await (await row(mine))?.getProperty("textContent")) ?? "");
export const menu = async (mine: boolean, action: string) => {
  const one = await row(mine);
  if (!one) throw new Error("that person has no row on the People part");
  await one.$('[data-testid="team-member-more"]').click();
  await click(action);
};

/** Makes both people: the first in the window's wizard, the second through its port. */
export async function twoPeople(name: string) {
  await browser.waitUntil(async () => there("wizard-welcome"), { timeout: 120_000, timeoutMsg: "no welcome screen" });
  await createIdentityInWizard(`UI ${name} A`, `ui-two-a-${Date.now()}@example.com`);
  await click("wizard-finish");
  await chip(300_000);
  await startSecondDevice(resolve(import.meta.dirname ?? ".", "..", "profile", "two-b"));
  const made = await vault(PORT_B, "/dev/setup-identity", { api_url: API, password: PASSWORD, email: `ui-two-b-${Date.now()}@example.com`, display_name: `UI ${name} B` });
  if (made.status !== 200) throw new Error(`the second person was not made: ${made.status} ${JSON.stringify(made.data)}`);
  two.other = String(made.data.did);
}

/** Starts a club in the window from its name alone, and leaves its page open. */
export async function startClub(title: string) {
  await (await $('a[href="/teams/"]')).click();
  await click("team-new-open", 120_000);
  await browser.waitUntil(async () => (await $$('[data-testid="team-new-templates"] button')).length === 4, { timeout: 60_000, timeoutMsg: "the templates were not offered" });
  await (await $$('[data-testid="team-new-templates"] button'))[1].click();
  await browser.waitUntil(async () => (await text("rule-fact-run")).includes("committee"), { timeout: 15_000, timeoutMsg: "the rows did not change to the club's" });
  await fill('[data-testid="team-new-title"]', title);
  await click("team-new-start");
  await (await byId("team-page")).waitForDisplayed({ timeout: 600_000, timeoutMsg: "the club's page never opened after Create" });
  two.team = ((await ag(PORT_A, { do: "teams" })).data ?? []).find((t: any) => t.title === title)?.team ?? "";
  expect(two.team).toMatch(/^[0-9a-f]{64}$/);
}
