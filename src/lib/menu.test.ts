import { test } from "node:test";
import assert from "node:assert/strict";
import { opensAbove } from "./menu";

test("a menu opens above its button only where it would run off the bottom and fits above", () => {
  assert.equal(opensAbove({ top: 100, bottom: 140 }, 300, 750), false);
  assert.equal(opensAbove({ top: 620, bottom: 660 }, 300, 750), true);
  assert.equal(opensAbove({ top: 200, bottom: 240 }, 300, 400), false, "no room above either: it stays below, where the page scrolls");
});
