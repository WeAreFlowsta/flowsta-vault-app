import assert from "node:assert/strict";
import { test } from "node:test";
import type { AgreementRow, PartyRow, Promise_ } from "./agreements";
import { doNow, happenedLines, restCard, subLine, whenWords } from "./agreement-reading";

const ME = "did:flowsta:uhCAkMe";
const ADA = "did:flowsta:uhCAkAda";
const DAY = 24 * 60 * 60 * 1000;
const NOW = Date.UTC(2026, 11, 27, 12);
const short = (did: string) => did.slice(-3);

const me: PartyRow = { role: "b", kind: "person", who: ME, name: null, state: "waiting", is_me: true, delivery: null };
const ada: PartyRow = { role: "a", kind: "person", who: ADA, name: "@ada-moreau", state: "signed", is_me: false, delivery: null };
const row = (over: Partial<AgreementRow>): AgreementRow =>
  ({ key: "k", title: "Logo design", state: "waiting", parties: [ada, me], waiting_for_me: true, made_by_me: false, open_until: null, ends_at: null, ...over }) as AgreementRow;

test("the card beside the text is the one thing to do now", () => {
  assert.equal(doNow(row({}), []), "sign");
  assert.equal(doNow(row({ parties: [ada, { ...me, state: "signed" }] }), []), "rest");
  assert.equal(doNow(row({ state: "draft" }), []), "send");
  assert.equal(doNow(row({ state: "draft" }), [{ state: "to_send" }]), "invite");
  assert.equal(doNow(row({ state: "draft" }), [{ state: "to_send" }, { state: "sent" }]), "invited");
  assert.equal(doNow(row({ state: "in_force" }), []), "rest");
});

test("with nothing to do the card says who it waits for, or how it stands", () => {
  const waits = row({ parties: [{ ...ada, state: "waiting" }, { ...me, state: "signed" }] });
  assert.equal(restCard(waits, short).title, "Waiting for @ada-moreau");
  assert.equal(restCard(row({ state: "in_force" }), short).title, "Nothing to do now");
  assert.match(restCard(row({ state: "ended", ends_at: NOW }), short).says, /^It ended .*Everything stays here to read\.$/);
  assert.equal(restCard(row({ state: "declined" }), short).title, "Declined");
});

test("the line under the title gives the day that matters next", () => {
  assert.match(subLine(row({ open_until: NOW + 5 * DAY })), /^Open until .*2027\.$/);
  assert.equal(subLine(row({ state: "draft" })), "Not sent yet.");
  assert.equal(subLine(row({ state: "declined" })), "");
});

test("what has happened is newest first, and says You for this person", () => {
  const promise = { what: "Kim pays back $600", done_at: NOW - DAY, done_by: ADA, answers: [{ by: ME, at: NOW, problem: null }] } as unknown as Promise_;
  const lines = happenedLines(
    [
      { kind: "made", who: ADA, who_name: null, mine: false, at: NOW - 3 * DAY },
      { kind: "sign", who: ME, who_name: null, mine: true, at: NOW - 2 * DAY },
      { kind: "comment", who: ADA, who_name: null, mine: false, at: NOW - 2 * DAY },
    ],
    [promise],
    [ada, me],
    NOW,
    short,
  );
  assert.deepEqual(
    lines.map((l) => l.says),
    ["You said it was received: Kim pays back $600", "@ada-moreau said this was done: Kim pays back $600", "You signed", "@ada-moreau sent it"],
  );
  assert.equal(lines[0].when, "Today");
  const same = happenedLines([{ kind: "made", who: ADA, who_name: null, mine: false, at: 5 }, { kind: "sign", who: ADA, who_name: null, mine: false, at: 5 }], [], [ada, me], NOW, short);
  assert.deepEqual(same.map((l) => l.says), ["@ada-moreau signed", "@ada-moreau sent it"]);
  assert.equal(whenWords(Date.UTC(2025, 5, 1, 12), NOW).includes("2025"), true);
});

test("the question asked once more names who is told, and its other button says what stays", async () => {
  const { asksAgain } = await import("./agreement-reading");
  const decline = asksAgain("decline", ["Ada Moreau"]);
  assert.equal(decline.says, "Ada Moreau is told, and nobody can sign this version any more. To ask for something else, suggest a change instead.");
  assert.deepEqual([decline.no, decline.yes], ["Go back", "Decline"]);
  assert.equal(asksAgain("end", ["Ada Moreau", "Kim Osei"]).says, "Ada Moreau and Kim Osei are told right away. What was agreed and signed stays here to read.");
  assert.equal(asksAgain("withdraw", ["", ""]).says, "Everyone in it is told, and can no longer sign it.");
  assert.equal(asksAgain("block", ["Ada Moreau"]).title, "Block Ada Moreau?");
  assert.equal(asksAgain("block", [""]).title, "Block this person?");
  assert.deepEqual([asksAgain("delete", []).no, asksAgain("delete", []).yes], ["Keep it", "Delete"]);
});
