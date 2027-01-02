/**
 * A team's agreement as a page of blocks: what the Vault gives of it, and
 * how a page is changed before it is sent back. What a block does is said
 * by the Vault, from the rules it makes of the whole page; the page here
 * only holds the answers and their order.
 */
import { appTitle, LATER, PART_NAMES, wordsLater, partLabel, roleTitle, type PagePart } from "./team-words";
import { dayWords, listed, roleNameOf, roleSays, type Changed, type PartChange, type RuleAnswer, type RuleStep } from "./teams";

export interface Sentence {
  id: string;
  says: string;
}

/** How many, of whom. Several roles in one are counted together. */
export interface Taken {
  needed: string | number;
  of: string[];
}

/** One thing an app lets people do, in the app's own words, and the roles that may. */
export interface InApp {
  power: string;
  says: string;
  of: string[];
}

export type HeldFor = { days: number } | { until: string };

/** What a rule's answer can be; null where it follows another rule. */
export type Answer =
  | RuleAnswer
  | boolean
  | null
  | { roles: string[] }
  | { added: string; received: string }
  | { from: string; one_in?: number; needed?: string | number }
  | { steps: RuleStep[] };

/**
 * A step that comes later, as the Vault takes it. It waits for one thing:
 * a day, a number of people, or something people confirm. Of the page from
 * then on it holds the blocks that are another than just before it.
 */
export interface Step {
  day?: string | null;
  people?: number | null;
  /** What has to happen, in the team's own words. */
  event?: string | null;
  /** The roles that confirm it. All of them: anyone in the team. */
  by?: string[];
  needed?: string | number | null;
  /** So many people hold this role first. */
  first?: { role: string; at_least: number } | null;
  /** Those who change the rules are asked, and it does not come by itself. */
  asks?: boolean;
  blocks?: Block[];
  /** The apps that are gone from then on. */
  gone?: string[];
  /** Words that come with it. */
  words?: Words[];
}

/** One block, as the Vault takes it. */
export interface Block {
  part: string;
  heading?: string | null;
  text?: string | null;
  /** What a role is called, where that is not what its part says. */
  name?: string | null;
  about?: string | null;
  at_least?: number | null;
  at_most?: number | null;
  term?: HeldFor | null;
  steps?: Taken[];
  answers?: Record<string, Answer>;
  /** What an app lets people do: only in its own block, `app.<id>`. */
  powers?: InApp[];
  /** A step that comes later: only in its own block, `later.<id>`. */
  step?: Step;
}

/** The blocks of a page and its usual answers. */
export interface Sides {
  blocks: BlockOut[];
  rest: BlockOut[];
}

/** One block, as the Vault gives it: with what its rules say. */
export interface BlockOut extends Block {
  says: Sentence[];
  /** What it says in a few words, where its sentences say more. For a role, all of it, where the block's fields do not say it. */
  short?: string | null;
  /** For a step: the whole page from then on. Null while the Vault can't read it. */
  then?: Sides | null;
}

/** One block on the page being changed. */
export interface Placed extends BlockOut {
  /** Its own on this page, whatever becomes of it. */
  key: number;
  /** What does not read in its fields, by field. None of it is sent. */
  bad?: Record<string, string>;
  /** The block as it was when the Vault last said what it does. */
  was?: string;
  /** What kind of thing a step waits for, while that is still to be filled in. */
  kind?: string;
}

/** What is still to be said, and at which block. `key` null: the page. */
export interface Missing {
  key: number | null;
  says: string;
}

/** The page of a step that comes later, while it is changed or read. */
export interface Inside {
  /** The step, by its part. */
  part: string;
  page: PageStore;
  /** As it was when it was opened, by the same keys. */
  opened: Placed[];
  before: Sides;
}

/** A page while it is looked at or changed. */
export interface PageStore {
  title: string;
  is_a: string | null;
  blocks: Placed[];
  rest: BlockOut[];
  missing: Missing[];
  /** The roles whoever starts the team is in, by their block. */
  mine: number[];
  /** The Vault has read the page as it is now. */
  settled: boolean;
  next: number;
  /** The step whose page is open in place of this one. Never sent. */
  inside?: Inside | null;
}

export interface Looked {
  says: Sentence[][];
  short: (string | null)[];
  /** The page from then on, for each block that is a step. */
  then?: (Sides | null)[];
  rest: BlockOut[];
  /** `within`: for a step, the part of its own page. */
  missing: { at: number | null; within?: string; says: string }[];
  mine: number[];
}

/** A page to start a team from. */
export interface PageTemplate {
  id: string;
  name: string;
  line: string;
  is_a: string | null;
  blocks: BlockOut[];
  rest: BlockOut[];
  ready: Words[];
  mine: number[];
}

export interface Words {
  heading: string | null;
  text: string;
}

/** The page of a team that is there. */
export interface TeamPageOut {
  title: string;
  is_a: string | null;
  blocks: BlockOut[];
  rest: BlockOut[];
  version: string;
  i_may_change: boolean;
  /** The roles that stay on the page. */
  held: string[];
  /** When this version was made, as it says itself. */
  made_at: string | null;
  /** Who signed it. */
  signed_by: string[];
}

/** The parts that are decisions, in the order they are offered. */
export const DECISIONS = ["add_member", "remove_member", "give_role", "sign", "end_team", "change_agreement"];

/** The two a team cannot be without. */
export const MUST = ["add_member", "change_agreement"];

/** What a page shows under the blocks at once; the other usual answers on asking. */
const FIRST_REST = ["remove_member", "give_role", "sign", "end_team", "keeping", "cannot_act", "pause_ais"];

export const roleKey = (part: string): string | null => (part.startsWith("role.") ? part.slice(5) : null);

/** Blocks from the Vault, each with a key of its own. */
export function placedBlocks(blocks: BlockOut[], from = 1): Placed[] {
  return structuredCloned(blocks).map((block, index) => ({ ...block, key: from + index, was: asSent(block) }));
}

/** A block as it is sent, to compare. */
export const asSent = (block: Block): string => JSON.stringify(sentBlocks([block])[0]);

// What the page holds can be a proxy of the store: a plain copy is taken through its text.
export function structuredCloned<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

/** A page opened from what the Vault gave. */
export function pageOf(from: { title: string; is_a: string | null; blocks: BlockOut[]; rest: BlockOut[]; mine?: number[] }): PageStore {
  const blocks = placedBlocks(from.blocks);
  return {
    title: from.title,
    is_a: from.is_a,
    blocks,
    rest: structuredCloned(from.rest),
    missing: [],
    mine: (from.mine ?? []).flatMap((at) => (blocks[at] ? [blocks[at].key] : [])),
    settled: true,
    next: blocks.length + 1,
  };
}

/**
 * Puts an answer in a block. What did not read in the rule's own fields is
 * gone with it, and so is the day the one before held until: that day was
 * for the answer that is not there any more.
 */
export function answer(block: Placed, rule: string, value: Answer): void {
  const all: Record<string, Answer> = { ...(block.answers ?? {}), [rule]: value };
  delete all[`ends.${rule}`];
  block.answers = all;
  block.bad = Object.fromEntries(Object.entries(block.bad ?? {}).filter(([field]) => field !== rule && !field.startsWith(`${rule}:`)));
}

/**
 * Changes one field of an answer that has several. The others are taken as
 * they are at that moment: what was typed in the field before can be newer
 * than what the page last drew.
 */
export function answerPart(block: Placed, rule: string, change: Record<string, unknown>): void {
  const now = block.answers?.[rule];
  block.answers = { ...block.answers, [rule]: { ...(now && typeof now === "object" ? now : {}), ...change } as Answer };
}

/** Counts a decision like this. A day its count held until goes with the count before. */
export function count(block: Placed, steps: Taken[]): void {
  block.steps = steps;
  const all = { ...(block.answers ?? {}) };
  delete all[`ends.needed.${block.part}`];
  block.answers = all;
}

/** Says what does not read in a field, or that it reads again. */
export function reads(block: Placed, field: string, wrong: string | null): void {
  const { [field]: _, ...others } = block.bad ?? {};
  block.bad = wrong === null ? others : { ...others, [field]: wrong };
}

/** What stands under "More" in a block, and its usual answer. */
const MORE: Record<string, Record<string, Answer>> = {
  join: { "lengths.join_link_days": 90, "lengths.join_ask_days": 30 },
  change_agreement: { "needed.tighten": null, "needed.name": null, everyone_signs: false },
  cannot_act: { nobody_left: { the_rest: "three_quarters", after_days: 30 } },
  pause_ais: { "lengths.ai_days": 90, "lengths.secret_yes_minutes": 60, "lengths.secret_change_months": 12 },
  keeping: { "keeping.keep_days": "no_limit" },
};

/** Whether a block has more to say than it shows at first. */
export const hasMore = (block: Block): boolean => block.part in MORE;

/** Whether some of that is not as usual, so that it is shown from the start. */
export function moreIsSaid(block: Block): boolean {
  if (block.part === "cannot_act" && !isTheOthers(block.answers?.cannot_act)) return true;
  // A notice only some roles give is changed under "More".
  const notice = block.answers?.leave_notice;
  if (notice && typeof notice === "object" && "days" in notice && notice.roles.length > 0) return true;
  return Object.entries(MORE[block.part] ?? {}).some(([rule, usual]) => {
    const now = block.answers?.[rule];
    return now !== undefined && ordered(now) !== ordered(usual);
  });
}

const isTheOthers = (now: Answer | undefined): boolean => now === undefined || (!!now && typeof now === "object" && "the_others" in now);

// The Vault gives an object's fields in an order of its own.
const ordered = (value: Answer): string => (value && typeof value === "object" && !Array.isArray(value) ? JSON.stringify(Object.entries(value).sort(([a], [b]) => a.localeCompare(b))) : JSON.stringify(value));

/** The roles that change the rules. */
export const whoChanges = (blocks: Block[]): string[] => [...new Set(stepsOfChanging(blocks).flatMap((step) => step.of))].sort();

/** The blocks as the Vault takes them: without what is the page's own. */
export function sentBlocks(blocks: Block[]): Block[] {
  return structuredCloned(blocks).map((block) => {
    const { part, heading, text, name, about, at_least, at_most, term, steps, answers, powers, step } = block;
    const sent: Block = { part };
    if (step) return { part, step: sentStep(step) };
    if (heading) sent.heading = heading;
    if (text != null) sent.text = text;
    if (name != null) sent.name = name;
    if (about) sent.about = about;
    if (at_least != null) sent.at_least = at_least;
    if (at_most != null) sent.at_most = at_most;
    if (term) sent.term = term;
    if (steps?.length) sent.steps = steps;
    if (answers && Object.keys(answers).length > 0) sent.answers = answers;
    if (powers?.length) sent.powers = powers;
    return sent;
  });
}

function sentStep({ day, people, event, by, needed, first, asks, blocks, gone, words }: Step): Step {
  const sent: Step = {};
  if (day != null) sent.day = day;
  if (people != null) sent.people = people;
  if (event != null) {
    sent.event = event;
    if (by?.length) sent.by = [...by].sort();
    if (needed != null) sent.needed = needed;
  }
  if (first) sent.first = first;
  if (asks) sent.asks = true;
  if (blocks?.length) sent.blocks = sentBlocks(blocks);
  if (gone?.length) sent.gone = gone;
  if (words?.length) sent.words = words.map(({ heading, text }) => ({ heading: heading?.trim() ? heading : null, text }));
  return sent;
}

/**
 * A page from the Vault with its roles by their keys on the page that was
 * sent: the Vault gives each by the name it ends with.
 */
export function byKey<B extends Block>(given: B[], blocks: Block[]): B[] {
  const keys = new Map<string, string>();
  for (const block of blocks) {
    const key = roleKey(block.part);
    const name = key !== null && roleNameOf(block.name ?? "", "");
    if (key !== null && name && name !== key) keys.set(name, key);
  }
  if (keys.size === 0) return given;
  const role = (name: string) => keys.get(name) ?? name;
  const named = (value: unknown, under = ""): unknown =>
    typeof value === "string"
      ? under === "of" || under === "from" ? role(value) : value
      : Array.isArray(value)
        ? value.map((one) => (typeof one === "string" ? (under === "roles" || under === "of" ? role(one) : one) : named(one)))
        : value && typeof value === "object"
          ? Object.fromEntries(Object.entries(value).map(([key, one]) => [key, named(one, key)]))
          : value;
  return given.map((block) => {
    const held = roleKey(block.part);
    const { steps, powers, answers } = block;
    return { ...block, ...(held === null ? {} : { part: `role.${role(held)}` }), ...(steps && { steps: named(steps) }), ...(powers && { powers: named(powers) }), ...(answers && { answers: named(answers) }) } as B;
  });
}

/** What the Vault read, put at the blocks it was asked about: `keys` are those, in the order they were sent. */
export function lookedAt(page: PageStore, looked: Looked, keys: number[]): void {
  for (const [at, says] of looked.says.entries()) {
    const block = page.blocks.find((one) => one.key === keys[at]);
    if (!block) continue;
    [block.says, block.short, block.was] = [says, looked.short[at] ?? null, asSent(block)];
    const then = looked.then?.[at];
    if (block.step) block.then = then ? { blocks: byKey(then.blocks, page.blocks), rest: byKey(then.rest, page.blocks) } : null;
  }
  if (looked.says.length > 0 || keys.length === 0) {
    page.rest = byKey(looked.rest, page.blocks);
    page.mine = looked.mine.flatMap((at) => (keys[at] === undefined ? [] : [keys[at]]));
  } else {
    // Something keeps the page from being read. A block that is as it was
    // still says what it said; a decision names roles that may be others by
    // now, so the page says what is picked in it, and its gaps.
    for (const block of page.blocks) if (isDecision(block) || block.step || block.was !== asSent(block)) [block.says, block.short, block.then] = [[], null, null];
    const steps = stepsOfChanging(page.blocks);
    for (const block of page.rest) if (isDecision(block)) [block.says, block.short, block.steps] = [[], null, structuredCloned(steps)];
  }
  // In the page of a step, what it is about there is said first.
  const there = (within?: string) => (within ? `${blockTitle({ part: within }, page.blocks, page.is_a)}: ` : "");
  page.missing = looked.missing.map((one) => ({ key: one.at === null ? null : (keys[one.at] ?? null), says: there(one.within) + one.says }));
}

/** All that is still to be said: what the Vault asks for, and what does not read in a field. */
export function stillMissing(page: Pick<PageStore, "blocks" | "missing">): Missing[] {
  const bad = page.blocks.flatMap((block) => Object.values(block.bad ?? {}).map((says) => ({ key: block.key, says })));
  const there = page.missing.filter((one) => one.key === null || page.blocks.some((block) => block.key === one.key));
  return [...bad, ...there];
}

/** A page the Vault has read and found whole. */
export const isWhole = (page: PageStore): boolean => page.settled && stillMissing(page).length === 0;

/** What the team is, as one word to put in a sentence: "club", or "team". */
export function thingOf(is_a: string | null): string {
  const found = (is_a ?? "").trim().match(/^an? (.+)$/i);
  return found ? found[1] : "team";
}

/** A role by the name it has on the page. */
export function roleOnPage(blocks: Block[], key: string): string {
  const block = blocks.find((one) => one.part === `role.${key}`);
  if (!block) return "";
  const typed = block.name?.trim();
  if (typed) return roleTitle(roleNameOf(typed, ""));
  return key.startsWith(NEW_ROLE) ? "A role" : roleTitle(key);
}

const PAUSING_BOTH = "Pausing an AI or an app";

/** The heading of a block. */
export function blockTitle(block: Block, blocks: Block[], is_a: string | null): string {
  const role = roleKey(block.part);
  if (role !== null) return roleOnPage(blocks, role) || "A role";
  if (block.part === "words") return block.heading?.trim() || "Words";
  if (block.step) return stepTitle(block.step);
  const name = appTitle(block.part) ?? (block.part === "pause_ais" && blocks.some(isApp) ? PAUSING_BOTH : PART_NAMES[block.part]) ?? "Another part";
  return block.part === "end_team" || block.part === "sign" ? name.replace("team", thingOf(is_a)) : name;
}

/** When a step comes, as its heading: what has to happen stands in quote marks, as it is the team's own words. */
export function stepTitle(step: Step): string {
  if (step.day) return Number.isNaN(Date.parse(step.day)) ? LATER : `On ${dayWords(Date.parse(step.day))}`;
  if (step.people) return `When the team has ${step.people} people`;
  const event = step.event?.trim();
  return event ? `When \u201c${event}\u201d` : LATER;
}

const isDecision = (block: Block): boolean => DECISIONS.includes(block.part);

/** What stands over the fields of a block that is open: what kind it is where its name is typed in it, and else its name. */
export function openTitle(block: Block, blocks: Block[], is_a: string | null): string {
  return roleKey(block.part) !== null ? "A role" : block.part === "words" ? "Words" : block.step ? LATER : blockTitle(block, blocks, is_a);
}

/**
 * What a decision takes, in a few words, from what is picked in it: the
 * same words the Vault has for it (`short_of` in `team_page.rs`), for while
 * the page is being filled in. Whom is still to be said is between [ ].
 */
export function shortWords(block: Block, blocks: Block[]): string {
  const parts = stepsSay(block.steps ?? [], blocks);
  const most = block.part === "give_role" ? " Nobody gives a role that can do more than theirs." : "";
  return parts.length > 0 ? `Takes ${listed(parts)}.${most}` : "Takes [whom?].";
}

/** Each step of a count, as it stands in a sentence: "any one person with the role manager". */
export function stepsSay(steps: Taken[], blocks: Block[]): string[] {
  const roles = rolesOn(blocks);
  const shares: Record<string, string> = { more_than_half: "more than half", two_thirds: "two thirds", three_quarters: "three quarters" };
  return steps.map((step) => {
    const many = String(step.needed);
    const share = shares[many];
    if (step.of.length === 0) return `${share ?? (many === "all" ? "all" : `any ${many === "1" ? "one" : many}`)} of [whom?]`;
    const names = step.of.map((role) => roleSays(roleNameOf(roleOnPage(blocks, role), "")));
    const all = steps.length === 1 && roles.every((role) => step.of.includes(role.key));
    const whom = all ? "in the team" : `with the role ${names.length > 1 ? `${names.slice(0, -1).join(", ")} or ${names[names.length - 1]}` : names[0]}`;
    return share ? `${share} of those ${whom}` : many === "all" ? `everyone ${whom}` : many === "1" ? `any one person ${whom}` : `any ${many} people ${whom}`;
  });
}

/**
 * The line a decision is read by: the Vault's, or what is picked while the
 * Vault has not read it. In full where there are no few words for it: a
 * count that holds until a day.
 */
export function decisionLine(block: BlockOut, blocks: Block[], settled = true): string {
  const full = block.says.filter((one) => one.id.endsWith(`needed.${block.part}`)).map((one) => one.says).join(" ");
  return (settled && (block.short || full)) || shortWords(block, blocks);
}

/** Sentences a block goes without while their answer is the usual one. */
const QUIET: Record<string, Answer> = {
  "needed.name": null,
  removal_notice: "none",
  team_ends: "none",
  leave_notice: "none",
  "keeping.keep_days": "no_limit",
};

const NOT_READ = "Shown once everything is filled in.";

/**
 * What a block says, as the page shows it: in short, or every sentence of
 * it (`all`). `settled`: the Vault has read the page as it is now. A step
 * that comes later is put in short by `stepInShort`.
 */
export function shownSays(block: BlockOut, blocks: Block[], all = false, settled = true): string[] {
  if (all && block.says.length > 0) return block.says.map((one) => one.says);
  if (roleKey(block.part) !== null) return settled && block.short ? [block.short] : roleLines(block);
  if (isApp(block)) return appLines(block, blocks);
  if (block.step) return [NOT_READ];
  const loud = block.says.filter((one) => !(one.id in QUIET) || ordered(block.answers?.[one.id] ?? null) !== ordered(QUIET[one.id]));
  if (isDecision(block)) {
    // Said in full where a few words are not all of it: a count that holds until a day.
    if (block.says.length > 0 && !block.short) return loud.map((one) => one.says);
    return [decisionLine(block, blocks, settled), ...loud.filter((one) => one.id !== `needed.${block.part}`).map((one) => one.says)];
  }
  return block.says.length === 0 ? [NOT_READ] : loud.map((one) => one.says);
}

export const isApp = (block: Block): boolean => block.part.startsWith("app.");

/** One thing in an app's block: in quote marks where the words are the app's own, and without where they are the Vault's. */
export const powerSays = (block: Block, one: InApp): string => (block.part === "app.secrets" ? one.says : `\u201c${one.says}\u201d`);

/** Whether every role on the page may do it. */
export const everyoneMay = (one: InApp, blocks: Block[]): boolean => rolesOn(blocks).every((role) => one.of.includes(role.key));

/** Who may do each thing in an app. */
export function appLines(block: Block, blocks: Block[]): string[] {
  const roles = rolesOn(blocks);
  return (block.powers ?? []).map((one) => {
    const who = roles.filter((role) => one.of.includes(role.key)).map((role) => roleSays(roleNameOf(role.name, "")));
    return `${powerSays(block, one)}: ${who.length === 0 ? "nobody" : who.length === roles.length ? "everyone in the team" : `those with the role ${who.length > 1 ? `${who.slice(0, -1).join(", ")} or ${who[who.length - 1]}` : who[0]}`}.`;
  });
}

/** How many a role has and for how long. What it may do is said where it is decided. */
export function roleLines(block: Block): string[] {
  const { at_least: least, at_most: most } = block;
  const lines: string[] = [];
  if (least && most) lines.push(least === most ? `There ${most === 1 ? "is" : "are"} always ${most}.` : `There are ${least} to ${most}.`);
  else if (least) lines.push(`There ${least === 1 ? "is" : "are"} always at least ${least}.`);
  else if (most) lines.push(`There ${most === 1 ? "is" : "are"} at most ${most}.`);
  if (block.term) lines.push("days" in block.term ? `Each is chosen for ${daysWords(block.term.days)} at a time.` : `Held until the end of ${block.term.until} (UTC).`);
  return lines;
}

/** Days as years where they are whole ones. */
export function daysWords(days: number): string {
  if (days === 365) return "a year";
  if (days > 0 && days % 365 === 0) return `${days / 365} years`;
  return days === 1 ? "a day" : `${days} days`;
}

/** The one sentence that says what a usual answer is, or all of them. */
export function restSays(block: BlockOut, blocks: Block[], all = false): string[] {
  if (all && block.says.length > 0) return block.says.map((one) => one.says);
  if (isDecision(block)) return [decisionLine(block, blocks)];
  if (block.short) return [block.short];
  const main = { pause_ais: "pause.ais", cannot_act: "cannot_act", keeping: "keeping.added" }[block.part] ?? block.part;
  const apps = block.part === "pause_ais" ? block.says.filter((one) => one.id === "pause.tools").map((one) => one.says) : [];
  return [(block.says.find((one) => one.id === main) ?? block.says[0])?.says ?? NOT_READ, ...apps];
}

/** The usual answers: those shown at once, and those on asking. One that says nothing is offered in the card alone. */
export function restRows(rest: BlockOut[]): { first: BlockOut[]; more: BlockOut[] } {
  const said = rest.filter((one) => one.says.length > 0 || isDecision(one));
  const place = (part: string) => FIRST_REST.indexOf(part);
  return {
    first: said.filter((one) => place(one.part) >= 0).sort((a, b) => place(a.part) - place(b.part)),
    more: said.filter((one) => place(one.part) < 0),
  };
}

/** The roles on a page, each with its key and its name. */
export function rolesOn(blocks: Block[]): { key: string; name: string }[] {
  return blocks.flatMap((block) => {
    const key = roleKey(block.part);
    return key === null ? [] : [{ key, name: roleOnPage(blocks, key) }];
  });
}

/** The blocks that hold now, without what changes later. */
export const nowBlocks = <B extends Block>(blocks: B[]): B[] => blocks.filter((block) => !block.step);

/** What changes later stands after everything else on the page. */
export const stepsLast = <B extends Block>(blocks: B[]): B[] => [...nowBlocks(blocks), ...blocks.filter((block) => block.step)];

/** What a role has a say in, by the blocks that count it. */
export function saysIn(blocks: Block[], key: string, is_a: string | null): string[] {
  return blocks.filter((block) => block.steps?.some((step) => step.of.includes(key))).map((block) => blockTitle(block, blocks, is_a).replace(/^./, (letter) => letter.toLowerCase()));
}

/** Whether a block has to stay: the two every team needs, a role someone holds, and the last role. */
export function stays(block: Block, blocks: Block[], held: string[] = []): boolean {
  const role = roleKey(block.part);
  if (role === null) return MUST.includes(block.part);
  return held.includes(role) || rolesOn(blocks).length === 1;
}

const NEW_ROLE = "new_";

/** A role nobody has named yet. */
export function newRoleBlock(blocks: Block[]): BlockOut {
  let count = 1;
  while (blocks.some((block) => block.part === `role.${NEW_ROLE}${count}`)) count++;
  return { part: `role.${NEW_ROLE}${count}`, name: "", says: [] };
}

/** The answers a block starts with where the usual one would say nothing new. */
const STARTS: Record<string, Record<string, Answer>> = {
  objection: { objection: { notice_days: 2, holds_days: 7 } },
  another_look: { another_look: { from: "every_person", one_in: 10 } },
  join: { join: "ask" },
};

/**
 * A block added from the card: a role, words, a decision (the first that
 * has no block), or a rule under "And the rest". Null where there is none
 * left to add.
 */
export function addedBlock(what: string, page: Pick<PageStore, "blocks" | "rest">, ready: Words[] = []): BlockOut | null {
  if (what === "role") return newRoleBlock(page.blocks);
  if (what === "words") return { part: "words", heading: "", text: "", says: [] };
  if (what.startsWith("ready:")) {
    const found = ready[Number(what.slice(6))];
    return found ? { part: "words", heading: found.heading, text: found.text, says: [] } : null;
  }
  const part = what === "decision" ? decisionsLeft(page.blocks)[0] : what;
  if (!part || page.blocks.some((block) => block.part === part)) return null;
  const usual = page.rest.find((one) => one.part === part);
  const block: BlockOut = usual ? structuredCloned(usual) : { part, says: [] };
  // The card adds what someone wants to say; "Change" under the rest opens what holds now.
  if (STARTS[part]) block.answers = { ...block.answers, ...structuredCloned(STARTS[part]) };
  if (DECISIONS.includes(part) && !block.steps?.length) block.steps = stepsOfChanging(page.blocks);
  return block;
}

/** A usual answer taken up to be changed, as it is. */
export function liftedBlock(part: string, page: Pick<PageStore, "blocks" | "rest">): BlockOut | null {
  const usual = page.rest.find((one) => one.part === part);
  return usual && !page.blocks.some((block) => block.part === part) ? structuredCloned(usual) : null;
}

const stepsOfChanging = (blocks: Block[]): Taken[] => structuredCloned(blocks.find((block) => block.part === "change_agreement")?.steps ?? []);

/** The decisions that have no block of their own yet. */
export function decisionsLeft(blocks: Block[]): string[] {
  return DECISIONS.filter((part) => !blocks.some((block) => block.part === part));
}

/** What the card offers to add, in its order. */
export function palette(blocks: Block[]): { what: string; name: string; about: string; line: string }[] {
  const there = (part: string) => blocks.some((block) => block.part === part);
  return [
    { what: "role", name: "A role", about: "People who do something in it", line: "M9 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM3 19a6 6 0 0 1 12 0M16 5.500a3 3 0 0 1 0 5.500M17.500 14a6 6 0 0 1 3.500 5" },
    ...(decisionsLeft(blocks).length > 0 ? [{ what: "decision", name: "A decision", about: "What takes how many, and of whom", line: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM8.5 12.5l2.5 2.5 4.5-5" }] : []),
    ...[
      { what: "join", name: PART_NAMES.join, about: "By invite, or with a link", line: "M10 14a4 4 0 0 0 5.700 0l3-3a4 4 0 0 0-5.700-5.700l-1 1M14 10a4 4 0 0 0-5.700 0l-3 3a4 4 0 0 0 5.700 5.700l1-1" },
      { what: "who_can_be", name: PART_NAMES.who_can_be, about: "What someone has to be or do", line: "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM5 20a7 7 0 0 1 14 0" },
      { what: "objection", name: PART_NAMES.objection, about: "Show a change before it is made", line: "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 8v4l3 2" },
      { what: "another_look", name: PART_NAMES.another_look, about: "People can ask to change the rules", line: "M4 12a8 8 0 0 1 14-5l2 2M20 4v5h-5M20 12a8 8 0 0 1-14 5l-2-2M4 20v-5h5" },
    ].filter((one) => !there(one.what)),
  ];
}

/** Says who may do one thing in an app. Nobody is an answer too, and what was asked about it is answered. */
export function appMay(block: Placed, power: string, of: string[]): void {
  block.powers = (block.powers ?? []).map((one) => (one.power === power ? { ...one, of: [...of].sort() } : one));
  reads(block, `can:${power}`, null);
}

/** A role that is new on the page may do in apps what everyone may. Beside the only role there is, it may not until someone says so: that role runs the team too. Call it before the role is there. */
export function withNewRole(blocks: Placed[], key: string): void {
  // Where anyone in the team confirms something, so does whoever holds the new one. Where those
  // are all people who change the rules, they were named for that, and the new role is not among them.
  const all = rolesOn(blocks).map((role) => role.key);
  const change = whoChanges(blocks);
  for (const { step } of blocks) if (step?.by?.length && all.every((role) => step.by!.includes(role)) && !all.every((role) => change.includes(role))) step.by = [...step.by, key];
  if (rolesOn(blocks).length < 2) return;
  for (const block of blocks) for (const one of block.powers ?? []) if (everyoneMay(one, blocks)) appMay(block, one.power, [...one.of, key]);
}

/** Takes a role out of every step that counts it: the decision then asks whom. So does what only that role could do in an app. */
export function withoutRole(blocks: Placed[], key: string): void {
  for (const block of blocks) {
    if (block.step) {
      // A step that named it asks again: its own decisions have a gap, and so has who confirms it.
      const step = block.step;
      step.by = step.by?.filter((role) => role !== key);
      if (step.first?.role === key) step.first = null;
      step.blocks = step.blocks?.map((one) => ({ ...one, steps: one.steps?.map((taken) => ({ ...taken, of: taken.of.filter((role) => role !== key) })), powers: one.powers?.map((power) => ({ ...power, of: power.of.filter((role) => role !== key) })) }));
    }
    for (const one of (block.powers ?? []).filter((one) => one.of.includes(key))) {
      const left = one.of.filter((role) => role !== key);
      appMay(block, one.power, left);
      if (left.length === 0) reads(block, `can:${one.power}`, `Say who can do this, or that nobody can: ${powerSays(block, one)}`);
    }
    if (!block.steps?.some((step) => step.of.includes(key))) continue;
    block.steps = block.steps.map((step) => ({ needed: step.needed, of: step.of.filter((role) => role !== key) }));
  }
}

/** A block to compare: a role's name typed as it was is no change, and neither are spaces at the ends. */
function plain(block: Block): string {
  const [sent] = sentBlocks([block]);
  const role = roleKey(sent.part);
  if (role !== null && sent.name != null && (!sent.name.trim() || roleNameOf(sent.name, "") === role)) delete sent.name;
  if (sent.about) sent.about = sent.about.trim();
  if (!sent.about) delete sent.about;
  if (sent.answers) sent.answers = Object.fromEntries(Object.entries(sent.answers).sort(([a], [b]) => a.localeCompare(b)));
  return JSON.stringify(sent);
}

/** One block that differs from the page it came from. */
export interface PageChange {
  key: number | null;
  title: string;
  what: "New" | "Changed" | "Taken out" | "Moved";
}

/** What differs on the page, block by block, and its name. */
export function pageChanges(base: PageStore, now: PageStore): PageChange[] {
  const same = (a: Block, b: Block) => plain(a) === plain(b);
  const out: PageChange[] = [];
  if (base.title.trim() !== now.title.trim()) out.push({ key: null, title: "The name", what: "Changed" });
  if ((base.is_a ?? "").trim() !== (now.is_a ?? "").trim()) out.push({ key: null, title: "What it calls itself", what: "Changed" });
  for (const block of now.blocks) {
    const was = base.blocks.find((one) => one.key === block.key);
    // A usual answer made a block and left as it is changes nothing yet.
    if (!was && base.rest.some((usual) => usual.part === block.part && same(usual, block))) continue;
    if (!was || !same(was, block)) out.push({ key: block.key, title: blockTitle(block, now.blocks, now.is_a), what: was ? "Changed" : "New" });
  }
  for (const was of base.blocks) {
    // Nor does taking out a block that said the usual answer.
    if (now.rest.some((usual) => usual.part === was.part && same(usual, was))) continue;
    if (!now.blocks.some((block) => block.key === was.key)) out.push({ key: null, title: blockTitle(was, base.blocks, base.is_a), what: "Taken out" });
  }
  const order = (page: PageStore, other: PageStore) => page.blocks.map((block) => block.key).filter((key) => other.blocks.some((block) => block.key === key)).join();
  if (order(base, now) !== order(now, base)) out.push({ key: null, title: "The order", what: "Moved" });
  return out;
}

/** One part of a change, as whoever signs it reads it. */
export interface ReviewPart {
  id: string;
  title: string;
  what: "New" | "Changed" | "Taken out" | "Moved";
  /** Words people wrote: never a rule. */
  words: boolean;
  lines: { before: string | null; now: string | null }[];
  /** Where it stands, or what moved. */
  note: string | null;
  /** The number of its block on the new page. */
  number?: number;
  /** Nobody wrote in this part: it changes with one that was written in. */
  follows: boolean;
}

/**
 * What a change does, part by part. All of it is what the Vault found in
 * the new version itself: the page that was written only says which parts
 * have a block and in what order, never what they say. The parts someone
 * wrote in come first, as they stand on the page; then those that follow.
 *
 * Without pages it is for someone who did not write it: the parts stand in
 * the order of the rules, and nothing is said of who wrote in which. A
 * role is called one in its heading: its name is someone else's words.
 */
export function reviewParts(was: PageStore | null, is: PageStore | null, rules: PartChange[], changed: Changed | null): ReviewPart[] {
  const [base, now] = [{ blocks: was?.blocks ?? [] }, { blocks: is?.blocks ?? [] }];
  const parts = new Map<string, ReviewPart>();
  const pausing = [...base.blocks, ...now.blocks].some(isApp) || rules.some((one) => one.part?.startsWith("app.")) ? PAUSING_BOTH : PART_NAMES.pause_ais;
  const at = (part: string | null): ReviewPart => {
    const id = part ?? "team";
    const have = parts.get(id);
    if (have) return have;
    const role = part === null ? null : roleKey(part);
    const step = part?.startsWith("later.") ? [...now.blocks, ...base.blocks].find((block) => block.part === part) : undefined;
    const title = step ? blockTitle(step, now.blocks, null) : part?.startsWith("later.") ? LATER : part === null ? "The team as a whole" : role !== null ? (was && is ? roleTitle(role) : `The role ${roleTitle(role)}`) : part === "pause_ais" ? pausing : (appTitle(part) ?? PART_NAMES[part] ?? "Another part");
    const made: ReviewPart = { id, title, what: "Changed", words: false, lines: [], note: null, follows: false };
    parts.set(id, made);
    return made;
  };
  for (const one of rules) {
    const part = at(one.part);
    part.lines.push({ before: one.before, now: one.now });
    // Which step it is, where its heading can't say: its own first sentence, unless that is among the lines.
    if (one.comes && (!was || !is)) part.note = rules.some((other) => other.part === one.part && (other.now === one.comes || other.before === one.comes)) ? null : `Part of a change that comes later. ${one.comes}`;
  }
  for (const one of changed?.about ?? []) {
    const says = (about: string | null) => (about === null ? null : `It is there for: \u201c${about}\u201d`);
    at(`role.${one.role}`).lines.push({ before: says(one.before), now: says(one.now) });
  }
  for (const part of parts.values()) {
    // The team as a whole has no block: it is never new and never taken out.
    if (part.id === "team") continue;
    if (!was || !is) {
      // A rule is never new: only what differs of it is given here, and the
      // rest of it stands. A role is, and what it is there for can be new
      // where the role is not.
      if (part.id.startsWith("app.")) {
        if (changed?.apps_new?.includes(part.id)) part.what = "New";
        else if (changed?.apps_gone?.includes(part.id)) part.what = "Taken out";
        continue;
      }
      if (roleKey(part.id) === null && !part.id.startsWith("later.")) continue;
      const said = rules.filter((one) => one.part === part.id);
      if (said.length > 0 && said.every((one) => one.before === null)) part.what = "New";
      else if (said.length > 0 && said.every((one) => one.now === null)) part.what = "Taken out";
      continue;
    }
    if (part.lines.every((line) => line.before === null) && !base.blocks.some((block) => block.part === part.id)) part.what = "New";
    else if (!now.blocks.some((block) => block.part === part.id || roleOf(block, now.blocks) === part.id) && base.blocks.some((block) => block.part === part.id)) part.what = "Taken out";
  }
  const all = [...parts.values()];
  const places = new Map<string, number>();
  const placeOf = (part: PagePart, text?: string): number => {
    const at = now.blocks.findIndex((block) => (part.part === "words" ? block.part === "words" && (block.heading?.trim() || null) === (part.heading?.trim() || null) && (text === undefined || block.text === text) : isPart(block, part.part, now.blocks)));
    return at < 0 ? LAST : at;
  };
  for (const [index, one] of (changed?.words ?? []).entries()) {
    const words = one.now ?? one.before;
    if (!words) continue;
    const lines = [];
    if (one.before && one.now && one.before.heading !== one.now.heading) lines.push({ before: one.before.heading, now: one.now.heading });
    lines.push({ before: one.before?.text ?? null, now: one.now?.text ?? null });
    all.push({ id: `words-${index}`, title: words.heading || "Words", what: !one.before ? "New" : !one.now ? "Taken out" : "Changed", words: true, lines, note: words.step ? wordsLater(one.comes) : one.now && !one.before ? (one.after ? `After ${partLabel(one.after)}.` : "First on the page.") : null, follows: false });
    places.set(`words-${index}`, one.now?.step ? Math.max(0, now.blocks.findIndex((block) => block.part === `later.${one.now!.step}`)) : one.now ? placeOf({ part: "words", heading: one.now.heading }, one.now.text) : LAST);
  }
  for (const [index, one] of (changed?.moved ?? []).entries()) {
    const label = partLabel(one.what);
    all.push({ id: `moved-${index}`, title: label[0].toUpperCase() + label.slice(1), what: "Moved", words: one.what.part === "words", lines: [], note: `Now ${one.after ? `after ${partLabel(one.after)}` : "first"}.`, follows: false });
    places.set(`moved-${index}`, placeOf(one.what));
  }
  if (!was || !is) return all;
  for (const part of parts.values()) {
    const [was, is] = [base.blocks.find((block) => isPart(block, part.id, base.blocks)), now.blocks.find((block) => isPart(block, part.id, now.blocks))];
    const before = is ? base.blocks.find((block) => block.key === is.key) : undefined;
    // The team as a whole is first. A part with no block, or whose block is as it was, only follows.
    part.follows = part.id !== "team" && (is ? !!before && plain(before) === plain(is) : !was);
    places.set(part.id, part.id === "team" ? -1 : is ? now.blocks.indexOf(is) : LAST);
  }
  const place = (part: ReviewPart) => (part.follows ? AFTER : 0) + (places.get(part.id) ?? LAST);
  for (const part of all) {
    const at = places.get(part.id) ?? LAST;
    if (at >= 0 && at < LAST) part.number = at + 1;
  }
  return all.map((part, index) => ({ part, index })).sort((a, b) => place(a.part) - place(b.part) || a.index - b.index).map((one) => one.part);
}

const LAST = 10_000;
const AFTER = 100_000;

/** Whether a block is this part, by its own name or by the name a role has in the new version. */
const isPart = (block: Block, id: string, blocks: Block[]): boolean => block.part === id || roleOf(block, blocks) === id;

// A role block by the name it has on the page, as the new version calls it.
const roleOf = (block: Block, blocks: Block[]): string | null => {
  const key = roleKey(block.part);
  return key === null ? null : `role.${roleNameOf(roleOnPage(blocks, key), "")}`;
};

/** How many blocks a change leaves as they are. */
export function unchanged(base: PageStore, now: PageStore, parts: ReviewPart[]): number {
  return base.blocks.filter((was) => {
    const block = now.blocks.find((one) => one.key === was.key);
    return !!block && plain(was) === plain(block) && !parts.some((part) => part.what !== "Moved" && part.id === was.part);
  }).length;
}

/** A text in pieces, its places to fill in apart: `[like this]` without the brackets. */
export function withGaps(text: string): { text: string; gap: boolean }[] {
  return text.split(/(\[[^\][]+\])/).filter(Boolean).map((piece) => (/^\[[^\][]+\]$/.test(piece) ? { text: piece.slice(1, -1), gap: true } : { text: piece, gap: false }));
}

/** Whether words still have a place to fill in, [like this]. */
export const hasGap = (block: Block): boolean => block.part === "words" && /\[[^\][]+\]/.test(`${block.heading ?? ""} ${block.text ?? ""}`);

/** The blocks a team is started with at one press: words with a place still to fill in wait for later. */
export function startAtOnce<B extends Block>(blocks: B[]): B[] {
  return blocks.filter((block) => !hasGap(block));
}

/** Words that are ready to add and are not on the page. */
export function readyLeft(ready: Words[], blocks: Block[]): { what: string; heading: string; about: string }[] {
  return ready.flatMap((words, index) => {
    const heading = words.heading ?? "";
    if (blocks.some((block) => block.part === "words" && (block.heading ?? "") === heading)) return [];
    const plain = words.text.replace(/[\][]/g, "");
    return [{ what: `ready:${index}`, heading, about: plain.length > 52 ? `${plain.slice(0, 52).replace(/\s\S*$/, "")} …` : plain }];
  });
}

/** A whole number a field holds: null for an empty field, undefined where it does not read. */
export function wholeNumber(typed: string, least: number, most: number): number | null | undefined {
  const text = typed.trim();
  if (text === "") return null;
  if (!/^\d{1,6}$/.test(text)) return undefined;
  const number = Number(text);
  return number >= least && number <= most ? number : undefined;
}

/** How many a step takes, to choose from: with what it has now, where that is another number. */
export function howMany(now: string | number): [string, string][] {
  const all: [string, string][] = [
    ["1", "Any one of"],
    ["2", "Any two of"],
    ["more_than_half", "More than half of"],
    ["two_thirds", "Two thirds of"],
    ["three_quarters", "Three quarters of"],
    ["all", "All of"],
  ];
  return all.some(([key]) => key === String(now)) ? all : [[String(now), `Any ${now} of`], ...all];
}

/** What was picked of how many, as the agreement writes it. */
export const neededOf = (picked: string): string | number => (/^\d+$/.test(picked) ? Number(picked) : picked);

/** Said where only where a line ends is new or gone: a line under nothing would not be seen. */
export const lineMark = (text: string): string => (text.trim() === "" && text.includes("\n") ? "(new line)" : "");

/** One new text word by word against the one before. */
export function wordChanges(before: string, now: string): { text: string; change?: "added" | "removed" }[] {
  const a = before.split(/(\s+)/);
  const b = now.split(/(\s+)/);
  // Too long to set side by side: the whole of each.
  if (a.length * b.length > 4_000_000) return [{ text: before, change: "removed" }, { text: now, change: "added" }];
  const long = Array.from({ length: a.length + 1 }, () => new Uint32Array(b.length + 1));
  for (let i = a.length - 1; i >= 0; i--) for (let j = b.length - 1; j >= 0; j--) long[i][j] = a[i] === b[j] ? long[i + 1][j + 1] + 1 : Math.max(long[i + 1][j], long[i][j + 1]);
  const out: { text: string; change?: "added" | "removed" }[] = [];
  const put = (text: string, change?: "added" | "removed") => {
    const last = out[out.length - 1];
    if (last && last.change === change) last.text += text;
    else if (text) out.push(change ? { text, change } : { text });
  };
  let [i, j] = [0, 0];
  while (i < a.length || j < b.length) {
    if (i < a.length && j < b.length && a[i] === b[j]) {
      put(a[i++]);
      j++;
    } else if (j >= b.length || (i < a.length && long[i + 1][j] >= long[i][j + 1])) put(a[i++], "removed");
    else put(b[j++], "added");
  }
  return out;
}
