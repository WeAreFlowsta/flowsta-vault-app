import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { deviceDots, hash32, pictureOf, pictureParts, RULE } from "./picture";

const fixed = JSON.parse(readFileSync(new URL("./picture-examples.json", import.meta.url), "utf8")) as {
  rule: number;
  examples: { id: string; hash: number; picture: unknown }[];
};

test("a person's picture follows the frozen rule: every fixed example of the shared package", () => {
  assert.equal(fixed.rule, RULE);
  assert.ok(fixed.examples.length >= 25);
  for (const example of fixed.examples) {
    assert.equal(hash32(example.id, 1), example.hash, example.id);
    assert.deepEqual(pictureOf(example.id), example.picture, example.id);
  }
});

test("a person's picture draws as many marks as its rule says", () => {
  const id = "did:flowsta:uhCAkExampleExampleExampleExampleExampleExample01";
  const p = pictureOf(id);
  const parts = pictureParts(id);
  assert.equal(parts.outer.split("/>").length - 1, p.outer.count);
  assert.equal(parts.inner.split("/>").length - 1, p.inner.count);
  assert.doesNotMatch(parts.outer + parts.inner + parts.middle + parts.center, /NaN|undefined/);
});

test("device dots: one for each device in sync, six at most", () => {
  assert.deepEqual(deviceDots(0), []);
  assert.deepEqual(deviceDots(2), [50, 230]);
  assert.equal(deviceDots(9).length, 6);
  assert.deepEqual(deviceDots(-1), []);
});
