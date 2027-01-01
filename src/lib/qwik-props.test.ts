import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { pathToFileURL } from "node:url";
import { fresh } from "../../qwik-props";

// A value read off an ordinary object reaches a part that is on the page
// already: the build changes Qwik for that, in each form it is shipped in.
for (const file of ["core.mjs", "core.prod.mjs", "core.min.mjs"])
  test(`a value off an ordinary object is not taken for one that never changes: ${file}`, async () => {
    const code = readFileSync(new URL(`../../node_modules/@builder.io/qwik/dist/${file}`, import.meta.url), "utf8");
    // Read from a folder of its own, so what it asks for is named in full.
    const inFull = (text: string) => text.replace(/from ?["'](@builder\.io\/qwik\/\w+)["']/g, (_, name) => `from "${import.meta.resolve(name)}"`);
    const folder = mkdtempSync(join(tmpdir(), "qwik-props-"));
    try {
      for (const [name, text, marked] of [["as-shipped", code, true], ["changed", fresh(code), false]] as const) {
        writeFileSync(join(folder, `${name}.mjs`), inFull(text));
        const qwik = await import(pathToFileURL(join(folder, `${name}.mjs`)).href);
        const team = { number: 7 };
        // When the first line says otherwise, Qwik no longer needs the change.
        assert.equal(qwik._wrapProp(team, "number") === qwik._IMMUTABLE, marked, name);
        assert.equal(qwik._wrapSignal(team, "number"), 7, name);
      }
    } finally {
      rmSync(folder, { recursive: true });
    }
  });

test("another Qwik stops the build", () => {
  assert.throws(() => fresh("const _wrapProp = (obj, prop) => obj[prop];"));
});
