import assert from "node:assert/strict";
import { test } from "node:test";
import { identitiesFound, identityId, identityLine, identityTitle, inOrder, sharesTitle, type IdentityEntry } from "./identities";

const one = (key: string, label: Partial<NonNullable<IdentityEntry["label"]>> | null, display_email: string | null = null): IdentityEntry => ({
  key,
  root: `/x/${key}`,
  active: false,
  label: label && { agent_pub_key: `uhCAk${key}`, display_name: null, username: null, profile_picture: null, email: null, ...label },
  display_email,
});

test("what an identity is called, and the line that tells two apart", () => {
  const sam = one("a", { display_name: "Sam Rivera", username: "samrivera", email: "sam@example.com" });
  assert.deepEqual([identityTitle(sam), identityLine(sam)], ["Sam Rivera", "@samrivera"]);
  assert.deepEqual([identityTitle(one("b", { username: "ada" })), identityLine(one("b", { username: "ada" }))], ["@ada", ""]);
  const old = one("legacy", null, "old@example.com");
  assert.deepEqual([identityTitle(old), identityLine(old)], ["old@example.com", "No username"]);
  assert.equal(identityTitle(one("c", {})), "Your identity");
  assert.deepEqual([identityId(sam), identityId(old)], ["did:flowsta:uhCAka", "legacy"]);
});

test("two of one name are told apart", () => {
  const list = [one("a", { display_name: "Sam", username: "sam" }), one("b", { display_name: "Sam" }), one("c", { display_name: "Ana" })];
  assert.deepEqual(list.map((e) => sharesTitle(e, list)), [true, true, false]);
});

test("last used first, then by name", () => {
  const list = [one("a", { display_name: "Zoe" }), one("b", { display_name: "Ana" }), one("c", { display_name: "Kim" })];
  assert.deepEqual(inOrder(list, {}).map(identityTitle), ["Ana", "Kim", "Zoe"]);
  assert.deepEqual(inOrder(list, { a: 5, c: 9 }).map(identityTitle), ["Kim", "Zoe", "Ana"]);
});

test("a few letters find it, with or without the @", () => {
  const list = [one("a", { display_name: "Rivera Prints", username: "rprints" }), one("b", { display_name: "Night Garden" }), one("c", null, "sam@example.com")];
  assert.deepEqual(identitiesFound(list, " @RPR").map((e) => e.key), ["a"]);
  assert.deepEqual(identitiesFound(list, "gard").map((e) => e.key), ["b"]);
  assert.deepEqual(identitiesFound(list, "example").map((e) => e.key), ["c"]);
  assert.equal(identitiesFound(list, "").length, 3);
  assert.equal(identitiesFound(list, "zzz").length, 0);
});
