/**
 * Every set of blocks the builder can put in an agreement, written as the
 * documents the builder would save. They are kept in a file the Vault's own
 * tests read, so each one is checked by the same code that checks a real
 * agreement before it is sent. Run with WRITE_FIXTURES=1 to write the file
 * again after the builder changes what it writes.
 */
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { test } from "node:test";
import { BLOCKS, fromDocument, needsWins, syncDefinitions, templateStart, toDocument, type Draft, type PersonRow, type Section } from "./builder";

const FILE = new URL("../../src-tauri/src/fixtures/builder_combinations.json", import.meta.url);
const EDGES = new URL("../../src-tauri/src/fixtures/builder_edges.json", import.meta.url);

// Stand-ins the Vault's tests put real identities in place of.
const ME = "did:flowsta:ME";
const DANA = "did:flowsta:DANA";
const THIRD = "did:flowsta:THIRD";
const HELPER = "did:flowsta:HELPER";

const day = (date: string) => ({ date, moment: `${date}T12:00:00Z` });
const none = { date: "", moment: null };

type Kind = Exclude<Section["kind"], "other">;

/** Each block filled in, in every way its fields allow. The first is the usual one. */
const WAYS: Record<Kind, Record<string, Section[]>> = {
  promise: {
    "to one, by a date": [{ kind: "promise", id: "", who: "second_party", to: "first_party", what: "Deliver the logo as a vector file", by: day("2027-03-01") }],
    "to everyone, no date": [{ kind: "promise", id: "", who: "first_party", to: "", what: "Keep the brief private", by: none }],
    "two promises, one each way": [
      { kind: "promise", id: "", who: "second_party", to: "first_party", what: "Deliver the logo as a vector file", by: day("2027-03-01") },
      { kind: "promise", id: "", who: "first_party", to: "second_party", what: "Give feedback within five days", by: none },
    ],
    "two promises with the same words": [
      { kind: "promise", id: "", who: "second_party", to: "first_party", what: "Send a report", by: day("2027-03-01") },
      { kind: "promise", id: "", who: "second_party", to: "first_party", what: "Send a report", by: day("2027-04-01") },
    ],
  },
  words: {
    "with a heading": [{ kind: "words", heading: "Scope", text: "Three concepts and two rounds of revisions." }],
    "no heading": [{ kind: "words", heading: "", text: "We meet on Fridays." }],
    "two parts": [
      { kind: "words", heading: "Scope", text: "Three concepts." },
      { kind: "words", heading: "Ownership", text: "Rights pass on acceptance." },
    ],
  },
  dates: {
    "starts and ends": [{ kind: "dates", from: day("2027-02-01"), until: day("2027-06-30") }],
    "starts only": [{ kind: "dates", from: day("2027-02-01"), until: none }],
    "ends only": [{ kind: "dates", from: none, until: day("2027-06-30") }],
  },
  ending: {
    "either, with notice": [{ kind: "ending", who: ["first_party", "second_party"], noticeDays: "14", needed: undefined }],
    "one side, no notice": [{ kind: "ending", who: ["first_party"], noticeDays: "", needed: undefined }],
    "both must sign": [{ kind: "ending", who: ["first_party", "second_party"], noticeDays: "30", needed: "all" }],
  },
  changing: {
    "both sign a change": [{ kind: "changing", who: ["first_party", "second_party"], needed: "all", toTighten: undefined }],
    "one side can change it": [{ kind: "changing", who: ["first_party"], needed: undefined, toTighten: undefined }],
  },
  table: {
    "with a header": [{ kind: "table", heading: "Day rates", header: true, rows: [["Role", "Day rate"], ["Designer", "600"], ["Illustrator", ""]] }],
    "one column, no header, an empty row": [{ kind: "table", heading: "", header: false, rows: [["Monday"], [""], ["Friday"]] }],
  },
  witnesses: {
    "one witness": [{ kind: "witnesses", who: [HELPER] }],
  },
  review: {
    "every 90 days": [{ kind: "review", everyDays: "90" }],
  },
  ais: {
    "one AI, no identity of its own": [{ kind: "ais", named: [{ name: "Scribe", ai: "", answersTo: DANA, may: "Draft the weekly notes.", until: day("2027-06-30") }] }],
    // What an AI may do always has an end date: the check refuses one without.
    "one AI with its own identity": [{ kind: "ais", named: [{ name: "Scribe", ai: HELPER, answersTo: ME, may: "Send revisions.", until: day("2027-03-31") }] }],
    "two AIs": [{ kind: "ais", named: [
      { name: "Scribe", ai: "", answersTo: DANA, may: "Draft the weekly notes.", until: day("2027-06-30") },
      { name: "Runner", ai: "", answersTo: ME, may: "File the invoices.", until: day("2027-12-31") },
    ] }],
  },
};

// The list of definitions is words the builder writes from rows: it has its own cases below.
const KINDS = BLOCKS.map((b) => b.kind).filter((kind): kind is Kind => kind !== "definitions");
const two: PersonRow[] = [
  { role: "first_party", kind: "person", who: ME },
  { role: "second_party", kind: "person", who: DANA },
];

const draftOf = (people: PersonRow[], sections: Section[], wins: Draft["wins"] = "rules"): Draft => ({ title: "A test agreement", public: "sealed", wins, coverEveryone: false, people, sections, attachments: [], terms: [] });

interface Case {
  name: string;
  /** How many of each block the document should hold. */
  holds: Record<string, number>;
  /** True when somebody is still to be named: it can be sent, not signed. */
  open: boolean;
  document: unknown;
}

function cases(): Case[] {
  const out: Case[] = [];
  const add = (name: string, draft: Draft, open = false) => {
    const document = toDocument(draft, {});
    const holds: Record<string, number> = {};
    for (const block of document.blocks as { block: string }[]) holds[block.block] = (holds[block.block] ?? 0) + 1;
    out.push({ name, holds, open, document });
  };
  const first = (kind: Kind) => Object.values(WAYS[kind])[0];
  // Every set of blocks, each filled in its usual way, in the order of the list.
  for (let mask = 0; mask < 1 << KINDS.length; mask++) {
    const picked = KINDS.filter((_, i) => mask & (1 << i));
    add(`set: ${picked.join(" + ") || "nothing"}`, draftOf(two, picked.flatMap(first)));
  }
  // Every way of filling each block, by itself and beside words.
  for (const kind of KINDS)
    for (const [way, sections] of Object.entries(WAYS[kind])) {
      add(`${kind}: ${way}`, draftOf(two, sections));
      if (kind !== "words") add(`${kind}: ${way}, with words, the words win`, draftOf(two, [...sections, ...first("words")], "words"));
    }
  // Everything at once, in the reverse order.
  add("everything, reversed", draftOf(two, [...KINDS].reverse().flatMap(first)));
  // Three people, the third named.
  const three: PersonRow[] = [...two, { role: "third_party", kind: "person", who: THIRD }];
  add("three people, everything", draftOf(three, KINDS.flatMap(first)));
  add("three people, a promise from the third to everyone", draftOf(three, [{ kind: "promise", id: "", who: "third_party", to: "", what: "Host the files", by: none }]));
  add("three people, ending needs two of three", draftOf(three, [{ kind: "ending", who: ["first_party", "second_party", "third_party"], noticeDays: "7", needed: 2 }]));
  // Somebody not named yet: a place held open.
  const held: PersonRow[] = [two[0], { role: "second_party", kind: "open", who: "" }];
  add("second person not named yet, a promise from them", draftOf(held, first("promise")), true);
  add("third person not named yet, everything", draftOf([...two, { role: "third_party", kind: "open", who: "" }], KINDS.flatMap(first)), true);
  // Words with bold and italic, a list three deep, a reference to a table and to a rule, and defined terms.
  const rich: Draft = draftOf(two, [
    { kind: "words", heading: "Payment", name: "fee", text: '"**Fee**" means the 4,000 paid for the work.\n\nThe Fee is due when:\n- the files are *delivered*\n- they are approved:\n  - in writing, at the rates in [[rates]]\n\n2*3*4 and *.* stay as typed.' },
    { kind: "table", heading: "Rates", name: "rates", header: true, rows: [["Role", "Day Rate"], ["Designer", "600"]] },
    { kind: "ending", who: ["first_party", "second_party"], noticeDays: "14", needed: undefined },
    { kind: "words", heading: "", text: "After notice under [[ending]], the Fee already paid is kept. See [[fee.2(b)(i)]]." },
  ]);
  rich.terms = [{ term: "Fee", in: "fee" }, { term: "Day Rate", in: "rates" }, { term: "Gone", in: "nowhere" }];
  add("bold, a list, references, a table and defined terms", rich);
  // The list of definitions, first in the agreement, its terms used in a clause after it.
  const defined: Draft = draftOf(two, [
    { kind: "words", heading: "", text: "", rows: [{ term: "Fee", means: "the amount the client pays the designer, 4,000" }, { term: "Services", means: "the design work set out in [[x]] this agreement *as written*" }, { term: "", means: "left without its word" }] },
    { kind: "words", heading: "Payment", text: "The Fee is paid when the Services are done." },
  ]);
  syncDefinitions(defined, 0);
  add("a list of definitions and a clause that uses them", defined);
  const single: Draft = draftOf(two, [{ kind: "words", heading: "", text: "", rows: [{ term: "Fee", means: "what is paid" }] }]);
  syncDefinitions(single, 0);
  add("a list of definitions with one term", single);
  // Parts called by their own names.
  const named: PersonRow[] = [
    { role: "client", kind: "person", who: ME },
    { role: "designer", kind: "person", who: DANA },
  ];
  add("parts with their own names", draftOf(named, [
    { kind: "promise", id: "", who: "designer", to: "client", what: "Deliver the logo", by: day("2027-03-01") },
    { kind: "ending", who: ["client", "designer"], noticeDays: "14", needed: undefined },
  ]));
  // Each template: as it opens with nothing typed, and with every block it opens with filled in.
  for (const [template, roles, extra] of TEMPLATES) {
    const start = (): Draft => {
      const draft = fromDocument({ title: "A test agreement", public: "sealed", blocks: [{ block: "parties", roles: { [roles[0]]: [ME], [roles[1]]: [DANA] } }, ...extra] });
      draft.sections = templateStart(template, draft);
      return draft;
    };
    add(`template: ${template}, as it opens`, start());
    const full = start();
    full.sections = full.sections.map(filled);
    if (needsWins(full)) full.wins = "rules";
    add(`template: ${template}, filled in`, full);
  }
  // Half filled: what is not finished is left out, never written half.
  const half: Record<string, Section> = {
    "a promise with no words": { kind: "promise", id: "", who: "second_party", to: "first_party", what: "   ", by: day("2027-03-01") },
    "an observer row left empty": { kind: "witnesses", who: ["", "  "] },
    "words with a heading only": { kind: "words", heading: "Scope", text: " \n " },
    "a table with only empty cells": { kind: "table", heading: "Rates", header: true, rows: [["", ""], ["", ""]] },
    "dates with nothing picked": { kind: "dates", from: none, until: none },
    "a review with no days": { kind: "review", everyDays: "" },
  };
  for (const [what, section] of Object.entries(half)) {
    add(`half filled: ${what}`, draftOf(two, [section]));
    add(`half filled: ${what}, beside a finished promise`, draftOf(two, [section, ...first("promise")]));
  }
  return out;
}

/** A template, the parts it names, and the blocks its starting document holds. */
const TEMPLATES: [string, [string, string], unknown[]][] = [
  ["blank", ["first_party", "second_party"], []],
  ["loan", ["lender", "borrower"], []],
  ["contractor", ["client", "contractor"], [{ block: "ending", who: ["client", "contractor"], notice_days: 14 }]],
  ["confidentiality", ["discloser", "recipient"], []],
  ["consent", ["asking", "consenting"], [{ block: "ending", who: ["asking", "consenting"], notice_days: 0 }]],
];

/** A block as a template opens it, with what it leaves empty typed in. */
function filled(section: Section): Section {
  switch (section.kind) {
    case "promise":
      return { ...section, what: section.what.trim() || "Do the work set out here", by: day("2027-03-01") };
    case "words":
      return section.rows ? section : { ...section, text: section.text.trim() || "What the two of us have agreed, in our own words." };
    case "dates":
      return { ...section, from: day("2027-02-01"), until: day("2027-06-30") };
    default:
      return section;
  }
}

/**
 * Fields at their edges, as the builder writes them. `sent` says whether
 * the Vault's check lets the document be sent: the Vault's tests hold each
 * to it, and a refusal must come with words.
 */
function edges(): { name: string; sent: boolean; document: unknown }[] {
  const out: { name: string; sent: boolean; document: unknown }[] = [];
  const add = (name: string, sent: boolean, draft: Draft) => out.push({ name, sent, document: toDocument(draft, {}) });
  const words = (text: string): Section => ({ kind: "words", heading: "Scope", text });
  const titled = (title: string): Draft => ({ ...draftOf(two, [words("We meet on Fridays.")]), title });
  add("a title of one letter", true, titled("A"));
  add("a title of 200 letters", true, titled("T".repeat(200)));
  add("a title of 201 letters", false, titled("T".repeat(201)));
  add("no title", false, titled("   "));
  add("words of 20,000 letters", true, draftOf(two, [words("w".repeat(20_000))]));
  add("words of 20,001 letters", false, draftOf(two, [words("w".repeat(20_001))]));
  add("dates in the past", true, draftOf(two, [{ kind: "dates", from: day("2020-01-01"), until: day("2020-06-30") }]));
  add("an end before the start", false, draftOf(two, [{ kind: "dates", from: day("2027-06-30"), until: day("2027-02-01") }]));
  const ending = (noticeDays: string): Section => ({ kind: "ending", who: ["first_party", "second_party"], noticeDays, needed: undefined });
  add("notice of 0 days", true, draftOf(two, [ending("0")]));
  add("notice of 3650 days", true, draftOf(two, [ending("3650")]));
  add("notice of 99999 days", false, draftOf(two, [ending("99999")]));
  add("a review every 0 days", false, draftOf(two, [{ kind: "review", everyDays: "0" }]));
  add("a review every 99999 days", false, draftOf(two, [{ kind: "review", everyDays: "99999" }]));
  const parts = (a: string, b: string, whoB = DANA): PersonRow[] => [
    { role: a, kind: "person", who: ME },
    { role: b, kind: "person", who: whoB },
  ];
  add("parts named with spaces, capitals and symbols", true, draftOf(parts("The Client (Pty) Ltd!", "  lead-DESIGNER #2 "), [words("We meet on Fridays.")]));
  add("two people given the same part name", true, draftOf(parts("partner", "Partner"), [words("We meet on Fridays.")]));
  // The check takes one person in two parts; the screen is what says "That is you. You are in the agreement already."
  add("the same person twice", true, draftOf(parts("first_party", "second_party", ME), [words("We meet on Fridays.")]));
  // An AI that is named is written, so the check can say what it still needs.
  add("an AI with a name only", false, draftOf(two, [{ kind: "ais", named: [{ name: "Scribe", ai: "", answersTo: "", may: "", until: none }] }]));
  // A part whose name comes to nothing is not written, and its person goes with it: what is left passes the check.
  add("a part with no name", true, draftOf(parts("first_party", " ! "), [words("We meet on Fridays.")]));
  return out;
}

test("the kept edge documents are what the builder writes today", () => {
  const text = JSON.stringify(edges(), null, 1) + "\n";
  if (process.env.WRITE_FIXTURES) writeFileSync(EDGES, text);
  assert.equal(readFileSync(EDGES, "utf8"), text, "the builder writes something else at the edges now: run with WRITE_FIXTURES=1 and let the Vault's tests check the new documents");
});

test("the kept documents are what the builder writes today", () => {
  const text = JSON.stringify(cases(), null, 1) + "\n";
  if (process.env.WRITE_FIXTURES) writeFileSync(FILE, text);
  assert.equal(readFileSync(FILE, "utf8"), text, "the builder writes something else now: run with WRITE_FIXTURES=1 and let the Vault's tests check the new documents");
});

test("every combination is opened again as the same draft and written the same", () => {
  for (const c of cases()) {
    const again = toDocument(fromDocument(c.document), c.document);
    assert.deepEqual(again, c.document, c.name);
  }
});

test("a combination says which wins exactly when it has both words and rules", () => {
  const RULES = ["dates", "review", "ending", "ais", "witnesses", "changing"];
  for (const c of cases()) {
    const kinds = Object.keys(c.holds);
    const both = (kinds.includes("clause") || kinds.includes("table")) && kinds.some((k) => RULES.includes(k));
    assert.equal("if_words_and_rules_disagree" in (c.document as object), both, c.name);
    assert.equal(needsWins(fromDocument(c.document)), both, c.name);
  }
});
