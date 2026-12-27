import { test } from "node:test";
import assert from "node:assert/strict";
import { answered, checkLine, found, happened, nameOf, NOTHING_SAID, pictureOf, rightsOf, saidRows, sayOf, shown, standing, usesLine, versions, type Creation } from "./creations";

const first: Creation = { action_hash: "a1", file_hash: "f".repeat(64), signed_at: 100, fileName: "Harbor at dusk.jpg", ai_generation: "None", content_rights: { license: "CCBY", ai_training: "NotAllowed" } };
const changed: Creation = { ...first, action_hash: "a2", signed_at: 300, supersedes: "a1", comment: "From the ferry." };
const old: Creation = { ...first, superseded_by: "a2" };
const other: Creation = { action_hash: "b1", file_hash: "0123456789abcdef0123", signed_at: 200, revoked: true, revoked_at: 250, comment: "Old logo" };

test("a record from the network reads as the form's answers, and back as rights", () => {
  const say = sayOf(first);
  assert.equal(say.aiGeneration, "none");
  assert.equal(say.license, "cc-by");
  assert.equal(say.aiTraining, "not_allowed");
  assert.deepEqual(rightsOf(say), { license: "cc-by", ai_training: "not_allowed" });
  assert.equal(rightsOf({ ...NOTHING_SAID }), null);
});

test("pressing a picked answer takes it back, and two answers turn on being written to", () => {
  const say = { ...NOTHING_SAID };
  answered(say, "aiGeneration", "none");
  assert.equal(say.aiGeneration, "none");
  answered(say, "aiGeneration", "none");
  assert.equal(say.aiGeneration, "");
  answered(say, "aiTraining", "requires_license");
  assert.equal(say.contactPreference, "allow_contact_requests");
  say.contactPreference = "";
  answered(say, "commercialLicensing", "open_to_licensing");
  assert.equal(say.contactPreference, "allow_contact_requests");
});

test("a creation's page lists only what was said, in the page's words", () => {
  assert.deepEqual(saidRows(changed), [
    ["AI", "Made without AI"],
    ["Use", "Free to share with credit (CC BY)"],
    ["Training AI", "Do not use it"],
    ["Note", "From the ferry."],
  ]);
  assert.deepEqual(saidRows({ action_hash: "x" }), []);
});

test("the list shows each creation once, newest first, with withdrawn ones kept; the count leaves those out", () => {
  const list = shown([old, other, changed]);
  assert.deepEqual(list.map((s) => s.action_hash), ["a2", "b1"]);
  assert.equal(standing([old, other, changed]), 1);
});

test("a name is the file's name, or the start of its fingerprint; a search reads names and notes", () => {
  assert.equal(nameOf(first), "Harbor at dusk.jpg");
  assert.equal(nameOf(other), "0123456789ab...");
  const list = shown([old, other, changed]);
  assert.deepEqual(found(list, "HARBOR").map((s) => s.action_hash), ["a2"]);
  assert.deepEqual(found(list, "logo").map((s) => s.action_hash), ["b1"]);
  assert.equal(found(list, " ").length, 2);
});

test("a picture is the one kept, or a drawing for its kind", () => {
  assert.equal(pictureOf({ thumbnail: "data:image/png;base64,AA" }), "data:image/png;base64,AA");
  assert.equal(pictureOf({ fileName: "song.WAV" }), "/sign-it/thumbnails/audio.svg");
  assert.equal(pictureOf({ perceptual_hash: { hash_type: "ImagePHash" } }), "/sign-it/thumbnails/image.svg");
  assert.equal(pictureOf({}), "/sign-it/thumbnails/file.svg");
});

test("what has happened runs newest first: withdrawn, changed, signed", () => {
  assert.deepEqual(versions(changed, [old, changed]).map((s) => s.action_hash), ["a1", "a2"]);
  assert.deepEqual(happened({ ...changed, revoked: true, revoked_at: 400 }, [old, changed]), [
    { at: 400, line: "You withdrew it" },
    { at: 300, line: "You changed what you say" },
    { at: 100, line: "You signed it" },
  ]);
});

test("the check of a file is one line; a concern is said in its own words", () => {
  assert.deepEqual(checkLine({ checks_performed: ["a"], issues_found: [] }, 2048, 500), { warn: false, line: "2.0 KB · Nothing hidden found in it" });
  assert.equal(checkLine({ checks_performed: ["a"], issues_found: [{ check_type: "gps", severity: "Warning", description: "The picture says where it was taken." }] }, 10, 500).warn, true);
  assert.match(checkLine(null, 2000, 500).line, /not checked/);
});

test("the line under Sign says what it uses", () => {
  assert.equal(usesLine(1, { used: 12, limit: 100 }), "Uses 1 of your 88 signatures left this month.");
  assert.equal(usesLine(1, { used: 4, limit: 5 }), "Uses your last signature this month.");
  assert.equal(usesLine(1, null), "");
});
