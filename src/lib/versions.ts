/**
 * What changed between two versions of an agreement, section by section,
 * in the words the builder uses for each kind of section.
 */
import type { Json } from "./agreements";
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
  if (a.wins !== b.wins && lines.length > 0)
    lines.push(
      b.wins === "rules"
        ? "If the words and the rules disagree, the rules now win."
        : "If the words and the rules disagree, the words now win.",
    );
  return lines;
}
