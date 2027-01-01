import assert from "node:assert/strict";
import { test } from "node:test";
import { partLabel, roleTitle } from "./team-words";

test("a part of a team's page has the name a person sees on it", () => {
  const label = (part: string, heading: string | null = null) => partLabel({ part, heading });
  assert.equal(label("role.night_watch"), "the role Night watch");
  assert.equal(label("add_member"), "Inviting someone");
  assert.equal(label("join"), "Joining");
  assert.equal(label("pause_ais"), "Pausing an AI");
  assert.equal(label("keeping"), "What people keep");
  // Words headed like a rule are still words.
  assert.equal(label("words", "Removing someone"), "the words \u201cRemoving someone\u201d");
  assert.equal(label("words"), "words with no heading");
  assert.equal(label("something_later"), "another part");
  assert.equal(roleTitle("member"), "Member");
});
