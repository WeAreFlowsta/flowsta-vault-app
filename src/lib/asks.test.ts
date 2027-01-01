import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { changeSignatureAsk, emailAsk, fileAsk, fromWords, isShare, linkAsk, pageOf, profileAsk, rawSignAsk, relayAsk, sealAsk, secretSetAsk, secretUseAsk, signInAsk, signInName, siteOf, standWords, teamAsk, toProve, waitingBehindLock, type AskWords } from "./asks";

const signIn = (over = {}) => ({ app_name: "Openboard", origin: "https://openboard.example", reason: null, ...over });
const link = (over = {}) => ({ app_name: "Field Notes", origin: "yoai://notes", organization_name: "Harbor Labs", scopes: ["display_name", "username", "holochain"], description: null, replacing_existing: false, ...over });
const facts = (words: AskWords) => Object.fromEntries(words.facts.map((f) => [f.label, f.value]));

test("a website is known by its address, an app on this device is not one", () => {
  assert.equal(siteOf("https://openboard.example"), "openboard.example");
  assert.equal(siteOf("http://localhost:4180"), "localhost:4180");
  for (const app of ["yoai://notes", "http://tauri.localhost", "https://tauri.localhost", null]) assert.equal(siteOf(app), null);
  assert.equal(fromWords("yoai://notes"), "On this device");
  assert.equal(siteOf("https://tauri.localhost.elsewhere.example"), "tauri.localhost.elsewhere.example");
});

test("a page without an address never passes for an app on this device", () => {
  for (const page of ["null", "browser://no-origin", "file://", "data:", "blob:https://a.example"]) {
    assert.equal(pageOf(page), "a web page that hides its address", page);
    assert.equal(fromWords(page), "A web page that hides its address");
    const ask = signInAsk(signIn({ app_name: "Your Bank", origin: page }));
    assert.deepEqual([ask.title, ask.name, ask.from], ["Sign in to a web page that hides its address?", "A web page that hides its address", "Calls itself “Your Bank”"]);
    // Not even where the address is on the maker's list.
    const connect = linkAsk(link({ origin: page, origin_registered: true }), null);
    assert.deepEqual([connect.title, connect.from], ["Let a web page that hides its address connect as Field Notes?", "Wants to connect as Field Notes"]);
    assert.equal(facts(fileAsk({ app_name: "Your Bank", label: null, origin: page }))["Goes to"], "A web page that hides its address. The Vault does not make it public");
  }
  assert.equal(pageOf("chrome-extension://abcdef"), "a browser extension");
  assert.equal(emailAsk(signIn({ origin: "null" }), null, null).title, "A web page that hides its address asks for an email");
  for (const other of [null, "yoai://notes", "tauri://localhost", "https://a.example"]) assert.equal(pageOf(other), null);
});

test("that a person uses an app elsewhere is said only of the app itself", () => {
  const says = (words: AskWords) => words.says.join(" ");
  assert.doesNotMatch(says(signInAsk(signIn(), true)), /another of your devices/);
  assert.match(says(signInAsk(signIn({ known_name: "Openboard" }), true)), /another of your devices/);
  assert.doesNotMatch(says(linkAsk(link({ origin: "https://elsewhere.example", origin_registered: null }), null, true)), /another of your devices/);
  assert.match(says(linkAsk(link({ origin_registered: true }), null, true)), /another of your devices/);
});

test("Flowsta's own page asks to share the email with an app by name", () => {
  const share = signIn({ app_name: "Flowsta", origin: "https://login.flowsta.com", reason: "Share your email with Recipe Box", scopes: ["email"], share_email: "sam@example.com", bound: true });
  const ask = signInAsk(share);
  assert.deepEqual([ask.title, ask.name, ask.yes], ["Share your email with Recipe Box?", "Recipe Box", "Share"]);
  assert.deepEqual(facts(ask), { "Your email": "sam@example.com" });
  assert.equal(isShare({ ...share, origin: "https://elsewhere.example" }), false);
});

test("a sign-in is named by what the Vault knows, never by what a page calls itself", () => {
  const unknown = signInAsk(signIn({ app_name: "Your Bank" }));
  assert.equal(unknown.title, "Sign in to openboard.example?");
  assert.deepEqual([unknown.name, unknown.from], ["openboard.example", "Calls itself “Your Bank”"]);
  const known = signInAsk(signIn({ app_name: "Your Bank", known_name: "Openboard" }));
  assert.deepEqual([known.title, known.name, known.from], ["Sign in to Openboard?", "Openboard", "openboard.example"]);
  // A page's reason names the app only on Flowsta's own sign-in page.
  assert.equal(signInName(signIn({ reason: "Sign in to Your Bank" })), "openboard.example");
  assert.equal(signInName(signIn({ app_name: "Flowsta", origin: "https://login.flowsta.com", reason: "Sign in to Website-dev" })), "Website-dev");
  assert.equal(signInName(signIn({ app_name: "Flowsta", origin: "https://notflowsta.com", reason: "Sign in to Website-dev" })), "notflowsta.com");
  assert.equal(signInName(signIn({ app_name: "Notes", origin: "yoai://notes" })), "Notes");
});

test("a sign-in says what the app gets, and only that", () => {
  assert.deepEqual(facts(signInAsk(signIn())), { "It gets": "Your permanent ID" });
  // It asks for the profile, but it is not known to be that app: it cannot read one.
  assert.deepEqual(facts(signInAsk(signIn({ scopes: ["profile"] }))), { "It gets": "Your permanent ID" });
  assert.deepEqual(signInAsk(signIn({ share_email: "sam@example.com" })).says, ["It can keep the address and write to you."]);
  const more = signInAsk(signIn({ known_name: "Openboard", bound: true, scopes: ["openid", "profile", "email"], share_email: "sam@example.com" }), true);
  assert.deepEqual(facts(more), { "It gets": "Your name, username, picture and permanent ID", "And your email": "sam@example.com" });
  assert.equal(more.says.length, 2);
  assert.equal(facts(signInAsk(signIn({ reason: "To post your notice" })))["It says"], "To post your notice");
});

test("an app that asks for an email: add one, confirm the one there is, and what to do after", () => {
  const add = emailAsk(signIn({ known_name: "Recipe Box" }), null, null);
  assert.deepEqual([add.title, add.yes, add.no], ["Recipe Box asks for an email", "Send link", "Not now"]);
  const held = emailAsk(signIn(), "sam@example.com", null);
  assert.equal(held.yes, "Send again");
  assert.match(held.says[0], /sam@example\.com/);
  const sent = emailAsk(signIn({ known_name: "Recipe Box" }), null, { done: "sent", to: "sam@example.com" });
  assert.deepEqual([sent.title, sent.says[0], sent.yes], ["Check your email", "Open the link we sent to sam@example.com. Then sign in to Recipe Box again.", "Done"]);
  assert.equal(emailAsk(signIn({ known_name: "Recipe Box" }), null, { done: "confirmed", to: "x" }).says[0], "Sign in to Recipe Box again.");
});

test("a sign-in on another device warns first, and its no says it was not them", () => {
  const claim = { app_name: "Openboard", ua_family: "Chrome", ip_prefix: "203.0", share_email: null, app_scopes: ["email"], email_missing: true };
  const there = relayAsk(claim, false);
  assert.deepEqual([there.title, there.name, there.from, there.no], ["Sign in to Openboard there?", "Another device", "Chrome", "It wasn't me"]);
  assert.equal(there.warn?.[1], "If someone gave you this code, it is a scam.");
  assert.equal(facts(there).Near, "203.0.x.x");
  assert.equal(facts(there)["It asks for an email"], "You have not added one, so it gets none");
  const here = relayAsk(claim, true);
  assert.equal(here.title, "Sign in to Openboard?");
  assert.doesNotMatch(here.warn!.join(" "), /code/);
  assert.match(here.warn!.join(" "), /scam/);
  assert.equal(relayAsk({ ...claim, ua_family: "browser" }, true).from, "A browser");
  for (const nowhere of ["unknown", "2001:db8::1", "", null]) assert.equal(facts(relayAsk({ ...claim, ip_prefix: nowhere }, false)).Near, undefined);
});

test("an app connects by its own name; a website whose address nobody vouched for by its address", () => {
  const app = linkAsk(link(), null);
  assert.deepEqual([app.title, app.name, app.from, app.yes], ["Connect Field Notes?", "Field Notes", "On this device · by Harbor Labs", "Connect"]);
  assert.equal(facts(app)["It can"], "Sign in and back up as you");
  assert.equal(app.warn, undefined);
  assert.match(app.says[0], /has not said where it connects from, so this is not checked/);
  assert.deepEqual(linkAsk(link({ origin_registered: true }), null).says, []);
  const vouched = linkAsk(link({ origin: "http://localhost:4180", origin_registered: true, already_linked_from: "yoai://notes" }), null);
  assert.deepEqual([vouched.title, vouched.from, vouched.warn?.[0]], ["Connect Field Notes again?", "localhost:4180 · by Harbor Labs", "It is connected from an app on this device already"]);
  const not = linkAsk(link({ origin: "https://elsewhere.example", origin_registered: null, already_linked_from: "https://notes.example" }), null);
  assert.deepEqual([not.title, not.name, not.from, not.warn?.[0]], ["Let elsewhere.example connect as Field Notes?", "elsewhere.example", "Wants to connect as Field Notes", "It is connected from notes.example already"]);
  assert.match(not.says[0], /has not said where it connects from/);
});

test("a permission this Vault has no words for is still named", () => {
  assert.equal(facts(linkAsk(link({ scopes: ["did", "calendar"] }), null))["It also asks for"], "calendar");
  assert.equal(linkAsk(link({ replacing_existing: true }), null).yes, "Update");
  assert.match(facts(linkAsk(link({ scopes: ["email"] }), "sam@example.com"))["And your email"], /^sam@example\.com, when/);
});

test("a file says what becomes public and what it uses", () => {
  const file = (over = {}) => fileAsk({ app_name: "Openboard", known_name: "Openboard", label: "Winter fair.png", origin: "https://openboard.example", commit: true, ...over });
  assert.equal(file().title, "Sign “Winter fair.png”?");
  assert.equal(file({ label: null }).title, "Sign this file?");
  assert.equal(facts(file({ quota_remaining: 1 })).Uses, "Your last signature this month");
  assert.equal(facts(file({ quota_remaining: 12 })).Uses, "1 of your 12 signatures left this month");
  assert.equal(facts(file({ quota_remaining: 12, sponsored_by: "Openboard" })).Uses, "None of yours: Openboard pays for it");
  assert.equal(facts(file({ quota_remaining: 1, sponsor_exhausted: true })).Uses, "Your last signature this month. Openboard has none left to give");
  assert.equal(facts(file({ sponsor_exhausted: true })).Uses, "1 of your own signatures. Openboard has none left to give");
  assert.ok(facts(file({ amends: true })).Replaces);
  // Nothing is published: nothing is said of the allowance either.
  assert.deepEqual(facts(file({ commit: false, quota_remaining: 3 })), { "Goes to": "Openboard. The Vault does not make it public" });
  // A website that is not connected cannot choose the name it is shown under.
  const unknown = file({ app_name: "Your Bank", known_name: null, commit: false });
  assert.deepEqual([unknown.name, unknown.from], ["openboard.example", "Calls itself “Your Bank”"]);
  assert.equal(file({ app_name: "Sign It", known_name: null, origin: "https://sign-it.flowsta.com" }).name, "Sign It");
});

test("a file says everything that is published with it, and nothing where nothing is", () => {
  const with_ = { intent: "approval", ai_generation: "assisted", content_rights: { license: "cc-by", ai_training: "not_allowed", commercial_licensing: "open_to_licensing", contact_preference: "allow_contact_requests" }, comment: " Second version ", picture: "data:image/png;base64,AAAA" };
  const file = (over = {}) => facts(fileAsk({ app_name: "Openboard", known_name: "Openboard", label: null, origin: "https://openboard.example", commit: true, ...with_, ...over }));
  assert.deepEqual(file(), {
    Public: "That you signed it, and when. With this small picture of it",
    "You sign as": "Someone who approves it",
    "Made with AI": "In part",
    License: "Free to share with credit",
    "AI training on it": "Do not use it",
    "Asking you for a license": "Yes",
    "Writing to you about it": "Yes",
    "Your note": "“Second version”",
  });
  // An answer the Vault has no words for is shown as it came, never left out.
  assert.equal(file({ ai_generation: "partly", content_rights: { license: "house-rules" } }).License, "house-rules");
  assert.equal(file({ intent: "authorship" })["You sign as"], undefined);
  // A picture that cannot be shown here is still told of, and never fetched.
  assert.match(file({ picture: "data:image/tiff;base64,AAAA" }).Public, /With a small picture/);
  // Given to the app alone: none of it is published.
  assert.deepEqual(Object.keys(file({ commit: false })), ["Goes to"]);
});

test("a change says which creation it is about, where the Vault has it", () => {
  const withdraw = { op: "revoke", origin: null, detail: "Wrong file" };
  assert.deepEqual(facts(changeSignatureAsk(withdraw)), { Reason: "Wrong file" });
  assert.match(facts(changeSignatureAsk(withdraw, { fileName: "Harbor.jpg", signed_at: Date.UTC(2026, 11, 20, 12) })).Creation, /^“Harbor\.jpg”, signed December \d+, 2026$/);
  assert.equal(facts(profileAsk({ origin: null, display_name: null, picture_changed: true, picture: "https://pictures.example/a/b.png" })).Picture, "A new one, from pictures.example");
});

test("what waits behind the lock is named for what it is, and by whom the Vault knows it to be", () => {
  const site = { reason: "sign-in", origin: "https://openboard.example", label: "Sign in to Your Bank" };
  assert.deepEqual(waitingBehindLock(site), { title: "openboard.example is waiting", body: "Unlock to answer its sign-in." });
  assert.equal(waitingBehindLock({ ...site, app_name: "Openboard" }).title, "Openboard is waiting");
  assert.equal(waitingBehindLock({ ...site, origin: "https://login.flowsta.com", label: "Sign in to Website-dev" }).title, "Website-dev is waiting");
  assert.equal(waitingBehindLock({ ...site, origin: "null" }).title, "A web page that hides its address is waiting");
  const titles = ["sign", "revoke", "thumbnail", "profile"].map((reason) => waitingBehindLock({ reason, origin: "https://flowsta.com" }).title);
  assert.equal(new Set(titles).size, 4);
});

test("a command says what it runs, and how long a yes can stand", () => {
  const r = { app_name: "Claude Code", origin: null, team: "Tool Co", secret: "Shop website", command: "npm run publish", cwd: "~/shop" };
  assert.equal(secretUseAsk(r).title, "Run this with Tool Co's “Shop website”?");
  assert.deepEqual(secretUseAsk(r).facts[0], { label: "Command", value: "npm run publish", code: true });
  assert.equal(standWords(r), "");
  assert.equal(standWords({ ...r, stand_minutes: 60 }), "Don't ask about this command for an hour");
});

test("no window uses words the Vault does not use, and each has a question and two answers", () => {
  const who = { app_name: "Openboard", origin: "https://openboard.example" };
  const all: AskWords[] = [
    signInAsk(signIn()), signInAsk(signIn({ scopes: ["profile"], share_email: "a@b.co" }), true), emailAsk(signIn(), null, null), linkAsk(link(), null, true),
    relayAsk({ app_name: "Openboard", ua_family: null, ip_prefix: null, share_email: null }, true), fileAsk({ ...who, label: null }), rawSignAsk({ ...who, payload_bytes: 2048 }),
    changeSignatureAsk({ op: "revoke", origin: null, detail: "Wrong file" }), changeSignatureAsk({ op: "thumbnail", origin: null, detail: null }),
    profileAsk({ origin: null, display_name: "Sam", picture_changed: true, picture_reset: true }), sealAsk(who), teamAsk({ id: "1", ...who }), secretSetAsk({ id: "1", ...who, team: "Tool Co", secret: "deploy_key" }),
    secretUseAsk({ ...who, team: "Tool Co", secret: "k", command: "ls", cwd: "/" }),
  ];
  for (const one of all) {
    const text = [one.name, one.from, one.title, ...(one.warn ?? []), ...one.facts.flatMap((f) => [f.label, f.value]), ...one.says, one.no, one.yes].join(" ");
    assert.doesNotMatch(text, /[—–]|undefined|null|\bcomputer\b|public key|private key|agent|hash|quota|revoke|\bdeny\b/i, text);
    assert.doesNotMatch(text, /\bDID\b/);
    assert.match(one.title, /\?$|email$/, one.title);
    assert.ok(one.no && one.yes);
  }
});

test("a program says what it is called, and the Vault says where it runs from", () => {
  const first = linkAsk(link({ program: { name: "Claude Code", runs_from: "~/.local/bin/claude" } }), null);
  assert.deepEqual([first.title, first.name, first.from, first.no, first.yes, first.warn], ["A new program wants to connect", "Claude Code", "On this device", "Not now", "Connect", undefined]);
  assert.deepEqual([facts(first)["Calls itself"], facts(first)["Runs from"]], ["Claude Code", "~/.local/bin/claude"]);
  assert.match(first.says.join(" "), /can't approve anything/);
  // Nothing of the tool's own registration is shown as if it were the program's.
  assert.doesNotMatch(JSON.stringify(first), /Field Notes|Harbor Labs/);
  assert.equal(facts(linkAsk(link({ program: { name: "x", runs_from: null } }), null))["Runs from"], "Your Vault could not tell");
});

test("a program that moved, or that uses another's name, is warned about", () => {
  const moved = linkAsk(link({ program: { name: "Claude Code", runs_from: "/tmp/claude", again: true, ran_from: "~/.local/bin/claude" } }), null);
  assert.deepEqual([moved.title, moved.warn?.[0]], ["Connect Claude Code again?", "It ran from ~/.local/bin/claude before"]);
  const second = linkAsk(link({ program: { name: "Claude Code", runs_from: "/tmp/claude", namesake: true } }), null);
  assert.equal(second.warn?.[0], "Another program called Claude Code is connected already");
});

test("a request that is answered and gone asks for no password, and no window reads it from the request itself", () => {
  assert.equal(toProve({ id: "r1", prove: true }), "r1");
  for (const none of [{ id: "r1" }, { id: "r1", prove: false }, null, undefined]) assert.equal(toProve(none), null);
  const windows = new URL("../components/requests/", import.meta.url);
  for (const file of readdirSync(windows)) assert.doesNotMatch(readFileSync(new URL(file, windows), "utf8"), /prove=\{(?!toProve\(|prove\b)/, file);
});
