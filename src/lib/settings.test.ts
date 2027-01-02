import assert from "node:assert/strict";
import { test } from "node:test";
import type { SaidHolds } from "./device-rules";
import { codeWhole, confirmFor, devicesCounted, deviceSaid, removeError, savesSaid, wordsError, wordsProblem, type DeviceRow } from "./devices-list";
import { emailProblem, knocked, knockLine, knocksLine, passwordProblem, settingsError, unlockError, versionSaid } from "./settings";

const NOW = new Date(2026, 11, 30, 15).getTime();
const MIN = 60_000;
const device = (over: Partial<DeviceRow> = {}): DeviceRow => ({ install_id: "b", name: "Office desktop", platform: "windows", added_at: 1, state: "up_to_date", record_at: NOW - 60 * MIN, ...over });
const holds = (records: number, setting_up = false): SaidHolds[] => [{ install_id: "b", holds: { records, setting_up } }];

test("a device has one mark, and is in sync only when it is on and said it holds the same", () => {
  const said = (over: Partial<DeviceRow>, has: SaidHolds[] = holds(10)) => deviceSaid(device(over), has, 10, NOW);
  assert.deepEqual(said({ heard_at: NOW - MIN }), { mark: "ok", says: "In sync", more: null });
  assert.equal(said({ heard_at: NOW - MIN }, []).says, "On now", "it has not said what it holds");
  assert.deepEqual(said({ heard_at: NOW - 60 * MIN }), { mark: "off", says: "Last seen today", more: null });
  assert.deepEqual(said({ heard_at: NOW - MIN }, holds(9)), { mark: "wait", says: "Syncing", more: "Getting 1 record from this device" });
  assert.equal(said({ heard_at: NOW - MIN }, holds(12)).more, "This device is getting 2 records from it");
  assert.equal(said({ heard_at: NOW - 60 * MIN }, holds(9)).more, "It does not have the newest yet");
  assert.deepEqual(said({ record_at: new Date(2026, 11, 3).getTime() }, []).more, "No longer have it? Remove it");
  assert.match(said({ record_at: new Date(2026, 11, 3).getTime() }, []).says, /^Last seen (?!on ).*3/);
});

test("a device that is on and locked says so", () => {
  assert.equal(deviceSaid(device({ heard_at: NOW - MIN, locked: true }), holds(10), 10, NOW).more, "Its Vault is locked");
});

test("this device, one being set up, one on an older Vault, and one removed", () => {
  const said = (over: Partial<DeviceRow>, has: SaidHolds[] = []) => deviceSaid(device(over), has, 10, NOW);
  assert.equal(said({ state: "this_device" }).says, "Open now");
  assert.equal(said({ state: "this_device_setting_up" }).mark, "wait");
  assert.deepEqual(said({ state: "setting_up", heard_at: NOW }, holds(4, true)), { mark: "wait", says: "Setting up", more: "4 of 10 records" });
  assert.equal(said({ state: "setting_up" }).more, "Open Flowsta Vault there to finish");
  assert.match(said({ state: "needs_update", needs_update_side: "this" }).more!, /^Update Flowsta Vault on this device/);
  assert.equal(said({ state: "removed", removing: true }).says, "Removing");
});

test("websites that knocked: Flowsta's own and this device's programs are not among them", () => {
  assert.deepEqual(["https://oldforum.example", "https://login.flowsta.com", "http://localhost:3000", "https://notflowsta.com", "x"].map((origin) => knocked({ origin, trusted: false, has_authenticated: false })), [true, false, false, true, false]);
  const site = { origin: "https://a.example", last_request: NOW / 1000, request_count: 1, trusted: false, has_authenticated: false };
  assert.equal(knocked({ ...site, has_authenticated: true }), false, "it learned who they are, with their yes");
  assert.equal(knockLine(site, NOW), "Asked once · today");
  assert.equal(knockLine({ ...site, request_count: 3 }, NOW), "Asked 3 times · last today");
  assert.deepEqual([knocksLine(0), knocksLine(2)], ["None so far", "2, and none learned who you are"]);
});

test("why an email or a password cannot be changed to what was typed", () => {
  assert.equal(emailProblem("nope", "a@example.com"), "Check the email address.");
  assert.equal(emailProblem(" A@example.com ", "a@example.com"), "That is your email already.");
  assert.equal(emailProblem("b@example.com", "a@example.com"), null);
  assert.equal(passwordProblem("", "x"), "Type the password you use now.");
  assert.equal(passwordProblem("old", "short"), "The new one needs at least 10 characters.");
  assert.equal(passwordProblem("Same-password-1", "Same-password-1"), "The new one is the same as the old one.");
  assert.equal(passwordProblem("old", "Another-good-one-7"), null);
});

test("what went wrong is said in words, never a code", () => {
  assert.equal(settingsError("api_unreachable: x"), "Flowsta could not be reached. Check your connection and try again.");
  assert.equal(settingsError("Failed to reach Flowsta: x"), "Flowsta could not be reached. Check your connection and try again.");
  for (const raw of ["device_remove_failed [500]", "Remove incomplete - x: Directory not empty (os error 39)", "not_allowed [403]"]) assert.equal(settingsError(raw), "That did not work. Try again in a moment.");
  assert.equal(settingsError("Failed to save settings: Operation not permitted"), "Failed to save settings: Operation not permitted");
  assert.equal(settingsError("Current password is incorrect"), "That is not the password you use now.");
  assert.equal(settingsError("some_code"), "That did not work. Try again in a moment.");
  assert.equal(settingsError("Error: Your Vault is busy."), "Your Vault is busy.");
});

test("what a device still gets, how many there are, and a code", () => {
  assert.equal(savesSaid(undefined), null);
  assert.equal(savesSaid({ records: 1, backups_wanted: 0, backups_pending: 0, setting_up: true }), null);
  assert.deepEqual(savesSaid({ records: 1, backups_wanted: 210e6, backups_pending: 126e6, setting_up: true }), { says: "84 MB of 210 MB of what your apps saved", part: 0.4 });
  assert.equal(devicesCounted([device(), device({ state: "removed" })]), "1 device");
  assert.equal(devicesCounted([device(), device()]), "2 devices");
  assert.deepEqual(["ABCD-EFGH-IJKL", "abcd efgh ijkl", "ABCD-EFGH"].map(codeWhole), [true, true, false]);
});

test("why a device was not removed", () => {
  assert.equal(removeError("api_unreachable: x"), "Flowsta could not be reached. Removing a device needs a connection.");
  assert.equal(removeError("not_allowed [403]"), "That device could not be removed. Try again.");
});

test("the 24 words: all of them, of this identity", () => {
  assert.equal(wordsProblem(" a b "), "It takes all 24 words.");
  assert.equal(wordsProblem(`  ${Array(24).fill("word").join("  ")}\n`), null);
  assert.equal(wordsError("That recovery phrase belongs to a different identity."), "Those words belong to another identity.");
  assert.match(wordsError("Invalid recovery phrase. Please check your words."), /^One of the words is not right/);
  assert.equal(wordsError("That did not work (503). Try again."), "That did not work. Try again in a moment.");
});

test("the version says what the Vault knows, never that there is nothing newer", () => {
  const u = { auto: true, version: "2.0.0", ready: null, notice: null, can_update: true };
  assert.equal(versionSaid(null), null);
  assert.equal(versionSaid(u), "Updates by itself");
  assert.equal(versionSaid({ ...u, auto: false }), "Does not update by itself");
  assert.equal(versionSaid({ ...u, can_update: false }), "This copy does not update itself");
  assert.match(versionSaid({ ...u, ready: { version: "2.0.1" } })!, /^2\.0\.1 is ready/);
});

test("why the Vault did not open", () => {
  assert.equal(unlockError("Wrong password"), "That is not the password. Try again.");
  // Said above the password, not under it as well.
  assert.equal(unlockError("device_removed"), "");
  assert.match(unlockError("Your vault file is damaged (bad nonce). Your password was right - restore this identity from its recovery phrase."), /^Your password is right/);
  assert.match(unlockError("Failed to read vault: os error 5"), /^Your Vault could not be opened\./);
});

test("a device is confirmed for the account first, and for teams where no recovery phrase stands behind it", () => {
  assert.equal(confirmFor({ device: "needs_confirming", enrollment: "in_force", for_teams: false }), "account");
  assert.equal(confirmFor({ device: "registered", enrollment: "in_force", for_teams: false }), "teams");
  assert.equal(confirmFor({ device: "registered", enrollment: "waiting", for_teams: false }), "teams");
  // With no words entered at all, the page has its own question for them.
  assert.equal(confirmFor({ device: "registered", enrollment: "none", for_teams: false }), null);
  assert.equal(confirmFor({ device: "registered", enrollment: "in_force", for_teams: true }), null);
  // An older answer says nothing of teams, and nobody is asked for nothing.
  assert.equal(confirmFor({ device: "registered", enrollment: "in_force" }), null);
  assert.equal(confirmFor({ device: "unknown", enrollment: null, for_teams: false }), null);
});
