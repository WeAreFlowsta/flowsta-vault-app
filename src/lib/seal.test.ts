import { test } from "node:test";
import assert from "node:assert/strict";
import { deviceDots, sealOf } from "./seal";

const A = "did:flowsta:uhCAkExfGdNq8BKJ07due4XwN7yKmQXKnkALCiB2kXdzOWvYHA2tC";
const B = "did:flowsta:uhCAk5pxyhv8uze4KAlPvQ2mT9rW3nJ6bY8cD1eF4gH7iK0lMnOpQ";

const FIXED_A = "{\"outer\":{\"count\":14,\"shape\":\"square\",\"turn\":0,\"colors\":[\"#34d399\",\"#22d3ee\"]},\"inner\":{\"count\":10,\"shape\":\"square\",\"turn\":18,\"colors\":[\"#3b82f6\",\"#6366f1\"]}}";
const FIXED_B = "{\"outer\":{\"count\":12,\"shape\":\"round\",\"turn\":0,\"colors\":[\"#34d399\",\"#22d3ee\"]},\"inner\":{\"count\":10,\"shape\":\"diamond\",\"turn\":18,\"colors\":[\"#3b82f6\",\"#6366f1\"]}}";

test("the same ID always gives the same seal", () => {
  assert.deepEqual(sealOf(A), sealOf(A));
});

test("fixed examples, so a second implementation can be checked against this one", () => {
  // If these change, every person's seal changes. Do not edit them to make a test pass.
  const a = sealOf(A);
  const b = sealOf(B);
  assert.equal(JSON.stringify(a), FIXED_A);
  assert.equal(JSON.stringify(b), FIXED_B);
});

test("every seal is inside the rule", () => {
  for (let i = 0; i < 500; i++) {
    const s = sealOf(`did:flowsta:test-${i}`);
    assert.ok([10, 12, 14, 16].includes(s.outer.count));
    assert.ok([6, 8, 10].includes(s.inner.count));
    assert.ok(s.inner.turn === 0 || s.inner.turn === 180 / s.inner.count);
    assert.equal(s.outer.colors.length, 2);
  }
});

test("IDs spread over many seals", () => {
  const seen = new Set<string>();
  for (let i = 0; i < 2000; i++) seen.add(JSON.stringify(sealOf(`did:flowsta:test-${i}`)));
  assert.ok(seen.size > 900, `only ${seen.size} different seals in 2000 IDs`);
});

test("device dots: none for none, one each up to six, six for more", () => {
  assert.deepEqual(deviceDots(0), []);
  assert.equal(deviceDots(1).length, 1);
  assert.equal(deviceDots(2).length, 2);
  assert.equal(deviceDots(9).length, 6);
  assert.equal(new Set(deviceDots(6)).size, 6);
});

