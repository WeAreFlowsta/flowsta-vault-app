// A team with two people in it, for the specs that need one: the window's
// Vault is the first person, and a second copy of the test build on its
// own data folder is the second, driven through its port, not its window.
// A third person is a third copy, started the same way (thirdPerson).
import { resolve } from "node:path";
import { API, byId, chip, click, createIdentityInWizard, fill, nudge, PASSWORD, PORT_A, PORT_B, PORT_C, startSecondDevice, startThirdDevice, vault } from "./_helpers";

/** The team the page and the Vaults are asked about, and the other people's identities. */
export const two = { team: "", other: "", third: "" };
/** The Vaults that send and fetch while a test waits. */
const ports = [PORT_A, PORT_B];

export const ag = async (port: number, body: Record<string, unknown>) => {
  const r = await vault(port, "/dev/agreement", body);
  return { ok: r.status === 200, data: r.data?.data, why: String(r.data?.description ?? "") };
};
export const teamOn = async (port: number) => ((await ag(port, { do: "teams" })).data ?? []).find((t: any) => t.team === two.team);
/** The Vaults send and fetch, until this holds. */
export const until = async (what: string, test: () => Promise<unknown>, secs = 600) => {
  const from = Date.now();
  while (Date.now() - from < secs * 1000) {
    await nudge();
    await Promise.all(ports.map((port) => ag(port, { do: "round" })));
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
/** Every row of someone else on the People part. */
export const others = async () => {
  const rows = [];
  for (const one of await $$('[data-testid="team-member"]')) if (!String(await one.getProperty("textContent")).startsWith("You")) rows.push(one);
  return rows;
};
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
  two.other = await person(PORT_B, "b", `UI ${name} B`);
}

/** Makes a third person, once both are there. */
export async function thirdPerson(name: string) {
  await startThirdDevice(resolve(import.meta.dirname ?? ".", "..", "profile", "two-c"));
  two.third = await person(PORT_C, "c", `UI ${name} C`);
  ports.push(PORT_C);
}

async function person(port: number, letter: string, display_name: string) {
  const made = await vault(port, "/dev/setup-identity", { api_url: API, password: PASSWORD, email: `ui-two-${letter}-${Date.now()}@example.com`, display_name });
  if (made.status !== 200) throw new Error(`person ${letter} was not made: ${made.status} ${JSON.stringify(made.data)}`);
  return String(made.data.did);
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
