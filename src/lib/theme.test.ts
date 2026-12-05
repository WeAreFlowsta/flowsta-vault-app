// node --import tsx --test src/lib/*.test.ts  (npm run test:unit)
import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { THEME_CHOICES, THEME_KEY, THEME_LABEL, asThemeChoice } from "./theme";

describe("the look the person chose", () => {
  it("is dark until they choose otherwise, and for anything it does not know", () => {
    assert.equal(asThemeChoice(null), "dark");
    assert.equal(asThemeChoice(""), "dark");
    assert.equal(asThemeChoice("sepia"), "dark");
    assert.equal(asThemeChoice("light"), "light");
    assert.equal(asThemeChoice("system"), "system");
  });
  it("has a name for every choice", () => {
    assert.deepEqual(THEME_CHOICES.map((c) => THEME_LABEL[c]), ["Dark", "Light", "Match system"]);
  });
  it("is read by the early script under the same key", () => {
    const early = readFileSync(new URL("../../public/theme.js", import.meta.url), "utf8");
    assert.ok(early.includes(`var KEY = "${THEME_KEY}";`));
  });
});
