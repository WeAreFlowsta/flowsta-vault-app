/** The words in a team's agreement, and the names of the parts of its page. */
import { roleSays, ruleLabel } from "./teams";

/** One written part, as typed. */
export interface TeamWordsPart {
  heading: string | null;
  text: string;
}

/** What a role is there for, in the team's own words. */
export interface RoleAbout {
  role: string;
  says: string;
}

/** A part of an agreement's page: `role.member`, `add_member`, or `words` with its heading. */
export interface PagePart {
  part: string;
  heading: string | null;
}

/** Written words that are new (`before` null), changed, or taken out (`now` null). */
export interface WordsChange {
  before: TeamWordsPart | null;
  now: TeamWordsPart | null;
  /** The part it comes after. Null: it is the first, or is taken out. */
  after: PagePart | null;
}

/** A role's name as a title: "Night watch". */
export function roleTitle(role: string): string {
  const says = roleSays(role);
  return says ? says[0].toUpperCase() + says.slice(1) : "A role";
}

/** A part of the page by the name a person sees on it. Words are always in quote marks, so they never pass for a rule. */
export function partLabel(part: PagePart): string {
  if (part.part === "words") return part.heading ? `the words \u201c${part.heading}\u201d` : "words with no heading";
  if (part.part.startsWith("role.")) return `the role ${roleTitle(part.part.slice(5))}`;
  if (part.part === "pause_ais") return ruleLabel("pause.ais");
  if (part.part === "keeping") return "What people keep";
  return ruleLabel(part.part) || ruleLabel(`needed.${part.part}`) || "another part";
}
