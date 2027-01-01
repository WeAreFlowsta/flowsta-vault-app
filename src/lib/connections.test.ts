import assert from "node:assert/strict";
import { test } from "node:test";
import type { AgreementRow, PartyRow } from "./agreements";
import { appRows, asked, disconnectWords, isFlowsta, knowsLine, peopleShared, programMay, programRows, programsLine, programUsed, sharedLine, siteLine, siteRows, whenWords, type Site, type WebSite } from "./connections";
import { connectedOnes, dedupeLinkedApps, VAULT_ROW } from "./linked-apps";
import type { Team } from "./teams";

const party = (who: string, over: Partial<PartyRow> = {}): PartyRow => ({ role: "r", kind: "person", who, name: null, state: "signed", is_me: false, delivery: null, ...over });
const row = (key: string, state: string, parties: PartyRow[], over: Partial<AgreementRow> = {}) => ({ key, title: key, state, parties, request: false, ...over }) as AgreementRow;
const person = (did: string, over = {}) => ({ did, ai: false, keeper: false, added_by: null, roles: ["member"], ...over });
const team = (id: string, people: ReturnType<typeof person>[], over = {}) => ({ team: id, title: id, me: "me", in_team: true, ended: false, people, ...over }) as unknown as Team;
const site = (origin: string, over: Partial<Site> = {}): Site => ({ origin, first_seen: 1, last_request: 1000, last_sign_in: 1000, request_count: 1, last_action: "", has_authenticated: true, trusted: false, ...over });

test("people are whoever shares an agreement or a team, each once, with no draft, request, AI, keeper or blocked person", () => {
  const rows = [
    row("loan", "in_force", [party("me", { is_me: true }), party("kim", { name: "@kim-osei" })]),
    row("lease", "ended", [party("me", { is_me: true }), party("kim"), party("hill", { signed_as: "Hill School" }), party("club", { kind: "team" })]),
    row("draft", "draft", [party("me", { is_me: true }), party("lee")]),
    row("ask", "waiting", [party("jo")], { request: true }),
    row("open", "waiting", [party("", { kind: "open" }), party("bad")]),
  ];
  const teams = [team("Tool Co", [person("me"), person("kim"), person("ada"), person("bot", { ai: true }), person("box", { keeper: true })]), team("Old", [person("sam")], { ended: true }), team("Left", [person("pat")], { in_team: false })];
  const people = peopleShared(rows, teams, [{ did: "kim", username: "kim-osei" }, { did: "ada", username: "ada" }], ["bad"]);
  assert.deepEqual(people.map((p) => [p.did, p.name, sharedLine(p)]), [
    ["ada", "@ada", "Tool Co"],
    ["kim", "@kim-osei", "2 agreements · Tool Co"],
    ["hill", "Hill School", "1 agreement"],
  ]);
});

test("one or two teams are named, more are counted", () => {
  const of = (...titles: string[]) => sharedLine({ agreements: [], teams: titles.map((title) => ({ team: title, title })) });
  assert.equal(of("A", "B"), "A and B");
  assert.equal(of("A", "B", "C"), "3 teams");
});

test("what an app knows is said in words, and the email is not in it", () => {
  assert.equal(knowsLine(["openid", "display_name", "username", "profile_picture", "email"]), "It knows your name, username and picture.");
  assert.equal(knowsLine(["did", "public_key", "sign"]), "It knows your permanent ID. It can ask you to sign something.");
  assert.equal(knowsLine(["username", "holochain"]), "It knows your username and permanent ID. It can sign in and back up as you.");
  assert.equal(knowsLine(["openid"]), "It knows your permanent ID.");
  assert.equal(knowsLine(["profile", "verify", "payments"]), "It knows your name, username and picture. It can check signatures. It also has: payments.");
  assert.match(knowsLine(["username", "email"], false), /which you have not shared with it/);
});

test("only Flowsta's own sites count as Flowsta's", () => {
  assert.ok(isFlowsta("https://flowsta.com") && isFlowsta("https://dev.flowsta.com"));
  assert.ok(!isFlowsta("https://notflowsta.com") && !isFlowsta("https://flowsta.com.example"));
});

test("websites: flowsta.com first; a site's own address joins its row; an app's address is not a website; one that only asked is not listed", () => {
  const grants = [{ client_id: "recipes", app_name: "Recipe Box", granted_at: 1 }, { client_id: "polls", app_name: "ProofPoll", granted_at: 1 }, { client_id: "board", app_name: "Openboard", granted_at: 1 }];
  const sites = [
    site("https://dev.flowsta.com"), site("https://flowsta.com", { trusted: true }), site("http://localhost:5173"), site("https://openboard.example", { client_id: "board" }),
    site("https://proofpoll.example", { client_id: "polls" }), site("https://asked.example", { has_authenticated: false }), site("https://alone.example"),
  ];
  const apps = appRows(dedupeLinkedApps([{ app_name: "ProofPoll", app_agent_pub_key: "k1", linked_at: 5, client_id: "polls" }, { app_name: "ProofPoll", app_agent_pub_key: "k2", linked_at: 6, client_id: "polls" }]), { polls: ["username"] }, sites, grants);
  assert.deepEqual([apps.length, apps[0].email, apps[0].sites.length, apps[0].agent_keys.length], [1, true, 1, 2]);
  const web: WebSite[] = [{ id: "7", clientId: "board", appName: "Openboard", permissions: ["username"] }];
  const rows = siteRows(web, sites, apps, grants);
  assert.deepEqual(rows.map((r) => [r.name, r.kind, r.email, r.sites.length]), [
    ["flowsta.com", "flowsta", false, 1],
    ["dev.flowsta.com", "address", false, 1],
    ["Openboard", "signed-in", true, 1],
    ["alone.example", "address", false, 1],
    ["Recipe Box", "email-only", true, 0],
  ]);
  assert.deepEqual(siteRows([], [], [], []).map((r) => r.name), ["flowsta.com"]);
});

test("a site's line says its address and when it was used", () => {
  const now = new Date(2026, 11, 30, 12).getTime();
  const at = (y: number, m: number, d: number) => new Date(y, m, d, 9).getTime();
  assert.deepEqual([whenWords(at(2026, 11, 30), now), whenWords(at(2026, 11, 29), now), whenWords(at(2026, 11, 19), now)], ["today", "yesterday", "on December 19, 2026"]);
  const base = siteRows([{ id: "1", appName: "Openboard", clientId: "b", firstConnectedAt: at(2026, 11, 19) }], [], [], [])[1];
  assert.equal(siteLine(base, now, true), "Connected on December 19, 2026");
  assert.equal(siteLine({ ...base, address: "openboard.example", last_used: at(2026, 11, 29) }, now, true), "openboard.example · last used yesterday");
  assert.equal(siteLine({ ...base, name: "openboard.example", last_used: at(2026, 11, 29) }, now, true), "Last used yesterday");
  // Flowsta's own date counts where this device has none, and an address that only asked was not used.
  const web = siteRows([{ id: "1", appName: "O", clientId: "b", lastUsedAt: at(2026, 11, 29) }], [site("https://o.example", { client_id: "b", last_sign_in: null })], [], [])[1];
  assert.equal(siteLine(web, now, true), "o.example · last used yesterday");
  const kept = siteRows([], [site("https://kept.example", { has_authenticated: false, trusted: true, last_request: 0, last_sign_in: null })], [], [])[1];
  assert.equal(siteLine(kept, now, true), "Signs you in without asking");
  assert.equal(siteRows([{ id: "1", connectionType: "password" }], [], [], [])[1].kind, "password");
  const main = siteRows([], [], [], [])[0];
  assert.deepEqual([siteLine(main, now, true), siteLine(main, now, false)], ["Your Flowsta account", "Not linked yet"]);
});

test("disconnecting says that the email stops only where it has it", () => {
  assert.ok(disconnectWords("app", true).endsWith("It stops getting your email address."));
  assert.ok(!disconnectWords("site", false).includes("email"));
});

test("what another page asked for opens its row, wherever it is listed now", () => {
  const sites = [site("https://openboard.example", { client_id: "board" }), site("https://polls.example", { client_id: "polls" })];
  const apps = appRows(dedupeLinkedApps([{ app_name: "ProofPoll", app_agent_pub_key: "k", linked_at: 5, client_id: "polls" }]), {}, sites, []);
  const rows = siteRows([{ id: "7", clientId: "board", appName: "Openboard" }], sites, apps, []);
  assert.deepEqual(asked("websites", apps, rows), { part: 2, row: null });
  assert.deepEqual(asked("app:ProofPoll", apps, rows), { part: 1, row: "polls" });
  assert.deepEqual(asked("site:openboard.example", apps, rows), { part: 2, row: "web:7" });
  assert.deepEqual(asked("app:Openboard", apps, rows), { part: 2, row: "web:7" }, "a website the email was shared with");
  assert.deepEqual(asked("site:polls.example", apps, rows), { part: 1, row: "polls" }, "an address of an app");
  assert.deepEqual(asked("app:Gone", apps, rows), { part: 1, row: null });
});

test("programs are listed under Flowsta Vault, each by itself, and are no apps", () => {
  const day = 24 * 60 * 60;
  const now = new Date(2026, 11, 30, 12).getTime();
  const tool = { app_name: "Flowsta command line", client_id: "tool", linked_at: 5 };
  const program = (name: string, over = {}) => ({ name, runs_from: "~/bin/x", used_at: now / 1000, paused: false, ...over });
  const linked = [
    { ...tool, app_agent_pub_key: "k0" },
    { ...tool, app_agent_pub_key: "k1", linked_at: 9, program: program("Release script", { paused: true }) },
    { ...tool, app_agent_pub_key: "k2", linked_at: 8, teams_listed: true, program: program("Claude Code", { used_at: now / 1000 - day }) },
  ];
  assert.deepEqual(dedupeLinkedApps(linked).map((a) => a.agent_keys), [["k0"]]);
  const rows = programRows(linked);
  assert.deepEqual(rows.map((p) => [p.key, p.name, p.teams]), [["k2", "Claude Code", true], ["k1", "Release script", false]]);
  assert.equal(programsLine(rows), "Used by Claude Code and Release script");
  assert.equal(programsLine([...rows, rows[0]]), "Used by 3 programs");
  assert.deepEqual(rows.map((p) => programUsed(p, now)), ["Used yesterday", "Paused. It can't ask you for anything."]);
  assert.match(programMay(rows[0]), /^It sees your teams/);
  assert.match(programMay(rows[1]), /asks before it sees your teams/);
  assert.deepEqual(connectedOnes(linked).map((a) => [a.app_name, a.row]), [["Flowsta command line", undefined], ["Release script", VAULT_ROW], ["Claude Code", VAULT_ROW]]);
  assert.deepEqual(asked(`app:${VAULT_ROW}`, [], []), { part: 1, row: VAULT_ROW });
});
