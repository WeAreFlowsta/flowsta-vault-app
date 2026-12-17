import assert from "node:assert/strict";
import { test } from "node:test";
import type { ClauseLine, Json, Section as Shown } from "./agreements";
import { anyChange, changesInPlace, unseen, whatChanged, wordParts } from "./versions";

const ME = "did:flowsta:uhCAkAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
const DANA = "did:flowsta:uhCAkBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB";

const first = (): { [member: string]: Json } => ({
  format: "flowsta.agreement.v1",
  title: "Freelance web design",
  made_by: ME,
  made_at: "2027-01-05T09:00:00Z",
  blocks: [
    { block: "parties", roles: { client: [ME], contractor: [DANA] } },
    { block: "clause", heading: "The work", text: "Dana delivers the site design." },
    { block: "clause", text: "Paid on delivery." },
    { block: "review", every_days: 90 },
  ],
});

test("the same document, sent again by someone else, has no changes", () => {
  const again = { ...first(), made_by: DANA, made_at: "2027-02-01T09:00:00Z", replaces: "a".repeat(64) };
  assert.deepEqual(whatChanged(first(), again), []);
});

test("each change is one line, in the builder's words", () => {
  const next = first();
  next.title = "Freelance web design, phase two";
  const blocks = next.blocks as { [member: string]: Json }[];
  blocks[1] = { block: "clause", heading: "The work", text: "Dana delivers it in three stages." };
  blocks[3] = { block: "review", every_days: 30 };
  blocks.push({ block: "ending", who: ["client"], notice_days: 14 });
  assert.deepEqual(whatChanged(first(), next), ['The title was "Freelance web design".', "Changed: Words: The work.", "Changed: A review.", "Added: Ending it."]);
});

test("a section taken out, a person changed, and how public", () => {
  const next = first();
  const blocks = next.blocks as { [member: string]: Json }[];
  blocks[0] = { block: "parties", roles: { client: [ME], contractor: [{ open: "A designer" }] } };
  blocks.splice(2, 1);
  next.public = "none";
  assert.deepEqual(whatChanged(first(), next), ["Who is agreeing changed.", "How public it is changed.", "Removed: Words."]);
});

test("the same sections in another order say so", () => {
  const next = first();
  const blocks = next.blocks as { [member: string]: Json }[];
  [blocks[2], blocks[3]] = [blocks[3], blocks[2]];
  assert.deepEqual(whatChanged(first(), next), ["The sections are in a different order."]);
});

const line = (text: string, level: 1 | 2 | 3 = 1, number = ""): ClauseLine => ({ level, number, reference: number, text });
const clause = (number: number, heading: string | null, lines: ClauseLine[], kind = "clause"): Shown => ({ number, kind, heading, written: kind === "clause" || kind === "table", lines });
const textOf = (l: ClauseLine, drop: "added" | "removed") => (l.parts ? l.parts.filter((p) => p.change !== drop).map((p) => p.text).join("") : l.text);
/** A marked clause list read without the marks: as it is now ("removed" dropped), or as it was. */
const read = (sections: Shown[], drop: "added" | "removed") =>
  sections
    .filter((s) => s.change !== drop)
    .map((s) => [
      s.headingParts ? s.headingParts.filter((p) => p.change !== drop).map((p) => p.text).join("") : (s.heading ?? ""),
      s.lines.filter((l) => l.change !== drop).map((l) => [l.level, textOf(l, drop)]),
      s.table ? (s.table.shown ? s.table.shown.filter((r) => r.change !== drop).map((r) => r.cells.map((cell, c) => (drop === "added" && r.was && r.was[c] !== null && r.was[c] !== undefined ? r.was[c] : cell))) : s.table.rows) : null,
    ]);
const plain = (sections: Shown[]) => sections.map((s) => [s.heading ?? "", s.lines.map((l) => [l.level, l.text]), s.table ? s.table.rows : null]);

test("a changed line shows the words taken out and the words that are new", () => {
  const parts = wordParts("The fee is 4,000, paid in two halves.", "The fee is 5,000, paid in three halves on delivery.");
  assert.deepEqual(parts.filter((p) => p.change === "removed").map((p) => p.text), ["4,000", "two"]);
  assert.deepEqual(parts.filter((p) => p.change === "added").map((p) => p.text.trim()), ["5,000", "three", "on delivery"]);
  assert.equal(parts.filter((p) => p.change !== "removed").map((p) => p.text).join(""), "The fee is 5,000, paid in three halves on delivery.");
  assert.equal(parts.filter((p) => p.change !== "added").map((p) => p.text).join(""), "The fee is 4,000, paid in two halves.");
  // A change of one character is a change: a look-alike letter is never passed over.
  assert.equal(wordParts("Pay 1000", "Pay 1OOO").some((p) => p.change), true);
  assert.deepEqual(wordParts("same words", "same words"), [{ text: "same words", change: null }]);
  // One number changed deep in a long paragraph is found there, not shown as two walls of text.
  const long = (n: string) => `${"word ".repeat(2500)}${n} ${"more ".repeat(2500)}`;
  assert.deepEqual(wordParts(long("4,000"), long("9,000")).filter((p) => p.change).map((p) => p.text), ["4,000", "9,000"]);
  // A change nobody could see is known as one.
  const [, added] = wordParts("The fee", "The​ fee");
  assert.equal(unseen(added), true);
  assert.equal(unseen({ text: "x", change: "added" }), false);
});

test("two versions clause by clause: nothing that differs is left unmarked", () => {
  const before = [
    clause(1, "Dates", [line("It starts on January 4, 2027.")], "dates"),
    clause(2, "Payment", [line("The fee is 4,000.", 1, "2.1"), line("It is due when:", 1, "2.2"), line("the files are delivered", 2, "(a)"), line("the client approves", 2, "(b)")]),
    clause(3, "Late payment", [line("Interest runs at 2% a month.")]),
    clause(4, "Ending", [line("Either party can end it with 14 days of notice.")], "ending"),
  ];
  const after = [
    clause(1, "Dates", [line("It starts on January 11, 2027.")], "dates"),
    clause(2, "Payment and costs", [line("The fee is 4,500.", 1, "2.1"), line("It is due when:", 1, "2.2"), line("the client approves", 2, "(a)"), line("Costs are paid as they fall.", 1, "2.3")]),
    clause(3, "Ending", [line("Either party can end it with 14 days of notice.")], "ending"),
    clause(4, "Ownership", [line("The work belongs to the client once paid for.")]),
  ];
  const shown = changesInPlace(before, after);
  // Read without what was taken out it is the new version, word for word; without what is new, the old one.
  assert.deepEqual(read(shown, "removed"), plain(after));
  for (const was of plain(before)) assert.deepEqual(read(shown, "added").find((s) => s[0] === was[0]), was);
  // The clause taken out stands where it stood, with no number; the new one is said to be new, lines and all.
  assert.deepEqual(shown.map((s) => [s.number, s.heading, s.change ?? null]), [[1, "Dates", null], [2, "Payment and costs", null], [0, "Late payment", "removed"], [3, "Ending", null], [4, "Ownership", "added"]]);
  assert.deepEqual(shown[1].lines.map((l) => l.change ?? (l.parts ? "changed" : "same")), ["changed", "same", "removed", "same", "added"]);
  assert.deepEqual(shown[4].lines.map((l) => l.change), ["added"]);
  assert.equal(anyChange(shown), true);
  assert.equal(anyChange(changesInPlace(before, before)), false);
  assert.deepEqual(read(changesInPlace(before, before), "removed"), plain(before));
});

test("a reference is compared by the clause it points at, not the number it shows", () => {
  const ref = (to: string): ClauseLine => ({ level: 1, number: "", reference: "x", text: `Subject to clause ${to}, the supplier is liable.`, pieces: [{ text: "Subject to ", bold: false, italic: false, refers_to: null, term: null }, { text: `clause ${to}`, bold: false, italic: false, refers_to: to, term: null }, { text: ", the supplier is liable.", bold: false, italic: false, refers_to: null, term: null }] });
  const before = [clause(1, "Payment", [line("Paid on delivery.")]), clause(2, "Liability", [ref("1")])];
  // A new clause 1 is put in and the reference now points at it: the words read the same and the meaning does not.
  const swapped = [clause(1, "Exclusions", [line("Nothing is covered.")]), clause(2, "Payment", [line("Paid on delivery.")]), clause(3, "Liability", [ref("1")])];
  const liability = changesInPlace(before, swapped)[2];
  assert.equal(liability.lines[0].parts?.some((p) => p.change === "added" && p.text === "clause 1"), true);
  // The honest one, where the reference followed its clause to its new number, is not marked.
  const honest = [swapped[0], swapped[1], clause(3, "Liability", [ref("2")])];
  assert.equal(anyChange([changesInPlace(before, honest)[2]]), false);
  // A word that gains bold is marked too.
  const bold = (on: boolean): ClauseLine => ({ level: 1, number: "", reference: "1", text: "is not liable", pieces: [{ text: "is ", bold: false, italic: false, refers_to: null, term: null }, { text: "not", bold: on, italic: false, refers_to: null, term: null }, { text: " liable", bold: false, italic: false, refers_to: null, term: null }] });
  assert.equal(anyChange(changesInPlace([clause(1, "A", [bold(false)])], [clause(1, "A", [bold(true)])])), true);
});

test("the clause that was taken out is the one named, and a moved clause is said to have moved", () => {
  const promise = (n: number, text: string) => clause(n, "Promise", [line(text)], "promise");
  const [refund, pay, deliver] = ["Dana refunds Eric in full by March 1.", "Eric pays Dana 4,000 by February 10.", "Dana delivers the files by February 1."];
  const shown = changesInPlace([promise(1, refund), promise(2, pay), promise(3, deliver)], [promise(1, pay), promise(2, deliver)]);
  assert.deepEqual(shown.map((s) => [s.lines[0].text, s.change ?? null]), [[refund, "removed"], [pay, null], [deliver, null]]);
  assert.equal(shown.slice(1).some((s) => anyChange([s])), false);

  const [rule, cap, none] = [clause(1, "Order", [line("If two clauses disagree, the earlier one wins.")]), clause(2, "Cap", [line("Liability is capped.")]), clause(3, "No cap", [line("Liability is not capped.")])];
  const moved = changesInPlace([rule, cap, none], [rule, { ...none, number: 2 }, { ...cap, number: 3 }]);
  assert.equal(moved.filter((s) => s.moved).length, 1);
  assert.equal(anyChange(moved), true);
});

test("a table row by row: a row taken out stands struck where it stood", () => {
  const table = (rows: string[][], header = true): Shown => ({ ...clause(1, "Rates", [], "table"), table: { header, rows } });
  const before = table([["Role", "Rate"], ["Writer", "400"], ["Designer", "600"], ["Refund on request", "100%"]]);
  const after = table([["Role", "Rate"], ["Designer", "650"]]);
  const shown = changesInPlace([before], [after]);
  assert.deepEqual(shown[0].table?.shown?.map((r) => [r.cells.join("|"), r.change ?? null, r.was ?? null]), [
    ["Role|Rate", null, null],
    ["Writer|400", "removed", null],
    ["Designer|650", null, [null, "600"]],
    ["Refund on request|100%", "removed", null],
  ]);
  assert.deepEqual(read(shown, "removed"), plain([after]));
  assert.deepEqual(read(shown, "added"), plain([before]));
  // A column taken out: the table as it was, struck, then as it is.
  const narrow = changesInPlace([before], [table([["Role"], ["Designer"]])]);
  assert.deepEqual(narrow[0].table?.shown?.map((r) => r.change), ["removed", "removed", "removed", "removed", "added", "added"]);
  // The first row stops naming the columns: said.
  assert.equal(changesInPlace([before], [table(before.table!.rows, false)])[0].table?.headerChanged, true);
  assert.equal(anyChange(changesInPlace([before], [before])), false);
});

test("any two versions: without the struck parts it is the new one, without the new parts the old one", () => {
  let seed = 7;
  const rand = (n: number) => (seed = (seed * 1103515245 + 12345) & 0x7fffffff) % n;
  const WORDS = ["fee", "Fee", "4,000", "4,500", "not", "is", "due", " ", "  ", "​", "a", "а", "clause", ".", "1"];
  const words = () => Array.from({ length: rand(6) }, () => WORDS[rand(WORDS.length)]).join(rand(3) ? " " : "");
  const version = (): Shown[] =>
    Array.from({ length: rand(5) }, (_, n) => {
      const kind = ["clause", "clause", "dates", "promise", "table"][rand(5)];
      const made = clause(n + 1, [null, "", "A", "B"][rand(4)], Array.from({ length: rand(4) }, () => line(words(), (1 + rand(3)) as 1 | 2 | 3)), kind);
      return kind === "table" ? { ...made, lines: [], table: { header: !rand(2), rows: Array.from({ length: 1 + rand(3) }, () => Array.from({ length: 2 }, () => WORDS[rand(WORDS.length)])) } } : made;
    });
  for (let round = 0; round < 3000; round++) {
    const [before, after] = [version(), version()];
    const shown = changesInPlace(before, after);
    assert.deepEqual(read(shown, "removed"), plain(after));
    const was = read(shown, "added").map((s) => JSON.stringify(s)).sort();
    assert.deepEqual(was, plain(before).map((s) => JSON.stringify(s)).sort());
    const whole = (sections: Shown[]) => JSON.stringify(sections.map((sec) => [sec.kind, sec.heading ?? "", sec.lines.map((l) => [l.level, l.text]), sec.table ?? null]));
    if (whole(before) !== whole(after)) assert.equal(anyChange(shown), true, `${whole(before)} -> ${whole(after)}`);
  }
});

test("a version built to cost the most to compare still opens at once", () => {
  const heavy = (mark: string): Shown[] => Array.from({ length: 200 }, (_, n) => clause(n + 1, `${mark}${n}`, [line(`x${mark}`.repeat(640))]));
  const started = Date.now();
  const shown = changesInPlace(heavy("."), heavy(","));
  assert.ok(Date.now() - started < 3000, `took ${Date.now() - started} ms`);
  assert.deepEqual(read(shown, "removed"), plain(heavy(",")));
});

test("an attached file swapped, a term pointed elsewhere, or anything else: never 'nothing changed'", () => {
  const doc = (more: Record<string, Json>): Json => ({ format: "flowsta.agreement.v1", title: "T", made_at: "x", blocks: [{ block: "parties", roles: { a: [ME], b: [DANA] } }, { block: "clause", name: "fee", text: "The Fee is 1." }], ...more });
  const file = (sha256: string) => ({ attachments: [{ name: "plans.pdf", sha256 }] });
  assert.deepEqual(whatChanged(doc(file("a".repeat(64))), doc(file("b".repeat(64)))), ["Attached file changed: plans.pdf is now a different file under the same name."]);
  assert.deepEqual(whatChanged(doc({}), doc(file("a".repeat(64)))), ["Attached file added: plans.pdf."]);
  assert.deepEqual(whatChanged(doc(file("a".repeat(64))), doc({})), ["Attached file removed: plans.pdf."]);
  assert.deepEqual(whatChanged(doc({ terms: [{ term: "Fee", defined_in: "fee" }] }), doc({ terms: [{ term: "Fee", defined_in: "fee.2" }] })), ["Defined term changed: Fee is now defined in a different place."]);
  assert.deepEqual(whatChanged(doc({}), doc({ terms: [{ term: "Fee", defined_in: "fee" }] })), ["Defined term added: Fee."]);
  assert.match(whatChanged(doc({}), doc({ cover: { when: "always", up_to: 3 } })).join(" "), /Something else in the document changed/);
  // Who sent it and when are every version's own: they are no change.
  assert.deepEqual(whatChanged(doc({}), doc({ made_at: "y", replaces: "h" })), []);
});
