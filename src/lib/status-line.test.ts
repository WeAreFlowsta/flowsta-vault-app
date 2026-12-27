import assert from "node:assert/strict";
import { test } from "node:test";
import { statusLine, type Lights } from "./status-line";

const fine: Lights = { connection: "online", conductor: "ready", cellsReady: true, devices: { label: "2 devices", color: "green" } };

test("the status line says all working when the three lights are fine", () => {
  assert.deepEqual(statusLine(fine), { tone: "ok", words: "All working" });
});

test("devices still being counted are not a thing gone wrong", () => {
  assert.equal(statusLine({ ...fine, devices: { label: "Checking devices", color: "grey" } }).words, "All working");
});

test("the status line names what is wrong, the worst first", () => {
  assert.deepEqual(statusLine({ ...fine, conductor: "error", connection: "offline" }), { tone: "bad", words: "Holochain stopped" });
  assert.deepEqual(statusLine({ ...fine, connection: "offline", conductor: "starting" }), { tone: "bad", words: "Offline" });
  assert.deepEqual(statusLine({ ...fine, conductor: "starting" }), { tone: "busy", words: "Starting up" });
  assert.deepEqual(statusLine({ ...fine, cellsReady: false }), { tone: "busy", words: "Starting up" });
  assert.equal(statusLine({ ...fine, connection: "dht-only" }).tone, "warn");
  assert.deepEqual(statusLine({ ...fine, devices: { label: "2 devices, not syncing", color: "amber" } }), { tone: "warn", words: "2 devices, not syncing" });
  assert.equal(statusLine({ ...fine, cellsReady: false, devices: { label: "x", color: "amber" } }).words, "Starting up");
});
