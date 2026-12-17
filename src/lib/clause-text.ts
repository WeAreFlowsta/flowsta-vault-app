/**
 * A clause's words as the editor holds them: lines at a level, each a row
 * of runs (plain, bold, italic, or a reference to another clause), and the
 * text the agreement format stores for them. The rules here follow the
 * public library's, which is what every reader shows: paragraphs apart by
 * an empty line, "- " for an item, "  - " for an item under it, **bold**,
 * *italic*, [[name]] for a reference.
 */

export interface Run {
  text: string;
  bold: boolean;
  italic: boolean;
  /** A reference as written between the brackets: "fee" or "fee.2(a)". */
  ref?: string;
}

export interface EditLine {
  /** 1 a paragraph, 2 an item, 3 an item under an item. */
  level: 1 | 2 | 3;
  runs: Run[];
}

const ALNUM = /[\p{Alphabetic}\p{N}]/u;
const alnum = (c: string | undefined): boolean => c !== undefined && ALNUM.test(c);

/** The character that ends at `at`, whole even when it is two units. */
function before(raw: string, at: number): string | undefined {
  if (at <= 0) return undefined;
  const low = raw.charCodeAt(at - 1);
  if (low >= 0xdc00 && low <= 0xdfff && at >= 2) return raw.slice(at - 2, at);
  return raw[at - 1];
}

function after(raw: string, at: number): string | undefined {
  const point = raw.codePointAt(at);
  return point === undefined ? undefined : String.fromCodePoint(point);
}

const REFERENCE = /\[\[([a-z0-9_]{1,40}(?:[.(][a-z0-9.()]{0,39})?)\]\]/g;

/** The lines of a clause's text and the level of each, as the library reads them. */
export function linesOf(text: string): { level: 1 | 2 | 3; text: string }[] {
  const parts: { level: 1 | 2 | 3; text: string }[] = [];
  let joins = false;
  let lifted = false;
  let indentedAt: 1 | 2 | 3 | null = null;
  for (const raw of text.split("\n")) {
    const line = raw.replace(/\r$/, "").trimEnd();
    if (!line.trim()) {
      joins = false;
      continue;
    }
    const indented = line.startsWith("  ") || line.startsWith("\t");
    const start = line.trimStart();
    const item = start.startsWith("- ") ? start.slice(2).trim() : null;
    if (item) {
      const above = parts.length ? parts[parts.length - 1].level : 0;
      if (above === 0) lifted = true;
      const wanted = (indented ? 3 : 2) - (lifted ? 1 : 0);
      const level = (indented && indentedAt !== null ? indentedAt : Math.min(wanted, above + 1)) as 1 | 2 | 3;
      indentedAt = indented ? level : null;
      parts.push({ level, text: item });
      joins = true;
    } else if (joins && parts.length) {
      parts[parts.length - 1].text += `\n${line.trim()}`;
    } else {
      parts.push({ level: 1, text: line.trim() });
      joins = true;
      lifted = false;
      indentedAt = null;
    }
  }
  return parts;
}

/**
 * Where stars open and close bold and italic in a line: [place, length].
 * A backslash straight before a star makes it a plain star: the backslash
 * is given back as a mark of length 0 and is not shown.
 */
function marksOf(raw: string, refs: [number, number][]): [number, number][] {
  const marks: { at: number; run: number; opens: boolean; closes: boolean }[] = [];
  const plain: [number, number][] = [];
  let at = 0;
  while (at < raw.length) {
    if (raw[at] !== "*" || refs.some(([from, to]) => at >= from && at < to)) {
      at += 1;
      continue;
    }
    if (at > 0 && raw[at - 1] === "\\") {
      plain.push([at - 1, 0]);
      at += 1;
      continue;
    }
    let run = 1;
    while (raw[at + run] === "*") run += 1;
    if (run <= 3) {
      const b = before(raw, at);
      const a = after(raw, at + run);
      const opens = a !== undefined && (alnum(a) || "\"'([".includes(a)) && !alnum(b);
      const closes = b !== undefined && (alnum(b) || "\"')].".includes(b)) && !alnum(a);
      if (!(opens && closes)) marks.push({ at, run, opens, closes });
    }
    at += run;
  }
  const paired: [number, number][] = [];
  for (const length of [3, 2, 1]) {
    let open: number | null = null;
    for (const mark of marks) {
      if (mark.run !== length) continue;
      if (open !== null && mark.closes && !raw.slice(open, mark.at).includes("\n") && mark.at > open + length) {
        paired.push([open, length], [mark.at, length]);
        open = null;
      } else if (mark.opens) open = mark.at;
    }
  }
  return [...paired, ...plain].sort((x, y) => x[0] - y[0]);
}

/** One line's words as runs: what is bold, italic, or a reference. */
export function runsOf(raw: string): Run[] {
  const refs = [...raw.matchAll(REFERENCE)].map((found) => ({
    from: found.index,
    to: found.index + found[0].length,
    ref: found[1],
  }));
  const marks = marksOf(
    raw,
    refs.map((r) => [r.from, r.to]),
  );
  const runs: Run[] = [];
  let bold = false;
  let italic = false;
  let at = 0;
  let r = 0;
  let m = 0;
  const words = (to: number) => {
    if (to > at) runs.push({ text: raw.slice(at, to), bold, italic });
  };
  for (;;) {
    const ref = refs[r];
    const mark = marks[m];
    if (ref && (!mark || ref.from <= mark[0])) {
      words(ref.from);
      runs.push({ text: "", bold: false, italic: false, ref: ref.ref });
      at = ref.to;
      r += 1;
    } else if (mark) {
      words(mark[0]);
      if (mark[1] >= 2) bold = !bold;
      if (mark[1] !== 2 && mark[1] !== 0) italic = !italic;
      // Of a plain star only the backslash before it is passed over.
      at = mark[0] + (mark[1] || 1);
      m += 1;
    } else {
      words(raw.length);
      return runs;
    }
  }
}

/** A clause's text as the editor's lines. */
export function parse(text: string): EditLine[] {
  return linesOf(text).map((line) => ({ level: line.level, runs: runsOf(line.text) }));
}

/** Runs with neighbors of one look joined, and nothing empty. */
export function tidy(runs: Run[]): Run[] {
  const out: Run[] = [];
  for (const run of runs) {
    if (!run.ref && !run.text) continue;
    const last = out[out.length - 1];
    if (last && !last.ref && !run.ref && last.bold === run.bold && last.italic === run.italic) last.text += run.text;
    else out.push({ ...run });
  }
  return out;
}

/** The space at each end of a bold or italic run is plain: a mark stands against a word. */
function edged(runs: Run[]): Run[] {
  const out: Run[] = [];
  for (const run of tidy(runs)) {
    if (run.ref || (!run.bold && !run.italic)) {
      out.push(run);
      continue;
    }
    const lead = /^\s*/.exec(run.text)?.[0] ?? "";
    const rest = run.text.slice(lead.length);
    const trail = /\s*$/.exec(rest)?.[0] ?? "";
    const core = rest.slice(0, rest.length - trail.length);
    if (lead) out.push({ text: lead, bold: false, italic: false });
    if (core) out.push({ text: core, bold: run.bold, italic: run.italic });
    if (trail) out.push({ text: trail, bold: false, italic: false });
  }
  return tidy(out);
}

function written(runs: Run[], keepBold: boolean, keepItalic: boolean, plainStars = false): string {
  let out = "";
  let bold = false;
  let italic = false;
  const turn = (toBold: boolean, toItalic: boolean) => {
    const b = bold !== toBold;
    const i = italic !== toItalic;
    out += b && i ? "***" : b ? "**" : i ? "*" : "";
    bold = toBold;
    italic = toItalic;
  };
  runs.forEach((run, n) => {
    if (run.ref) {
      turn(false, false);
      // A reader sees a number there: nothing is left touching it.
      if (out && !/[\s("']$/.test(out)) out += " ";
      out += `[[${run.ref}]]`;
      const next = runs[n + 1];
      const follows = next ? (next.ref ? "x" : next.text) : "";
      if (follows && !/^(\s|[!?)"']|[,;:](?![\p{Alphabetic}\p{N}])|\.(\s|$|[)"']))/u.test(follows)) out += " ";
      return;
    }
    turn(run.bold && keepBold, run.italic && keepItalic);
    out += plainStars ? run.text.replace(/\*/g, "\\*") : run.text;
  });
  turn(false, false);
  return out;
}

const same = (a: Run[], b: Run[]): boolean =>
  a.length === b.length &&
  a.every((run, n) => run.ref === b[n].ref && run.text === b[n].text && run.bold === b[n].bold && run.italic === b[n].italic);

/**
 * One line's runs as the text the format stores. Bold or italic that the
 * format cannot hold where it was put (inside a word, against a reference)
 * is left out, so what is stored always reads back as what is shown.
 */
export function lineText(runs: Run[]): string {
  const wanted = edged(runs);
  // A star in the words is a star: where it would read as a mark, or a
  // backslash before one would be lost, every star is written as a plain one.
  for (const plainStars of [false, true])
    for (const [keepBold, keepItalic] of [
      [true, true],
      [true, false],
      [false, true],
      [false, false],
    ] as const) {
      const text = written(wanted, keepBold, keepItalic, plainStars);
      const meant = tidy(
        wanted.map((run) => ({ ...run, bold: run.bold && keepBold && !run.ref, italic: run.italic && keepItalic && !run.ref })),
      );
      if (same(tidy(runsOf(text)), meant)) return text;
    }
  return written(wanted, false, false, true);
}

/** The editor's lines as a clause's text. A line with nothing on it is left out. */
export function write(lines: EditLine[]): string {
  let out = "";
  let above = 0;
  for (const line of lines) {
    const text = lineText(line.runs)
      .split("\n")
      .map((part) => part.trim())
      .filter((part) => part)
      // A line carried on is never read as an item of its own.
      .map((part, n) => (n > 0 ? part.replace(/^(-\s+)+/, "") : part))
      .filter((part) => part)
      .join("\n");
    if (!text) continue;
    const level = Math.min(line.level, above + 1);
    out += level === 1 ? (out ? "\n\n" : "") + text : `\n${level === 3 ? "  " : ""}- ${text}`;
    above = level;
  }
  return out;
}

/** 1 is a, 26 is z, 27 is aa. */
export function letters(n: number): string {
  let out = "";
  while (n > 0) {
    n -= 1;
    out = String.fromCharCode(97 + (n % 26)) + out;
    n = Math.floor(n / 26);
  }
  return out;
}

export function roman(n: number): string {
  let out = "";
  for (const [value, mark] of [
    [1000, "m"], [900, "cm"], [500, "d"], [400, "cd"], [100, "c"], [90, "xc"],
    [50, "l"], [40, "xl"], [10, "x"], [9, "ix"], [5, "v"], [4, "iv"], [1, "i"],
  ] as const) {
    while (n >= value) {
      out += mark;
      n -= value;
    }
  }
  return out;
}

/**
 * The number each line shows and what follows the clause's own number in a
 * reference to it: "" for the whole clause, ".2" a paragraph, ".2(a)(i)".
 */
export function numbersOf(levels: number[]): { shown: string; tail: string }[] {
  const paragraphs = levels.filter((level) => level === 1).length;
  let paragraph = 0;
  let item = 0;
  let sub = 0;
  let within = "";
  let under = "";
  return levels.map((level) => {
    if (level === 1) {
      paragraph += 1;
      item = 0;
      within = paragraphs > 1 ? `.${paragraph}` : "";
      return { shown: within, tail: within };
    }
    if (level === 2) {
      item += 1;
      sub = 0;
      under = `${within}(${letters(item)})`;
      return { shown: `(${letters(item)})`, tail: under };
    }
    sub += 1;
    return { shown: `(${roman(sub)})`, tail: `${under}(${roman(sub)})` };
  });
}

/** Where `term` stands in `text` as whole words. */
export function usesOf(text: string, term: string): number[] {
  const found: number[] = [];
  if (!term) return found;
  let from = 0;
  for (;;) {
    const at = text.indexOf(term, from);
    if (at < 0) return found;
    const end = at + term.length;
    if (!alnum(before(text, at)) && !alnum(after(text, end))) {
      found.push(at);
      from = end;
    } else from = at + (after(text, at)?.length ?? 1);
  }
}

/** A line's words as a reader sees them, a reference standing as a gap. */
export const shownOf = (runs: Run[]): string => runs.map((run) => (run.ref ? "\u0000" : run.text)).join("");

/** Whether words can be a defined term, as the format takes one. */
export function termOk(term: string): boolean {
  return (
    [...term].length >= 2 &&
    [...term].length <= 100 &&
    /^[\p{Alphabetic}\p{N}]([\p{Alphabetic}\p{N} \-'&.,/]*[\p{Alphabetic}\p{N}])?$/u.test(term) &&
    !term.includes("  ") &&
    /\p{Alphabetic}/u.test(term) &&
    !term.toLowerCase().startsWith("clause ")
  );
}

/**
 * What follows a clause's name in the place a term is defined: the first
 * line that sets the term in quotes or in bold, else the first that holds
 * it. Null when no line of the clause holds it.
 */
export function definedAt(text: string, term: string): string | null {
  const lines = parse(text);
  const numbers = numbersOf(lines.map((line) => line.level));
  let held: string | null = null;
  for (const [n, line] of lines.entries()) {
    const shown = shownOf(line.runs);
    if (usesOf(shown, term).length === 0) continue;
    const marked =
      shown.includes(`"${term}"`) ||
      shown.includes(`\u201c${term}\u201d`) ||
      line.runs.some((run) => run.bold && usesOf(run.text, term).length > 0);
    if (marked) return numbers[n].tail;
    held ??= numbers[n].tail;
  }
  return held;
}

/** Whether the line of `text` that a reference would end in `tail` holds `term`. */
export function holdsAt(text: string, tail: string, term: string): boolean {
  const lines = parse(text);
  const at = numbersOf(lines.map((line) => line.level)).findIndex((number) => number.tail === tail);
  return at >= 0 && usesOf(shownOf(lines[at].runs), term).length > 0;
}

/** What follows a clause's name in a reference to its line `n`, counting the lines that hold words. */
export function tailOf(text: string, n: number): string | null {
  const lines = parse(text);
  return numbersOf(lines.map((line) => line.level))[n]?.tail ?? null;
}

/** Words set in quotes with a capital, as a contract sets a term it defines. */
export function quotedTerms(text: string): string[] {
  const found: string[] = [];
  for (const line of parse(text)) {
    for (const hit of shownOf(line.runs).matchAll(/["“]([\p{Lu}][^"“”\n]{1,60})["”]/gu)) {
      const term = hit[1].trim();
      if (termOk(term) && term.split(" ").length <= 5 && !found.includes(term)) found.push(term);
    }
  }
  return found;
}
