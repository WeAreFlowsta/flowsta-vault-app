import assert from "node:assert/strict";
import { test } from "node:test";
import { definedAt, holdsAt, tailOf, letters, lineText, linesOf, numbersOf, parse, quotedTerms, roman, runsOf, termOk, tidy, usesOf, write } from "./clause-text";

const shown = (raw: string) => runsOf(raw).map((r) => (r.ref ? `<${r.ref}>` : `${r.bold ? "B" : ""}${r.italic ? "I" : ""}[${r.text}]`)).join("");

test("lines and levels are read as the library reads them", () => {
  const text = "The fee is 4,000.\n\nThe second half is due when:\n- the files are delivered\n- they are approved:\n  - in writing\n  carried on";
  assert.deepEqual(linesOf(text), [
    { level: 1, text: "The fee is 4,000." },
    { level: 1, text: "The second half is due when:" },
    { level: 2, text: "the files are delivered" },
    { level: 2, text: "they are approved:" },
    { level: 3, text: "in writing\ncarried on" },
  ]);
  // A list that opens a clause is its paragraphs.
  assert.deepEqual(linesOf("- one\n- two\n  - under").map((l) => l.level), [1, 1, 2]);
  assert.deepEqual(numbersOf([1, 1, 2, 2, 3, 3, 1]).map((n) => n.tail), [".1", ".2", ".2(a)", ".2(b)", ".2(b)(i)", ".2(b)(ii)", ".3"]);
  assert.deepEqual(numbersOf([1, 2, 2]).map((n) => [n.shown, n.tail]), [["", ""], ["(a)", "(a)"], ["(b)", "(b)"]]);
  assert.equal(letters(27), "aa");
  assert.equal(roman(14), "xiv");
});

test("bold and italic are read by the library's rules, and other stars stay", () => {
  assert.equal(shown("The **Fee** is *due* on ***day one***."), "[The ]B[Fee][ is ]I[due][ on ]BI[day one][.]");
  for (const typed of ["Delete *.* in the folder", "Fields marked (*) are required and fields marked (*) are not", "Remove files named *.doc, *.pdf*", 'see "*" and "*" here', "5 *+* 3", "Price* is net. *note", "x**2 and y**2", "día*1*año", "a ** b ** c", "2*3*4", "****four****", "**open only"]) {
    assert.equal(shown(typed), `[${typed}]`, typed);
  }
  assert.equal(shown('The *"Fee"* and **(net)** and *日本語* here.'), '[The ]I["Fee"][ and ]B[(net)][ and ]I[日本語][ here.]');
  assert.equal(shown("*See* [[fee.2(a)]] and *that*."), "I[See][ ]<fee.2(a)>[ and ]I[that][.]");
  assert.equal(shown("a **b *c** d*"), "[a ]B[b ]BI[c]I[ d]");
});

test("what the editor holds is written so that it reads back the same", () => {
  const plain = (text: string) => ({ text, bold: false, italic: false });
  const bold = (text: string) => ({ text, bold: true, italic: false });
  const italic = (text: string) => ({ text, bold: false, italic: true });
  assert.equal(lineText([plain("The "), bold("Fee"), plain(" is "), italic("due"), plain(".")]), "The **Fee** is *due*.");
  // Space at the edge of a marked run goes outside the mark.
  assert.equal(lineText([plain("The"), bold(" Fee "), plain("is")]), "The **Fee** is");
  assert.equal(lineText([bold("a "), { text: "b", bold: true, italic: true }, bold(" c")]), "**a** ***b*** **c**");
  assert.equal(shown("**a** ***b*** **c**"), "B[a][ ]BI[b][ ]B[c]");
  // Bold inside a word cannot be held: the words stay, the mark goes.
  assert.equal(lineText([plain("un"), bold("believ"), plain("able")]), "unbelievable");
  // A reference keeps clear of what is typed against it, and of marks.
  assert.equal(lineText([plain("as in"), { text: "", bold: true, italic: false, ref: "fee.2" }, plain("and")]), "as in [[fee.2]] and");
  assert.equal(lineText([plain("See "), { text: "", bold: false, italic: false, ref: "fee" }, plain(".")]), "See [[fee]].");
  assert.equal(lineText([plain("See "), { text: "", bold: false, italic: false, ref: "fee" }, plain(",5")]), "See [[fee]] ,5");

  const text = "The **Fee** is 4,000.\n\nDue when:\n- delivered\n- approved:\n  - *in writing*\n\nSee [[ending]].";
  assert.equal(write(parse(text)), text);
  // Typed loosely, it is written the editor's one way and reads the same.
  const loose = "One\nmore\n\n\n- a\n   - b\nTwo";
  assert.deepEqual(parse(write(parse(loose))), parse(loose));
  // Levels never skip, and an empty line is left out.
  assert.equal(write([{ level: 3, runs: [plain("a")] }, { level: 2, runs: [] }, { level: 3, runs: [plain("b")] }]), "a\n- b");
  assert.equal(write([{ level: 1, runs: [plain("a\n- b")] }]), "a\nb");
});

test("a star that is typed stays a star", () => {
  const plain = (text: string) => ({ text, bold: false, italic: false });
  const bold = (text: string) => ({ text, bold: true, italic: false });
  // Read: a backslash before a star makes it plain and is not shown.
  assert.deepEqual(tidy(runsOf("Due in \\*2026\\* and \\*\\*paid\\*\\*.")), [plain("Due in *2026* and **paid**.")]);
  assert.deepEqual(tidy(runsOf("C:\\temp and a\\\\*b")), [plain("C:\\temp and a\\*b")]);
  // Written: stars that would read as marks are written plain, and only then.
  assert.equal(lineText([plain("Due in *2026* now")]), "Due in \\*2026\\* now");
  assert.equal(lineText([plain("2*3*4 and *.* stay")]), "2*3*4 and *.* stay");
  assert.equal(lineText([plain("The "), bold("Fee"), plain(" is *due*")]), "The **Fee** is \\*due\\*");
  // A backslash typed before a star is kept.
  assert.equal(lineText([plain("a\\*b")]), "a\\\\*b");
  // Whatever is typed reads back as typed.
  for (const typed of ["*2026*", "**x**", "***a***", "*a", "a*", "\\*", "\\\\*x*", "(*)", "* *", "*a* **b** *c", "x\\", "\\**a**"])
    assert.deepEqual(tidy(runsOf(lineText([plain(typed)]))), [plain(typed)], typed);
});

test("a defined term is found where the clause sets it", () => {
  const text = 'In this agreement:\n- "Fee" means the 4,000.\n- "Work" means the logo.\n\nThe Fee is due.';
  assert.equal(definedAt(text, "Fee"), ".1(a)");
  assert.equal(definedAt(text, "Work"), ".1(b)");
  assert.equal(definedAt("The Fee is due.\n\nThe **Fee** means 4,000.", "Fee"), ".2");
  assert.equal(definedAt("The Fee is 4,000.", "Fee"), "");
  assert.equal(definedAt("The Fee is due.\n\n\u201cFee\u201d means 4,000.", "Fee"), ".2");
  assert.equal(holdsAt("The Fee is due.\n\nOther.", ".1", "Fee"), true);
  assert.equal(holdsAt("The Fee is due.\n\nOther.", ".2", "Fee"), false);
  assert.equal(tailOf("One.\n- item", 1), "(a)");
  // A line carried on that starts with dashes is never an item of its own.
  for (const typed of ["a\n- - x", "a\n-   - x", "a\n- -"])
    assert.equal(parse(write([{ level: 1, runs: [{ text: typed, bold: false, italic: false }] }])).length, 1, typed);
  assert.equal(definedAt("A Feeble thing, see [[fee]].", "Fee"), null);
  assert.deepEqual(usesOf("Fee, Fees and the Fee's", "Fee"), [0, 18]);
  assert.deepEqual(quotedTerms(text + ' He said "ok" and "Net Fee" and "10".'), ["Fee", "Work", "Net Fee"]);
  for (const bad of ["F", "10", "clause 2", "Fee.", " Fee", "Fe*e", "Fee​", "A  B"]) assert.equal(termOk(bad), false, bad);
  for (const good of ["Fee", "Net Fee", "Q1", "R&D", "Smith's Share"]) assert.equal(termOk(good), true, good);
});
