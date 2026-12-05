// node --import tsx --test src/lib/*.test.ts  (npm run test:unit)
import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { kindOf, kindsIn, matches, pick, rowsFrom, type SignedRecord } from "./signature-rows";

const file = (action_hash: string, signed_at: number, more: Partial<SignedRecord> = {}): SignedRecord => ({
  action_hash,
  file_hash: `hash-of-${action_hash}`,
  signed_at,
  supersedes: null,
  superseded_by: null,
  ...more,
});

describe("one row per thing signed", () => {
  it("gives each file signed its own row, newest first", () => {
    const rows = rowsFrom([file("a", 10), file("b", 30), file("c", 20)]);
    assert.deepEqual(rows.map((r) => r.current.action_hash), ["b", "c", "a"]);
    assert.ok(rows.every((r) => r.kind === "file" && r.earlier.length === 0));
  });

  it("keeps a file amended twelve times as one row that opens to the twelve", () => {
    const records: SignedRecord[] = [];
    for (let i = 0; i <= 12; i++) {
      records.push(file(`v${i}`, 100 + i, { supersedes: i > 0 ? `v${i - 1}` : null, superseded_by: i < 12 ? `v${i + 1}` : null }));
    }
    const rows = rowsFrom(records);
    assert.equal(rows.length, 1);
    assert.equal(rows[0].current.action_hash, "v12");
    assert.equal(rows[0].earlier.length, 12);
    assert.equal(rows[0].earlier[0].action_hash, "v11", "the earlier signatures read newest first");
    assert.equal(rows[0].key, "file:v0", "the row keeps one key however often it is amended");
  });

  it("keeps the same file signed twice, without amending, as two rows", () => {
    const rows = rowsFrom([file("a", 10, { file_hash: "same" }), file("b", 20, { file_hash: "same" })]);
    assert.equal(rows.length, 2);
  });

  it("puts every signature on one agreement in one row, and each team in its own", () => {
    const rows = rowsFrom([
      file("f", 5),
      { action_hash: "s1", signed_at: 10, kind: "agreement", thing_id: "lease", title: "Lease for the studio" },
      { action_hash: "s2", signed_at: 40, kind: "agreement", thing_id: "lease", title: "Lease for the studio" },
      { action_hash: "t1", signed_at: 20, kind: "team", thing_id: "band", title: "The band" },
      { action_hash: "t2", signed_at: 30, kind: "team", thing_id: "club", title: "The club" },
    ]);
    assert.deepEqual(rows.map((r) => r.key), ["agreement:lease", "team:club", "team:band", "file:f"]);
    assert.equal(rows[0].current.action_hash, "s2");
    assert.deepEqual(rows[0].earlier.map((r) => r.action_hash), ["s1"]);
    assert.deepEqual(kindsIn(rows), ["file", "agreement", "team"]);
  });

  it("reads a record of an unknown kind as a file, so nothing is ever left out of the list", () => {
    assert.equal(kindOf({ kind: "something-new" }), "file");
    assert.equal(rowsFrom([{ action_hash: "x", signed_at: 1, kind: "something-new" }]).length, 1);
  });

  it("says a row is revoked when the signature that stands is", () => {
    const rows = rowsFrom([file("a", 10, { revoked: true }), file("b", 20)]);
    assert.deepEqual(rows.map((r) => r.revoked), [false, true]);
  });

  it("does not loop on records that name each other", () => {
    const rows = rowsFrom([file("a", 10, { supersedes: "b" }), file("b", 5, { supersedes: "a", superseded_by: "a" })]);
    assert.equal(rows.length, 1);
  });

  it("holds a row whose earlier signature has not arrived yet", () => {
    const rows = rowsFrom([file("b", 20, { supersedes: "not-here-yet" })]);
    assert.equal(rows.length, 1);
    assert.equal(rows[0].earlier.length, 0);
  });
});

describe("finding a row", () => {
  const rows = rowsFrom([
    file("a", 10, { fileName: "Cover art.png", tags: ["album"], comment: "final master" }),
    file("b2", 30, { fileName: "Contract.pdf", supersedes: "b1" }),
    file("b1", 20, { fileName: "Contract.pdf", comment: "first draft", superseded_by: "b2" }),
    { action_hash: "s", signed_at: 40, kind: "agreement", thing_id: "lease", title: "Lease for the studio" },
  ]);

  it("matches every word typed, in any order and any case", () => {
    assert.deepEqual(pick(rows, { query: "ART cover" }).map((r) => r.current.action_hash), ["a"]);
    assert.equal(pick(rows, { query: "cover contract" }).length, 0);
  });
  it("finds a tag with or without its mark, and the start of a file's hash", () => {
    assert.equal(pick(rows, { query: "#album" }).length, 1);
    assert.equal(pick(rows, { query: "hash-of-a" }).length, 1);
  });
  it("finds a row by what an earlier signature on it said", () => {
    assert.deepEqual(pick(rows, { query: "draft" }).map((r) => r.current.action_hash), ["b2"]);
  });
  it("shows everything for an empty search and narrows by kind", () => {
    assert.equal(pick(rows, { query: "   " }).length, 3);
    assert.deepEqual(pick(rows, { kind: "agreement" }).map((r) => r.key), ["agreement:lease"]);
    assert.ok(matches(rows[0], "studio"));
  });
});
