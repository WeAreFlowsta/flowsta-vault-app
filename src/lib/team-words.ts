/** The words in a team's agreement, and the names of the parts of its page. */
import { roleSays } from "./teams";

/** One written part, as typed. */
export interface TeamWordsPart {
  heading: string | null;
  text: string;
  /** The step they come with, where they are not part of the agreement yet. */
  step?: string | null;
  /** What that step says of when it comes. */
  comes?: string;
}

/** What a role is there for, in the team's own words. */
export interface RoleAbout {
  role: string;
  says: string;
}

/** Someone the agreement names, where a sentence says only "the person it names". */
export interface NamedPerson {
  what: string;
  who: string;
  /** The name to show, where the page has one. */
  name?: string | null;
}

/** What someone is named for: "@kim settles a tie." */
export function namedLine(what: string, name: string): string {
  const you = name === "You";
  if (what === "takes_over") return `${name} ${you ? "take" : "takes"} over if whoever runs the team can no longer take part.`;
  if (what === "settles_ties") return `${name} ${you ? "settle" : "settles"} a tie.`;
  return `The agreement names ${you ? "you" : name}.`;
}

/** What a role is there for, in the team's words and in quote marks. */
export function aboutLine(one: RoleAbout): string {
  return `${roleTitle(one.role)} is there for: \u201c${one.says}\u201d`;
}

/** What a section of an agreement is. In a team's, words its people wrote never pass for a rule, and its rule blocks are rules only where the Vault can say they state what they do. */
export function sectionIs(section: { kind: string; written: boolean }, team: { not_signed?: string | null } | null | undefined): "words" | "author" | "promise" | "rule" {
  if (section.kind === "promise" && !section.written) return "promise";
  if (!section.written) return "rule";
  if (!team) return "author";
  if (section.kind === "clause" || section.kind === "table") return "words";
  return ["roles", "who_may", "keeping"].includes(section.kind) && !team.not_signed ? "rule" : "author";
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
  /** For words that come with a step: what that step says of when it comes. */
  comes?: string;
}

/** A role's name as a title: "Night watch". */
export function roleTitle(role: string): string {
  const says = roleSays(role);
  return says ? says[0].toUpperCase() + says.slice(1) : "A role";
}

/** What a step that comes later is called while it is not said what it waits for. */
export const LATER = "What changes later";
/** Said at words that come with a step: nobody is held to them before. */
export const wordsLater = (comes?: string): string => `Not part of the agreement yet. ${comes ? `They come with this: ${comes}` : "They come with a change that comes later."}`;

/** The name of each part of a team's page, as its heading says it. */
export const PART_NAMES: Record<string, string> = {
  add_member: "Letting someone in",
  remove_member: "Removing someone",
  give_role: "Choosing who holds a role",
  change_agreement: "Changing these rules",
  sign: "Signing for the team",
  end_team: "Ending the team",
  join: "Joining",
  who_can_be: "Who can be a member",
  objection: "Time to object",
  another_look: "Another look",
  cannot_act: "Someone who goes quiet",
  tie_breaker: "A tie",
  pause_ais: "Pausing an AI",
  remind_days: "Reminders",
  keeping: "When someone leaves",
  later: LATER,
};

/** What an app's block is called, from its part `app.<id>`. Null for any other. A team's own secrets stand in one too. */
export function appTitle(part: string): string | null {
  if (!part.startsWith("app.")) return null;
  return part === "app.secrets" ? "The team's secrets" : `In the app ${part.slice(4)}`;
}

/** A heading people wrote, to stand in quote marks: it ends none of them, and is no longer than a line. */
function quoted(heading: string): string {
  // The same marks a team's name can't have (`plain_title` in `team_rules.rs`), and two small ones side by side.
  const plain = heading
    .replace(/["\u02ba\u02ee\u3003\u201c-\u201f\u00ab\u00bb\uff02\u275d\u275e\u300c-\u300f\u301d-\u301f\u2033\u2036\u2039\u203a\u{1f676}-\u{1f678}]/gu, "'")
    .replace(/['`\u00b4\u02b9\u02bb-\u02bd\u2018-\u201b\u2032\u2035\uff07]{2,}/g, "'");
  return `\u201c${plain.length > 60 ? `${plain.slice(0, 60).trimEnd()} \u2026` : plain}\u201d`;
}

/** A part of the page by the name a person sees on it. Words are always in quote marks, so they never pass for a rule. */
export function partLabel(part: PagePart): string {
  if (part.part === "words") return part.heading ? `the words ${quoted(part.heading)}` : "words with no heading";
  if (part.part.startsWith("role.")) return `the role ${roleTitle(part.part.slice(5))}`;
  return appTitle(part.part) ?? (part.part.startsWith("later.") ? "what changes later" : PART_NAMES[part.part]) ?? "another part";
}
