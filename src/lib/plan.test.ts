import assert from "node:assert/strict";
import { test } from "node:test";
import { leftWords, planButton, planFromKept, planGives, planLine, planName, plansShown, priceWords, PLANS_KNOWN } from "./plan";

test("the button above the page says the plan, and on Free what is left", () => {
  assert.equal(planButton(null), null);
  assert.deepEqual(planButton({ tier: "free", used: 1, limit: 2 }), { name: "Free plan", left: "1 signature left", upgrade: true });
  assert.deepEqual(planButton({ tier: "free", used: 0, limit: 2 }), { name: "Free plan", left: "2 signatures left", upgrade: true });
  assert.equal(planButton({ tier: "free", used: 5, limit: 2 })?.left, "No signatures left");
  assert.deepEqual(planButton({ tier: "premium_plus", used: 12, limit: 1000 }), { name: "Premium Plus", left: null, upgrade: false });
});

test("a plan is named as people know it", () => {
  assert.equal(planName("free"), "Free");
  assert.equal(planName("premium_plus"), "Premium Plus");
  assert.equal(planName("founder_tier"), "Founder tier");
  assert.equal(leftWords({ used: 0, limit: 1000 }), "1,000 signatures left");
});

test("the line on the plan page says the count and when it starts again", () => {
  assert.equal(planLine({ tier: "premium", used: 12, limit: 100, resetsAt: "2027-01-01T00:00:00.000Z" }), "Premium · 12 of 100 signatures used this month · resets January 1");
  assert.equal(planLine({ tier: "free", used: 1, limit: 2 }), "Free · 1 of 2 signatures used this month");
  assert.equal(planLine({ tier: "free", used: 1, limit: 2, resetsAt: "soon" }), "Free · 1 of 2 signatures used this month");
});

test("what a plan gives", () => {
  assert.deepEqual(planGives(PLANS_KNOWN[0]), ["2 signatures a month", "Usernames of 8 characters or more"]);
  assert.deepEqual(planGives(PLANS_KNOWN[2]), ["1,000 signatures a month", "Usernames from 5 characters", "Priority support"]);
  assert.equal(priceWords(1000), "$10");
  assert.equal(priceWords(0), "$0");
  assert.equal(priceWords(1250), "$12.50");
});

test("prices are shown only from a well-formed answer", () => {
  const good = [{ id: "free", name: "Free", monthly_cents: 0, annual_cents: 0, signatures: 2, username_min: 8 }];
  assert.deepEqual(plansShown(good), { offers: good, priced: true });
  assert.equal(plansShown(undefined).priced, false);
  assert.equal(plansShown([]).priced, false);
  assert.equal(plansShown([{ ...good[0], monthly_cents: "10" }]).priced, false);
  assert.equal(plansShown(undefined).offers.length, 3);
});

test("the kept plan is read back only when it is one", () => {
  assert.deepEqual(planFromKept('{"tier":"free","used":1,"limit":2}'), { tier: "free", used: 1, limit: 2, resetsAt: null });
  assert.equal(planFromKept("nonsense"), null);
  assert.equal(planFromKept('{"tier":1}'), null);
  assert.equal(planFromKept(null), null);
});
