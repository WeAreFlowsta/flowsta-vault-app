import assert from "node:assert/strict";
import { test } from "node:test";
import type { AgreementRow, PartyRow } from "./agreements";
import type { Team } from "./teams";
import { ALL, YOU, stateWord, lineOf, listRows, namesOf, narrowed, ownerOf, ownersOf } from "./agreement-list";

const ME = "did:flowsta:uhCAkMe";
const ADA = "did:flowsta:uhCAkAda";
const TOOL = "did:flowsta:uhCAkToolCo";
const DAY = 24 * 60 * 60 * 1000;

const me: PartyRow = { role: "b", kind: "person", who: ME, name: null, state: "waiting", is_me: true, delivery: null };
const ada: PartyRow = { role: "a", kind: "person", who: ADA, name: "@ada-moreau", state: "signed", is_me: false, delivery: null };
const tool: PartyRow = { role: "t", kind: "team", who: TOOL, name: null, state: "waiting", is_me: false, delivery: null };

const agreement = (over: Partial<AgreementRow>): AgreementRow =>
  ({
    key: "k1",
    hash: null,
    title: "Logo design",
    state: "waiting",
    parties: [ada, me],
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

const team = (id: string, title: string): Team => ({ team: id, title }) as Team;
const teams = [team(TOOL, "Tool Co")];

test("an agreement is the person's unless one of their teams is a party", () => {
  assert.equal(ownerOf(agreement({}), teams), YOU);
  assert.equal(ownerOf(agreement({ parties: [tool, ada] }), teams), TOOL);
  // A team the person is not in does not make it a team's.
  assert.equal(ownerOf(agreement({ parties: [tool, ada] }), []), YOU);
});

test("names are said in full for one or two, and counted after that", () => {
  assert.equal(namesOf([ada], [], []), "@ada-moreau");
  assert.equal(namesOf([ada, { ...ada, name: "@kim" }], [], []), "@ada-moreau and @kim");
  assert.equal(namesOf([ada, ada, ada], [], []), "@ada-moreau and 2 others");
  assert.equal(namesOf([{ ...ada, kind: "open" }], [], []), "someone not named yet");
  assert.equal(namesOf([{ ...ada, signed_as: "Ada Moreau" }], [], []), "Ada Moreau");
});

test("the line says who sent it and how long it is open", () => {
  assert.equal(lineOf(agreement({ open_until: 5 * DAY }), 0, [], []), "@ada-moreau sent it · open for 5 more days");
  assert.equal(lineOf(agreement({ made_by_me: true, open_until: DAY }), 0, [], []), "With @ada-moreau · open for 1 more day");
  assert.equal(lineOf(agreement({ waiting_for_me: false, state: "partly_signed" }), 0, [], []), "With @ada-moreau");
});

test("a draft says whether it can be sent, and to whom", () => {
  assert.equal(lineOf(agreement({ state: "draft", waiting_for_me: false }), 0, [], []), "Ready to send to @ada-moreau");
  assert.equal(lineOf(agreement({ state: "draft", problems: 2 }), 0, [], []), "With @ada-moreau · not ready to send");
  assert.equal(lineOf(agreement({ state: "draft", parties: [] }), 0, [], []), "Nobody in it yet · ready to send");
  assert.equal(lineOf(agreement({ state: "draft", parties: [me], drafted_by: "Openboard" }), 0, [], []), "Only you · ready to send · drafted by Openboard");
});

test("a team's row leaves its own team out of the line and shows its picture", () => {
  const [row] = listRows([agreement({ parties: [tool, ada], state: "in_force", waiting_for_me: false })], 0, teams, []);
  assert.equal(row.owner, TOOL);
  assert.equal(row.picture, TOOL);
  assert.equal(row.line, "With @ada-moreau");
  const [mine] = listRows([agreement({})], 0, teams, []);
  assert.equal(mine.picture, ADA);
  assert.equal(mine.section, "waiting");
  assert.equal(listRows([agreement({ request: true })], 0, [], [])[0].section, "requests");
  assert.equal(listRows([agreement({ parties: [me], waiting_for_me: false })], 0, [], [])[0].picture, null);
});

test("the row of names is there only when a team has an agreement", () => {
  assert.deepEqual(ownersOf(listRows([agreement({})], 0, teams, []), teams), []);
  const list = listRows([agreement({}), agreement({ key: "k2", parties: [tool, ada, me] })], 0, teams, []);
  const owners = ownersOf(list, [...teams, team("did:flowsta:uhCAkOther", "Garden Club")]);
  assert.deepEqual(owners, [
    { id: ALL, name: "All", waiting: 2 },
    { id: YOU, name: "You", waiting: 1 },
    { id: TOOL, name: "Tool Co", waiting: 1 },
  ]);
  assert.equal(narrowed(list, TOOL, owners).length, 1);
  assert.equal(narrowed(list, ALL, owners).length, 2);
  // A name that has gone from the row shows everything.
  assert.equal(narrowed(list, "did:flowsta:gone", owners).length, 2);
});

test("the state beside a row is short, and the day is in the line", () => {
  const ended = agreement({ state: "ended", waiting_for_me: false, ends_at: Date.UTC(2026, 10, 30, 12) });
  assert.equal(stateWord(ended, 0).label, "Ended");
  assert.match(lineOf(ended, 0, [], []), /^With @ada-moreau · ended .*2026$/);
  assert.equal(stateWord(agreement({ state: "replaced" }), 0).label, "Replaced");
  assert.equal(stateWord(agreement({ state: "in_force" }), 0).label, "In force");
});
