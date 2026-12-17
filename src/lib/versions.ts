/**
 * What changed between two versions of an agreement, section by section,
 * in the words the builder uses for each kind of section.
 */
import type { Change, ClauseLine, Json, Part, Section as Shown, TableRow } from "./agreements";
import { fromDocument, SECTION_NAMES, type Draft, type Section } from "./builder";

const canonical = (v: unknown): string => {
  if (Array.isArray(v)) return `[${v.map(canonical).join(",")}]`;
  if (typeof v === "object" && v !== null) {
    const map = v as Record<string, unknown>;
    return `{${Object.keys(map)
      .sort()
      .map((k) => `${JSON.stringify(k)}:${canonical(map[k])}`)
      .join(",")}}`;
  }
  return JSON.stringify(v) ?? "null";
};

/** A section in a few words: its kind, and its heading when it has one. */
function named(section: Section): string {
  if (section.kind === "words")
    return section.heading
      ? `${SECTION_NAMES.words}: ${section.heading}`
      : SECTION_NAMES.words;
  if (section.kind === "other")
    return String(section.block.block).replace(/_/g, " ");
  return SECTION_NAMES[section.kind];
}

/** What identifies a section across versions: its kind and heading. */
const slot = (section: Section): string =>
  section.kind === "words"
    ? `words:${section.heading}`
    : section.kind === "other"
      ? `other:${String(section.block.block)}`
      : section.kind;

const people = (draft: Draft): string =>
  canonical(draft.people.map((p) => [p.role, p.kind, p.who]));

/** One line for each thing that differs; empty when nothing does. */
export function whatChanged(before: Json, after: Json): string[] {
  const [a, b] = [fromDocument(before), fromDocument(after)];
  const lines: string[] = [];
  if (a.title !== b.title) lines.push(`The title was "${a.title}".`);
  if (people(a) !== people(b)) lines.push("Who is agreeing changed.");
  if (a.public !== b.public) lines.push("How public it is changed.");

  // Sections are matched by kind and heading, each one once, in order.
  const left = a.sections.map((s) => ({ s, used: false }));
  for (const section of b.sections) {
    const match = left.find((l) => !l.used && slot(l.s) === slot(section));
    if (!match) {
      lines.push(`Added: ${named(section)}.`);
      continue;
    }
    match.used = true;
    if (canonical(match.s) !== canonical(section))
      lines.push(`Changed: ${named(section)}.`);
  }
  for (const l of left.filter((l) => !l.used))
    lines.push(`Removed: ${named(l.s)}.`);

  const order = (d: Draft) => d.sections.map(slot).join("|");
  if (
    lines.every((line) => !/^(Added|Removed)/.test(line)) &&
    order(a) !== order(b)
  )
    lines.push("The sections are in a different order.");
  lines.push(...filesChanged(before, after), ...termsChanged(before, after));
  if (a.wins !== b.wins && lines.length > 0)
    lines.push(
      b.wins === "rules"
        ? "If the words and the rules disagree, the rules now win."
        : "If the words and the rules disagree, the words now win.",
    );
  // Never "nothing changed" while the two documents differ in something not named above.
  if (lines.length === 0 && rest(before) !== rest(after))
    lines.push("Something else in the document changed. Read it through before you sign.");
  return lines;
}

const members = (doc: Json): Record<string, Json> =>
  typeof doc === "object" && doc !== null && !Array.isArray(doc) ? doc : {};

/** A document without what every new version changes by itself: who sent it, when, and what it replaces. */
function rest(doc: Json): string {
  const kept = { ...members(doc) };
  for (const own of ["made_by", "made_at", "open_until", "replaces", "written_by"]) delete kept[own];
  return canonical(kept);
}

function filesChanged(before: Json, after: Json): string[] {
  const files = (doc: Json) =>
    (Array.isArray(members(doc).attachments) ? (members(doc).attachments as Json[]) : []).map(members);
  const [was, now] = [files(before), files(after)];
  const lines: string[] = [];
  for (const file of now) {
    const old = was.find((f) => f.name === file.name);
    if (!old) lines.push(`Attached file added: ${String(file.name)}.`);
    else if (old.sha256 !== file.sha256)
      lines.push(`Attached file changed: ${String(file.name)} is now a different file under the same name.`);
    else if (canonical(old) !== canonical(file)) lines.push(`Attached file changed: ${String(file.name)}.`);
  }
  for (const file of was)
    if (!now.some((f) => f.name === file.name)) lines.push(`Attached file removed: ${String(file.name)}.`);
  if (canonical(members(before).if_document_and_attachment_disagree) !== canonical(members(after).if_document_and_attachment_disagree) && now.length > 0 && was.length > 0)
    lines.push("Which wins when the agreement and an attached file disagree changed.");
  return lines;
}

function termsChanged(before: Json, after: Json): string[] {
  const terms = (doc: Json) =>
    (Array.isArray(members(doc).terms) ? (members(doc).terms as Json[]) : []).map(members);
  const [was, now] = [terms(before), terms(after)];
  const lines: string[] = [];
  for (const term of now) {
    const old = was.find((t) => t.term === term.term);
    if (!old) lines.push(`Defined term added: ${String(term.term)}.`);
    else if (old.defined_in !== term.defined_in)
      lines.push(`Defined term changed: ${String(term.term)} is now defined in a different place.`);
  }
  for (const term of was)
    if (!now.some((t) => t.term === term.term)) lines.push(`Defined term removed: ${String(term.term)}.`);
  return lines;
}

/** One word, number, run of space or other character of a line: what is shown and what it is compared by. */
interface Tok {
  show: string;
  key: string;
  bold?: boolean;
  italic?: boolean;
}

/**
 * Words, runs of space, each other character by itself, and a number as
 * one piece with its separators: "4,000" to "4,500" is one number taken
 * out and one put in, never digits changed inside a number.
 */
const split = (text: string): string[] =>
  text.match(/\s+|\p{N}+(?:[.,:\/-]\p{N}+)*|[\p{L}\p{M}\p{N}]+|[^\s\p{L}\p{N}\p{M}]/gu) ?? [];

/** How much comparing one opening of an agreement may cost, so no document can hold the page. */
const LIMIT = 40_000_000;
let work = 0;

/**
 * The places where two lists hold the same thing, in order. What they
 * start and end with alike is taken first; the middle is compared only
 * while there is room for it, and past that counts as all different,
 * which marks more and never less.
 */
function common(a: string[], b: string[]): [number, number][] {
  let lead = 0;
  while (lead < a.length && lead < b.length && a[lead] === b[lead]) lead++;
  let tail = 0;
  while (tail < a.length - lead && tail < b.length - lead && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail++;
  const [n, m] = [a.length - lead - tail, b.length - lead - tail];
  const pairs: [number, number][] = [];
  for (let i = 0; i < lead; i++) pairs.push([i, i]);
  if (n > 0 && m > 0 && n * m <= 4_000_000 && work + n * m <= LIMIT) {
    work += n * m;
    const width = m + 1;
    const table = new Uint32Array((n + 1) * width);
    for (let i = n - 1; i >= 0; i--)
      for (let j = m - 1; j >= 0; j--)
        table[i * width + j] =
          a[lead + i] === b[lead + j]
            ? table[(i + 1) * width + j + 1] + 1
            : Math.max(table[(i + 1) * width + j], table[i * width + j + 1]);
    let [i, j] = [0, 0];
    while (i < n && j < m) {
      if (a[lead + i] === b[lead + j]) pairs.push([lead + i++, lead + j++]);
      else if (table[(i + 1) * width + j] >= table[i * width + j + 1]) i++;
      else j++;
    }
  }
  for (let t = tail; t > 0; t--) pairs.push([a.length - t, b.length - t]);
  return pairs;
}

function partsOf(a: Tok[], b: Tok[]): Part[] {
  const pairs = common(
    a.map((t) => t.key),
    b.map((t) => t.key),
  );
  const parts: Part[] = [];
  const say = (tok: Tok, change: Change | null) => {
    if (!tok.show) return;
    const last = parts[parts.length - 1];
    if (last && last.change === change && !!last.bold === !!tok.bold && !!last.italic === !!tok.italic) last.text += tok.show;
    else parts.push({ text: tok.show, change, ...(tok.bold ? { bold: true } : {}), ...(tok.italic ? { italic: true } : {}) });
  };
  let [i, j] = [0, 0];
  for (const [x, y] of [...pairs, [a.length, b.length] as [number, number]]) {
    for (const tok of a.slice(i, x)) say(tok, "removed");
    for (const tok of b.slice(j, y)) say(tok, "added");
    if (y < b.length) say(b[y], null);
    [i, j] = [x + 1, y + 1];
  }
  return parts;
}

const plainToks = (text: string): Tok[] => split(text).map((show) => ({ show, key: show }));

/**
 * One line as it changed, word by word. Leaving out what was taken out
 * gives the line as it is now, exactly; leaving out what is new gives the
 * line as it was.
 */
export function wordParts(before: string, after: string): Part[] {
  work = 0;
  return partsOf(plainToks(before), plainToks(after));
}

/**
 * A line in pieces to compare. A reference is one piece, compared by the
 * clause it points at and not by the number it shows; bold and italic
 * are part of a word, so a word that gains either is marked.
 */
function toksOf(line: ClauseLine, pointsAt: (target: string) => string): Tok[] {
  const pieces = line.pieces;
  if (!pieces || pieces.map((piece) => piece.text).join("") !== line.text) return plainToks(line.text);
  return pieces.flatMap((piece): Tok[] =>
    piece.refers_to !== null
      ? [{ show: piece.text, key: `\u0001${pointsAt(piece.refers_to)}` }]
      : split(piece.text).map((show) => ({
          show,
          key: show.trim() ? `${show}${piece.bold ? "\u0002b" : ""}${piece.italic ? "\u0002i" : ""}` : show,
          ...(piece.bold ? { bold: true } : {}),
          ...(piece.italic ? { italic: true } : {}),
        })),
  );
}

/** How often each word stands in a text. */
type Words = { count: Map<string, number>; all: number };

function wordsOf(keys: string[]): Words {
  const count = new Map<string, number>();
  let all = 0;
  for (const key of keys) {
    if (!key.trim()) continue;
    count.set(key, (count.get(key) ?? 0) + 1);
    all++;
  }
  return { count, all };
}

/** Whether two texts share at least half their words: near enough to show one as a change of the other. */
function alike(a: Words, b: Words): boolean {
  if (Math.min(a.all, b.all) * 2 < Math.max(a.all, b.all)) return false;
  const [small, large] = a.count.size <= b.count.size ? [a, b] : [b, a];
  work += small.count.size;
  let shared = 0;
  for (const [word, n] of small.count) shared += Math.min(n, large.count.get(word) ?? 0);
  return shared * 2 >= Math.max(a.all, b.all);
}

interface Read {
  line: ClauseLine;
  toks: Tok[];
  key: string;
  words: Words;
}

const readLine = (line: ClauseLine, pointsAt: (target: string) => string): Read => {
  const toks = toksOf(line, pointsAt);
  const keys = toks.map((t) => t.key);
  return { line, toks, key: `${line.level}\u0003${keys.join("\u0004")}`, words: wordsOf(keys) };
};

const gone = (line: ClauseLine): ClauseLine => ({
  level: line.level,
  number: "",
  reference: line.reference,
  text: line.text,
  change: "removed",
});

function linesChanged(before: Read[], after: Read[]): ClauseLine[] {
  const pairs = common(
    before.map((read) => read.key),
    after.map((read) => read.key),
  );
  const out: ClauseLine[] = [];
  let [i, j] = [0, 0];
  for (const [x, y] of [...pairs, [before.length, after.length] as [number, number]]) {
    const [was, now] = [before.slice(i, x), after.slice(j, y)];
    // Lines between two that did not change: each new one is a change of the
    // next old one that is like it; old ones passed over were taken out.
    let k = 0;
    for (const read of now) {
      let at = -1;
      for (let m = k; m < was.length && work <= LIMIT; m++)
        if (was[m].line.level === read.line.level && alike(was[m].words, read.words)) {
          at = m;
          break;
        }
      if (at < 0) {
        out.push({ ...read.line, change: "added" as const });
        continue;
      }
      out.push(...was.slice(k, at).map((old) => gone(old.line)));
      out.push({ ...read.line, pieces: undefined, parts: partsOf(was[at].toks, read.toks) });
      k = at + 1;
    }
    out.push(...was.slice(k).map((old) => gone(old.line)));
    if (y < after.length) out.push(after[y].line);
    [i, j] = [x + 1, y + 1];
  }
  return out;
}

type Table = NonNullable<Shown["table"]>;

/** A table row by row: rows taken out stand struck where they stood, and a changed cell keeps what it said. */
function rowsChanged(old: Table | null | undefined, now: Table): TableRow[] {
  const head = (r: number) => now.header && r === 0;
  const added = (cells: string[], r: number): TableRow => ({ cells, change: "added", head: head(r) });
  const removed = (cells: string[]): TableRow => ({ cells, change: "removed", head: false });
  if (!old) return now.rows.map(added);
  const width = (table: Table) => Math.max(0, ...table.rows.map((row) => row.length));
  // Columns taken out or put in: the table as it was, struck, then the table as it is.
  if (width(old) !== width(now)) return [...old.rows.map(removed), ...now.rows.map(added)];
  const key = (row: string[]) => JSON.stringify(row);
  const pairs = common(old.rows.map(key), now.rows.map(key));
  const out: TableRow[] = [];
  let [i, j] = [0, 0];
  for (const [x, y] of [...pairs, [old.rows.length, now.rows.length] as [number, number]]) {
    const [was, next] = [old.rows.slice(i, x), now.rows.slice(j, y)];
    let k = 0;
    next.forEach((cells, n) => {
      const like = (old: string[]) => cells.filter((cell, c) => cell === (old[c] ?? "")).length * 2 >= cells.length;
      let at = -1;
      for (let m = k; m < was.length; m++)
        if (like(was[m])) {
          at = m;
          break;
        }
      if (at < 0) {
        out.push(added(cells, j + n));
        return;
      }
      out.push(...was.slice(k, at).map(removed));
      out.push({ cells, was: cells.map((cell, c) => ((was[at][c] ?? "") === cell ? null : (was[at][c] ?? ""))), head: head(j + n) });
      k = at + 1;
    });
    out.push(...was.slice(k).map(removed));
    if (y < now.rows.length) out.push({ cells: now.rows[y], head: head(y) });
    [i, j] = [x + 1, y + 1];
  }
  return out;
}

/** The places of a list of numbers that, read in order, only go up: the longest such run. */
function rising(values: number[]): Set<number> {
  const best: number[] = values.map(() => 1);
  const prev: number[] = values.map(() => -1);
  let end = -1;
  values.forEach((value, n) => {
    for (let m = 0; m < n; m++)
      if (values[m] < value && best[m] + 1 > best[n]) {
        best[n] = best[m] + 1;
        prev[n] = m;
      }
    if (end < 0 || best[n] > best[end]) end = n;
  });
  const kept = new Set<number>();
  for (let n = end; n >= 0; n = prev[n]) kept.add(n);
  return kept;
}

/**
 * A version clause by clause with what changed from the one before shown
 * where it changed: words that are new, words taken out, a clause that is
 * new, one taken out, one moved. Nothing that differs is left unmarked;
 * what is not marked reads the same in both.
 */
export function changesInPlace(before: Shown[], after: Shown[]): Shown[] {
  work = 0;
  const same = (section: Shown) =>
    JSON.stringify([section.kind, section.heading ?? "", section.lines.map((line) => [line.level, line.text]), section.table ?? null]);
  const place = (section: Shown) => `${section.kind}\n${section.heading ?? ""}`;
  const raw = (section: Shown) => wordsOf(section.lines.flatMap((line) => split(line.text)));
  const [wasKeys, nowKeys] = [before.map(same), after.map(same)];
  const [wasWords, nowWords] = [before.map(raw), after.map(raw)];
  const from: (number | null)[] = after.map(() => null);
  const used = before.map(() => false);
  const pair = (n: number, m: number) => {
    from[n] = m;
    used[m] = true;
  };
  // A clause is the same clause when all of it is the same; then when its
  // kind and heading are (the one of those most like it); then, a rule of
  // its kind, or words that are mostly the same words under a new heading.
  after.forEach((_, n) => {
    const m = wasKeys.findIndex((key, at) => !used[at] && key === nowKeys[n]);
    if (m >= 0) pair(n, m);
  });
  for (const exact of [true, false])
    after.forEach((section, n) => {
      if (from[n] !== null) return;
      let pick = -1;
      for (let m = 0; m < before.length && work <= LIMIT; m++) {
        if (used[m] || before[m].kind !== section.kind) continue;
        if (exact && place(before[m]) !== place(section)) continue;
        const near = alike(wasWords[m], nowWords[n]);
        if (near || (pick < 0 && (exact || !section.written))) pick = m;
        if (near) break;
      }
      if (pick >= 0) pair(n, pick);
    });

  // A reference is compared by the clause it points at: the earlier version's numbers are read as this one's.
  const numberNow = new Map<number, number>();
  from.forEach((m, n) => {
    if (m !== null) numberNow.set(before[m].number, after[n].number);
  });
  const asNow = (target: string): string => {
    const clause = /^\d+/.exec(target)?.[0] ?? "";
    const now = numberNow.get(Number(clause));
    return now === undefined ? `gone ${target}` : `${now}${target.slice(clause.length)}`;
  };
  const asIs = (target: string) => target;

  const paired = from.flatMap((m) => (m === null ? [] : [m]));
  const inOrder = rising(paired);
  let seen = 0;
  const out: Shown[] = after.map((section, n) => {
    const m = from[n];
    if (m === null)
      return {
        ...section,
        change: "added" as const,
        lines: section.lines.map((line) => ({ ...line, change: "added" as const })),
        ...(section.table ? { table: { ...section.table, shown: rowsChanged(null, section.table) } } : {}),
      };
    const was = before[m];
    const moved = !inOrder.has(seen++);
    const shown: Shown = {
      ...section,
      lines: linesChanged(
        was.lines.map((line) => readLine(line, asNow)),
        section.lines.map((line) => readLine(line, asIs)),
      ),
    };
    if (moved) shown.moved = true;
    if ((was.heading ?? "") !== (section.heading ?? "")) shown.headingParts = partsOf(plainToks(was.heading ?? ""), plainToks(section.heading ?? ""));
    if (section.table && JSON.stringify(was.table ?? null) !== JSON.stringify(section.table))
      shown.table = {
        ...section.table,
        shown: rowsChanged(was.table, section.table),
        ...(was.table && was.table.header !== section.table.header ? { headerChanged: true } : {}),
      };
    return shown;
  });
  // A clause taken out is shown where it stood: before the clause that followed it.
  const kept = out.slice();
  before.forEach((was, m) => {
    if (used[m]) return;
    let next = -1;
    from.forEach((at, n) => {
      if (at !== null && at > m && (next < 0 || at < (from[next] as number))) next = n;
    });
    const removed: Shown = {
      ...was,
      number: 0,
      change: "removed",
      lines: was.lines.map(gone),
      ...(was.table ? { table: { ...was.table, shown: was.table.rows.map((cells): TableRow => ({ cells, change: "removed", head: false })) } } : {}),
    };
    out.splice(next < 0 ? out.length : out.indexOf(kept[next]), 0, removed);
  });
  return out;
}

/** True when anything in the clauses is marked as changed. */
export function anyChange(sections: Shown[]): boolean {
  return sections.some(
    (s) =>
      s.change ||
      s.moved ||
      s.headingParts ||
      s.table?.headerChanged ||
      s.table?.shown?.some((row) => row.change || row.was?.some((cell) => cell !== null)) ||
      s.lines.some((line) => line.change || line.parts?.some((part) => part.change)),
  );
}

/** True for a changed run of words with nothing in it that can be seen: spaces, a line end, an unseen character. */
export const unseen = (part: Part): boolean => part.change !== null && !/[^\s\p{Cf}]/u.test(part.text);
