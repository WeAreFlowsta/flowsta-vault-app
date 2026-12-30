/**
 * The builder's own picture of a draft agreement, and the way to and from
 * the document in the public format. The builder edits the parts it knows;
 * everything else in a document is carried through untouched, so a draft a
 * program wrote loses nothing by being opened here.
 */
import { definedAt, holdsAt, tailOf, parse, quotedTerms, shownOf, termOk, usesOf, write } from "./clause-text";

export type PersonRow =
  | { role: string; kind: "person"; who: string; wrapped?: boolean; signsFor?: string; signsAs?: string }
  /** `signsFor` is held while the person is being typed; it is written once they are named. */
  | { role: string; kind: "open"; who: string; signsFor?: string; signsAs?: string }
  /** A party the builder does not edit (a team): kept as written. */
  | { role: string; kind: "other"; who: Json };

export type Section =
  /** `name`: what other clauses refer to this one by; made when first needed. */
  /** `rows`: it is the list of definitions, and its text is written from them. */
  | { kind: "words"; heading: string; text: string; name?: string; rows?: Definition[] }
  /** Rows of plain cells, every row as long as the first. */
  | { kind: "table"; heading: string; header: boolean; rows: string[][]; name?: string }
  | { kind: "dates"; from: DateField; until: DateField }
  | { kind: "review"; everyDays: string }
  | { kind: "ending"; who: string[]; noticeDays: string; needed: Json | undefined }
  | {
      kind: "changing";
      who: string[];
      needed: Json | undefined;
      /** Who can make it stricter, kept as written. */
      toTighten: Json | undefined;
    }
  | { kind: "witnesses"; who: string[] }
  /** One thing a role is to do for another, and by when. */
  | {
      kind: "promise";
      /** Its name in the document; made from what it says when there is none. */
      id: string;
      who: string;
      /** The role it is for; empty for every other party. */
      to: string;
      what: string;
      by: DateField;
    }
  | { kind: "ais"; named: AiRow[] }
  /** A section the builder does not edit yet: kept as written. */
  | { kind: "other"; block: { [member: string]: Json } };

/** One AI named in an agreement: what it may do, for whom, and until when. */
export interface AiRow {
  name: string;
  /** The AI's own identity, if it has one. */
  ai: string;
  /** The party who answers for it. */
  answersTo: string;
  may: string;
  until: DateField;
}

/** A date as the person picks it, and the moment it came from if unchanged. */
export interface DateField {
  date: string;
  moment: string | null;
}

export interface Draft {
  title: string;
  /** "sealed" (the default), "none" or "open". */
  public: "sealed" | "none" | "open";
  /** Which wins if the words and the rules disagree. */
  wins: "words" | "rules";
  /** "I cover everyone's signatures on this agreement" (a paid plan). */
  coverEveryone: boolean;
  people: PersonRow[];
  sections: Section[];
  /** Files the agreement names by their fingerprint. Never the files themselves. */
  attachments: Attached[];
  /** The defined terms, each with the name of the block that says what it means. */
  terms: Term[];
}

/** One row of the Definitions block: a term and what it means. */
export interface Definition {
  term: string;
  means: string;
}

/** What can be added from the stack of blocks. Definitions are words the builder writes from rows. */
export type BlockKind = Exclude<Section["kind"], "other"> | "definitions";

export const DEFINITIONS = "Definitions";

export interface Term {
  term: string;
  /** The name of the clause or table that defines it. */
  in: string;
  /** The line of the clause its author picked: what follows the name, ".3" or ".2(a)". */
  part?: string;
}

/** A file an agreement names: what binds is its SHA-256. */
export interface Attached {
  name: string;
  sha256: string;
  /** For a picture: how it looks, a hint for a resized copy. */
  perceptual?: string;
}

/** The files a document names, as the builder holds them. */
function attachedOf(doc: { [member: string]: Json }): Attached[] {
  const files = Array.isArray(doc.attachments) ? doc.attachments : [];
  return files.flatMap((file) =>
    isObject(file) && typeof file.name === "string" && typeof file.sha256 === "string"
      ? [
          {
            name: file.name,
            sha256: file.sha256,
            ...(typeof file.perceptual === "string" ? { perceptual: file.perceptual } : {}),
          },
        ]
      : [],
  );
}

/**
 * Adds a file to the draft, or says why not: the same file is named once,
 * and two files do not share a name.
 */
export function attach(draft: Draft, file: Attached): string | null {
  if (draft.attachments.some((a) => a.sha256 === file.sha256)) return "This file is already attached.";
  if (draft.attachments.some((a) => a.name === file.name))
    return `Another file called ${file.name} is already attached. Rename one of them.`;
  if (draft.attachments.length >= 50) return "An agreement names 50 files at most.";
  draft.attachments.push(file);
  return null;
}

import type { Json } from "./agreements";

type Doc = { [member: string]: Json };

const isObject = (v: unknown): v is { [member: string]: Json } =>
  typeof v === "object" && v !== null && !Array.isArray(v);

const text = (v: unknown): string => (typeof v === "string" ? v : "");

const dateOf = (v: unknown): DateField => {
  const moment = typeof v === "string" ? v : null;
  return { date: moment ? moment.slice(0, 10) : "", moment };
};

/** The offset of the person's own clock on that day, as "+02:00". */
export function offsetOn(date: string, time: string): string {
  const minutes = -new Date(`${date}T${time}`).getTimezoneOffset();
  if (!Number.isFinite(minutes) || minutes === 0) return "Z";
  const sign = minutes < 0 ? "-" : "+";
  const abs = Math.abs(minutes);
  const two = (n: number) => String(n).padStart(2, "0");
  return `${sign}${two(Math.floor(abs / 60))}:${two(abs % 60)}`;
}

/** The moment a picked date stands for: the start of the day, or its end. */
export function momentOf(field: DateField, end: boolean): string | null {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(field.date)) return null;
  if (field.moment && field.moment.slice(0, 10) === field.date)
    return field.moment;
  const time = end ? "23:59:59" : "00:00:00";
  return `${field.date}T${time}${offsetOn(field.date, time)}`;
}

/** A role's name as the format takes it: "The Client" becomes "the_client". */
export function roleName(typed: string): string {
  const name = typed
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "")
    .replace(/^[0-9]+/, "")
    .slice(0, 40);
  return name;
}

/** Typed words as one line: single spaces, none at the ends. */
const oneLine = (typed: string | undefined): string => (typed ?? "").replace(/\s+/g, " ").trim();

export function fromDocument(document: unknown): Draft {
  const doc: Doc = isObject(document) ? document : {};
  const blocks = Array.isArray(doc.blocks) ? doc.blocks : [];
  const people: PersonRow[] = [];
  const sections: Section[] = [];
  for (const block of blocks) {
    if (!isObject(block)) continue;
    switch (block.block) {
      case "parties": {
        const roles = isObject(block.roles) ? block.roles : {};
        for (const [role, holders] of Object.entries(roles)) {
          for (const holder of Array.isArray(holders) ? holders : []) {
            if (typeof holder === "string")
              people.push({ role, kind: "person", who: holder });
            else if (isObject(holder) && typeof holder.person === "string")
              people.push({
                role,
                kind: "person",
                who: holder.person,
                wrapped: true,
                ...(typeof holder.for === "string" ? { signsFor: holder.for, signsAs: text(holder.as) } : {}),
              });
            else if (isObject(holder) && typeof holder.open === "string")
              people.push({ role, kind: "open", who: holder.open });
            else people.push({ role, kind: "other", who: holder });
          }
        }
        break;
      }
      case "clause":
        sections.push({
          kind: "words",
          heading: text(block.heading),
          // A mark some programs leave in text is no part of its words.
          text: text(block.text).replace(/\ufeff/g, ""),
          ...(typeof block.name === "string" ? { name: block.name } : {}),
          // A clause headed "Definitions" whose every line is '"X" means ...' opens as rows.
          ...(text(block.heading).trim() === DEFINITIONS && definitionRows(text(block.text))
            ? { rows: definitionRows(text(block.text))! }
            : {}),
        });
        break;
      case "table": {
        const rows = (Array.isArray(block.rows) ? block.rows : []).map((row) =>
          (Array.isArray(row) ? row : []).map((cell) => text(cell)),
        );
        sections.push({
          kind: "table",
          heading: text(block.heading),
          header: block.header === true,
          rows: rows.length ? rows : [["", ""], ["", ""]],
          ...(typeof block.name === "string" ? { name: block.name } : {}),
        });
        break;
      }
      case "dates":
        sections.push({
          kind: "dates",
          from: dateOf(block.from),
          until: dateOf(block.until),
        });
        break;
      case "review":
        sections.push({
          kind: "review",
          everyDays: String(block.every_days ?? ""),
        });
        break;
      case "ending":
        sections.push({
          kind: "ending",
          who: Array.isArray(block.who)
            ? block.who.filter((w): w is string => typeof w === "string")
            : [],
          noticeDays: String(block.notice_days ?? "0"),
          needed: block.needed,
        });
        break;
      case "changing":
        sections.push({
          kind: "changing",
          who: Array.isArray(block.who)
            ? block.who.filter((w): w is string => typeof w === "string")
            : [],
          needed: block.needed,
          toTighten: block.to_tighten,
        });
        break;
      case "witnesses":
        sections.push({
          kind: "witnesses",
          who: Array.isArray(block.who)
            ? block.who.filter((w): w is string => typeof w === "string")
            : [],
        });
        break;
      case "promise":
        sections.push({
          kind: "promise",
          id: text(block.id),
          who: text(block.who),
          to: text(block.to),
          what: text(block.what),
          by: dateOf(block.by),
        });
        break;
      case "ais":
        sections.push({
          kind: "ais",
          named: (Array.isArray(block.named) ? block.named : [])
            .filter(isObject)
            .map((ai) => ({
              name: text(ai.name),
              ai: text(ai.ai),
              answersTo: text(ai.answers_to),
              may: text(ai.may),
              until: dateOf(ai.until),
            })),
        });
        break;
      default:
        sections.push({ kind: "other", block });
    }
  }
  return {
    title: text(doc.title),
    public: doc.public === "none" || doc.public === "open" ? doc.public : "sealed",
    wins: doc.if_words_and_rules_disagree === "words" ? "words" : "rules",
    coverEveryone: isObject(doc.cover) && doc.cover.when === "always",
    people,
    sections,
    attachments: attachedOf(doc),
    terms: (Array.isArray(doc.terms) ? doc.terms : []).flatMap((entry) =>
      isObject(entry) && typeof entry.term === "string" && typeof entry.defined_in === "string"
        ? [
            {
              term: entry.term,
              in: /^[a-z0-9_]*/.exec(entry.defined_in)?.[0] ?? "",
              part: entry.defined_in.replace(/^[a-z0-9_]*/, ""),
            },
          ]
        : [],
    ),
  };
}

const whole = (typed: string): number | null =>
  /^\d{1,5}$/.test(typed.trim()) ? Number(typed.trim()) : null;

const RULES = ["dates", "review", "ending", "ais", "witnesses", "changing"];

/** True when what the draft will write has both words and rules, so it must say which wins. */
export const needsWins = (draft: Draft): boolean => {
  const kinds = sectionBlocks(draft, rolesOf(draft)).map((b) => String(b.block));
  // A promise is neither words nor a rule: it never calls for the choice.
  // An attached file is the author's words too.
  return (
    kinds.some((k) => RULES.includes(k)) &&
    (draft.attachments.length > 0 || kinds.some((k) => !RULES.includes(k) && k !== "promise"))
  );
};

/** The blocks the draft's sections write; an empty section writes nothing. */
function sectionBlocks(draft: Draft, roles: string[]): { [member: string]: Json }[] {
  const blocks: { [member: string]: Json }[] = [];
  for (const s of draft.sections) {
    switch (s.kind) {
      case "words": {
        if (!s.text.trim()) break;
        const clause: { [member: string]: Json } = { block: "clause" };
        // A name is written only while something refers to it.
        if (s.name && isNeeded(draft, s.name)) clause.name = s.name;
        if (s.heading.trim()) clause.heading = s.heading.trim();
        clause.text = s.text.trim();
        blocks.push(clause);
        break;
      }
      case "table": {
        const rows = tableRows(s.rows);
        if (rows.length === 0) break;
        const table: { [member: string]: Json } = { block: "table" };
        if (s.name && isNeeded(draft, s.name)) table.name = s.name;
        if (s.heading.trim()) table.heading = s.heading.trim();
        // The first row is a heading row only when it is the row that was written as one.
        if (s.header && rows.length > 1 && (s.rows[0] ?? []).some((cell) => cell.replace(/[\s|]+/g, " ").trim()))
          table.header = true;
        table.rows = rows;
        blocks.push(table);
        break;
      }
      case "dates": {
        const dates: { [member: string]: Json } = { block: "dates" };
        const from = momentOf(s.from, false);
        const until = momentOf(s.until, true);
        if (from) dates.from = from;
        if (until) dates.until = until;
        if (from || until) blocks.push(dates);
        break;
      }
      case "review": {
        const days = whole(s.everyDays);
        if (days !== null) blocks.push({ block: "review", every_days: days });
        break;
      }
      case "ending": {
        const who = s.who.map(roleName).filter((r) => roles.includes(r));
        if (who.length === 0) break;
        const ending: { [member: string]: Json } = { block: "ending", who };
        if (s.needed !== undefined) ending.needed = s.needed;
        ending.notice_days = whole(s.noticeDays) ?? 0;
        blocks.push(ending);
        break;
      }
      case "changing": {
        const who = s.who.map(roleName).filter((r) => roles.includes(r));
        if (who.length === 0) break;
        const changing: { [member: string]: Json } = { block: "changing", who };
        if (s.needed !== undefined) changing.needed = s.needed;
        if (s.toTighten !== undefined) changing.to_tighten = s.toTighten;
        blocks.push(changing);
        break;
      }
      case "witnesses": {
        const who = s.who.map((w) => w.trim()).filter((w) => w);
        if (who.length > 0) blocks.push({ block: "witnesses", who });
        break;
      }
      case "ais": {
        const named: Json[] = [];
        for (const row of s.named) {
          // A row nothing was typed in writes nothing; a row begun is
          // written as it is, and the check says what it still lacks.
          if (!row.name.trim() && !row.may.trim()) continue;
          const ai: { [member: string]: Json } = { name: row.name.trim() };
          if (row.ai.trim()) ai.ai = row.ai.trim();
          if (row.answersTo) ai.answers_to = row.answersTo;
          ai.may = row.may.trim();
          const until = momentOf(row.until, true);
          if (until) ai.until = until;
          named.push(ai);
        }
        if (named.length > 0) blocks.push({ block: "ais", named });
        break;
      }
      case "promise": {
        // A promise nothing was written for writes nothing.
        if (!s.what.trim()) break;
        const taken = blocks.flatMap((b) =>
          isObject(b) && b.block === "promise" && typeof b.id === "string"
            ? [b.id]
            : [],
        );
        const promise: { [member: string]: Json } = {
          block: "promise",
          id: promiseId(s.id || s.what, taken),
          who: s.who,
        };
        if (s.to) promise.to = s.to;
        promise.what = s.what.trim();
        const by = momentOf(s.by, true);
        if (by) promise.by = by;
        blocks.push(promise);
        break;
      }
      case "other":
        blocks.push(s.block);
    }
  }
  return blocks;
}

/**
 * The document for a draft. `base` is the document it was opened from:
 * members the builder does not show (who made it, attachments, a cover)
 * are kept, and so is the order of signing if the parties block had one.
 */
export function toDocument(draft: Draft, base: unknown): Doc {
  const kept: Doc = isObject(base) ? { ...base } : {};
  const oldParties = (Array.isArray(kept.blocks) ? kept.blocks : []).find(
    (b) => isObject(b) && b.block === "parties",
  ) as { [member: string]: Json } | undefined;

  const roles: { [role: string]: Json[] } = {};
  for (const row of draft.people) {
    const role = roleName(row.role);
    if (!role) continue;
    const holder =
      row.kind === "person"
        ? oneLine(row.signsFor)
          ? {
              person: row.who.trim(),
              for: oneLine(row.signsFor),
              ...(oneLine(row.signsAs) ? { as: oneLine(row.signsAs) } : {}),
            }
          : row.wrapped
            ? { person: row.who.trim() }
            : row.who.trim()
        : row.kind === "open"
          ? { open: row.who.trim() || "The other party" }
          : row.who;
    if (row.kind === "person" && !row.who.trim()) continue;
    (roles[role] ??= []).push(holder);
  }
  const blocks: { [member: string]: Json }[] = [];
  if (Object.keys(roles).length > 0) {
    const parties: { [member: string]: Json } = { block: "parties", roles };
    const order = oldParties?.signing_order;
    if (Array.isArray(order) && order.every((r) => typeof r === "string" && r in roles))
      parties.signing_order = order;
    blocks.push(parties);
  }
  blocks.push(...sectionBlocks(draft, Object.keys(roles)));
  kept.format = "flowsta.agreement.v1";
  kept.title = draft.title.trim();
  kept.blocks = blocks;
  if (draft.attachments.length > 0)
    kept.attachments = draft.attachments.map((a) => ({
      name: a.name,
      sha256: a.sha256,
      ...(a.perceptual ? { perceptual: a.perceptual } : {}),
    }));
  else {
    delete kept.attachments;
    delete kept.if_document_and_attachment_disagree;
  }
  const terms = draft.terms.flatMap((t) => {
    const home = draft.sections.find((s) => (s.kind === "words" || s.kind === "table") && s.name === t.in);
    if (!home || !blocks.some((b) => b.name === t.in)) return [];
    // The part of the clause that sets the term; the whole clause when none seems to.
    // The line its author picked while that line still holds it.
    const words = home.kind === "words" ? home.text.trim() : "";
    const part =
      home.kind !== "words"
        ? ""
        : t.part !== undefined && holdsAt(words, t.part, t.term)
          ? t.part
          : (definedAt(words, t.term) ?? "");
    return [{ term: t.term, defined_in: `${t.in}${part}` }];
  });
  if (terms.length > 0) kept.terms = terms;
  else delete kept.terms;
  if (draft.public === "sealed") delete kept.public;
  else kept.public = draft.public;
  // The cover is the Vault's to write when the agreement is sent, from
  // what its maker has free. A draft only says whether everyone is covered.
  const others = Math.max(1, Object.values(roles).flat().length - 1);
  if (draft.coverEveryone) kept.cover = { when: "always", up_to: others };
  else delete kept.cover;
  if (needsWins(draft)) kept.if_words_and_rules_disagree = draft.wins;
  else delete kept.if_words_and_rules_disagree;
  return kept;
}

/**
 * A promise's name in the document: from what it says, as the format takes
 * it (a to z, 0 to 9 and _, 40 at most), and not one already taken.
 */
export function promiseId(from: string, taken: string[]): string {
  const base =
    from
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "_")
      .replace(/^_+|_+$/g, "")
      .slice(0, 36)
      .replace(/_+$/, "") || "promise";
  if (!taken.includes(base)) return base;
  for (let n = 2; ; n++) if (!taken.includes(`${base}_${n}`)) return `${base}_${n}`;
}

/** The roles of a draft, once each, in the order the people are listed. */
export function rolesOf(draft: Draft): string[] {
  const found: string[] = [];
  for (const row of draft.people) {
    const role = roleName(row.role);
    if (role && !found.includes(role)) found.push(role);
  }
  return found;
}

/** A section moved one place up or down. */
export function moved<T>(list: T[], index: number, by: -1 | 1): T[] {
  const to = index + by;
  if (to < 0 || to >= list.length) return list;
  const next = [...list];
  [next[index], next[to]] = [next[to], next[index]];
  return next;
}

/**
 * The list with the item at `from` moved to the place `to` names: the index
 * it is put before, or the length for the end.
 */
export function movedTo<T>(list: T[], from: number, to: number): T[] {
  if (from < 0 || from >= list.length) return list;
  const at = Math.max(0, Math.min(to, list.length));
  if (at === from || at === from + 1) return list;
  const next = [...list];
  const [item] = next.splice(from, 1);
  next.splice(at > from ? at - 1 : at, 0, item);
  return next;
}

const ORDINALS = ["first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth"];

/** A name for one more person's part, none of the ones taken: "third_party". */
export function nextRole(taken: string[]): string {
  for (let n = taken.length; n < ORDINALS.length; n++) {
    const role = `${ORDINALS[n]}_party`;
    if (!taken.includes(role)) return role;
  }
  for (let n = taken.length + 1; ; n++) {
    const role = `party_${n}`;
    if (!taken.includes(role)) return role;
  }
}

export const SECTION_NAMES: Record<Section["kind"], string> = {
  words: "Words",
  table: "A table",
  dates: "Dates",
  review: "A review",
  ending: "Ending it",
  changing: "Changing it",
  witnesses: "Observers",
  promise: "A promise",
  ais: "AIs named in it",
  other: "Another section",
};

/** The names a clause cannot take: each is a kind of block. */
const KIND_NAMES = [
  "parties", "dates", "ending", "changing", "review", "witnesses", "ais", "promise", "clause", "table",
  "roles", "who_may", "keeping", "payment", "shares",
];

/** The rule blocks there is one of: referred to by their kind. */
const BY_KIND = ["dates", "review", "ending", "changing", "witnesses", "ais"];

/** A reference as written in a clause's text: [[name]] or [[name.2(b)(i)]]. */
const REFERENCE = /\[\[([a-z0-9_]{1,40})((?:[.(][a-z0-9.()]{0,39})?)\]\]/g;

/** A table's rows as they are written: cells trimmed, rows with nothing in them left out, none at all when it is empty. */
export function tableRows(rows: string[][]): string[][] {
  const width = Math.min(8, Math.max(1, ...rows.map((row) => row.length)));
  const kept = rows
    .map((row) => Array.from({ length: width }, (_, c) => (row[c] ?? "").replace(/[\s|]+/g, " ").trim()))
    .filter((row) => row.some((cell) => cell));
  // A column nobody wrote in is left out too.
  const used = Array.from({ length: width }, (_, c) => kept.some((row) => row[c]));
  return kept.map((row) => row.filter((_, c) => used[c])).slice(0, 100);
}

/** True while a block's name has to be written: something refers to it, or a term is defined in it. */
export const isNeeded = (draft: Draft, name: string): boolean =>
  isReferredTo(draft, name) || draft.terms.some((t) => t.in === name);

export function isReferredTo(draft: Draft, name: string): boolean {
  return draft.sections.some(
    (s) =>
      s.kind === "words" &&
      [...s.text.matchAll(REFERENCE)].some((found) => found[1] === name),
  );
}

/** A clause's name from its heading, as the format takes it, not one taken. */
export function clauseName(from: string, taken: string[]): string {
  const base =
    from
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "_")
      .replace(/^_+|_+$/g, "")
      .slice(0, 36)
      .replace(/_+$/, "") || "clause";
  const free = (name: string) => !taken.includes(name) && !KIND_NAMES.includes(name);
  if (free(base)) return base;
  for (let n = 2; ; n++) if (free(`${base}_${n}`)) return `${base}_${n}`;
}

/** What a block is referred to by, or null when it cannot be yet. */
function refersBy(section: Section): string | null {
  if (section.kind === "words" || section.kind === "table") return section.name ?? null;
  return BY_KIND.includes(section.kind) ? section.kind : null;
}

/**
 * The clause number of each block as the agreement will count them: a
 * block left empty is left out, so it has no number (null) and the blocks
 * after it do not count it.
 */
export function blockNumbers(draft: Draft): (number | null)[] {
  const roles = rolesOf(draft);
  let n = 0;
  return draft.sections.map((section) =>
    sectionBlocks({ ...draft, sections: [section] }, roles).length > 0 ? ++n : null,
  );
}

/** The number block `at` has, or the one it takes once something is written in it. */
export function numberAt(draft: Draft, at: number): { has: number | null; takes: number } {
  const numbers = blockNumbers(draft);
  const has = numbers[at] ?? null;
  return { has, takes: has ?? numbers.slice(0, at).filter((n) => n !== null).length + 1 };
}

/** A block as a line to pick or read: "2. Payment". One left empty has no number yet. */
export function blockLabel(section: Section, number: number | null): string {
  const said =
    section.kind === "words" || section.kind === "table"
      ? section.heading.trim() || SECTION_NAMES[section.kind]
      : SECTION_NAMES[section.kind];
  return number === null ? said : `${number}. ${said}`;
}

/** Takes block `at` out, and the terms it defined with it. */
export function removeSection(draft: Draft, at: number): void {
  const [gone] = draft.sections.splice(at, 1);
  const name = gone && (gone.kind === "words" || gone.kind === "table") ? gone.name : undefined;
  if (name) draft.terms = draft.terms.filter((t) => t.in !== name);
}

/** The other blocks a clause can refer to, each by its place in the draft. */
export function referTargets(draft: Draft, from: number): { at: number; label: string }[] {
  const numbers = blockNumbers(draft);
  return draft.sections.flatMap((section, at) =>
    at !== from && (section.kind === "words" || section.kind === "table" || BY_KIND.includes(section.kind))
      ? [{ at, label: blockLabel(section, numbers[at]) }]
      : [],
  );
}

/**
 * What block `at` is referred to by. A clause or a table is given a name
 * the first time, from its heading.
 */
export function nameAt(draft: Draft, at: number): string | null {
  const target = draft.sections[at];
  if (!target) return null;
  if ((target.kind === "words" || target.kind === "table") && !target.name) {
    // A name something still points at, a term or a reference left behind
    // by a block that is gone, is never handed to another block.
    const taken = [
      ...draft.sections.flatMap((s) =>
        (s.kind === "words" || s.kind === "table") && s.name ? [s.name] : s.kind === "promise" && s.id ? [s.id] : [],
      ),
      ...draft.terms.map((t) => t.in),
      ...draft.sections.flatMap((s) => (s.kind === "words" ? [...s.text.matchAll(REFERENCE)].map((found) => found[1]) : [])),
    ];
    target.name = clauseName(target.heading || (target.kind === "table" ? "table" : "clause"), taken);
  }
  return refersBy(target);
}

/** The clause number each name refers to, as the builder counts them. */
export function refNumbers(draft: Draft): Record<string, number> {
  const out: Record<string, number> = {};
  const numbers = blockNumbers(draft);
  draft.sections.forEach((section, at) => {
    const name = refersBy(section);
    const number = numbers[at];
    if (name && number !== null) out[name] = number;
  });
  return out;
}

/** The terms defined in block `at`. */
export function termsIn(draft: Draft, at: number): string[] {
  const section = draft.sections[at];
  const name = section && (section.kind === "words" || section.kind === "table") ? section.name : undefined;
  return name ? draft.terms.filter((t) => t.in === name).map((t) => t.term) : [];
}

/**
 * Makes the selected words a defined term, defined by block `at`. Returns
 * what is wrong with them when they cannot be one.
 */
export function defineTerm(draft: Draft, at: number, words: string, line?: number): string | null {
  const term = words.replace(/^["\u201c\s]+|["\u201d\s]+$/g, "");
  if (!term) return "Select the words to define first.";
  if (!termOk(term))
    return "A term is a few plain words with a letter in it: letters, numbers, spaces and - ' & . , / only.";
  if (draft.terms.some((t) => t.term.toLowerCase() === term.toLowerCase())) return `"${term}" is defined already.`;
  const section = draft.sections[at];
  if (section?.kind === "words" && usesOf(parse(section.text).map((line) => shownOf(line.runs)).join("\n"), term).length === 0)
    return `These words do not hold "${term}".`;
  const name = nameAt(draft, at);
  if (!name) return "A term is defined in words of your own.";
  const part = section?.kind === "words" && line !== undefined && line >= 0 ? tailOf(section.text.trim(), line) : null;
  draft.terms.push(part !== null && section?.kind === "words" && holdsAt(section.text.trim(), part, term) ? { term, in: name, part } : { term, in: name });
  return null;
}

/** Words set in quotes with a capital that are not defined terms yet: block and words. */
export function undefinedTerms(draft: Draft): { at: number; term: string }[] {
  const known = [
    ...draft.terms.map((t) => t.term.toLowerCase()),
    // A term in the list whose meaning is still being typed is not asked about again.
    ...draft.sections.flatMap((s) => (s.kind === "words" && s.rows ? s.rows.map((row) => row.term.trim().toLowerCase()) : [])),
  ];
  const out: { at: number; term: string }[] = [];
  draft.sections.forEach((section, at) => {
    if (section.kind !== "words") return;
    for (const term of quotedTerms(section.text))
      if (!known.includes(term.toLowerCase()) && !out.some((o) => o.term.toLowerCase() === term.toLowerCase())) out.push({ at, term });
  });
  return out;
}

/**
 * Clause numbers typed into block `at` as plain words ("clause 9") where
 * the agreement has no such clause. A typed number does not follow its
 * clause when blocks move; a reference does.
 */
export function typedClauses(draft: Draft, at: number): string[] {
  const section = draft.sections[at];
  if (!section || section.kind !== "words") return [];
  const found: string[] = [];
  const count = blockNumbers(draft).filter((n) => n !== null).length;
  for (const line of parse(section.text))
    for (const hit of shownOf(line.runs).matchAll(/\b[Cc]lauses?\s+(\d{1,3})\b/g))
      if ((Number(hit[1]) < 1 || Number(hit[1]) > count) && !found.includes(hit[1])) found.push(hit[1]);
  return found;
}

/** The terms whose block is gone or no longer holds them. */
export function lostTerms(draft: Draft): string[] {
  return draft.terms
    .filter((t) => {
      const home = draft.sections.find((s) => (s.kind === "words" || s.kind === "table") && s.name === t.in);
      if (!home) return true;
      if (home.kind === "words") return definedAt(home.text, t.term) === null;
      return home.kind === "table" && !home.rows.flat().some((cell) => usesOf(cell, t.term).length > 0);
    })
    .map((t) => t.term);
}

/**
 * Writes a reference to block `to` into the words of block `from`, where
 * the caret was (or at the end). The block referred to is given a name
 * the first time, from its heading.
 */
export function referTo(draft: Draft, from: number, to: number, caret: number | null): void {
  const source = draft.sections[from];
  const target = draft.sections[to];
  if (!source || !target || source.kind !== "words") return;
  const name = nameAt(draft, to);
  if (!name) return;
  const at = caret === null ? source.text.length : Math.min(Math.max(caret, 0), source.text.length);
  const before = source.text.slice(0, at);
  const after = source.text.slice(at);
  // A reader sees a number there: nothing is left touching it.
  const gap = before && !/[\s("]$/.test(before) ? " " : "";
  const then = after && !/^[\s.,;:)"]/.test(after) ? " " : "";
  source.text = `${before}${gap}[[${name}]]${then}${after}`;
}

/**
 * Each reference in a block's words, as a line that says how it reads:
 * the clause's number where it stands now, or that it points at nothing.
 */
export function referenceNotes(draft: Draft, from: number): { written: string; reads: string | null }[] {
  const source = draft.sections[from];
  if (!source || source.kind !== "words") return [];
  const numbers = blockNumbers(draft);
  return [...source.text.matchAll(REFERENCE)].map((found) => {
    const to = draft.sections.findIndex((s) => refersBy(s) === found[1]);
    const tail = found[2] ?? "";
    return {
      written: found[0],
      reads:
        to < 0
          ? null
          : numbers[to] === null
            ? null
            : `clause ${numbers[to]}${tail} (${blockLabel(draft.sections[to], null)})`,
    };
  });
}

export const newAi = (): AiRow => ({
  name: "",
  ai: "",
  answersTo: "",
  may: "",
  until: { date: "", moment: null },
});

/** How many of the people in the roles it takes, as the builder's pick shows it. */
export const neededPick = (needed: Json | undefined): string =>
  needed === undefined || needed === "all" ? "all" : String(needed);

/** One row as the line the agreement holds, or null while it is not whole. */
function definitionLine(row: Definition): string | null {
  const term = row.term.trim();
  // A meaning is plain words on one line: no reference is written into it.
  const means = oneLine(row.means).replace(/\[\[|\]\]/g, "").slice(0, 500);
  return term && means && termOk(term) ? `"${term}" means ${means}` : null;
}

/** The rows a clause's text holds when every line of it reads '"X" means ...'; null when it is other words. */
export function definitionRows(text: string): Definition[] | null {
  const lines = parse(text);
  if (lines.length === 0) return null;
  const rows: Definition[] = [];
  for (const line of lines) {
    const found = /^["\u201c]([^"\u201c\u201d\n]+)["\u201d] means (.+)$/su.exec(shownOf(line.runs));
    if (line.level !== 1 || line.runs.some((run) => run.ref || run.bold || run.italic) || !found) return null;
    rows.push({ term: found[1].trim(), means: found[2].trim() });
  }
  return rows;
}

/** Where the Definitions block is, or -1. */
export function definitionsAt(draft: Draft): number {
  return draft.sections.findIndex((s) => s.kind === "words" && s.rows !== undefined);
}

/** What is wrong with row `n` of the Definitions block at `at`, said under it; null when nothing is. */
export function definitionProblem(draft: Draft, at: number, n: number): string | null {
  const section = draft.sections[at];
  if (section?.kind !== "words" || !section.rows) return null;
  const row = section.rows[n];
  const term = row.term.trim();
  if (!term) return row.means.trim() ? "Name the word or phrase this defines." : null;
  if (!termOk(term)) return "A term is a few plain words with a letter in it: letters, numbers, spaces and - ' & . , / only.";
  const same = (other: string) => other.trim().toLowerCase() === term.toLowerCase();
  if (section.rows.findIndex((other) => same(other.term)) < n) return `"${term}" is in this list already.`;
  if (draft.terms.some((t) => t.in !== section.name && same(t.term))) return `"${term}" is defined in another clause already.`;
  return row.means.trim() ? null : `Say what "${term}" means.`;
}

/**
 * The first Definitions block with a row that cannot be written as it is
 * (a word with no meaning, a meaning with no word, a word said twice), or
 * null. Next waits on it: a row left like that would be dropped unsaid.
 */
export function unfinishedDefinitions(draft: Draft): number | null {
  const at = draft.sections.findIndex((section, i) => section.kind === "words" && !!section.rows && section.rows.some((_, n) => definitionProblem(draft, i, n) !== null));
  return at < 0 ? null : at;
}

/**
 * Writes the Definitions block at `at` from its rows: its heading, its
 * words (a line for each whole row) and the terms it defines. Called after
 * any change to a row.
 */
export function syncDefinitions(draft: Draft, at: number): void {
  const section = draft.sections[at];
  if (section?.kind !== "words" || !section.rows) return;
  section.heading = DEFINITIONS;
  const whole = section.rows
    .map((row, n) => ({ term: row.term.trim(), line: definitionLine(row), n }))
    .filter((row): row is { term: string; line: string; n: number } => row.line !== null && definitionProblem(draft, at, row.n) === null);
  section.text = write(whole.map((row) => ({ level: 1 as const, runs: [{ text: row.line, bold: false, italic: false }] })));
  const name = nameAt(draft, at);
  if (!name) return;
  draft.terms = draft.terms.filter((t) => t.in !== name);
  whole.forEach((row, n) => {
    const part = tailOf(section.text, n);
    draft.terms.push(part !== null && holdsAt(section.text, part, row.term) ? { term: row.term, in: name, part } : { term: row.term, in: name });
  });
}

/**
 * Puts `term` in the Definitions block, with its meaning still to be
 * typed; the block is made, first in the agreement, when there is none.
 * Returns where the block is.
 */
export function addDefinition(draft: Draft, term: string): number {
  let at = definitionsAt(draft);
  if (at < 0) {
    draft.sections = [{ kind: "words", heading: DEFINITIONS, text: "", rows: [] }, ...draft.sections];
    at = 0;
  }
  const section = draft.sections[at];
  if (section.kind !== "words" || !section.rows) return at;
  const word = term.replace(/^["\u201c\s]+|["\u201d\s]+$/g, "");
  if (word && !section.rows.some((row) => row.term.trim().toLowerCase() === word.toLowerCase())) {
    const empty = section.rows.findIndex((row) => !row.term.trim() && !row.means.trim());
    if (empty >= 0) section.rows[empty].term = word;
    else section.rows.push({ term: word, means: "" });
  }
  syncDefinitions(draft, at);
  return at;
}

/** The name a block is shown by: its kind, or "Definitions" for the list of them. */
export function kindName(section: Section): string {
  return section.kind === "words" && section.rows ? DEFINITIONS : SECTION_NAMES[section.kind];
}

/** A new, empty section of a kind. */
export function newSection(kind: BlockKind, draft: Draft): Section {
  switch (kind) {
    case "definitions":
      return { kind: "words", heading: DEFINITIONS, text: "", rows: [{ term: "", means: "" }] };
    case "words":
      return { kind, heading: "", text: "" };
    case "table":
      return { kind, heading: "", header: true, rows: [["", ""], ["", ""], ["", ""]] };
    case "dates":
      return { kind, from: { date: "", moment: null }, until: { date: "", moment: null } };
    case "review":
      return { kind, everyDays: "365" };
    case "ending":
      return { kind, who: rolesOf(draft), noticeDays: "30", needed: undefined };
    case "changing":
      return { kind, who: rolesOf(draft), needed: undefined, toTighten: undefined };
    case "witnesses":
      return { kind, who: [""] };
    case "promise": {
      const roles = rolesOf(draft);
      return { kind, id: "", who: roles[1] ?? roles[0] ?? "", to: roles.length > 1 ? roles[0] : "", what: "", by: { date: "", moment: null } };
    }
    case "ais":
      return { kind, named: [newAi()] };
  }
}

const MONTHS = [
  "January",
  "February",
  "March",
  "April",
  "May",
  "June",
  "July",
  "August",
  "September",
  "October",
  "November",
  "December",
];

/** A picked day as it is read: "March 1, 2027". Empty when none is picked. */
export function dayText(date: string): string {
  const parts = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date);
  if (!parts) return "";
  const month = MONTHS[Number(parts[2]) - 1];
  return month ? `${month} ${Number(parts[3])}, ${parts[1]}` : "";
}

const inWords = (items: string[], last: "and" | "or"): string =>
  items.length > 1
    ? `${items.slice(0, -1).join(", ")} ${last} ${items[items.length - 1]}`
    : (items[0] ?? "");

const roleWords = (roles: string[]): string[] =>
  roles.map((role) => `the ${role.replace(/_/g, " ").replace(/^the /, "")}`);

/**
 * One block as a person reads it while making the agreement: a sentence in
 * place of its fields. `name` gives a person's name for an identity. The
 * Vault's own summary, beside it, is what is read before signing.
 */
export function sentenceOf(section: Section, name: (who: string) => string): string {
  switch (section.kind) {
    case "words": {
      const text = section.text.trim();
      if (!text) return "Nothing written here yet.";
      const heading = section.heading.trim();
      // As it reads, without the marks for bold and italic.
      const said = parse(text)
        .map((line) => line.runs.map((run) => (run.ref ? `[[${run.ref}]]` : run.text)).join(""))
        .join(" ");
      return heading ? `${heading}: ${said}` : said;
    }
    case "table": {
      const rows = tableRows(section.rows);
      if (rows.length === 0) return "Nothing written in the table yet.";
      const heading = section.heading.trim();
      const size = `A table of ${rows.length} ${rows.length === 1 ? "row" : "rows"} and ${rows[0].length} ${rows[0].length === 1 ? "column" : "columns"}`;
      return heading ? `${heading}: ${size.charAt(0).toLowerCase()}${size.slice(1)}.` : `${size}.`;
    }
    case "dates": {
      const [from, until] = [dayText(section.from.date), dayText(section.until.date)];
      if (from && until) return `It starts on ${from} and ends on ${until}.`;
      if (from) return `It starts on ${from}.`;
      if (until) return `It ends on ${until}.`;
      return "No dates are chosen yet.";
    }
    case "review": {
      const days = Number.parseInt(section.everyDays, 10);
      if (!(days > 0)) return "How often it is looked at again is not set yet.";
      return `Everyone looks at it again every ${days === 365 ? "year" : days === 1 ? "day" : `${days} days`}.`;
    }
    case "ending": {
      if (section.who.length === 0) return "Nobody who can end it is named yet.";
      const who = inWords(roleWords(section.who), "or");
      const days = Number.parseInt(section.noticeDays, 10);
      const notice = days > 0 ? `with ${days === 1 ? "1 day's" : `${days} days'`} notice` : "at any time";
      const needed = typeof section.needed === "number" && section.needed > 1 ? ` ${section.needed} of them must agree.` : "";
      return `${who.charAt(0).toUpperCase()}${who.slice(1)} can end it, ${notice}.${needed}`;
    }
    case "changing": {
      if (section.who.length === 0) return "Nobody who signs a change is named yet.";
      const who = inWords(roleWords(section.who), "and");
      return typeof section.needed === "number"
        ? `A change needs ${section.needed} of ${who} to sign.`
        : `A change needs ${who} to sign.`;
    }
    case "witnesses": {
      const named = section.who.map((who) => who.trim()).filter(Boolean).map(name);
      if (named.length === 0) return "No observer is named yet.";
      return `${inWords(named, "and")} ${named.length > 1 ? "are" : "is"} told of every change and ${named.length > 1 ? "do" : "does"} not sign.`;
    }
    case "promise": {
      const what = section.what.trim().replace(/\.$/, "");
      if (!what) return "What is promised is not said yet.";
      const who = section.who ? roleWords([section.who])[0] : "someone";
      const to = section.to ? `, for ${roleWords([section.to])[0]}` : "";
      const by = dayText(section.by.date);
      return `${who.charAt(0).toUpperCase()}${who.slice(1)} is to: ${what}${to}${by ? `, by ${by}` : ""}.`;
    }
    case "ais":
      return section.named.length === 1 ? "One AI is named in it." : `${section.named.length} AIs are named in it.`;
    case "other":
      return `${String(section.block.block ?? "A section").replace(/_/g, " ")}, kept as written.`;
  }
}

/** The blocks an agreement can be built from, in the order the stack shows them. */
export const BLOCKS: { kind: BlockKind; name: string; about: string; once: boolean }[] = [
  { kind: "promise", name: "A promise", about: "One thing someone is to do, and by when", once: false },
  { kind: "dates", name: "Dates", about: "When it starts and when it ends", once: true },
  { kind: "ending", name: "Ending it", about: "Who can end it, and with how much notice", once: true },
  { kind: "changing", name: "Changing it", about: "Who must sign a change", once: true },
  { kind: "witnesses", name: "Observers", about: "People told of every change, who do not sign", once: true },
  { kind: "review", name: "A review", about: "A reminder to look at it again", once: true },
  { kind: "ais", name: "An AI", about: "An AI that may act under it, and who answers for it", once: true },
  { kind: "definitions", name: DEFINITIONS, about: "What words and phrases in it mean", once: true },
  { kind: "words", name: "Words", about: "Anything in your own words", once: false },
  { kind: "table", name: "A table", about: "Rows and columns, such as rates or a schedule", once: false },
];

/** A section put in at a place: before the section there now, or at the end. */
export function placed<T>(list: T[], item: T, at: number | null): T[] {
  const index = at === null || at < 0 || at > list.length ? list.length : at;
  return [...list.slice(0, index), item, ...list.slice(index)];
}

/**
 * What was typed for a person, if it is an identity and not a username:
 * the whole identity, or its key alone without "did:flowsta:" in front.
 * Given back as the whole identity; null for anything else.
 */
export function identityOf(typed: string): string | null {
  const value = typed.trim();
  const key = value.startsWith("did:flowsta:") ? value.slice(12) : value;
  return /^uhCAk[A-Za-z0-9_-]{48}$/.test(key) ? `did:flowsta:${key}` : null;
}

const BLOCK_NAMES: Record<string, string> = {
  parties: "Who is agreeing",
  clause: SECTION_NAMES.words,
  dates: SECTION_NAMES.dates,
  ending: SECTION_NAMES.ending,
  changing: SECTION_NAMES.changing,
  witnesses: SECTION_NAMES.witnesses,
  review: SECTION_NAMES.review,
  ais: SECTION_NAMES.ais,
  promise: SECTION_NAMES.promise,
};

const FIELD_NAMES: Record<string, string> = {
  until: "the end date",
  from: "the start date",
  by: "the date it is due",
  what: "what is to be done",
  who: "who",
  to: "for whom",
  may: "what it may do",
  answers_to: "who answers for it",
  name: "the name",
  ai: "its identity",
  text: "what is written",
  heading: "the heading",
  notice_days: "the days of notice",
  every_days: "how often",
  needed: "how many must sign",
  roles: "the people",
};

/**
 * What the check says of a document, in the words of the screen: the block
 * it is about by its name and the field by what it is called there, in
 * place of where it sits in the file ("blocks[2].named[0].until").
 */
export function problemLine(problem: { at: string; says: string }, document: unknown): string {
  const at = problem.at.trim();
  if (!at) return problem.says;
  const inBlock = /^blocks\[(\d+)\](?:\.(.*))?$/.exec(at);
  const last = (path: string) => {
    const member = /([a-z_]+)(?:\[\d+\])?$/.exec(path);
    return member ? (FIELD_NAMES[member[1]] ?? member[1].replace(/_/g, " ")) : "";
  };
  if (inBlock) {
    const blocks = isObject(document) && Array.isArray(document.blocks) ? document.blocks : [];
    const block = blocks[Number(inBlock[1])];
    const kind = isObject(block) ? text(block.block) : "";
    const name = BLOCK_NAMES[kind] ?? (kind ? kind.replace(/_/g, " ") : "A block");
    const field = inBlock[2] ? last(inBlock[2]) : "";
    return field ? `${name}: ${field} ${problem.says}` : `${name} ${problem.says}`;
  }
  if (at === "title") return `The title ${problem.says}`;
  return `${last(at) || at} ${problem.says}`.replace(/^./, (c) => c.toUpperCase());
}

/**
 * The blocks in a draft that nothing has been filled in for yet, each with
 * what it wants. A block left like this writes nothing to the agreement.
 */
export function emptyOnes(draft: Draft): string[] {
  return emptyAt(draft).map((one) => one.line);
}

/** The same, each with the place of its block among the sections: a press on the line opens it. */
export function emptyAt(draft: Draft): { at: number; line: string }[] {
  const roles = rolesOf(draft);
  const found: { at: number; line: string }[] = [];
  draft.sections.forEach((s, at) => {
    const lines = { push: (line: string) => found.push({ at, line }) };
    switch (s.kind) {
      case "words":
        if (!s.text.trim()) lines.push(`${SECTION_NAMES.words}: nothing is written yet.`);
        break;
      case "table":
        if (tableRows(s.rows).length === 0) lines.push(`${SECTION_NAMES.table}: nothing is written in it yet.`);
        break;
      case "dates":
        if (!momentOf(s.from, false) && !momentOf(s.until, true)) lines.push(`${SECTION_NAMES.dates}: pick a start, an end, or both.`);
        break;
      case "review":
        if (whole(s.everyDays) === null) lines.push(`${SECTION_NAMES.review}: say how many days between reviews.`);
        break;
      case "ending":
        if (!s.who.map(roleName).some((r) => roles.includes(r))) lines.push(`${SECTION_NAMES.ending}: pick who can end it.`);
        break;
      case "changing":
        if (!s.who.map(roleName).some((r) => roles.includes(r))) lines.push(`${SECTION_NAMES.changing}: pick who must sign a change.`);
        break;
      case "witnesses":
        if (!s.who.some((w) => w.trim())) lines.push(`${SECTION_NAMES.witnesses}: name an observer.`);
        break;
      case "promise":
        if (!s.what.trim()) lines.push(`${SECTION_NAMES.promise}: say what is to be done.`);
        break;
      case "ais":
        if (!s.named.some((row) => row.name.trim() || row.may.trim())) lines.push(`${SECTION_NAMES.ais}: give it a name and say what it may do.`);
        else if (s.named.some((row) => (row.name.trim() || row.may.trim()) && !momentOf(row.until, true)))
          lines.push(`${SECTION_NAMES.ais}: pick the day what the AI may do ends. An AI is always named until a date.`);
        break;
    }
  });
  return found;
}

/** The kinds offered first in "Add a block"; the rest are under "More blocks". */
export const FIRST_KINDS: BlockKind[] = ["words", "promise", "dates", "ending", "definitions"];

/**
 * The blocks a template opens with, beside any its draft holds already:
 * the ones that kind of agreement usually has, filled in where the kind
 * itself says what goes there and left empty where only its maker can.
 */
export function templateStart(template: string, draft: Draft): Section[] {
  const [first, second] = rolesOf(draft);
  if (!first || !second) return draft.sections;
  const empty = { date: "", moment: null };
  const has = (kind: Section["kind"]) => draft.sections.some((s) => s.kind === kind);
  const promise = (who: string, to: string, what: string): Section => ({ kind: "promise", id: "", who, to, what, by: { ...empty } });
  const words = (heading: string): Section => ({ kind: "words", heading, text: "" });
  const dates = (): Section => ({ kind: "dates", from: { ...empty }, until: { ...empty } });
  const kept = draft.sections;
  switch (template) {
    case "loan":
      // The lender is first, the borrower second.
      return [promise(second, first, "Repay the loan"), words("The loan"), ...kept];
    case "contractor":
      // The client is first, the contractor second.
      return [promise(second, first, ""), ...(has("dates") ? [] : [dates()]), ...kept];
    case "confidentiality":
      // Whoever shares is first, whoever keeps it second.
      return [words("What is kept confidential"), promise(second, first, "Keep it confidential"), ...(has("dates") ? [] : [dates()]), ...kept];
    case "consent":
      // Whoever asks is first, whoever consents second: consent can be taken back by the one who gave it.
      return [words("What is agreed to"), ...kept.map((s): Section => (s.kind === "ending" ? { ...s, who: [second], noticeDays: "0" } : s))];
    default:
      return kept;
  }
}
