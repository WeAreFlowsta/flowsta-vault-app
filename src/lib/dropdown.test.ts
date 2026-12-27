import assert from "node:assert/strict";
import { test } from "node:test";
import { found, opensUp } from "./dropdown";

const teams = [
  { value: "a", label: "Garden Club", note: "12 members" },
  { value: "b", label: "Film Night" },
  { value: "c", label: "Élan Co" },
];
const values = (typed: string) => found(teams, typed).map((c) => c.value);

test("a drop-down's search leaves every choice when nothing is typed", () => {
  assert.deepEqual(found(teams, "  "), teams);
});

test("a drop-down's search finds by any word, in the name or the second line, whatever the case or accent", () => {
  assert.deepEqual(values("club gard"), ["a"]);
  assert.deepEqual(values("MEMBERS"), ["a"]);
  assert.deepEqual(values("elan"), ["c"]);
  assert.deepEqual(values("zebra"), []);
});

test("a drop-down opens upward only when there is no room below and more above", () => {
  assert.equal(opensUp(100, 150, 750), false);
  assert.equal(opensUp(600, 650, 750), true);
  assert.equal(opensUp(60, 110, 300), false);
});
