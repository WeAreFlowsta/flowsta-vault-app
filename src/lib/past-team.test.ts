import assert from "node:assert/strict";
import { test } from "node:test";
import { appLine, appState, boxes, canKeepAll, canRemoveNow, copyFiles, limit, notes, removesLine, removeWarnings, stillHere, vaultLine, waitLines, type AppHere, type Left, type Wait } from "./past-team";

const AT = Date.UTC(2027, 0, 5, 12);
const name = (did: string) => `@${did}`;
const app = (over: Partial<AppHere> = {}): AppHere => ({ client_id: "polls", name: "Polls", connected: true, removed: null, count: null, copies: [], removes: true, ...over });
const left = (over: Partial<Left> = {}): Left => ({ change: "c", how: "left", pressed: true, copy: false, keeps: false, wait: { state: "due" }, unless_shared: null, caught_up: true, now: false, gone: null, elsewhere: false, shown: {}, apps: [], begun_anew: null, saves_removed: 0, saves_waiting: 0, ...over });

test("the three boxes say what someone has, what stayed and what comes off", () => {
  const items = (one: Partial<Left>, before = false) => boxes(left(one), before).map((box) => [box.title, box.items]);
  const stayed = ["What you added", "What everyone else added"];
  assert.deepEqual(items({ copy: true }), [["You have", ["A copy of what you added"]], ["Stayed with the team", stayed], ["Comes off your devices", ["What others shared with you"]]]);
  assert.deepEqual(items({}, true), [["You take", []], ["Stays with the team", stayed], ["Comes off your devices", ["What you added", "What others shared with you"]]]);
  assert.deepEqual(items({ copy: true, keeps: true })[0][1], ["A copy of what you added", "What others already shared with you"]);
  // No right to what they added, and it is still there: said, and not that it comes off.
  assert.deepEqual(items({ keeps: true })[2][1], []);
  assert.ok(stillHere(left({ keeps: true }))?.includes("still on your devices") && stillHere(left()) === null && stillHere(left({ keeps: true, copy: true })) === null);
  // A team that ended stays with nobody.
  assert.deepEqual(items({ how: "ended" }), [["You have", []], ["Comes off your devices", ["What you added", "What others shared with you"]]]);
  assert.deepEqual(items({ how: "ended", keeps: true }), [["You have", ["Everything you hold of it"]], ["Comes off your devices", []]]);
  assert.deepEqual(boxes(left(), false, true)[0].items, ["What you added", "What others shared with you"]);
  assert.equal(boxes(left(), false, true)[2].none, "Nothing. You said to keep everything.");
});

test("every wait says what it waits for, and only what is open can be hurried", () => {
  const all: [Wait, boolean][] = [
    [{ state: "nothing" }, false],
    [{ state: "kept" }, false],
    [{ state: "newer" }, true],
    [{ state: "doubt", by: "sam" }, true],
    [{ state: "withdrawn", by: "sam" }, true],
    [{ state: "days", until: AT }, true],
    [{ state: "answer", since: null }, true],
    [{ state: "answer", since: AT }, true],
    [{ state: "yes" }, true],
    [{ state: "due" }, false],
  ];
  for (const [wait, can] of all) {
    const one = left({ wait });
    assert.equal(canRemoveNow(one), can, wait.state);
    assert.equal(waitLines(one, name).length > 0, wait.state !== "nothing", wait.state);
  }
  assert.ok(waitLines(left({ wait: { state: "doubt", by: "sam" } }), name)[0].startsWith("@sam has"));
  assert.ok(canRemoveNow(left({ unless_shared: AT })) && waitLines(left({ unless_shared: AT }), name)[0].includes("January"));
  assert.ok(!canRemoveNow(left({ unless_shared: AT, gone: AT })));
  // Done: no wait to speak of, and the Vault's part stands beside the apps.
  assert.deepEqual([waitLines(left({ gone: AT }), name), vaultLine(left())], [[], null]);
  assert.equal(vaultLine(left({ gone: AT, saves_removed: 3 })), "It let go of this team’s keys on January 5, 2027 and deleted 3 saves of this team.");
  const long: Wait = { state: "answer", since: null };
  assert.deepEqual(waitLines(left({ gone: AT, wait: long }), name), []);
  assert.ok(!canRemoveNow(left({ gone: AT, wait: long })) && canRemoveNow(left({ gone: AT, wait: long, apps: [app()] })) && waitLines(left({ gone: AT, wait: long, apps: [app()] }), name).length === 1);
  // Said before it is done: what may be lost, and that it is for good.
  for (const how of ["left", "removed", "ended"] as const) assert.ok(removeWarnings(left({ how, wait: { state: "yes" } }), name).at(-1)?.includes("can’t be taken back"));
  assert.ok(removeWarnings(left({ how: "ended" }), name)[0].includes("nothing of this team will be left anywhere"));
});

test("only a leaving from another device can be said not to be theirs", () => {
  const days: Wait = { state: "days", until: AT };
  assert.ok(canKeepAll(left({ pressed: false, wait: days })));
  assert.ok(!canKeepAll(left({ pressed: true, wait: days })) && !canKeepAll(left({ pressed: false, how: "removed", wait: days })) && !canKeepAll(left({ pressed: false, wait: { state: "kept" } })));
  // Nothing left here to keep.
  assert.ok(!canKeepAll(left({ pressed: false, gone: AT, apps: [app({ removed: AT })] })) && canKeepAll(left({ pressed: false, gone: AT, apps: [app()] })));
});

test("each app says what it did, or why it may still hold something", () => {
  const due = left();
  assert.equal(appState(app(), due).words, "Waits until you open it");
  assert.equal(appState(app(), left({ wait: { state: "yes" } })).words, "Waits");
  assert.deepEqual([appState(app({ removed: AT, count: 4 }), due).words, appLine(app({ removed: AT, count: 4 }), due)], ["Done", "It says it removed 4 things."]);
  assert.equal(appLine(app({ removed: AT, count: 1, copies: ["a"] }), due), "It says it removed 1 thing. It handed over your copy.");
  assert.deepEqual([appState(app({ connected: false }), due).words, appLine(app({ connected: false }), due)], ["Not connected", "It may still hold the team’s data."]);
  assert.equal(appState(app({ removes: false }), due).mark, "warn");
  const stays = left({ keeps: true, wait: { state: "nothing" } });
  assert.deepEqual([appState(app({ connected: false }), stays).words, appLine(app(), stays), limit(stays)], ["Stays", "", ""]);
  assert.deepEqual(notes(due), []);
  assert.equal(notes(left({ elsewhere: true, saves_removed: 1, saves_waiting: 2, begun_anew: AT })).length, 3);
  assert.deepEqual([removesLine(undefined), removesLine(false)], [null, "Can’t take data off devices"]);
});

test("each copy gets a file of its own", () => {
  const one = left({ apps: [app({ copies: ["a", "b"] }), app({ client_id: "n", name: null, copies: ["c"] })] });
  assert.deepEqual(copyFiles(one, "Tool & Co").map((copy) => [copy.label, copy.file]), [["a", "Tool-Co-Polls.json"], ["b", "Tool-Co-Polls-2.json"], ["c", "Tool-Co-app.json"]]);
});
