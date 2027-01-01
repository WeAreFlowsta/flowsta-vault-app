// Programs that use the `flowsta` tool under a name of their own, as an AI
// does with `flowsta mcp --as "..."`:
//   1. The window that connects one says what it calls itself and where it
//      runs from, and nothing of the tool's own registration.
//   2. A yes to one program's question is not a yes to another's.
//   3. A file it asks to have signed needs the Vault's password too.
//   4. Connections lists each under Flowsta Vault; paused, it is told so and
//      the person is asked nothing; removed, its connection is over.
import { randomBytes } from "node:crypto";
import { byId, click, ensureIdentity, fill, PASSWORD, PORT_A, vault } from "../_helpers";

const FIXTURE_CLIENT = "flowsta_app_2f0660aa9c7afdda85e8e8fc88e59cbcce79921cdecf9c81a2cbba8e34420a9b"; // staging fixture app
const TOOL = "flowsta-cli://tool";
const ADA = `Ada ${randomBytes(3).toString("hex")}`;
const BOT = `Bot ${randomBytes(3).toString("hex")}`;

const ask = (method: string, path: string, body?: unknown, showDialog = true) =>
  fetch(`http://127.0.0.1:${PORT_A}${path}`, {
    method,
    headers: { "content-type": "application/json", origin: TOOL, ...(showDialog ? { "x-flowsta-test-dialog": "1" } : {}) },
    ...(body ? { body: JSON.stringify(body) } : {}),
  }).then(async (r) => ({ status: r.status, data: (await r.json().catch(() => null)) as any }));
const connect = (name: string, showDialog: boolean) =>
  ask("POST", "/link-identity", { app_name: "Flowsta command line", client_id: FIXTURE_CLIENT, app_agent_pub_key: "uhCAk" + randomBytes(36).toString("base64url").slice(0, 48), require_link_token: true, program_name: name }, showDialog);
const teams = (token: string) => ask("GET", `/team-list?client_id=${FIXTURE_CLIENT}&link_token=${encodeURIComponent(token)}`);

const shown = async (id: string) => (await byId(id)).isDisplayed().catch(() => false);
const text = async (id: string) => ((await (await byId(id)).getText().catch(() => "")) || "").replace(/\s+/g, " ").trim();
const program = (name: string) => $(`[data-testid="program"][data-name="${name}"]`);

describe("programs connect by name", () => {
  let [ada, bot] = ["", ""];

  before(async function () {
    this.timeout(400_000);
    await ensureIdentity("UI Programs", `ui-programs-${Date.now()}@example.com`);
    // A new identity answers about its teams once its own records are open.
    await browser.waitUntil(async () => Array.isArray((await vault(PORT_A, "/dev/agreement", { do: "teams" })).data?.data), { timeout: 180_000, interval: 2_000, timeoutMsg: "the new identity's teams could not be read" });
  });

  it("the window says what it calls itself and where it runs from", async function () {
    this.timeout(180_000);
    const asked = connect(ADA, true);
    await browser.waitUntil(() => shown("link-dialog"), { timeout: 30_000, timeoutMsg: "no window for a program that connects" });
    expect(await text("link-title")).toBe("A new program wants to connect");
    const all = await text("link-dialog");
    console.log(`e2e: the window says: ${all}`);
    expect(all).toMatch(new RegExp(`Calls itself\\s*${ADA}`));
    expect(all).toMatch(/Runs from\s*(?!Your Vault could not tell)\S/);
    expect(all).toContain("It can't approve anything.");
    await click("link-allow");
    const yes = await asked;
    expect(yes.status).toBe(200);
    ada = yes.data.link_token;
    bot = (await connect(BOT, false)).data.link_token;
    expect(ada && bot && ada !== bot).toBe(true);
    // Only the tool connects a program by name.
    const site = await fetch(`http://127.0.0.1:${PORT_A}/link-identity`, { method: "POST", headers: { "content-type": "application/json", origin: "https://program.example" }, body: JSON.stringify({ app_name: "x", client_id: FIXTURE_CLIENT, app_agent_pub_key: "uhCAk" + randomBytes(36).toString("base64url").slice(0, 48), program_name: "x" }) });
    expect(site.status).toBe(400);
  });

  it("a yes to one is not a yes to another", async function () {
    this.timeout(240_000);
    const first = teams(ada);
    await browser.waitUntil(() => shown("team-access-dialog"), { timeout: 60_000, timeoutMsg: "no window for the first program's question" });
    expect(await text("team-access-dialog")).toContain(ADA);
    await click("team-access-approve");
    expect((await first).status).toBe(200);
    expect((await teams(ada)).status).toBe(200);
    const second = teams(bot);
    await browser.waitUntil(() => shown("team-access-dialog"), { timeout: 60_000, timeoutMsg: "the second program was not asked about by itself" });
    expect(await text("team-access-dialog")).toContain(BOT);
    await click("team-access-deny");
    expect((await second).status).toBe(403);
    // What belongs to apps is not reached with a program's connection.
    const sign = await ask("POST", "/sign", { type: "bytes", bytes: "AAAA", client_id: FIXTURE_CLIENT, link_token: ada }, false);
    expect([sign.status, sign.data?.error]).toEqual([403, "not_for_programs"]);
  });

  it("what it asks for in the person's name needs the Vault's password", async function () {
    this.timeout(240_000);
    const sign = (label: string) => ask("POST", "/sign-document", { file_hash: randomBytes(32).toString("hex"), label, app_name: "x", commit: false, client_id: FIXTURE_CLIENT, link_token: ada });
    const first = sign("plan.pdf");
    await browser.waitUntil(() => shown("document-sign-dialog"), { timeout: 60_000, timeoutMsg: "no window for the file" });
    expect(await text("document-sign-dialog")).toContain(ADA);
    expect(await (await byId("sign-approve")).isEnabled()).toBe(false);
    await fill('[data-testid="prove-password"]', "not the password");
    await click("sign-approve");
    await browser.waitUntil(async () => (await text("document-sign-dialog")).includes("That is not your Vault's password."), { timeout: 30_000, timeoutMsg: "a wrong password is not said" });
    await fill('[data-testid="prove-password"]', PASSWORD);
    await click("sign-approve");
    const signed = await first;
    expect(signed.status).toBe(200);
    expect(typeof signed.data?.signature).toBe("string");
    // The next one is asked for again, with nothing left in the field.
    const second = sign("other.pdf");
    await browser.waitUntil(() => shown("document-sign-dialog"), { timeout: 60_000, timeoutMsg: "no window for the second file" });
    expect(await (await byId("prove-password")).getValue()).toBe("");
    await click("document-sign-deny");
    expect((await second).status).toBe(403);
    console.log("e2e: a file signed for a program after the password");
  });

  it("is paused, resumed and removed in Connections", async function () {
    this.timeout(240_000);
    const link = await $('a[href="/identities/"]');
    await link.waitForDisplayed({ timeout: 30_000 });
    await link.click();
    await browser.waitUntil(async () => (await $$('[data-testid="connections-parts"] button')).length === 3, { timeout: 60_000, timeoutMsg: "Connections has no three parts" });
    await (await $$('[data-testid="connections-parts"] button'))[1].click();
    const row = await byId("vault-programs");
    await row.waitForDisplayed({ timeout: 60_000, timeoutMsg: "programs are not listed under Flowsta Vault" });
    await (await row.$("button")).click();
    await (await program(ADA)).waitForDisplayed({ timeout: 10_000 });
    expect(await (await program(ADA)).getText()).toContain("It sees your teams.");
    expect(await (await program(BOT)).getText()).toContain("It asks before it sees your teams");
    await (await (await program(ADA)).$('[data-testid="program-pause"]')).click();
    await browser.waitUntil(async () => (await (await program(ADA)).getText()).includes("Paused"), { timeout: 30_000, timeoutMsg: "it does not read as paused" });
    const paused = await teams(ada);
    expect([paused.status, paused.data?.error]).toEqual([403, "program_paused"]);
    expect(await shown("team-access-dialog")).toBe(false);
    await (await (await program(ADA)).$('[data-testid="program-pause"]')).click();
    await browser.waitUntil(async () => (await teams(ada)).status === 200, { timeout: 30_000, timeoutMsg: "resumed, it is still refused" });
    for (const name of [ADA, BOT]) {
      await (await (await program(name)).$('[data-testid="program-remove"]')).click();
      expect(await text("disconnect-confirm")).toContain(`Remove ${name}?`);
      await click("disconnect-yes");
      await browser.waitUntil(async () => !(await (await program(name)).isExisting()), { timeout: 30_000, timeoutMsg: `${name} is still listed` });
    }
    const gone = await teams(ada);
    expect([gone.status, gone.data?.error]).toEqual([403, "invalid_link_token"]);
    console.log("e2e: paused, resumed, removed");
  });
});
