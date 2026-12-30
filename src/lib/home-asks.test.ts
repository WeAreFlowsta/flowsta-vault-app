import assert from "node:assert/strict";
import { test } from "node:test";
import { asksForExport, homeAsks, type HomeAskFacts } from "./home-asks";

const made: HomeAskFacts = { deviceHosted: true, username: null, editing: false, email: null, pendingEmail: null, unconfirmed: false, joined: false, settingUp: false, known: false };

test("an identity made without an email is asked for one, then waits for its link, then picks a username", () => {
  assert.deepEqual(homeAsks({ ...made, unconfirmed: true }), { email: "add", then: "nothing" });
  assert.deepEqual(homeAsks({ ...made, pendingEmail: "sam@example.com" }), { email: "waiting", then: "nothing" });
  assert.deepEqual(homeAsks({ ...made, email: "sam@example.com" }), { email: null, then: "name" });
});

test("an email given at setup is confirmed before the username", () => {
  assert.deepEqual(homeAsks({ ...made, email: "sam@example.com", unconfirmed: true }), { email: null, then: "confirm" });
  assert.deepEqual(homeAsks({ ...made, email: "sam@example.com", unconfirmed: true, username: "sam" }), { email: null, then: "nothing" });
});

test("a device that joined waits for its own data before it asks, and asks beside a username", () => {
  const joined = { ...made, joined: true, known: true, username: "sam" };
  assert.deepEqual(homeAsks({ ...joined, settingUp: true }), { email: null, then: "nothing" });
  assert.deepEqual(homeAsks(joined), { email: "add", then: "nothing" });
  assert.deepEqual(homeAsks({ ...joined, editing: true }), { email: null, then: "name" });
});

test("one question at a time after an identity came back", () => {
  assert.equal(asksForExport({ pending: true, known: true, card: { kind: "ask" } }), false);
  assert.equal(asksForExport({ pending: true, known: false, card: null }), false);
  assert.equal(asksForExport({ pending: true, known: true, card: null }), true);
  assert.equal(asksForExport({ pending: false, known: true, card: null }), false);
});
