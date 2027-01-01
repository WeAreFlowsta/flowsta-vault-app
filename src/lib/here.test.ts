import assert from "node:assert/strict";
import { test } from "node:test";
import { isHere } from "./here";

test("Home is open at the address the window starts with, and only Home", () => {
  // What a window of this app starts at.
  assert.equal(new URL("tauri://localhost").pathname, "");
  for (const start of ["", "/"]) {
    assert.ok(isHere(start, "/"));
    assert.ok(!isHere(start, "/teams/"));
  }
  assert.ok(isHere("/teams/", "/teams/"));
  assert.ok(isHere("/teams/one/", "/teams/"));
  assert.ok(!isHere("/teams/", "/"));
});
