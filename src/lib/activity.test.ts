import assert from "node:assert/strict";
import { test } from "node:test";
import { buildFeed, groups, pick, type ActivityLogEntry, type AgreementActivity } from "./activity";

const feed = (over: Partial<Parameters<typeof buildFeed>[0]> = {}) => buildFeed({ log: [], sigs: [], sigsLoaded: true, stats: null, linkedApps: [], ...over });
const log = (kind: string, label: string, over: Partial<ActivityLogEntry> = {}): ActivityLogEntry => ({ at: 100, kind, label, ...over });
const agreed = (kind: string, over: Partial<AgreementActivity> = {}): AgreementActivity => ({ key: "k", title: "Shared tools", kind, who: "me", who_name: null, mine: true, at: 1_000_000, in_force: false, ...over });
const said = (items: ReturnType<typeof feed>) => items.map((i) => [i.says, i.detail]);

test("a sign-in is said to the person, with whether it asked and what it got", () => {
  const one = (detail: string | null) => said(feed({ log: [log("sign_in", "Signed in to Openboard", { detail, origin: "https://openboard.example" })] }))[0];
  assert.deepEqual(one(null), ["You signed in to Openboard", null]);
  assert.deepEqual(one("Remembered site - no dialog"), ["You signed in to Openboard", "Without asking, as you chose"]);
  assert.deepEqual(one("Your email was shared"), ["You signed in to Openboard", "It got your email address"]);
  assert.deepEqual(said(feed({ log: [log("relay_approved", "Approved a sign-in to Openboard from another device", { app_name: "Openboard", detail: "Your email was shared" })] })), [["You approved a sign-in on another device", "Openboard, it got your email address"]]);
});

test("a sign-in through Flowsta's own page leads to the website it was for", () => {
  const goes = (label: string, origin: string) => feed({ log: [log("sign_in", label, { origin })] })[0].goes;
  assert.deepEqual(goes("Signed in to Openboard", "https://login.flowsta.com"), { to: "site", name: "Openboard" });
  assert.deepEqual(goes("Signed in to Flowsta", "https://www.flowsta.com"), { to: "site", name: "www.flowsta.com" });
  assert.deepEqual(goes("Signed in to Openboard", "https://openboard.example"), { to: "site", name: "openboard.example" });
});

test("an email address shared with a sign-in is said once, in its own line", () => {
  const lines = said(feed({ log: [log("sign_in", "Signed in to Openboard", { app_name: "Openboard", detail: "Your email was shared" }), log("email_shared", "x", { app_name: "Openboard", at: 101 })] }));
  assert.deepEqual(lines, [["You shared your email address with Openboard", null], ["You signed in to Openboard", null]]);
});

test("a device just added says so once, and an export that could not have all of it is not everything", () => {
  assert.deepEqual(said(feed({ log: [log("device_added", "Added Tablet as one of your devices", { device: "Laptop" }), log("device_joined", "x", { at: 160 })] })), [["You added this device", null]]);
  assert.deepEqual(said(feed({ log: [log("exported_part", "x", { detail: "Without your private data" })] })), [["You exported what could be read", "Without your private data"]]);
  assert.deepEqual(said(feed({ agreements: [agreed("sign", { signed_for: "Garden Club" })] })), [["You signed “Shared tools”", "For Garden Club"]]);
});

test("a kind that is not known keeps the words it was written with", () => {
  assert.deepEqual(said(feed({ log: [log("something_new", "Something new happened", { detail: "more" })] })), [["Something new happened", "more"]]);
});

test("what another device did names it, and one thing told by several devices is one line", () => {
  assert.deepEqual(said(feed({ log: [log("password_changed", "Changed your password", { device: "Office desktop" })] })), [["You changed your password", "On Office desktop"]]);
  assert.deepEqual(said(feed({ log: [log("identity_restored", "x", { device: "Laptop" })] })), [["You brought your identity back", "On Laptop"]]);
  // Seen from a third device: the one that added it, the one added, and this one all wrote it down.
  const third = feed({
    log: [
      log("device_added", "Added Tablet as one of your devices", { device: "Laptop" }),
      log("device_joined", "Added this device to your identity", { device: "Tablet" }),
      log("device_added_elsewhere", "Tablet was added to your identity", { detail: "Not you? Remove it in Settings, Devices." }),
    ],
  });
  assert.deepEqual(said(third), [["Tablet was added to your identity", "Not you? Remove it in Settings, Devices."]]);
  assert.deepEqual(said(feed({ log: [log("app_unlinked", "Unlinked ProofPoll", { app_name: "ProofPoll", device: "Laptop" }), log("app_unlinked_elsewhere", "x", { app_name: "ProofPoll" })] })), [["You disconnected ProofPoll", "On Laptop"]]);
});

test("agreements: one press is one line, and the signature that finished it says so", () => {
  const lines = [agreed("made"), agreed("sign"), agreed("sign", { who: "hill", who_name: "Hill School", mine: false, at: 9_000_000, in_force: true })];
  assert.deepEqual(said(feed({ agreements: lines })), [["“Shared tools” is in force", "Hill School signed"], ["You signed “Shared tools”", null]]);
  assert.deepEqual(said(feed({ agreements: [agreed("made")] })), [["You sent “Shared tools”", null]]);
  assert.deepEqual(said(feed({ agreements: [agreed("sign", { in_force: true })] })), [["You signed “Shared tools”", "It is in force"]]);
  assert.deepEqual(said(feed({ agreements: [agreed("decline", { mine: false, who: "x" })] })), [["Someone declined “Shared tools”", null]]);
});

test("a file, an app and a save each lead to what they are about; copies and the moved account are left out", () => {
  const items = feed({
    sigs: [{ signed_at: 5_000_000, fileName: "Harbor.jpg", action_hash: "h" }],
    linkedApps: [{ app_name: "Field Notes", linked_at: 4000 }],
    stats: { apps: [{ client_id: "polls", app_name: "ProofPoll", last_backup_at: 3000 }, { client_id: "polls", app_name: "ProofPoll", last_backup_at: 3000, from_device: "x" }, { client_id: "flowsta", app_name: "flowsta", last_backup_at: 3000 }] },
  });
  assert.deepEqual(items.map((i) => i.goes), [{ to: "creation", hash: "h" }, { to: "app", name: "Field Notes" }, { to: "saved", client_id: "polls" }]);
  assert.equal(feed({ sigs: [{ signed_at: 5_000_000 }], sigsLoaded: false }).length, 0);
});

test("the choices and the find field", () => {
  const items = feed({ log: [log("sign_in", "Signed in to Openboard")], agreements: [agreed("sign")] });
  assert.equal(pick(items, "signed", "").length, 1);
  assert.equal(pick(items, null, " OPEN ").length, 1);
  assert.equal(pick(items, "apps", "").length, 0);
});

test("the parts: today, yesterday, the rest of the month, then months", () => {
  const now = new Date(2026, 11, 30, 15).getTime();
  const at = (...d: [number, number, number, number]) => new Date(...d).getTime() / 1000;
  const items = feed({ log: [at(2026, 11, 30, 9), at(2026, 11, 29, 9), at(2026, 11, 3, 9), at(2026, 10, 3, 9), at(2025, 11, 3, 9)].map((t) => log("password_changed", "x", { at: t })) });
  const parts = groups(items, now);
  assert.equal(parts.length, 5);
  assert.deepEqual(parts.slice(0, 2).map((p) => p.title), ["Today", "Yesterday"]);
  assert.match(parts[2].title, /^Earlier in /);
  assert.match(parts[4].title, /2025$/);
});
