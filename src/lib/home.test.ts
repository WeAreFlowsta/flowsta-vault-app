import assert from "node:assert/strict";
import { test } from "node:test";
import type { AgreementRow } from "./agreements";
import type { Team, TeamInvite } from "./teams";
import { allowanceNearlyUsed, usernameProblem, usernameSay, waitingRows } from "./home";

const agreement = (over: Partial<AgreementRow>): AgreementRow =>
  ({
    key: "k1",
    hash: null,
    title: "Logo design",
    state: "waiting",
    parties: [
      { role: "a", kind: "person", who: "did:flowsta:uhCAkAda", name: "@ada-moreau", state: "signed", is_me: false, delivery: null },
      { role: "b", kind: "person", who: "did:flowsta:uhCAkMe", name: null, state: "waiting", is_me: true, delivery: null },
    ],
    waiting_for_me: true,
    request: false,
    second_use_at: null,
    replaces: null,
    newer: null,
    made_by_me: false,
    written_by_program: false,
    drafted_by: null,
    problems: 0,
    open_until: null,
    ends_at: null,
    updated_at: 0,
    ...over,
  }) as AgreementRow;

const none = { requests: [], agreements: [], invites: [], teams: [], known: [] };

test("nothing waiting gives no rows", () => {
  assert.deepEqual(waitingRows(none), []);
});

test("an agreement to sign names who sent it and opens that agreement", () => {
  const [row] = waitingRows({ ...none, agreements: [agreement({})] });
  assert.equal(row.title, "Logo design");
  assert.equal(row.line, "@ada-moreau sent you an agreement");
  assert.equal(row.button, "Sign");
  assert.deepEqual(row.to, { kind: "agreement", key: "k1" });
  assert.equal(row.picture, "did:flowsta:uhCAkAda");
});

test("an agreement that does not wait for me is not listed, and my own says so plainly", () => {
  assert.equal(waitingRows({ ...none, agreements: [agreement({ waiting_for_me: false })] }).length, 0);
  assert.equal(waitingRows({ ...none, agreements: [agreement({ made_by_me: true })] })[0].line, "Needs your signature");
});

test("a request from a program comes first", () => {
  const rows = waitingRows({ ...none, agreements: [agreement({})], requests: [{ id: "r1", kind: "sign-in", who: "ProofPoll" }] });
  assert.deepEqual(rows.map((r) => r.title), ["ProofPoll", "Logo design"]);
  assert.equal(rows[0].line, "Wants to sign you in");
  assert.equal(rows[0].picture, null);
});

test("a team invite and a change to a team's agreement are both listed", () => {
  const invite = { proposal: "p1", team: "t1", title: "Seed Library", by: "did:flowsta:uhCAkKim", state: "waiting" } as TeamInvite;
  const answered = { ...invite, proposal: "p2", state: "accepted" } as TeamInvite;
  const team = {
    me: "did:me",
    team: "t2",
    title: "Tool Co",
    ended: false,
    changes: [{ proposal: "c1", act: "x", by: "did:flowsta:uhCAkNoor", signed_by: [], could_sign: ["did:me"], must_sign: [], stale: false }],
  } as unknown as Team;
  const rows = waitingRows({ ...none, invites: [invite, answered], teams: [team], known: [{ did: "did:flowsta:uhCAkKim", username: "kim-osei" }, { did: "did:flowsta:uhCAkNoor", username: "noor" }] });
  assert.deepEqual(rows.map((r) => [r.title, r.line, r.button]), [
    ["Seed Library", "@kim-osei invited you to this team", "Answer"],
    ["Tool Co", "@noor suggests a change", "Look"],
  ]);
});

test("a username is checked here before anyone is asked", () => {
  assert.equal(usernameProblem(""), "8 or more letters and numbers");
  assert.equal(usernameProblem("7up"), "Start with a letter");
  assert.equal(usernameProblem("sam rivera"), "Letters, numbers, - and _ only");
  assert.equal(usernameProblem("Sam-Rivera_2"), null);
});

test("the line under the field follows the server's answer", () => {
  const site = "flowsta.com";
  assert.deepEqual(usernameSay("samrivera", { available: true, userCanUse: true }, site), {
    ok: true,
    tone: "good",
    words: "Available",
    more: "Your public profile: flowsta.com/samrivera",
  });
  assert.equal(usernameSay("ada-moreau", { available: false, reason: "taken" }, site).words, "@ada-moreau is taken");
  assert.equal(usernameSay("admin", { available: false, reason: "reserved" }, site).words, "@admin is not available");
  const short = usernameSay("samriv", { available: true, userCanUse: false, requiredTier: "premium" }, site);
  assert.deepEqual([short.ok, short.words, short.plans], [false, "6 characters come with Premium", true]);
  assert.equal(usernameSay("samri", { available: true, userCanUse: false, requiredTier: "premiumplus_5" }, site).words, "5 characters come with Premium Plus");
  assert.equal(usernameSay("sam", { available: true, userCanUse: false, requiredTier: "premiumplus_3" }, site).words, "Usernames this short are an extra, on flowsta.com");
  assert.equal(usernameSay("samrivera", "offline", site).words, "You can pick one when you are online");
  assert.equal(usernameSay("samrivera", "checking", site).ok, false);
  assert.equal(usernameSay("samrivera", { available: true, userCanUse: true }, site, "samrivera").ok, false);
});

test("Home speaks of the allowance only when it is nearly used", () => {
  assert.equal(allowanceNearlyUsed(null), false);
  assert.equal(allowanceNearlyUsed({ used: 1, limit: 2 }), false);
  assert.equal(allowanceNearlyUsed({ used: 2, limit: 2 }), true);
  assert.equal(allowanceNearlyUsed({ used: 89, limit: 100 }), false);
  assert.equal(allowanceNearlyUsed({ used: 90, limit: 100 }), true);
});
