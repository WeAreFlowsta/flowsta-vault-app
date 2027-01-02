/**
 * The Teams page: what the Vault gives it, and the words it shows.
 * Everything here is read from the team's own agreement and history; the
 * page decides nothing.
 */
import { shortDid, type KnownPerson } from "./agreements";
import type { Left } from "./past-team";
import type { NamedPerson, PagePart, RoleAbout, TeamWordsPart, WordsChange } from "./team-words";
export { agreedDay as dayWords, localDay } from "./dates";
import { agreedDay as dayWords, localDay, shortDay } from "./dates";

export interface Who {
  every_person: boolean;
  roles: string[];
  people: string[];
}

export interface Ask {
  /** True when a person holding it asks too; false when only an AI asks. */
  everyone: boolean;
  yes_from: string[];
  /** How many must say yes. null: every one of them, or the share below. */
  needed: number | null;
  /** A share of those who can say yes, in place of a number. */
  share: Share | null;
  those_who_answer: "may" | "at_most_one" | "may_not";
  waits_hours: number;
  standing_yes_hours: number | null;
  emergency: boolean;
}

/** A share of a group of people, as a team's agreement writes it. */
export type Share = "more_than_half" | "two_thirds" | "three_quarters";

/** A share in words, to stand before "of ...". */
export function shareWords(share: Share): string {
  return share === "more_than_half" ? "more than half" : share === "two_thirds" ? "two thirds" : "three quarters";
}

/** Anything JSON holds: an app's limits are its own, the page only shows them. */
export type Json = string | number | boolean | null | Json[] | { [key: string]: Json };

export interface Held {
  role: string;
  open_to_ais: boolean;
  holders: string[];
  how: "do" | "ask";
  ask: Ask | null;
  limits: Json;
}

export interface Part {
  power: string;
  says: string;
  held: Held[];
}

export interface Tool {
  tool: string;
  app: string;
  paused_by: string | null;
  pause: Who | null;
  can_pause: string[];
  i_can_pause: boolean;
  parts: Part[];
}

export interface Ai {
  did: string;
  roles: string[];
  answers_to: string | null;
  answers_to_role: string | null;
  until: number | null;
  paused_by: string | null;
  can_pause: string[];
  i_can_pause: boolean;
  /** True for a person who answers for it, or an owner. */
  i_can_renew: boolean;
}

/** Until when an AI is in the team, in words; empty when it has no end date. */
export function untilText(until: number | null, now: number): string {
  if (until === null) return "";
  const day = shortDay(until);
  return until <= now ? `Its time in the team ended ${day}` : `In the team until ${day}`;
}

export interface Works {
  tools: Tool[];
  ais: Ai[];
  pause_ais: Who;
}

/** One step of a change the agreement counts by steps. */
export interface CountStep {
  roles: string[];
  /** People the agreement names in the step, beside the roles. */
  named: number;
  /** What the step's people confirm, when they confirm something. */
  confirms: string | null;
  have: number;
  needed: number;
  /** Its only person is the one the change is about: it is not counted. */
  passed_over: boolean;
}

export interface Change {
  proposal: string;
  act: string;
  by: string;
  signed_by: string[];
  have: number;
  needed: number;
  could_sign: string[];
  must_sign: string[];
  /** For a change the agreement counts by steps: how each step stands. */
  steps?: CountStep[];
  /** When it confirms a later part of the agreement: what that part says. */
  stage: string | null;
  /** For a new version of the agreement: what it would change. */
  changed: Changed | null;
  /** Made under an earlier version of the agreement: it can no longer be made. */
  stale: boolean;
  /** Where the agreement says it is shown to the team before it is made: how that stands. */
  shown: Shown | null;
  /** Who it is about, when it adds or removes someone or changes their roles. */
  about: string | null;
  /** What its proposer wrote with it: the reason, for a removal shown to the team. */
  note?: string | null;
  /** Where it stands at exactly half and the agreement names someone to settle that. */
  tie?: Tie | null;
  /** The role it gives or takes, or the roles someone joins with. */
  role: string | null;
  /** What people in the team said they think of it. In nobody's count. */
  signals: Said[];
}

/** What one person said they think of a waiting change. */
export interface Said {
  by: string;
  says: "support" | "concern" | "objection";
  words: string | null;
  at: number;
}

/** One person's word on a waiting change, as a line. `name` is how the page names them. */
export function saidLine(said: Said, name: string): string {
  const word = { support: "Support", concern: "Concern", objection: "Objection" }[said.says];
  return said.words ? `${name} · ${word}: “${said.words}”` : `${name} · ${word}`;
}

/** One rule of a team as a label and a few words: what a page shows first. */
export interface RuleFact {
  id: string;
  label: string;
  short: string;
}

/** A number of minutes in words: whole hours as hours. */
export function minutesWords(minutes: number): string {
  if (minutes === 1) return "1 minute";
  if (minutes === 60) return "an hour";
  return minutes > 0 && minutes % 60 === 0 ? `${minutes / 60} hours` : `${minutes} minutes`;
}

/** How long a yes to use a secret can stand, to choose from: with what the team has now, where that is another. */
export function secretYesChoices(now: number): [string, string][] {
  const all = [0, 15, 60, 480, 1440];
  if (!all.includes(now)) all.push(now);
  return all.sort((one, other) => one - other).map((minutes) => [String(minutes), minutes === 0 ? "Each time" : `Once, and then not for ${minutesWords(minutes)}`]);
}

/** After how many months someone is reminded to change a secret, to choose from: with what the team has now. */
export function secretChangeChoices(now: number): [string, string][] {
  const all = [3, 6, 12, 24];
  if (now > 0 && !all.includes(now)) all.push(now);
  const says = (months: number) => (months % 12 > 0 ? (months === 1 ? "a month" : `${months} months`) : months === 12 ? "a year" : `${months / 12} years`);
  return [...all.sort((one, other) => one - other).map((months): [string, string] => [String(months), `After ${says(months)}`]), ["0", "Never"]];
}

/** The label a rule's row carries, from the id of its sentence. */
const RULE_LABELS: Record<string, string> = {
  run: "Who runs it",
  title: "Name",
  is: "Calls itself",
  who_can_be: "Who can be a member",
  "roles.add": "A new role",
  join: "Joining",
  "needed.add_member": "Inviting someone",
  "needed.remove_member": "Removing someone",
  "needed.give_role": "Giving or taking away a role",
  "needed.change_agreement": "Changing this agreement",
  "needed.tighten": "Taking powers away",
  "needed.name": "Changing its name",
  "needed.end_team": "Ending the team",
  "needed.sign": "Signing for the team",
  everyone_signs: "A new version",
  cannot_act: "If someone can no longer take part",
  nobody_left: "If nobody is left to replace someone",
  objection: "Before a change",
  removal_notice: "Before a removal",
  tie_breaker: "A tie",
  team_ends: "The team ends",
  leave_notice: "Before leaving",
  another_look: "Another look",
  "lengths.join_link_days": "A link to join",
  "lengths.join_ask_days": "An ask to join",
  "lengths.ai_days": "Renewing an AI",
  "lengths.remind_days": "Reminders",
  "lengths.secret_yes_minutes": "Asking to use a secret",
  "lengths.secret_change_months": "Changing secrets",
  "pause.ais": "Pausing an AI",
  "pause.tools": "Pausing an app",
  "keeping.added": "What someone added",
  "keeping.received": "What someone received",
  "keeping.removed": "If someone is removed",
  "keeping.when_ended": "If the team ends",
  "keeping.keep_days": "How long things are kept",
};

export function ruleLabel(id: string): string {
  if (RULE_LABELS[id]) return RULE_LABELS[id];
  if (id.startsWith("role.")) {
    const role = roleSays(id.slice(5));
    return role ? role[0].toUpperCase() + role.slice(1) : "A role";
  }
  if (id.startsWith("ends.")) return "Until a day";
  if (id.startsWith("later.")) return "Later";
  return "";
}

const WHO_CAN_BE = "Who can be a member: ";

/** What a sentence says beside its row's label: the one that starts with the label's own words, without them. */
export function besideLabel(sentence: { id: string; says: string }): string {
  return sentence.id === "who_can_be" && sentence.says.startsWith(WHO_CAN_BE) ? sentence.says.slice(WHO_CAN_BE.length) : sentence.says;
}

/** The few rules a page shows first. */
const FIRST_RULES = ["run", "who_can_be", "needed.add_member", "needed.remove_member", "needed.change_agreement", "objection"];

/** The first rules of a team known only by its sentences, each a label and its sentence; and the sentences left. */
export function firstRules<S extends { id: string; says: string }>(sentences: S[]): { facts: RuleFact[]; rest: S[] } {
  const facts = FIRST_RULES.flatMap((id) => {
    const found = sentences.find((sentence) => sentence.id === id);
    // Who can be a member comes first only where the team says it.
    if (!found || (id === "who_can_be" && !found.says.startsWith(WHO_CAN_BE))) return [];
    return [{ id, label: ruleLabel(id), short: besideLabel(found) }];
  });
  return { facts, rest: sentences.filter((sentence) => !facts.some((fact) => fact.id === sentence.id)) };
}

/** The sentences of a team's agreement under a few headings, in the order a person reads them. A heading with nothing under it is left out. */
export function ruleGroups<S extends { id: string }>(sentences: S[]): { heading: string; sentences: S[] }[] {
  const of = (id: string) =>
    id === "title" || id === "is" ? 0 : id === "run" || id.startsWith("role.") ? 1 : id.startsWith("keeping.") ? 3 : id.startsWith("pause.") || id.startsWith("app.") || id === "lengths.ai_days" || id.startsWith("lengths.secret_") ? 4 : id.startsWith("later.") ? 5 : 2;
  return ["Name", "Who does what", "Deciding", "Leaving and ending", "AIs and apps", "What changes later"]
    .map((heading, index) => ({ heading, sentences: sentences.filter((sentence) => of(sentence.id) === index) }))
    .filter((group) => group.sentences.length > 0);
}

/** A change that is shown to the team before it is made. */
export interface Shown {
  state: "not_shown" | "shown" | "stopped";
  /** How many days it is shown for, as things stand. */
  days: number | null;
  /** When it can be made, once that is known. */
  from: number | null;
  /** Who objects. */
  objections: string[];
}

/** What a waiting change says about being shown to the team. `objected` are the names of those who object. */
export function shownLine(shown: Shown, objected: string[]): string {
  const who = objected.length > 0 ? `${listed(objected)} objected. ` : "";
  if (shown.state === "not_shown") return who + "The team's agreement says this is shown to the team before it is made. That starts by itself.";
  if (shown.state === "stopped") return `${who}The team's agreement says it is not made while someone objects.`;
  const at_once = "at once if every person in the team signs";
  if (shown.from !== null) return `${who}Shown to the team. It can be made from ${dayText(shown.from)}, or ${at_once}.`;
  return `${who}It is shown to the team for ${shown.days} ${shown.days === 1 ? "day" : "days"} before it is made. ${DAY_TO_COME} It is made ${at_once}.`;
}

/** One sentence that differs in a new version, and the part of the page it is in. */
export interface PartChange {
  part: string | null;
  before: string | null;
  now: string | null;
  /** For something in a step that comes later: what that step says of when it comes. */
  comes?: string;
}

/** What a new version of an agreement says that the one before did not, and what it no longer says. */
export interface Changed {
  now: string[];
  before: string[];
  /** Who the new version names to take over from a single owner, when that is someone else than now. */
  takes_over: string | null;
  /** Who settles a tie under the new version, when that is someone else than before. */
  settles_ties?: string | null;
  /** Written words that are new, changed or taken out. */
  words?: WordsChange[];
  /** What a role is there for, where that changes. */
  about?: { role: string; before: string | null; now: string | null }[];
  /** Parts that are the same and stand somewhere else. */
  moved?: { what: PagePart; after: PagePart | null }[];
  /** The sentences of `now` and `before` again, each at its part of the page. Empty where it has no such parts. */
  parts?: PartChange[];
  /** The apps, as parts of the page, that the version before did not name, and those only it does. */
  apps_new?: string[];
  apps_gone?: string[];
  /** The version before held something that cannot be shown: everything the new one says is listed. */
  held_more?: boolean;
  /** What it changes cannot be shown: the Vault does not sign it. */
  unreadable: boolean;
}

/** Something the team's agreement says changes later. */
export interface Later {
  id: string;
  /** What happens and what then holds, in the agreement's own words. */
  says: string;
  when: "date" | "people" | "confirmed";
  from: number | null;
  people: number | null;
  by: Who | null;
  /** How many confirm it; null: all of them, or the share below. */
  needed: number | null;
  share: Share | null;
  /** "came": it came, and a later one holds now. "passed_over": a later one came first, and it never does. */
  state: "to_come" | "in_force" | "came" | "passed_over";
  /** The people in the team who can confirm it now. */
  can_confirm: string[];
  i_can_confirm: boolean;
  /** It happened, and it waits for the answer of those who change the agreement. */
  due?: boolean;
  /** What it waits for beside its own event, in sentences. */
  waits?: string[];
  /** Those who change the agreement are asked, and it does not come by itself. */
  asks?: boolean;
  /** The agreement it is read from: whoever says it happened says it of this one. */
  version?: string;
}

/** What someone invited reads of the agreement's later parts: the one whose rules hold now, then those still to come. */
export function inviteLater(later: Pick<Later, "state" | "says">[]): string[] {
  return [
    ...later.filter((one) => one.state === "in_force").map((one) => `In force now: ${one.says}`),
    ...later.filter((one) => one.state === "to_come").map((one) => `Later: ${one.says}`),
  ];
}

/** The line under a later part of the agreement: where it stands, or what brings it. */
export function laterLine(later: Later, me: string, known: KnownPerson[], timing: Timing[] = []): string {
  if (later.state === "in_force") return "In force now.";
  if (later.state === "came") return "Came into force earlier.";
  if (later.state === "passed_over") return "This no longer comes: a later part of the agreement came first.";
  if (later.when === "people") return "It happens by itself, with the change that brings the team to that size.";
  if (timing.some((change) => change.act === "happened" && change.event === later.id)) return TIME_WAIT;
  if (later.when === "date") return `It happens by itself from ${dayWords(later.from ?? 0)}, when that day starts (UTC).`;
  if (later.i_can_confirm) return "";
  const others = later.can_confirm.map((did) => nameOf(did, me, known));
  return others.length === 0 ? "Nobody in the team can confirm this right now." : `${listed(others)} can confirm it.`;
}

/** Under a step on the team's page, which says itself what brings it: where it stands. `asked`: the change by which someone said it happened, while others are still to. */
export function stepStands(later: Later, me: string, known: KnownPerson[], timing: Timing[], asked?: Pick<Change, "signed_by" | "have" | "needed">): string[] {
  if (later.state !== "to_come") return [];
  if (later.due) return ["This has happened. Those who change the agreement are asked to make this change now."];
  if (timing.some((change) => change.act === "happened" && change.event === later.id)) return [TIME_WAIT];
  if (asked) {
    const left = asked.needed - asked.have;
    const who = asked.signed_by.includes(me) ? "You" : listed(asked.signed_by.map((did) => nameOf(did, me, known))) || "Someone";
    return [`${who} confirmed it. ${left > 0 ? `It needs ${left === 1 ? "one" : left} more.` : "It takes effect once the team's history has it."}`];
  }
  if (later.waits?.length) return later.waits;
  return later.when === "confirmed" && !later.i_can_confirm ? [laterLine(later, me, known)] : [];
}

/** An invite sent by email and not opened yet. */
export interface Emailed {
  code: string;
  email: string;
  roles: string[];
  until: number | null;
}

/** A role's name as it is read, not as the agreement's rules spell it: "night watch". */
export function roleSays(role: string): string {
  return role.replace(/_/g, " ");
}

/** What the page says under the address of an emailed invite. */
export function emailedLine(one: Emailed): string {
  const role = listed(one.roles.map(roleSays));
  return `Invited by email${role ? ` as ${role}` : ""}${one.until === null ? "" : ` until ${dayWords(one.until)}`}. They have not opened it yet.`;
}

export interface Team {
  me: string;
  /** Where this person is no longer in it, or it ended: what stays and what comes off. */
  left?: Left | null;
  /** Another of this person's devices let go of it, and this one can't read what was kept. */
  left_unread?: boolean;
  /** For each app of the team connected here: whether it can take the team's data off a device. */
  apps_remove?: Record<string, boolean>;
  team: string;
  title: string;
  members: string[];
  waiting: string | null;
  in_team: boolean;
  ended: boolean;
  number: number;
  changes: Change[];
  works: Works | null;
  people: {
    did: string;
    ai: boolean;
    /** A computer that keeps copies for the team and reads none of it. */
    keeper: boolean;
    /** For such a computer: who added it. */
    added_by: string | null;
    roles: string[];
    /** A person the team marked away: not counted until they say they are back. */
    away?: boolean;
    /** A person who joined by themselves with the team's link and holds no role the team gave: counted in nothing. */
    by_link?: boolean;
    /** A person who is in the team until a day: the end of that day, in milliseconds. */
    until?: number | null;
    /** Their day has come and the team cannot go on without them yet. */
    kept?: boolean;
    /** A person the team suspended: in the team, taking no part until the team lifts it. */
    suspended?: boolean;
  }[];
  /** What this person may do in the team, as the library names it. */
  i_may: string[];
  /** The roles this person may invite someone to. */
  can_invite_as: string[];
  keeping: Keeping | null;
  /** Every role the agreement names. */
  roles: string[];
  /** The roles the agreement says are held until a date: that moment, in milliseconds. */
  held_until: { role: string; until: number }[];
  /** The days a removal of a person is shown to the team first, where the agreement says so. */
  removal_notice_days?: number | null;
  /** Who can be a member, in the team's own words, where the agreement says. */
  who_can_be?: string | null;
  /** It is time for this person, who can remove people, to look again at who meets that. */
  look_at_members?: boolean;
  /** The secrets this person can set whose value nobody changed for a year: each with when it was set. */
  old_secrets?: { name: string; since: number }[];
  /** How many days one renewal keeps an AI in the team. */
  ai_days: number;
  /** How many days before a rule's or a role's day those who can act on it are reminded. */
  remind_days: number;
  /** Who settles a tie, where the agreement names someone, and after how many days shown. */
  tie_breaker?: Tie | null;
  /** When the team ends by itself, where the agreement says it does. */
  team_ends?: TeamEnds | null;
  /** The days of notice the agreement asks of me before leaving, if any. */
  i_owe_notice?: number | null;
  /** Who said they will leave, and from when they can. */
  /** Invites this person emailed that nobody has opened yet. */
  emailed?: Emailed[];
  notices?: LeaveNotice[];
  /** The rules that hold until a day, soonest first: that moment, and the sentence that says so. */
  ends: RuleEnd[];
  /** Where asking for another look at the agreement stands; null where the agreement has no such sentence. */
  look: AnotherLook | null;
  /** The roles this person may give or take away. */
  can_give: string[];
  /** What the team calls itself, in its own word, when its agreement says. */
  is_a: string | null;
  /** The changes made to the team, newest first. */
  history: Past[];
  /** What the agreement says changes later, in its order. */
  later: Later[];
  /** The asks to pause something that wait for this person, newest first. */
  pause_asks: PauseAsk[];
  /** The changes made that wait for the network to confirm their time. */
  timing: Timing[];
  /** The roles with fewer holders than the agreement says the team needs. */
  short?: { role: string; more: number }[];
  /** The waits to replace an owner who cannot act that have begun. */
  replacing: Replacing[];
  /** The owners this person may begin to replace, should they be unable to act. */
  can_replace: string[];
  replace_after_days: number | null;
  /** Of those, the people for whom the rest of the team name who takes over, and after how many days. */
  replace_names?: string[];
  replace_names_after_days?: number | null;
  /** Who the agreement names to take over, where it names someone. */
  replace_takes: string | null;
}

/** A change that is made and does nothing until the network has confirmed its time. */
export interface Timing {
  act: string;
  by: string;
  placed_at: number;
  /** The later part of the agreement it is about, when it says a date has come. */
  event: string | null;
  /** The wait it ends, by the change that began it, when it ends one. */
  start: string | null;
}

/** A wait to replace an owner who cannot act. */
export interface Replacing {
  start: string;
  owner: string;
  takes: string | null;
  by: string;
  days: number;
  /** When the wait began, once that is known. */
  began: number | null;
  over_at: number | null;
  i_may_finish: boolean;
  /** Who runs the team changed since it began: it can't be finished any more, only begun again. */
  stale?: boolean;
  i_may_cancel: boolean;
}

/** What a day still to be counted says: it needs someone else's Vault, then the network's time. */
export const DAY_TO_COME = "The day shows here by itself, usually several minutes after someone else in the team is online.";

/** How long joining takes once it is under way. */
export const JOINING_TAKES = "This usually takes several minutes once someone in the team is online, sometimes longer, and finishes by itself.";

/** What a change says while the network has not confirmed its time. */
export const TIME_WAIT = "Waiting for the network to confirm the time. This usually takes several minutes, sometimes longer, and finishes by itself. You can close this page.";

const dayText = (at: number) => localDay(at);

/** A wait to replace an owner, in sentences: who began it, and what happens when. */
export function replacingLines(wait: Replacing, me: string, known: KnownPerson[], now: number, ending: boolean, onlyTwo = false): string[] {
  const [by, owner] = [nameOf(wait.by, me, known), nameOf(wait.owner, me, known)];
  const mine = wait.owner === me;
  const first = `${by} ${wait.by === me ? "say" : "says"} ${mine ? "you" : owner} can no longer take part.`;
  if (ending) return [first, TIME_WAIT];
  if (wait.stale) return [first, `Who runs the team changed since then, so this wait leads to nothing.${mine ? "" : ` If ${owner} still can't take part, say so again and a new wait begins.`}`];
  if (wait.began === null || wait.over_at === null) {
    // With nobody else in the team to have seen it, the wait counts from when the owner's own Vault has.
    return [
      first,
      onlyTwo && !mine
        ? `The wait of ${wait.days} days starts once ${owner}'s own Vault has seen this. The day shows here by itself, usually several minutes after they are online.`
        : `The wait of ${wait.days} days starts once the network has confirmed when this began. The day shows here by itself, usually after several minutes, sometimes longer.`,
    ];
  }
  const leaves = mine ? "you are away, not counted until you say you are back" : `${owner} is away, not counted until they say they are back`;
  const takes = wait.takes === null ? null : wait.takes === me ? "you take" : `${nameOf(wait.takes, me, known)} takes`;
  const what = takes ? `${takes} over ${mine ? "your" : "their"} roles and ${leaves}` : leaves;
  const unless = mine ? "unless you cancel this" : `unless ${owner} cancels this`;
  return now < wait.over_at
    ? [first, `From ${dayText(wait.over_at)}, ${what}, ${unless} first.`]
    : [first, `The wait of ${wait.days} days is over: ${what} when this is finished, ${unless} first.`];
}

/** The last day someone is in the team, typed as 2028-01-31: the end of that day, UTC. Null when it is no day still to come. */
export function lastDay(text: string, now: number): number | null {
  const start = parseDay(text, now - 24 * 60 * 60 * 1000);
  const end = start === null ? null : start + 24 * 60 * 60 * 1000 - 1;
  return end !== null && end > now ? end : null;
}

/** What a person's row says of the day they are in the team until; empty when they have none. */
export function memberUntilLine(person: { until?: number | null; kept?: boolean }, now: number): string {
  if (person.until === null || person.until === undefined) return "";
  if (person.kept) return `Their last day was ${dayWords(person.until)} · They stay until someone else can run the team`;
  return person.until < now ? `Their last day was ${dayWords(person.until)}` : `In the team until ${dayWords(person.until)}`;
}

/** A day typed as 2028-01-31: the start of that day, UTC, when it is a real day after `now`. */
export function parseDay(text: string, now: number): number | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(text.trim());
  if (!m) return null;
  const at = Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3]));
  const back = new Date(at);
  if (back.getUTCMonth() !== Number(m[2]) - 1 || back.getUTCDate() !== Number(m[3])) return null;
  return at > now ? at : null;
}


/** Someone who may not pause a tool or an AI asks this person, who may. */
export interface PauseAsk {
  by: string;
  /** A tool's id, or an AI's identity. */
  what: string;
  ai: boolean;
  why: string | null;
  at: number;
}

/** The most characters of the one line of why. */
export const MAX_WHY = 140;

/** What an ask to pause says at the top of the team. */
export function pauseAskTitle(ask: PauseAsk, me: string, known: KnownPerson[]): string {
  return `${nameOf(ask.by, me, known)} asks you to pause ${ask.ai ? nameOf(ask.what, me, known) : toolName(ask.what)}`;
}

/** True when this person can ask someone else to pause it: they cannot, it runs, and somebody else can. */
export function canAskToPause(thing: { paused_by: string | null; can_pause: string[]; i_can_pause: boolean }, me: string): boolean {
  return !thing.i_can_pause && thing.paused_by === null && thing.can_pause.some((did) => did !== me);
}

/** One change that was made to a team. */
export interface Past {
  number: number;
  act: string;
  by: string;
  at: number;
  about: string | null;
  roles: string[];
  tool: string | null;
  signed_by: string[];
  note: string | null;
  /** What a later part of the agreement says, when it came into force with this change. */
  brought: string | null;
  /** For a new version of the agreement: what it changed. */
  changed: Changed | null;
}

/** The agreement's lines on who keeps what. */
export interface Keeping {
  added: "team_keeps_and_copy" | "team_keeps";
  received: "keep" | "no_rights";
  /** The same two for someone who is removed. */
  removed?: [Keeping["added"], Keeping["received"]];
  when_ended: "keep" | "no_rights";
  keep_days: number | null;
}

/** The answers as they are for someone who is removed. */
export function asRemoved(keeping: Keeping): Keeping {
  const [added, received] = keeping.removed ?? [keeping.added, keeping.received];
  return { ...keeping, added, received, removed: undefined };
}

export interface TeamInvite {
  proposal: string;
  team: string;
  title: string;
  by: string;
  roles: string[];
  /** The end of the last day they would be in the team, when the invite names one. */
  until?: number | null;
  members: string[];
  state: "waiting" | "accepted" | "declined";
  problem: string | null;
  /** Whoever sent it took it back: said once, until this person has read it. */
  taken_back?: boolean;
  keeping: Keeping | null;
  works: Works | null;
  is_a: string | null;
  later: Later[];
  /** Where someone new is shown to the team before they join: for how many days. */
  shown_days: number | null;
  /** The few rules a page shows first, each in a few words. */
  facts?: RuleFact[];
  /** Everything the team's agreement says, a sentence each. */
  sentences?: { id: string; says: string }[];
  words?: TeamWordsPart[];
  about?: RoleAbout[];
  named?: NamedPerson[];
}

/**
 * Whether an invite is shown. One that could not be read says nothing of
 * who sent it; one that reads but cannot be signed here is shown with the
 * reason, so nobody waits for an answer that never comes.
 */
export const inviteShown = (invite: Pick<TeamInvite, "problem" | "by" | "taken_back">): boolean => !invite.problem || (invite.by !== "" && !invite.taken_back);

/** What an invited person reads about when they would join. Nothing where they join as soon as they accept. */
export function joinsWhen(invite: Pick<TeamInvite, "shown_days">): string {
  if (invite.shown_days === null) return "";
  return `This team shows a new member to everyone in it for ${invite.shown_days} ${invite.shown_days === 1 ? "day" : "days"} before they join. It is sooner if everyone in the team signs.`;
}

/** What a person who accepted an invite reads while they are not in the team yet. */
export function joiningLine(invite: Pick<TeamInvite, "shown_days"> & { problem?: string | null }): string {
  // Accepted before this Vault looked for it: it is signed already, so it is only said.
  if (invite.problem) return "You accepted. The team's agreement holds something Flowsta Vault cannot show you. Ask whoever invited you what it is.";
  return invite.shown_days === null ? "You accepted. The team shows up here by itself once the person who invited you is next online. You can close this page." : `You accepted. ${joinsWhen(invite)}`;
}

/** Where another page leaves the team it asks the Teams page to open. */
export const OPEN_TEAM = "vault.teams.open";

/** A person as the page names them: "You", their username, or their identity in short. */
export function nameOf(did: string, me: string, known: KnownPerson[]): string {
  if (did === me) return "You";
  const username = known.find((person) => person.did === did)?.username;
  return username ? `@${username}` : shortDid(did);
}

/** What this computer keeps for a team its person is not in, at one person's asking. */
export interface Kept {
  team: string;
  by: string;
  asked_at: number;
  agreed: boolean;
  homes: number;
  records: number;
}

/** The line under a computer that keeps copies, on the team's page. */
export function keeperLine(addedBy: string | null, me: string, known: KnownPerson[]): string {
  const by = addedBy ? ` Added by ${addedBy === me ? "you" : nameOf(addedBy, me, known)}.` : "";
  return `Keeps copies and reads none of it.${by}`;
}

/** What the person at a computer that keeps copies reads: the ask, or what is kept. */
export function keptLine(kept: Kept, me: string, known: KnownPerson[]): string {
  const who = nameOf(kept.by, me, known);
  if (!kept.agreed) {
    return `${who} asks this device to keep copies for a team. It would store that team's work and pass it on to the team's members. It is never given the team's key, so nothing of it can be read here.`;
  }
  const records = kept.records === 1 ? "1 record" : `${kept.records} records`;
  return `Keeping copies for a team, asked by ${who}: ${records}. None of it can be read here.`;
}

/** A list in words: "a", "a and b", "a, b and c". */
export function listed(items: string[]): string {
  if (items.length <= 1) return items.join("");
  return `${items.slice(0, -1).join(", ")} and ${items[items.length - 1]}`;
}

/**
 * How many have signed a change: "1 of 2 signed", or for one counted by
 * steps, each step's own count.
 */
export function signedLine(change: Pick<Change, "have" | "needed" | "steps">): string {
  const steps = (change.steps ?? []).filter((step) => !step.passed_over);
  if (steps.length === 0) return `${change.have} of ${change.needed} signed`;
  return steps
    .map((step) => {
      const who = [
        step.roles.length > 0 ? `with the role ${step.roles.map(roleSays).join(" or ")}` : "",
        step.named > 0 ? `named in the agreement` : "",
      ].filter(Boolean).join(" or ");
      return `${step.have} of ${step.needed} ${who}${step.confirms === null ? "" : " to confirm"}`;
    })
    .join(" · ");
}

/** A tool's own name, from how its app names it: the last word of `app:<app>:<tool>`. */
export function toolName(tool: string): string {
  const parts = tool.split(":");
  return (parts[2] ?? parts[1] ?? tool).replace(/_/g, " ");
}

/** Hours as a person says them: "1 hour", "8 hours", "1 day", "3 days". */
export function hoursText(hours: number): string {
  if (hours % 24 === 0) {
    const days = hours / 24;
    return days === 1 ? "1 day" : `${days} days`;
  }
  return hours === 1 ? "1 hour" : `${hours} hours`;
}

/** The roles whose people say yes, in words: "an owner", "an owner or an editor". */
const anyOf = (roles: string[]) =>
  roles.map((role) => `${/^[aeiou]/.test(role) ? "an" : "a"} ${roleSays(role)}`).join(" or ");

/** How a role holds one part of a tool, in a few words for the row. */
export function heldShort(held: Held): string {
  if (held.how === "do" || !held.ask) return "acts on their own";
  const count = held.ask.share ? `${shareWords(held.ask.share)} of those who can` : held.ask.needed === null ? "everyone who can" : `${held.ask.needed}`;
  return `${held.ask.everyone ? "asks each time" : "an AI asks each time"}: ${count} must say yes`;
}

/**
 * How a role holds one part of a tool, in full sentences: what is behind
 * the short line, one step away.
 */
export function heldSentences(held: Held): string[] {
  const role = roleSays(held.role);
  if (held.how === "do" || !held.ask) {
    return [`Whoever holds the role ${role} does this on their own. The app records each time.`];
  }
  const ask = held.ask;
  const out: string[] = [];
  out.push(
    ask.everyone
      ? `Whoever holds the role ${role} asks each time, a person or an AI.`
      : `A person who holds the role ${role} does this on their own. An AI with the role asks each time.`,
  );
  const fromWhom = anyOf(ask.yes_from);
  out.push(
    ask.share
      ? `${shareWords(ask.share).replace(/^./, (c) => c.toUpperCase())} of the people who are each ${fromWhom} must say yes, counted as they are that day. Whoever asks does not count.`
      : ask.needed === null
      ? `Everyone who is ${fromWhom} must say yes. Whoever asks does not count.`
      : ask.needed === 1
        ? `One person who is ${fromWhom} must say yes. Whoever asks does not count.`
        : `${ask.needed} people who are each ${fromWhom} must say yes. Whoever asks does not count.`,
  );
  out.push(`An ask waits ${hoursText(ask.waits_hours)} for its yes, then runs out.`);
  if (ask.those_who_answer === "may_not") {
    out.push("When an AI asks, the people who answer for it cannot be the ones who say yes.");
  } else if (ask.those_who_answer === "at_most_one") {
    out.push("When an AI asks, at most one yes can come from the people who answer for it.");
  }
  out.push(
    ask.standing_yes_hours === null
      ? "A yes is for one request only."
      : `A yes can be given to stand for up to ${hoursText(ask.standing_yes_hours)}, in place of a yes each time.`,
  );
  if (ask.emergency) {
    out.push("When the others cannot be reached, an owner alone can say yes, and it is recorded as that.");
  }
  return out;
}

/** Who may pause, as the agreement states it. */
export function whoText(who: Who, me: string, known: KnownPerson[]): string {
  if (who.every_person) return "Every person in the team";
  const roles = who.roles.map((role) => `whoever holds the role ${roleSays(role)}`);
  const people = who.people.map((did) => nameOf(did, me, known));
  return listed([...roles, ...people]);
}

/**
 * The line under a tool or an AI about pausing: who paused it, or who can.
 * A person who cannot pause it reads who can, by name.
 */
export function pauseLine(
  thing: { paused_by: string | null; can_pause: string[]; i_can_pause: boolean },
  me: string,
  known: KnownPerson[],
): string {
  if (thing.paused_by) {
    return thing.paused_by === me ? "Paused by you." : `Paused by ${nameOf(thing.paused_by, me, known)}.`;
  }
  if (thing.i_can_pause) return "";
  const others = thing.can_pause.filter((did) => did !== me).map((did) => nameOf(did, me, known));
  return others.length === 0 ? "Nobody in the team can pause this right now." : `${listed(others)} can pause this.`;
}

/** A change waiting for signatures, in words. */
export function changeWord(act: string): string {
  const words: Record<string, string> = {
    add: "Add a member",
    remove: "Remove a member",
    leave: "A member leaves",
    give_role: "Give a role",
    take_role: "Take a role away",
    renew_role: "Renew a role",
    end_term: "End a role whose time is up",
    renew_member: "Keep someone in the team longer",
    suspend: "Suspend a member",
    unsuspend: "Lift a suspension",
    end_member: "End someone's time in the team",
    change_agreement: "Change the team's agreement",
    end_team: "End the team",
    pause_ai: "Pause an AI",
    resume_ai: "Resume an AI",
    pause_tool: "Pause a tool",
    resume_tool: "Resume a tool",
    standing_yes: "A yes that stands for a while",
    end_standing_yes: "End a standing yes",
    renew_ai: "Keep an AI in the team for longer",
    open_link: "Open a link anyone can join with",
    end_link: "End the link to join with",
    join: "Join with the team's link",
    back: "Say they are back",
    replace_start: "Replace someone who cannot act",
    replace_cancel: "Stop replacing someone",
    replace_finish: "Finish replacing someone",
    take_back: "Take a proposed change back",
    open: "Show a change to the team",
    object: "Object to a change",
    withdraw: "Withdraw an objection",
    sign_for: "Sign an agreement for the team",
    happened: "Confirm that this has happened",
    ended: "A rule's day has come",
    ask_again: "Ask for another look at the agreement",
    looked: "Say the agreement was looked at again",
  };
  return words[act] ?? "A change to the team";
}

/** A change that was made, as the history's heading for it. */
export function pastWord(act: string): string {
  const words: Record<string, string> = {
    add: "Joined",
    remove: "Removed",
    leave: "Left the team",
    give_role: "Role given",
    take_role: "Role taken away",
    renew_role: "Role renewed",
    end_term: "A role's time ended",
    renew_member: "Kept in the team longer",
    suspend: "Suspended",
    unsuspend: "Suspension lifted",
    end_member: "Their time in the team ended",
    change_agreement: "The team's agreement changed",
    end_team: "The team ended",
    pause_ai: "AI paused",
    resume_ai: "AI resumed",
    pause_tool: "Tool paused",
    resume_tool: "Tool resumed",
    standing_yes: "A yes that stands for a while",
    end_standing_yes: "A standing yes ended",
    renew_ai: "AI kept in the team for longer",
    open_link: "A link anyone can join with was opened",
    end_link: "The link to join with was ended",
    join: "Someone joined with the link",
    back: "Someone away is back",
    replace_start: "Replacing someone began",
    replace_cancel: "Replacing someone was stopped",
    replace_finish: "Someone was replaced",
    take_back: "A proposed change was taken back",
    open: "A change was shown to the team",
    object: "Someone objected to a change",
    withdraw: "An objection was withdrawn",
    sign_for: "An agreement was signed for the team",
    happened: "What a later change waits for has happened",
    ended: "A rule's day came",
    ask_again: "Asked for another look at the agreement",
    looked: "The agreement was looked at again",
  };
  return words[act] ?? "A change to the team";
}

/** Who and what a past change was about, then who made it and who else signed. */
export function pastLine(past: Past, me: string, known: KnownPerson[]): string {
  const name = (did: string) => nameOf(did, me, known);
  const parts: string[] = [];
  if (past.act === "happened" && past.brought) parts.push(past.brought);
  const role = past.roles.length > 0 ? listed(past.roles.map(roleSays)) : "";
  if (past.act === "leave") parts.push(name(past.by));
  else if (past.about && (past.act === "standing_yes" || past.act === "end_standing_yes")) parts.push(`${name(past.about)}, for ${toolName(past.tool ?? "")}`);
  else if (past.about) parts.push(role ? `${name(past.about)}, ${role}` : name(past.about));
  else if (past.tool) parts.push(toolName(past.tool));
  if (past.act !== "leave") parts.push(`${past.act === "add" ? "Invited by" : "By"} ${name(past.by)}`);
  const others = past.signed_by.filter((signer) => signer !== past.by && !(past.act === "add" && signer === past.about));
  if (others.length > 0) parts.push(`Also signed by ${listed(others.map(name))}`);
  if (past.act !== "happened" && past.brought) parts.push(`With it: ${past.brought}`);
  return parts.join(" · ");
}

/**
 * A past change as a sentence and the line under it: "@sam joined" over
 * "Invited by You". What has no sentence of its own keeps its few words
 * over who and what it was about.
 */
export function pastSentence(past: Past, me: string, known: KnownPerson[]): [string, string] {
  const who = past.act === "leave" ? past.by : past.about;
  const role = listed(past.roles.map(roleSays));
  const said: Record<string, [string, string]> = {
    add: ["joined", "joined"],
    remove: ["was removed", "were removed"],
    leave: ["left", "left"],
    give_role: [`got the role ${role}`, `got the role ${role}`],
    take_role: [`no longer holds the role ${role}`, `no longer hold the role ${role}`],
  };
  const words = said[past.act];
  if (!who || !words || ((past.act === "give_role" || past.act === "take_role") && !role)) return [pastWord(past.act), pastLine(past, me, known)];
  const rest = pastLine(past, me, known).split(" · ").slice(1);
  return [`${nameOf(who, me, known)} ${who === me ? words[1] : words[0]}`, rest.join(" · ")];
}

/** The roles this person may give to a member or take from them, each with whether the member holds it. */
export function roleChoices(team: Team, member: string): { role: string; has: boolean }[] {
  const person = team.people.find((one) => one.did === member);
  if (!person || person.ai || !team.i_may.includes("give_role")) return [];
  return team.can_give.map((role) => ({ role, has: person.roles.includes(role) })).filter((choice) => !(choice.has && person.roles.length === 1));
}

/** What waits for this person in a team: changes they could sign and have not. */
export function waitingForMe(team: Team): Change[] {
  return team.changes.filter(
    (change) => !change.stale && !change.signed_by.includes(team.me) && [...change.could_sign, ...change.must_sign].includes(team.me),
  );
}

/** The few words beside a team in the list. */
export function teamLine(team: Team): string {
  if (team.waiting) return team.left_unread ? "A past team" : "Getting in step";
  if (team.ended) return "Ended";
  if (pastTeamLine(team, [])) return "A past team";
  const waiting = waitingForMe(team).length;
  if (waiting > 0) return waiting === 1 ? "1 change waits for you" : `${waiting} changes wait for you`;
  const paused = (team.works?.tools.filter((tool) => tool.paused_by).length ?? 0) + (team.works?.ais.filter((ai) => ai.paused_by).length ?? 0);
  if (paused > 0) return paused === 1 ? "1 paused" : `${paused} paused`;
  return team.members.length === 1 ? "1 member" : `${team.members.length} members`;
}

/**
 * For a team this person is no longer in: how that came about, from the
 * team's own history. Empty while they are in it, and when this Vault's
 * copy of the history does not say.
 */
export function pastTeamLine(team: Team, known: KnownPerson[]): string {
  if (team.in_team || team.waiting) return "";
  const title = team.title || "the team";
  const how = team.history.find((past) => ((past.act === "remove" || past.act === "end_member") && past.about === team.me) || (past.act === "leave" && past.by === team.me));
  // Dropped by a new version of the agreement or a later step: no change names them.
  if (team.left?.how === "removed" && how?.act !== "remove") return `You are no longer in ${title}. A change to its agreement left you out.`;
  if (!how) return "";
  const day = localDay(how.at);
  if (how.act === "end_member") return `Your time in ${title} ended on ${day}.`;
  return how.act === "leave" ? `You left ${title} on ${day}.` : `You were removed from ${title} on ${day} by ${nameOf(how.by, team.me, known)}.`;
}

/** What a person who has left or been removed keeps, as the agreement states it. */
export function keptSentences(keeping: Keeping): string[] {
  return [
    keeping.added === "team_keeps_and_copy"
      ? "What you added stays with the team. You may keep and use your copy of it."
      : "What you added stays with the team, and you have no rights to it any more.",
    keeping.received === "keep"
      ? "You keep what you had already received from the others."
      : "You have no rights any more to what you received from the others. It comes off your devices, in each app that can take it off.",
  ];
}

/** Something a team's agreement says changes later, as the setup asks for it. */
export interface Step {
  when: "date" | "people" | "confirmed";
  date: number | null;
  /** The day as typed, while it is being typed. */
  day: string;
  people: number | null;
  what: string | null;
  /** Who runs the team from then on. */
  run: "everyone" | "owners";
  /** What changing the agreement takes from then on. Null: as before the step. */
  decide: "all" | Share | null;
  /** Who removes a member from then on. Null: as before the step. */
  remove: "any_owner" | "every_owner" | null;
}

/** The most steps one agreement lists. */
export const MAX_STEPS = 8;

/** A step as it starts when someone adds one: the team reaching a size. */
export function newStep(people: number, everyone: boolean): Step {
  return { when: "people", date: null, day: "", people: Math.max(people + 1, 5), what: null, run: "everyone", decide: everyone ? "more_than_half" : "two_thirds", remove: null };
}

/** The steps as the Vault takes them. */
export function stepsOut(steps: Step[]): object[] {
  return steps.map((step) => ({ when: step.when, date: step.date, people: step.people, what: step.what, run: step.run, decide: step.decide, remove: step.remove }));
}

/** The answers on "How this team works" when a team is started, or changed. */
export interface Setup {
  /**
   * One owner, several who decide together, or everyone in one role.
   * "everyone": a team with two roles where both run it now (a team is
   * not started that way; a step brings it).
   */
  kind: "owner" | "owners" | "equals" | "everyone";
  /** What the team calls itself, in its own word. It changes no rule. */
  is_a: string | null;
  /** With "owners": who owns the team beside the starter. */
  owners: string[];
  /** What the two roles are called, when not "owner" and "member". */
  owner_name: string | null;
  member_name: string | null;
  remove: "any_owner" | "every_owner";
  added: Keeping["added"];
  /** With one owner: who takes over when they cannot act; the first person named when null. */
  successor: string | null;
  after_days: 7 | 30 | 90;
  pause: "every_person" | "owners";
  /** What changing the agreement or ending the team takes of those who run it. */
  decide: "all" | Share;
  /** A new version of the agreement is also signed by every person in the team. */
  everyone_signs: boolean;
  /** What changes later, in the order it comes. */
  later: Step[];
  /** The apps the team uses and who may do what in each. Carried as read: "Add an app" changes them. */
  apps?: AppSetup[];
}

/** Who holds something of an app's in a team. */
export type HeldBy = "run" | "everyone" | "as_it_is";

/** One app in a team: each thing it lets someone do there, in the app's words, and who may do it. */
export interface AppSetup {
  app: string;
  /** "as_it_is": neither those who run the team nor everyone, but the roles the agreement says now. */
  powers: { power: string; says: string; who: HeldBy }[];
}

/** What a new version with an app or a secret in it would change, and the mark it is signed with. */
export type AppPreview = Changed & { seen: string };

/** An app that can be added to a team, filled in with who would hold each power. */
export interface AppOffer {
  setup: AppSetup;
  /** The app's name and who registered it, as Flowsta's registry gives them. */
  name: string;
  by: string | null;
  /** The team's agreement names this app already. */
  added: boolean;
  /** Where the team has it: the app's words for what it has come to offer since. */
  gained: string[];
  /** It can take the team's data off a device once its person is no longer in the team. */
  removes?: boolean;
}

/** An app a team has that has come to offer more since. */
export interface AppNews {
  name: string;
  gained: string[];
}

/** One line for the team's page: what an app the team has offers now that nobody holds yet. */
export function appNewsLine(news: AppNews): string {
  const said = news.gained.map((one) => `"${one}"`);
  const list =
    said.length > 1
      ? `${said.slice(0, -1).join(", ")} and ${said[said.length - 1]}`
      : said[0];
  return `${news.name} also offers ${list}. Nobody in this team has ${said.length > 1 ? "these" : "it"} until the agreement says who.`;
}

/** What the "Add an app" screen opens with. */
export interface AppsOffered {
  apps: AppOffer[];
  /** Everyone in the team runs it, so there is no one else to give a power to. */
  everyone_runs: boolean;
  /** The roles that run it. */
  run?: string[];
  /** Each thing apps let people do now, and the roles that may. */
  held?: Record<string, string[]>;
}

/** The app with one of its powers held by someone else. */
export function withWho(app: AppSetup, power: string, who: string): AppSetup {
  return {
    ...app,
    powers: app.powers.map((one) =>
      one.power === power
        ? { ...one, who: who === "everyone" || who === "as_it_is" ? who : "run" }
        : one,
    ),
  };
}

/** Whose words the lines under it are: the app's, as registered with Flowsta. */
export function appBy(offer: AppOffer): string {
  const from = offer.by ? `${offer.name}, from ${offer.by}` : offer.name;
  return offer.added
    ? offer.gained.length > 0
      ? `${from}. This team has it already, and nobody in it has this yet: ${offer.gained.map((one) => `"${one}"`).join(", ")}. These are the app's own words for what it lets people do now.`
      : `${from}. This team has it already. These are the app's own words for what it lets people do now.`
    : `${from}. These are the app's own words for what it lets people do.`;
}

/** What the Change screen opens with: the answers as they hold now, and the steps still to come. */
export interface ChangeAnswers {
  setup: Setup;
  steps: { id: string; says: string; everyone: boolean }[];
  /** Who could be named to take over from a single owner. */
  successors: string[];
  people: number;
}

/** The most characters of the thing owners confirm. */
export const MAX_WHAT = 80;

/** A role's name as the agreement will carry it: lower case, words joined by "_". */
export function roleNameOf(typed: string | null, filled: string): string {
  return (typed ?? "").trim().toLowerCase().split(/\s+/).filter(Boolean).join("_") || filled;
}

/** A team whose founding agreement is out for signatures. */
export interface Starting {
  me: string;
  key: string;
  title: string;
  made_by: string | null;
  signed: string[];
  waiting_for: string[];
  declined: string[];
  state: "waiting" | "declined" | "expired" | "withdrawn";
}

/** Where a team being started stands, for the person reading. */
export function startingLine(starting: Starting, me: string, known: KnownPerson[]): string {
  const names = (dids: string[]) => listed(dids.map((did) => nameOf(did, me, known)));
  if (starting.state === "declined") return `${names(starting.declined)} declined. It cannot start as it is.`;
  if (starting.state === "expired") return "Not everyone signed in time. It did not start.";
  if (starting.state === "withdrawn") return "It was taken back before everyone signed.";
  if (starting.waiting_for.includes(me)) return "Waiting for you to sign its agreement, under Agreements.";
  const others = starting.waiting_for;
  return others.length === 0 ? "Everyone has signed. It starts in a moment." : `Waiting for ${names(others)} to sign.`;
}

/**
 * "If you leave or are removed", as the team's agreement states it, with
 * what is otherwise for someone who is removed. Written for the person themselves ("you")
 * or about someone else ("they"). It says what the Vault does and what
 * the person has rights to, and promises nothing a Vault cannot do.
 */
export function leavingSentences(keeping: Keeping, who: "you" | "they"): string[] {
  const you = who === "you";
  const [They, they, their, have] = you ? ["You", "you", "your", "have"] : ["They", "they", "their", "have"];
  const out: string[] = [];
  out.push(
    keeping.added === "team_keeps_and_copy"
      ? `What ${they} added stays with the team. ${They} may keep and use a copy of it.`
      : `What ${they} added stays with the team, and ${they} ${have} no rights to it any more.`,
  );
  out.push(
    keeping.received === "keep"
      ? `${They} keep what ${they} had already received from the others.`
      : `${They} ${have} no rights any more to what ${they} received from the others. It comes off ${their} devices, in each app that can take it off. The team holds ${their} signed agreement to this.`,
  );
  const out_of_it = asRemoved(keeping);
  const If = `If ${they} are removed, ${they}`;
  if (out_of_it.added !== keeping.added) out.push(out_of_it.added === "team_keeps_and_copy" ? `${If} may keep and use a copy of what ${they} added.` : `${If} have no rights any more to what ${they} added.`);
  if (out_of_it.received !== keeping.received)
    out.push(out_of_it.received === "keep" ? `${If} keep what ${they} had already received from the others.` : `${If} have no rights any more to what ${they} received from the others. It comes off ${their} devices, in each app that can take it off.`);
  return out;
}

/** What the agreement says about the team ending and how long it keeps things. */
export function endingSentences(keeping: Keeping): string[] {
  return [
    keeping.when_ended === "keep"
      ? "If the team ends, everyone keeps what they hold of it."
      : "If the team ends, nobody has rights any more to what they hold of it. It comes off everyone's devices, in each app that can take it off.",
    keeping.keep_days === null
      ? "The team keeps its material with no time limit."
      : `The team keeps its material for ${keeping.keep_days === 1 ? "1 day" : `${keeping.keep_days} days`}.`,
  ];
}

/** One of a team's secrets, as its page shows it: never the value. */
export interface TeamSecret {
  name: string;
  who: HeldBy;
  /** The roles that may use it. */
  roles?: string[];
  set: boolean;
  set_by: string | null;
  set_at: number | null;
  i_can_use: boolean;
  i_can_set: boolean;
  here: boolean;
  waiting: string[];
  no_longer: string[];
  paused: boolean;
}

/** One use of a secret on the team's record. */
export interface SecretUse {
  name: string;
  by: string;
  at: number;
  command: string;
}

/** A name as typed, made into one a secret can have: small letters, digits and underscores. */
export function secretName(typed: string): string {
  return typed
    .trim()
    .toLowerCase()
    .replace(/[\s-]+/g, "_")
    .replace(/[^a-z0-9_]/g, "")
    .slice(0, 40);
}

/** The people who hold one of these roles: "Those with the role chair or treasurer". */
export function thoseWith(roles: string[]): string {
  const names = roles.map(roleSays);
  if (names.length === 0) return "Those who run the team";
  return `Those with the role ${names.length > 1 ? `${names.slice(0, -1).join(", ")} or ${names[names.length - 1]}` : names[0]}`;
}

/** Where a secret stands, in a line under its name. */
export function secretLine(secret: TeamSecret, me: string, known: KnownPerson[]): string {
  const who = `${secret.who === "everyone" ? "Everyone in the team" : thoseWith(secret.roles ?? [])} can use it.`;
  if (!secret.set) return `${who} No value yet.`;
  const by = secret.set_by ? nameOf(secret.set_by, me, known) : "Someone";
  const set = secret.set_at ? `${by} set it on ${dayWords(secret.set_at)}.` : `${by} set it.`;
  if (secret.i_can_use && !secret.here) return `${who} ${set} It reaches this Vault once the Vault of someone who holds it has been open.`;
  return `${who} ${set}`;
}

/** Said to whoever sets a secret when people who held it may no longer use it. */
export function secretNoLonger(secret: TeamSecret, me: string, known: KnownPerson[]): string | null {
  if (!secret.i_can_set || secret.no_longer.length === 0) return null;
  const names = listed(secret.no_longer.map((did) => nameOf(did, me, known)));
  return `${names} had this value and can no longer use it here. A value someone has had stays known to them: change it where it comes from, then set the new one.`;
}

/** Said to whoever can set a secret whose value has stood for a year. */
export const oldSecretLine = (secret: { name: string; since: number }): string => `The secret ${secret.name} has had the same value since ${dayWords(secret.since)}. Change it where it comes from, then save the new one here.`;

/** One use on the record, as a line. */
export function secretUseLine(use: SecretUse, me: string, known: KnownPerson[]): string {
  return `${nameOf(use.by, me, known)} used ${use.name} on ${dayWords(use.at)}`;
}

/** A yes that stands: a command that runs with a secret without asking, until a time. */
export interface SecretStanding {
  id: string;
  team: string;
  secret: string;
  app_name: string;
  command: string;
  cwd: string;
  until: number;
}

/** Said above a command that runs without asking. */
export function standingLine(standing: SecretStanding, now = Date.now()): string {
  const until = new Date(standing.until);
  const time = until.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  const today = until.toDateString() === new Date(now).toDateString();
  return `${standing.app_name} runs this without asking until ${time}${today ? "" : ` on ${dayText(standing.until)}`}`;
}

/** A program on this computer asks the person to supply one of a team's secrets. */
export interface SecretSetRequestInfo {
  id: string;
  /** A program asked: a yes needs the Vault's password too. */
  prove?: boolean;
  app_name: string;
  origin: string | null;
  team: string;
  secret: string;
  /** The program's own line about where the value is found, if it gave one. */
  from?: string;
  /** A value is set already: this one takes its place. */
  is_set?: boolean;
}

/** The title, the line under it and the word on the yes button. */
export function secretSetWords(request: SecretSetRequestInfo): {
  title: string;
  from: string;
  /** The Vault's own words, whatever the program says. */
  warning: string;
  yes: string;
} {
  const name = secretName(request.secret);
  return {
    title: request.is_set
      ? `Change ${request.team}'s secret ${name}?`
      : `Supply ${request.team}'s secret ${name}?`,
    from: `${request.app_name} asks. What you give here goes into the team's home, sealed to those who can use it. ${request.app_name} is told that it was set and never sees it.${request.is_set ? " It takes the place of the value set now." : ""}`,
    warning: `People in ${request.team} who can use this secret will be able to read what you give here. Never give your Vault password or your recovery phrase. For a value of several lines, pick the file that holds it.`,
    yes: request.is_set ? "Change it" : "Set it",
  };
}

/** What the Vault asks a person about their teams for an app or a program. */
export interface TeamAccessRequestInfo {
  id: string;
  /** A program asked: a yes needs the Vault's password too. */
  prove?: boolean;
  app_name: string;
  origin: string | null;
  /** A program on this computer asks for every team, not only those that use it. */
  all?: boolean;
  /** A program on this computer asks for this change to `team`: one sentence. */
  change?: string;
  team?: string;
}

/** The title, the line under it and the word on the yes button. */
export function teamAccessWords(request: TeamAccessRequestInfo): {
  title: string;
  from: string;
  yes: string;
} {
  const app = request.app_name;
  if (request.change) {
    return {
      title: request.change,
      from: `${app} asks you to make this change${request.team ? ` to ${request.team}` : ""}. You make it as yourself; the team's agreement says whether anyone else has to agree.`,
      yes: "Do it",
    };
  }
  if (request.all) {
    return {
      title: `Let ${app} see your teams?`,
      from: `${app} will see the name of each team you are in, your roles there and the roles you can give. It can then ask you to invite someone or change a role, one question each time. It can also ask your Vault whether a text has one of your teams' secrets in it, and never sees the secret itself. It will not see who else is in a team.`,
      yes: "Allow",
    };
  }
  return {
    title: `Let ${app} see your teams that use it?`,
    from: `${app} will see the name of each team that added it, your role there and what you can do in ${app}. It will not see your other teams, or who else is in a team.`,
    yes: "Allow",
  };
}

/** A rule's answer, as a change gives it: a word, a number, or who takes over. */
export type RuleAnswer =
  | string
  | string[]
  | { says: string; again_every_months: number | null }
  | { name: string; may: string[] }
  | number
  | { who: string; after_days: number }
  | { days: number; roles: string[] }
  | { on: string | null; below: number | null; after_days: number | null }
  | { named: string; after_days: number }
  | { until: string }
  | { until?: string | null; at_least: number | null; at_most: number | null; name?: string; may?: string[] }
  | { the_others: true; after_days: number }
  | { the_rest: string; after_days: number }
  | { notice_days: number; holds_days: number }
  | { notice_days: number; stops: true }
  | { steps: RuleStep[] };

/** One step of a rule counted by steps: how many of a role's holders. */
export interface RuleStep {
  of: string;
  needed: string | number;
}

/** A rule's steps where it is counted by steps, or none. */
export function ruleSteps(answer: RuleAnswer | undefined | null): RuleStep[] {
  return answer && typeof answer === "object" && "steps" in answer ? answer.steps : [];
}

/** The most steps a rule has. */
export const MAX_RULE_STEPS = 6;

/**
 * The steps with one more: of the first role no step has yet. A rule
 * counted by one number starts from that number as its first step, of
 * the role that holds the power (`start`). Unchanged where no role is
 * left, at the most steps, or where one number is not one role's.
 */
export function withStep(steps: RuleStep[], roles: string[], start: string | undefined, stands: RuleAnswer | undefined): RuleStep[] {
  const from = steps.length > 0 ? steps : start && (typeof stands === "number" || typeof stands === "string") ? [{ of: start, needed: stands }] : [];
  const free = roles.find((role) => !from.some((step) => step.of === role));
  if (from.length === 0 || !free || from.length >= MAX_RULE_STEPS) return steps;
  return [...from, { of: free, needed: 1 }];
}

/** A rule that holds until a day. */
export interface RuleEnd {
  rule: string;
  at: number;
  says: string;
}

/** Where asking for another look at a team's agreement stands. */
export interface AnotherLook {
  /** Who asks now, in the order they asked. */
  asked: string[];
  /** How many asking it takes, of how many who may ask. */
  needed: number;
  of: number;
  /** Enough have asked, and nobody has answered yet. */
  marked: boolean;
  i_may_ask: boolean;
  i_may_answer: boolean;
}

/** How long before a day those who can act on it are reminded: the team's agreement says. */
const remindMs = (team: Pick<Team, "remind_days">) => team.remind_days * 24 * 60 * 60 * 1000;

/** How many ask for another look, and what that means so far. */
export function lookLine(look: AnotherLook): string {
  const count = `${look.asked.length} of ${look.of} ask for another look at the agreement.`;
  if (look.marked) return `${count} Those who can change it are asked to look at it again.`;
  return `${count} At ${look.needed}, those who can change it look at it again.`;
}

/** The rules whose day comes within the reminder time, for someone who can change the agreement. */
export function endsSoon(team: Pick<Team, "ends" | "i_may" | "ended" | "remind_days">, now: number): RuleEnd[] {
  if (team.ended || !team.i_may.includes("change_agreement")) return [];
  return team.ends.filter((end) => end.at > now && end.at - now <= remindMs(team));
}

/** The roles someone holds whose day comes within the reminder time or has come, for someone who can change the agreement. */
export function rolesEndingSoon(team: Pick<Team, "held_until" | "people" | "i_may" | "ended" | "remind_days">, now: number): { role: string; until: number; line: string }[] {
  if (team.ended || !team.i_may.includes("change_agreement")) return [];
  return team.held_until
    .filter((held) => held.until - now <= remindMs(team) && team.people.some((person) => person.roles.includes(held.role)))
    .map((held) => ({ ...held, line: `The time for the role ${roleSays(held.role)} ${held.until <= now ? "ended" : "ends"} on ${dayWords(held.until - 1)}.` }));
}

/** The roles someone holds, as a line: one whose time has ended says so. */
export function rolesLine(roles: string[], heldUntil: { role: string; until: number }[], now: number): string {
  return listed(roles.map((role) => (heldUntil.some((held) => held.role === role && held.until <= now) ? `${roleSays(role)} (time ended)` : roleSays(role))));
}

/** The last day a role is held, "2027-06-30", from its answer; "" where it has no end date. */
export function heldUntilDay(answer: RuleAnswer | undefined): string {
  return answer && typeof answer === "object" && "until" in answer ? (answer.until ?? "") : "";
}

/** How many hold a role, as the two fields show it: empty for no number. */
export function holdersOf(answer: RuleAnswer | undefined): [string, string] {
  if (!answer || typeof answer !== "object" || !("at_most" in answer)) return ["", ""];
  return [answer.at_least === null ? "" : String(answer.at_least), answer.at_most === null ? "" : String(answer.at_most)];
}

/**
 * A role's answer as it is sent: the day it is held until and how many
 * hold it, together. `null` while a number does not read (not a whole
 * number from 1 to 500, or the least above the most).
 */
export function roleAnswer(until: string, least: string, most: string): RuleAnswer | null {
  const read = (typed: string): number | null | undefined => {
    const t = typed.trim();
    if (t === "") return null;
    return /^[0-9]{1,3}$/.test(t) && Number(t) >= 1 && Number(t) <= 500 ? Number(t) : undefined;
  };
  const [at_least, at_most] = [read(least), read(most)];
  if (at_least === undefined || at_most === undefined) return null;
  if (at_least !== null && at_most !== null && at_least > at_most) return null;
  return { until: until || null, at_least, at_most };
}

/** What a role can let someone do, as a page lists it to tick: the usual ones, and the rest on asking. */
export const POWERS: [string, string][] = [
  ["read", "Read what the team shares"],
  ["contribute", "Add to it"],
  ["add_member", "Invite people"],
  ["remove_member", "Remove people"],
  ["give_role", "Give and take away roles"],
  ["change_agreement", "Change this agreement"],
  ["end_team", "End the team"],
  ["sign", "Sign for the team"],
];
export const MORE_POWERS: [string, string][] = [
  ["pool", "Pool what they learn"],
  ["train", "Train on what the team shares"],
  ["set_keeping", "Set how long things are kept"],
  ["delete", "Delete what the team holds"],
  ["delegate", "Let someone act for the team"],
];

/** The answer for a role: when it ends, how many hold it, what it is called where that is changed, and what it lets someone do. Null while something in it does not read. */
export function roleEdit(role: string, until: string, least: string, most: string, name: string, may: string[]): RuleAnswer | null {
  const base = roleAnswer(until, least, most);
  if (!base || !name.trim()) return null;
  // The label the page shows of the role, given back as it was, is no new name.
  const called = roleNameOf(name, "") === roleNameOf(ruleLabel(`role.${role}`), "") ? {} : { name: name.trim() };
  return { ...(base as { at_least: number | null; at_most: number | null }), ...called, may };
}

/** The answer for a new role, once it has a name. */
export function newRole(name: string, may: string[]): RuleAnswer | null {
  return name.trim() ? { name: name.trim(), may } : null;
}

/** The answer for who can be a member: nothing said, or the team's words and the months until it looks again. Null while the months do not read. */
export function whoAnswer(says: string, months: string): RuleAnswer | null {
  if (!says.trim()) return "none";
  const every = months.trim();
  if (every && !/^[0-9]{1,2}$/.test(every)) return null;
  return { says: says.trim(), again_every_months: every ? Number(every) : null };
}

/** The reason that names what the agreement says of who can be a member. */
export const NOT_A_MEMBER_ANY_MORE = "No longer meets who can be a member.";

/** What a team's page says of a role with fewer holders than the agreement says it needs. */
export function shortLine(short: { role: string; more: number }): string {
  return `The role ${roleSays(short.role)} needs ${short.more} more ${short.more === 1 ? "person" : "people"}.`;
}

/** Which answer "is a change shown to the team first" is: said, holds or stops. */
export function shownKind(answer: RuleAnswer | undefined): string {
  if (!answer || typeof answer !== "object" || !("notice_days" in answer))
    return "said";
  return "stops" in answer ? "stops" : "holds";
}

/** The answer the choice and its days make, or nothing while a number is not whole or the hold is the shorter. */
/** Someone who said they will leave. */
export interface LeaveNotice {
  who: string;
  days: number | null;
  from: number | null;
  until: number | null;
}

const noticeDay = (at: number) => localDay(at);

/** What the page says of someone who said they will leave: "You" for the reader. */
export function noticeLine(notice: LeaveNotice, who: string, now: number): string {
  const [said, can] = who === "You" ? ["You said you will leave.", "You can leave"] : [`${who} said they will leave.`, "They can leave"];
  if (notice.days === null) return said;
  if (notice.from === null) return `${said} ${can} ${notice.days} ${notice.days === 1 ? "day" : "days"} after someone else's Vault has seen that. ${DAY_TO_COME}`;
  if (notice.until !== null && now > notice.until) return `${said} That was long ago, so it has to be said again.`;
  return now >= notice.from ? `${said} ${can} now.` : `${said} ${can} from ${noticeDay(notice.from)}.`;
}

/** The answer for notice before leaving: "none", or the days, for everyone or for one role. Null when it does not read. */
export function leaveNoticeAnswer(kind: string, role: string, days: string): RuleAnswer | null {
  if (kind === "none") return kind;
  const whole = Number(days);
  if (!(Number.isInteger(whole) && whole >= 1 && whole <= 90) || (kind === "role" && !role)) return null;
  return { days: whole, roles: kind === "role" ? [role] : [] };
}

/** When a team ends by itself, as its agreement says and as it stands. */
export interface TeamEnds {
  on: number | null;
  below: number | null;
  after_days: number | null;
  people: number;
  too_few: boolean;
  too_few_until: number | null;
}

const endDay = (at: number) => dayWords(at - 1);

/** What a team's page says about its ending by itself: nothing while that is far off and it has enough people. */
export function teamEndsLine(ends: TeamEnds, now: number): string | null {
  const parts: string[] = [];
  if (ends.too_few && ends.below !== null) {
    parts.push(
      ends.too_few_until !== null
        ? `The team has fewer than ${ends.below} people. It ends after ${endDay(ends.too_few_until)} unless someone joins.`
        : `The team has fewer than ${ends.below} people. It ends after ${ends.after_days} ${ends.after_days === 1 ? "day" : "days"} like this unless someone joins. The day shows here by itself.`,
    );
  }
  if (ends.on !== null && ends.on - now <= 30 * 86400000) {
    parts.push(now < ends.on ? `The team's last day is ${endDay(ends.on)}. Its agreement can be changed to keep it going.` : `The team's last day was ${endDay(ends.on)}. It ends shortly.`);
  }
  return parts.length > 0 ? parts.join(" ") : null;
}

/** The answer for when a team ends by itself: "none", or a last day, a number of people with days, or both. Null when it does not read. */
export function teamEndsAnswer(kind: string, day: string, people: string, days: string): RuleAnswer | null {
  if (kind === "none") return kind;
  const withDay = kind === "day" || kind === "both";
  const withPeople = kind === "people" || kind === "both";
  const [count, whole] = [Number(people), Number(days)];
  if (withDay && !/^\d{4}-\d{2}-\d{2}$/.test(day)) return null;
  if (withPeople && !(Number.isInteger(count) && count >= 2 && count <= 500 && Number.isInteger(whole) && whole >= 1 && whole <= 365)) return null;
  return { on: withDay ? day : null, below: withPeople ? count : null, after_days: withPeople ? whole : null };
}

/** A tie: who settles it, after how many days shown, and from when for a change that stands at one. */
export interface Tie {
  who: string;
  days: number;
  from: number | null;
}

/** What a change that stands at exactly half says about who settles it. */
export function tieLine(tie: Tie, who: string, signed: boolean, now: number): string {
  if (tie.from === null) return `Exactly half have signed. ${who} can settle it once the team has seen it for ${tie.days} ${tie.days === 1 ? "day" : "days"}. ${DAY_TO_COME}`;
  const day = localDay(tie.from);
  const has = who === "You" ? "you have" : `${who} has`;
  if (signed) return now >= tie.from ? `Exactly half have signed, and ${has} settled it. It is made shortly.` : `Exactly half have signed, and ${has} signed to settle it. It is made on ${day}.`;
  return now >= tie.from ? `Exactly half have signed. ${who} can settle it now by signing.` : `Exactly half have signed. ${who} can settle it from ${day}.`;
}

/** The answer for who settles a tie: "none", or the person and the days. Null when it does not read. */
export function tieAnswer(kind: string, who: string, days: string): RuleAnswer | null {
  if (kind === "none") return kind;
  const whole = Number(days);
  return who && Number.isInteger(whole) && whole >= 1 && whole <= 90 ? { who, after_days: whole } : null;
}

/** The answer for whether a removal is shown to the team first: "none", or the days. Null when the days do not read. */
export function noticeAnswer(kind: string, days: string): RuleAnswer | null {
  if (kind === "none") return kind;
  const whole = Number(days);
  return Number.isInteger(whole) && whole >= 1 && whole <= 90 ? whole : null;
}

export function shownAnswer(
  kind: string,
  notice: string,
  holds: string,
): RuleAnswer | null {
  if (kind === "said") return kind;
  const whole = (text: string) => {
    const days = Number(text);
    return Number.isInteger(days) && days >= 1 && days <= 90 ? days : null;
  };
  const notice_days = whole(notice);
  if (notice_days === null) return null;
  if (kind === "stops") return { notice_days, stops: true };
  const holds_days = whole(holds);
  return holds_days === null || holds_days < notice_days
    ? null
    : { notice_days, holds_days };
}


/** Which of the three answers "who takes over" is. */
export function takeoverKind(answer: RuleAnswer | undefined): string {
  if (answer && typeof answer === "object") {
    if ("named" in answer) return "named";
    if ("the_others" in answer) return "the_others";
  }
  return "nobody_yet";
}

/** The answer a number of days and a kind make, or nothing while it is not whole. */
export function takeoverAnswer(
  kind: string,
  who: string,
  days: string,
): RuleAnswer | null {
  if (kind === "nobody_yet") return kind;
  const count = Number(days);
  if (!Number.isInteger(count) || count < 1) return null;
  if (kind === "the_others") return { the_others: true, after_days: count };
  return who ? { named: who, after_days: count } : null;
}

/** Who of the rest name someone, as the rule's row picks it: "nobody" or a share. */
export function restKind(answer: RuleAnswer | undefined): string {
  return answer && typeof answer === "object" && "the_rest" in answer ? String(answer.the_rest) : "nobody";
}

/** The answer a share of the rest and a number of days make, or nothing while the days are not whole or under a week. */
export function restAnswer(kind: string, days: string): RuleAnswer | null {
  if (kind === "nobody") return kind;
  const count = Number(days);
  if (!Number.isInteger(count) || count < 7) return null;
  return { the_rest: kind, after_days: count };
}

/** A team's link to join, as someone who may let people in sees it. */
export interface TeamJoinLink {
  /** The code, in groups: read out or typed in. */
  code: string;
  /** The link that opens a Vault on it. */
  url: string;
  ends: number;
}

/** Someone asking to join a team by its link. */
export interface JoinAsk {
  by: string;
  roles: string[];
  at: number;
}

/** What a team's page shows about joining by link. */
export interface TeamJoining {
  may: boolean;
  /** The team's agreement lets anyone with the link join by themselves. */
  anyone?: boolean;
  link: TeamJoinLink | null;
  asks: JoinAsk[];
  /** The links the team's history holds open for anyone to join through, whoever made them. */
  open_links?: number;
}

/** A team's link, opened by someone who may ask to join. */
export interface JoinLook {
  team: string;
  title: string;
  is_a: string | null;
  sentences: { id: string; says: string }[];
  words?: TeamWordsPart[];
  about?: RoleAbout[];
  named?: NamedPerson[];
  roles: string[];
  by: string;
  ends: number;
  state: "open" | "asked" | "joining" | "declined" | "member" | "entering";
  /** Anyone with the link joins by themselves: nobody lets them in. */
  anyone?: boolean;
}

/** A team this person asked to join. */
export interface AskedToJoin {
  team: string;
  title: string;
  /** "entering": a joining of their own on its way; "lapsed": one that did not go through in time; "differs": they are in, and the team's agreement says something else than its link did. */
  state: "asked" | "declined" | "entering" | "lapsed" | "differs";
  at: number;
}

/** Until when a team's link works. */
export function linkEndsLine(ends: number): string {
  const day = localDay(ends);
  return `Works until ${day}`;
}

/** What the Teams list says about a team this person asked to join. */
export function askedLine(asked: Pick<AskedToJoin, "title" | "state">): string {
  if (asked.state === "entering") return `Joining. ${JOINING_TAKES}`;
  if (asked.state === "lapsed") return "Joining did not go through. Open the link again.";
  return asked.state === "declined" ? `${asked.title || "The team"} did not let you in` : "You asked to join. You are in once someone there lets you in.";
}
