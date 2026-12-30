import assert from "node:assert/strict";
import { test } from "node:test";
import { bars, begin, emailProblem, firstWrong, largePicture, movingSays, newSetup, pairProblem, passwordProblem, pickAsked, readySays, readyTitle, setupError, strengthOf, wordCount, wordsProblem } from "./setup";

test("a new identity takes four steps, a move three, and the short ways in show no bars", () => {
  assert.deepEqual((["details", "email", "phrase", "check", "work", "ready"] as const).map((step) => bars(step, "create")?.[0]), [1, 2, 3, 3, 3, 4]);
  assert.deepEqual((["signin", "twofa", "words", "oldphrase", "phrase", "check", "confirm", "work", "ready"] as const).map((step) => bars(step, "move")?.join("/")), ["1/3", "1/3", "2/3", "2/3", "2/3", "2/3", "2/3", "2/3", "3/3"]);
  assert.equal(bars("start", "create"), null);
  assert.equal(bars("restore", "restore"), null);
  assert.equal(bars("code", "pair"), null);
  assert.ok(largePicture("ready") && !largePicture("details"));
});

test("setup opens where the person goes on", () => {
  assert.equal(newSetup().flow, "create");
  assert.equal(newSetup("have").flow, "restore");
  assert.equal(newSetup("restore").step, "restore");
});

test("the line under a password says what it needs, and never calls a refused one good", () => {
  assert.deepEqual(strengthOf(""), { bars: 0, says: "At least 10 characters" });
  assert.deepEqual(strengthOf("short"), { bars: 1, says: "At least 10 characters" });
  assert.equal(strengthOf("lowercaseonly").bars, 1);
  assert.equal(strengthOf("password123").says, "Too easy to guess");
  assert.equal(strengthOf("Harbor-9-lem").says, "Good");
  assert.equal(strengthOf("Harbor-9-lemon-night").says, "Strong");
  for (const typed of ["", "short", "lowercaseonly", "password123", "Harbor-9-lem", "a long line of small words"]) assert.equal(passwordProblem(typed) === null, strengthOf(typed).bars > 1, typed);
});

test("24 words are counted as they are typed, however they are spaced", () => {
  const all = Array.from({ length: 24 }, (_, i) => `word${i}`).join("  \n");
  assert.equal(wordCount(""), "");
  assert.equal(wordCount("  Harbor \n violet "), "2 of 24 words");
  assert.equal(wordsProblem(all), null);
  assert.ok(wordsProblem("harbor violet"));
});

test("three different words are asked for, in order, and the wrong one is named", () => {
  const row = [0.5, 0.5, 0.1, 0.99];
  assert.deepEqual(pickAsked(() => row.shift() ?? 0), [2, 12, 23]);
  const words = Array.from({ length: 24 }, (_, i) => `word${i}`).join(" ");
  assert.equal(firstWrong(words, [2, 12, 23], [" Word2 ", "word12", "WORD23"]), -1);
  assert.equal(firstWrong(words, [2, 12, 23], ["word2", "word13", ""]), 1);
});

test("no code, status number or system error reaches the person", () => {
  for (const raw of [
    "registration_failed: something_new () [500]",
    "me_failed: unknown_error () [502]",
    "Error: Unexpected export bundle shape: missing field `x` at line 1",
    "Import failed on session: (os error 28)",
    "HTTP client build failed",
    "unauthorized",
    "Lookup key is 12 bytes (wanted 32)",
  ])
    assert.equal(setupError(raw), "That did not work. Try again in a moment.", raw);
  assert.match(setupError("api_unreachable: registration request failed: error sending request for url (https://x)"), /could not be reached/);
  assert.match(setupError("registration_failed: email_already_registered () [409]"), /This address has an identity already/);
  assert.match(setupError("registration_failed: rate_limited () [429]"), /too often/);
  assert.match(setupError("Invalid recovery phrase"), /Check each word/);
  // A whole sentence written for a person is shown as it is.
  assert.equal(setupError("Your device's clock is about 9 minutes ahead of the real time. Turn on automatic date and time in your system settings, then try again."), "Your device's clock is about 9 minutes ahead of the real time. Turn on automatic date and time in your system settings, then try again.");
  for (const raw of ["Invalid credentials", "Invalid email or password"]) assert.match(setupError(raw), /^That is not the right email/);
  assert.match(setupError("Invalid 2FA code"), /shows now/);
  assert.match(setupError("2FA session expired. Please login again."), /sign in again/);
  for (const moved of ["device_hosted_account", "This account signs in with Flowsta Vault, not a password"]) assert.match(setupError(moved), /I already have one/);
  assert.match(setupError("Password reset not available"), /sign in with your password/);
  assert.match(setupError("rate_limited", { noEmail: true }), /tomorrow/);
  // Beside another identity there is no link to move an account with.
  assert.doesNotMatch(setupError("not_device_hosted", { adding: true }), /choose/);
});

test("what one way in left behind never goes into another", () => {
  const s = newSetup();
  begin(s, "move");
  Object.assign(s, { words: "an older account's", checked: true, typed: ["a", "b", "c"], older: true, name: "Sam", password: "kept" });
  begin(s, "create");
  assert.deepEqual([s.words, s.checked, s.typed, s.older, s.flow], ["", false, ["", "", ""], false, "create"]);
  assert.deepEqual([s.name, s.password], ["Sam", "kept"]);
  // The same way again keeps them: they may be on paper by now.
  s.words = "made here";
  begin(s, "create");
  assert.equal(s.words, "made here");
  for (const step of ["have", "pair", "code", "restore"] as const) assert.equal(bars(step, "create"), null);
});

test("why another device could not add this one", () => {
  assert.match(pairProblem("pair_closed"), /stopped on your other device/);
  assert.match(pairProblem("mailbox_gone"), /not used in time/);
  assert.match(pairProblem("api_unreachable: x"), /recovery phrase/);
  assert.equal(pairProblem("malformed_thing"), "That did not work. Try again in a moment.");
});

test("what is said at the end fits the way in", () => {
  assert.equal(readyTitle({ flow: "create", who: { id: "x", name: "" } }), "This is you");
  assert.equal(readyTitle({ flow: "create", who: { id: "x", name: "Sam" } }), "Sam");
  assert.equal(readyTitle({ flow: "restore", who: { id: "x", name: "Sam" } }), "Welcome back, Sam");
  assert.match(readySays({ flow: "pair" }), /both are on/);
  assert.equal(new Set((["create", "restore", "pair", "move"] as const).map((flow) => readySays({ flow }))).size, 4);
  assert.equal(movingSays("anything new"), "Making your Vault on this device");
  assert.ok(emailProblem("sam@") && !emailProblem(" Sam@Example.com "));
});
