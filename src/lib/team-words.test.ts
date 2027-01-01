import assert from "node:assert/strict";
import { test } from "node:test";
import { aboutLine, namedLine, partLabel, roleTitle, sectionIs } from "./team-words";
import { inviteShown } from "./teams";

test("a part of a team's page has the name a person sees on it", () => {
  const label = (part: string, heading: string | null = null) => partLabel({ part, heading });
  assert.equal(label("role.night_watch"), "the role Night watch");
  assert.equal(label("add_member"), "Letting someone in");
  assert.equal(label("join"), "Joining");
  assert.equal(label("pause_ais"), "Pausing an AI");
  assert.equal(label("keeping"), "When someone leaves");
  assert.equal(label("tie_breaker"), "A tie");
  assert.equal(label("remind_days"), "Reminders");
  // Words headed like a rule are still words.
  assert.equal(label("words", "Removing someone"), "the words \u201cRemoving someone\u201d");
  assert.equal(label("words"), "words with no heading");
  assert.equal(label("app.proof-poll"), "In the app proof-poll");
  assert.equal(label("something_later"), "another part");
  assert.equal(roleTitle("member"), "Member");
});

test("who an agreement names is said by name", () => {
  assert.equal(namedLine("settles_ties", "@kim"), "@kim settles a tie.");
  assert.equal(namedLine("settles_ties", "You"), "You settle a tie.");
  assert.equal(namedLine("takes_over", "You"), "You take over if whoever runs the team can no longer take part.");
  assert.equal(namedLine("something_later", "@kim"), "The agreement names @kim.");
  assert.equal(aboutLine({ role: "night_watch", says: "Locks up." }), "Night watch is there for: \u201cLocks up.\u201d");
});

test("words in a team's agreement never pass for a rule", () => {
  const team = { not_signed: null };
  const is = (kind: string, written: boolean, of: { not_signed?: string | null } | null = team) => sectionIs({ kind, written }, of);
  assert.equal(is("clause", true), "words");
  assert.equal(is("table", true), "words");
  assert.deepEqual(["roles", "who_may", "keeping"].map((kind) => is(kind, true)), ["rule", "rule", "rule"]);
  // Where the Vault cannot say they state what they do, they are words someone wrote.
  assert.equal(is("who_may", true, { not_signed: "It says something else." }), "author");
  assert.equal(is("clause", true, { not_signed: "It says something else." }), "words");
  assert.equal(is("shares", true), "author");
  assert.equal(is("dates", false), "rule");
  // Any other agreement reads as it did.
  assert.equal(is("clause", true, null), "author");
  assert.equal(is("promise", false, null), "promise");
  assert.equal(is("dates", false, null), "rule");
});

test("an invite that cannot be signed here is shown with its reason", () => {
  assert.ok(inviteShown({ problem: null, by: "did:flowsta:uA" }));
  assert.ok(inviteShown({ problem: "It holds something else.", by: "did:flowsta:uA" }));
  assert.ok(!inviteShown({ problem: "It does not read.", by: "" }));
  assert.ok(!inviteShown({ problem: "It was taken back.", by: "did:flowsta:uA", taken_back: true }));
});
