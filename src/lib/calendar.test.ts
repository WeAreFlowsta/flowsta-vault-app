import { test } from "node:test";
import assert from "node:assert/strict";
import { dayInWords, monthMoved, partsOf, pickable, utcToday, weeksOf } from "./calendar";

test("a month is whole weeks, Sunday first, filled from the months beside it", () => {
  const december = weeksOf(2026, 12);
  assert.equal(december.length, 5);
  assert.ok(december.every((week) => week.length === 7));
  assert.deepEqual(december[0].map((d) => d.day), [29, 30, 1, 2, 3, 4, 5]);
  assert.equal(december[0][0].iso, "2026-11-29");
  assert.equal(december[0][0].inMonth, false);
  assert.equal(december[0][2].iso, "2026-12-01");
  assert.equal(december[4][4].iso, "2026-12-31");
  assert.equal(december[4][5].iso, "2027-01-01");
  // A February that fits four weeks exactly, and a month that needs six.
  assert.equal(weeksOf(2026, 2).length, 4);
  assert.equal(weeksOf(2026, 8).length, 6);
  // A leap day is there in a leap year only.
  assert.ok(weeksOf(2028, 2).flat().some((d) => d.iso === "2028-02-29" && d.inMonth));
  assert.ok(!weeksOf(2027, 2).flat().some((d) => d.iso === "2027-02-29"));
});

test("moving by a month crosses the year, and a day reads in words", () => {
  assert.deepEqual(monthMoved(2026, 12, 1), { year: 2027, month: 1 });
  assert.deepEqual(monthMoved(2027, 1, -1), { year: 2026, month: 12 });
  assert.deepEqual(monthMoved(2026, 6, 12), { year: 2027, month: 6 });
  assert.equal(dayInWords("2026-12-29"), "December 29, 2026");
  assert.equal(dayInWords(""), "");
  assert.equal(dayInWords("2026-02-30"), "");
  assert.equal(partsOf("2026-13-01"), null);
  assert.deepEqual(partsOf("2026-01-04"), { year: 2026, month: 1, day: 4 });
});

test("a last day is picked from today on, by the day it is in UTC", () => {
  assert.equal(utcToday(Date.UTC(2027, 0, 5, 23, 59)), "2027-01-05");
  assert.deepEqual(["2027-01-04", "2027-01-05", "2028-01-01"].map((day) => pickable(day, "2027-01-05")), [false, true, true]);
  assert.ok(pickable("1999-01-01"), "with no first day every day can be picked");
});
