/**
 * What changes later on a team's page: the page a step is changed on, and
 * what of it the step holds. A step keeps only the blocks that are another
 * than just before it, so a change made to the page as it is now reaches
 * every step that leaves that block alone.
 */
import { asSent, blockTitle, byKey, isApp, lookedAt, nowBlocks, pageOf, placedBlocks, roleKey, roleOnPage, rolesOn, sentBlocks, shownSays, stepsSay, structuredCloned, whoChanges, type Block, type BlockOut, type Inside, type Looked, type PageStore, type Placed, type Sides, type Step, type Words } from "./team-page";
import { roleSays } from "./teams";

/** An agreement holds so many changes that come later, and no more. */
export const MAX_LATER = 8;

/** What a step can wait for. Each has its question, and what is typed for it. */
export const STEP_KINDS: { kind: string; name: string; asks: string; example: string; confirmed: boolean }[] = [
  { kind: "revenue", name: "Yearly revenue passes an amount", asks: "How much?", example: "$1,000,000", confirmed: true },
  { kind: "customers", name: "You reach a number of customers", asks: "How many customers?", example: "1,000", confirmed: true },
  { kind: "people", name: "The team reaches a size", asks: "How many people?", example: "50", confirmed: false },
  { kind: "date", name: "A date comes", asks: "Which day? (UTC)", example: "", confirmed: false },
  { kind: "own", name: "Something else happens", asks: "What happens?", example: "we open a second shop", confirmed: true },
];

/** What is signed for the two kinds that have words of their own. */
const SAID: Record<string, [string, string]> = { revenue: ["yearly revenue passes ", ""], customers: ["there are ", " customers"] };

export const stepKind = (block: Pick<Placed, "step" | "kind">): string => {
  const step = block.step ?? {};
  if (block.kind) return block.kind;
  if (step.day != null) return "date";
  if (step.people != null) return "people";
  return Object.keys(SAID).find((kind) => typedFor(step.event ?? "", kind) !== null) ?? "own";
};

/** What was typed for an event of this kind; null where it is none of that kind. */
function typedFor(event: string, kind: string): string | null {
  const [before, after] = SAID[kind] ?? ["", ""];
  return event.length > before.length + after.length && event.startsWith(before) && event.endsWith(after) ? event.slice(before.length, event.length - after.length) : null;
}

/** What stands in the field of a step that people confirm. */
export const eventTyped = (block: Pick<Placed, "step" | "kind">): string => typedFor(block.step?.event ?? "", stepKind(block)) ?? "";

/** Writes what has to happen. Empty: still to be said. */
export function setEvent(block: Placed, typed: string): void {
  const kind = stepKind(block);
  const [before, after] = SAID[kind] ?? ["", ""];
  // It stays what was picked, whatever is typed.
  block.kind = kind;
  const text = typed.replace(/\s+/g, " ").trim();
  block.step = { ...block.step, event: text ? `${before}${text}${after}` : "" };
}

/** Makes a step wait for another kind of thing. Who confirms is kept where someone does. */
export function setKind(block: Placed, kind: string, blocks: Block[]): void {
  const { day: _, people: __, event: ___, ...kept } = block.step ?? {};
  block.kind = kind;
  block.step = kind === "date" ? { ...kept, day: "" } : kind === "people" ? { ...kept, people: 0 } : { ...kept, event: "", by: kept.by?.length ? kept.by : whoChanges(blocks), needed: kept.needed ?? "more_than_half" };
  block.bad = {};
}

/** A new step, at the end of the page. Null where there is no room for one more. */
export function newStep(kind: string, blocks: Block[]): Omit<Placed, "key"> | null {
  const there = blocks.filter((block) => block.step);
  if (there.length >= MAX_LATER) return null;
  let count = 1;
  while (there.some((block) => block.part === `later.step_${count}`)) count++;
  const block: Placed = { part: `later.step_${count}`, says: [], step: {}, key: 0 };
  setKind(block, kind, blocks);
  const { key: _, ...made } = block;
  return made;
}

/** The page with a step's changes in it. */
function compose(before: Sides, step: Step): Sides {
  const own = structuredCloned(step.blocks ?? []).map((block): BlockOut => ({ ...block, says: [] }));
  const kept = before.blocks.filter((block) => !(step.gone ?? []).includes(block.part));
  return {
    blocks: [...kept.map((block) => own.find((one) => one.part === block.part) ?? block), ...own.filter((one) => !kept.some((block) => block.part === one.part))],
    rest: before.rest.filter((block) => !own.some((one) => one.part === block.part)),
  };
}

const withoutWords = (sides: Sides): Sides => ({ blocks: nowBlocks(sides.blocks).filter((block) => block.part !== "words"), rest: sides.rest });

/** The page from a step on: as the Vault read it, or as it is put together here while the Vault can't. */
function thenOf(page: Pick<PageStore, "blocks" | "rest">, block: BlockOut): Sides {
  if (block.then) {
    // Back at the usual answer, a block of the step is a block there all the same.
    const { blocks, rest } = block.then;
    const back = rest.filter((one) => !blocks.some((have) => have.part === one.part) && (block.step?.blocks ?? []).some((own) => own.part === one.part));
    return back.length === 0 ? block.then : { blocks: [...blocks, ...back], rest: rest.filter((one) => !back.includes(one)) };
  }
  return compose(beforeOf(page, block.part), block.step ?? {});
}

/** The page just before a step: as it is now, or from the step above it on. The team's words are not in it. */
export function beforeOf(page: Pick<PageStore, "blocks" | "rest">, part: string): Sides {
  const steps = page.blocks.filter((block) => block.step);
  const at = steps.findIndex((block) => block.part === part);
  return at > 0 ? thenOf(page, steps[at - 1]) : withoutWords(page);
}

const isSame = (one: Block, other: Block) => JSON.stringify(sorted(JSON.parse(asSent(one)))) === JSON.stringify(sorted(JSON.parse(asSent(other))));
// The Vault gives roles and fields in an order of its own.
function sorted(value: unknown): unknown {
  if (Array.isArray(value)) return value.every((one) => typeof one === "string") ? [...value].sort() : value.map(sorted);
  if (value && typeof value === "object") return Object.fromEntries(Object.entries(value).filter(([key, one]) => one !== null && key !== "name").sort(([a], [b]) => a.localeCompare(b)).map(([key, one]) => [key, sorted(one)]));
  return value;
}

/** Opens the page from a step on. */
export function insideOf(page: PageStore, part: string): Inside {
  const block = page.blocks.find((one) => one.part === part)!;
  const then = thenOf(page, block);
  // A role is called what it is called on the page as it is now.
  const blocks = then.blocks.map((one) => (roleKey(one.part) === null ? one : { ...one, name: page.blocks.find((now) => now.part === one.part)?.name ?? one.name }));
  const words = (block.step?.words ?? []).map(({ heading, text }): BlockOut => ({ part: "words", heading, text, says: [] }));
  const inside = pageOf({ title: page.title, is_a: page.is_a, blocks: [...blocks, ...words], rest: then.rest });
  return { part, page: inside, opened: placedBlocks(inside.blocks), before: structuredCloned(beforeOf(page, part)) };
}

/** What stays as it is on the page of a step: who there is, and what is asked of the whole agreement. */
export const isFixed = (block: Block): boolean => roleKey(block.part) !== null || block.part === "another_look";

/** The blocks of a step's page that are another than just before it. */
function differing(inside: Inside): Placed[] {
  return inside.page.blocks.filter((block) => {
    if (isFixed(block) || block.part === "words") return false;
    const was = [...inside.before.blocks, ...inside.before.rest].find((one) => one.part === block.part);
    return !was || !isSame(was, block);
  });
}

/** The apps that are gone from a step on. */
const goneFrom = (inside: Inside): BlockOut[] => inside.before.blocks.filter((was) => isApp(was) && !inside.page.blocks.some((block) => block.part === was.part));

/** What a step changes, each by its heading. */
export function stepChanges(inside: Inside): { key: number | null; title: string; what: string }[] {
  const title = (block: Block) => blockTitle(block, inside.page.blocks, inside.page.is_a);
  return [
    ...differing(inside).map((block) => ({ key: block.key as number | null, title: title(block), what: inside.before.blocks.some((was) => was.part === block.part) ? "Changed" : "New" })),
    ...inside.page.blocks.filter((block) => block.part === "words").map((block) => ({ key: block.key as number | null, title: title(block), what: "New" })),
    ...goneFrom(inside).map((block) => ({ key: null, title: title(block), what: "Taken out" })),
  ];
}

/** Whether a block there is another than just before the step, so that it can be put back. */
export const canPutBack = (inside: Inside, block: Placed): boolean => !isApp(block) && block.part !== "words" && inside.before.blocks.some((was) => was.part === block.part) && differing(inside).some((one) => one.key === block.key);

/** Puts a block back as it is just before the step. */
export function putBack(inside: Inside, key: number): void {
  const at = inside.page.blocks.findIndex((block) => block.key === key);
  const was = inside.before.blocks.find((block) => block.part === inside.page.blocks[at]?.part);
  if (was) inside.page.blocks[at] = { ...structuredCloned(was), key: inside.page.next++ };
}

/**
 * The roles that change the rules from a step on and don't before it. The
 * step should wait for people to hold them: the first one would decide alone.
 */
export function heirsOf(page: Pick<PageStore, "blocks" | "rest">, block: BlockOut): string[] {
  const had = whoChanges(beforeOf(page, block.part).blocks);
  return whoChanges(thenOf(page, block).blocks).filter((role) => !had.includes(role));
}

const FIRST = 5;

/** The step with what its page says now. What was not touched there goes on following the page before it. */
export function stepFrom(step: Step, inside: Inside, blocks: Block[]): Step {
  const own = (step.blocks ?? []).map((block) => block.part);
  const held = differing(inside).filter((block) => {
    const was = inside.opened.find((one) => one.key === block.key);
    return own.includes(block.part) || !was || !isSame(was, block);
  });
  const words: Words[] = inside.page.blocks.filter((block) => block.part === "words").map((block) => ({ heading: block.heading?.trim() || null, text: block.text ?? "" }));
  const made: Step = { ...step, blocks: sentBlocks(held), gone: goneFrom(inside).map((block) => block.part), words };
  // It waits for those who get the rules, unless it was said how many already.
  const heirs = whoChanges(inside.page.blocks).filter((role) => !whoChanges(inside.before.blocks).includes(role));
  const left = !!made.first && !heirs.includes(made.first.role);
  if (left) made.first = null;
  // Said already that it waits for nobody: that stays, while nobody else gets them.
  const had = whoChanges(inside.opened);
  if (left ? heirs.length > 0 : !made.first && heirs.some((role) => !had.includes(role))) {
    const most = blocks.find((block) => block.part === `role.${heirs[0]}`)?.at_most;
    made.first = { role: heirs[0], at_least: Math.min(FIRST, most ?? FIRST) };
  }
  return made;
}

/**
 * What the Vault is asked while a step's page is written: the page as it is
 * now with the steps up to this one. What this one waits for is left out of
 * it, as only what it changes is being written.
 */
export function insideAsked(page: PageStore, part: string, inside: Inside): { title: string; isA: string | null; blocks: Block[] } {
  const at = page.blocks.findIndex((block) => block.part === part);
  const { blocks, gone, words } = stepFrom(page.blocks[at].step ?? {}, inside, page.blocks);
  const everyone = page.blocks.flatMap((block) => roleKey(block.part) ?? []);
  const stand: Block = { part, step: { event: "it happens", by: everyone, needed: 1, blocks, gone, words } };
  return { title: page.title, isA: page.is_a, blocks: sentBlocks([...page.blocks.slice(0, at), stand]) };
}

/** What the Vault read of a step's page, put at its blocks. */
export function lookedInside(page: PageStore, inside: Inside, looked: Looked, asked: Block[]): void {
  const at = asked.length - 1;
  const given = looked.then?.[at];
  const then = given && { blocks: byKey(given.blocks, page.blocks), rest: byKey(given.rest, page.blocks) };
  const { blocks } = inside.page;
  const own = looked.missing.filter((one) => one.at === at);
  // Nothing wrong here, and still it can't be read: it is the page it stands on.
  const elsewhere = !then && own.length === 0 && looked.missing.length > 0 ? [{ at: null, says: "The page as it is now has something to fill in first." }] : [];
  // Set back to the usual answer, a block there is read with the rest.
  const read = (block: Block) => [...(then?.blocks ?? []), ...(then?.rest ?? [])].find((one) => one.part === block.part);
  const gap = (within: string | undefined) => {
    if (!within) return null;
    if (within !== "words") return blocks.findIndex((block) => block.part === within);
    const words = blocks.findIndex((block) => block.part === "words" && (!block.text?.trim() || /\[[^\][]+\]/.test(`${block.heading ?? ""} ${block.text}`)));
    return words < 0 ? blocks.findIndex((block) => block.part === "words") : words;
  };
  lookedAt(
    inside.page,
    {
      says: then ? blocks.map((block) => read(block)?.says ?? []) : [],
      short: blocks.map((block) => read(block)?.short ?? null),
      rest: (then?.rest ?? []).filter((one) => !blocks.some((block) => block.part === one.part)),
      missing: [...own.map((one) => ({ at: gap(one.within), says: one.says })), ...elsewhere],
      mine: [],
    },
    blocks.map((block) => block.key),
  );
}

/** A step's page that is as just before it: the Vault has read that already. */
export function asBefore(inside: Inside): void {
  const all = [...inside.before.blocks, ...inside.before.rest];
  for (const block of inside.page.blocks) {
    const was = all.find((one) => one.part === block.part);
    if (was) [block.says, block.short] = [structuredCloned(was.says), was.short ?? null];
  }
  inside.page.rest = structuredCloned(inside.before.rest.filter((one) => !inside.page.blocks.some((block) => block.part === one.part)));
  [inside.page.missing, inside.page.settled] = [[], true];
}

/** Takes what the page of a step says now into the step, and closes it. Opened and left as it was, the step stays as it was. */
export function closeInside(page: PageStore): number | null {
  const inside = page.inside;
  const block = page.blocks.find((one) => one.part === inside?.part);
  if (!inside || !block?.step) return null;
  const made = stepFrom(block.step, inside, page.blocks);
  const sent = (step: Step) => asSent({ part: block.part, step });
  if (sent(made) !== sent(stepFrom(block.step, insideOf(page, block.part), page.blocks))) block.step = made;
  page.inside = null;
  return block.key;
}

/**
 * The page with a step made: what it changes stands on the page, its words
 * among the team's own, and the step is gone. The steps after it stay.
 */
export function applied(page: PageStore, part: string): void {
  const at = page.blocks.findIndex((block) => block.part === part);
  const block = page.blocks[at];
  if (!block?.step) return;
  const then = thenOf(page, block);
  const step = block.step;
  const now = nowBlocks(page.blocks).filter((one) => !(step.gone ?? []).includes(one.part)).map((one) => {
    const own = then.blocks.find((other) => other.part === one.part);
    // By its own key, so it is the same block changed.
    return own && (step.blocks ?? []).some((changed) => changed.part === one.part) ? { ...structuredCloned(own), key: one.key } : one;
  });
  const placed = (one: BlockOut): Placed => ({ ...structuredCloned(one), key: page.next++ });
  const fresh = (step.blocks ?? []).filter((one) => !now.some((have) => have.part === one.part)).map((one) => placed(then.blocks.find((other) => other.part === one.part) ?? { ...one, says: [] }));
  const words = (step.words ?? []).map(({ heading, text }) => placed({ part: "words", heading, text, says: [] }));
  page.blocks = [...now, ...fresh, ...words, ...page.blocks.filter((one) => one.step && one.key !== block.key)];
  page.rest = page.rest.filter((one) => !fresh.some((own) => own.part === one.part));
}

/** What a step says while its block is closed: who confirms it, each thing it changes, and what it waits for. */
export interface StepShort {
  who: string | null;
  /** How it comes. */
  comes: string;
  parts: { title: string; lines: string[] }[];
  /** Rules nobody picked there that change because of it: a usual answer follows those who change the rules. */
  follow: { title: string; lines: string[] }[];
  words: Words[];
  waits: string[];
}

/**
 * A step in short, from what is picked in it and what the Vault read of the
 * page from then on. Every sentence of it is in the block's own `says`.
 */
export function stepInShort(page: Pick<PageStore, "blocks" | "rest" | "is_a">, block: BlockOut, settled = true): StepShort {
  const step = block.step ?? {};
  // What the Vault read still stands while only the rest of the page is written.
  const read = !!block.then && (settled || (block as Partial<Placed>).was === asSent(block));
  const then = read ? thenOf(page, block) : compose(beforeOf(page, block.part), step);
  const before = beforeOf(page, block.part);
  const title = (one: Block) => blockTitle(one, then.blocks, page.is_a);
  const own = (step.blocks ?? []).map((one) => then.blocks.find((other) => other.part === one.part) ?? { ...one, says: [] });
  const gone = (step.gone ?? []).map((part) => before.blocks.find((one) => one.part === part) ?? { part, says: [] });
  const picked = new Set([...(step.blocks ?? []), ...own, ...gone].map((one) => one.part));
  const stood = [...before.blocks, ...before.rest];
  /** What it says from then on, with what it goes without elsewhere where the step is what changed it, and what it no longer says. */
  const lines = (one: BlockOut): string[] => {
    const shown = shownSays(one, then.blocks, false, read);
    const was = stood.find((other) => other.part === one.part);
    if (!read || !was || isApp(one)) return shown;
    const has = (all: BlockOut, id: string) => all.says.find((other) => other.id === id)?.says;
    const other = one.says.filter(({ id, says }) => id !== `needed.${one.part}` && says !== has(was, id) && !shown.includes(says)).map(({ says }) => says);
    return [...shown, ...other, ...was.says.filter(({ id }) => has(one, id) === undefined).map(({ says }) => `No longer: ${says}`)];
  };
  const follow = (read ? [...then.blocks, ...then.rest] : []).filter((one) => {
    if (picked.has(one.part) || one.step || one.part === "words" || roleKey(one.part) !== null || isApp(one)) return false;
    const was = stood.find((other) => other.part === one.part);
    return !was || one.says.map(({ says }) => says).join("\n") !== was.says.map(({ says }) => says).join("\n");
  });
  const confirmed = step.event !== undefined && step.event !== null;
  const waits = step.first ? [`It waits until at least ${step.first.at_least} ${step.first.at_least === 1 ? "person holds" : "people hold"} the role ${roleSays(roleOnPage(page.blocks, step.first.role))}.`] : [];
  const steps = page.blocks.filter((one) => one.step);
  if (steps.length > 1 && steps[steps.length - 1].part === block.part) waits.push("These changes come in this order. If one does not happen, those after it wait until the team signs a new version.");
  const needed = String(step.needed ?? 1);
  const whom = stepsSay([{ needed: step.needed ?? 1, of: step.by ?? [] }], page.blocks)[0];
  const confirms = isEveryone(step.by ?? [], page.blocks) && needed === "1" ? "anyone in the team can confirm" : `${whom} ${needed === "1" || (needed === "all" && !!step.by?.length) ? "confirms" : "confirm"}`;
  return {
    who: confirmed ? `${confirms[0].toUpperCase()}${confirms.slice(1)} that it happened.` : null,
    comes: step.asks ? "Then these changes are put to those who decide:" : `${confirmed ? "" : "It comes by itself. "}Then, with nobody signing again:`,
    parts: [...own.map((one) => ({ title: title(one), lines: lines(one) })), ...gone.map((one) => ({ title: title(one), lines: ["Taken out."] }))],
    follow: follow.map((one) => ({ title: title(one), lines: lines(one) })),
    words: (step.words ?? []).filter((one) => one.text.trim()),
    waits,
  };
}

/** The roles whose word can bring a step: those that change the rules now, and with every step before it. */
export function confirmersOf(page: Pick<PageStore, "blocks" | "rest">, part: string): string[] {
  const steps = page.blocks.filter((block) => block.step);
  const earlier = steps.slice(0, Math.max(0, steps.findIndex((block) => block.part === part)));
  return earlier.reduce((left, step) => left.filter((role) => whoChanges(thenOf(page, step).blocks).includes(role)), whoChanges(page.blocks));
}

/** Whether these are every role there is: anyone in the team. */
export const isEveryone = (by: string[], blocks: Block[]): boolean => by.length > 0 && rolesOn(blocks).every((role) => by.includes(role.key));

/** What is another from a step on than just before it, by part. Words that come with it have no part of their own: their keys are below 0. */
export function marksAt(page: PageStore, at: number): Record<string, string> {
  const steps = page.blocks.filter((block) => block.step);
  if (at === 0 || steps.length === 0) return {};
  const inside = insideOf(page, steps[Math.min(at, steps.length) - 1].part);
  return Object.fromEntries(differing(inside).map((block) => [block.part, inside.before.blocks.some((was) => was.part === block.part) ? "Changed" : "New"]));
}

/**
 * Where something seen in the page from a step on (1 the first) stands on
 * the page itself: in the step that brought it, or where it stands today.
 */
export function spotOn(page: PageStore, at: number, spot: { key: number | null; part: string }): { key: number | null; part: string } {
  const steps = page.blocks.filter((block) => block.step).slice(0, at);
  if (steps.length === 0) return spot;
  const inStep = (block: Placed) => ({ key: block.key, part: block.part });
  const last = steps[steps.length - 1];
  if (spot.part === "words") {
    if (page.blocks.some((block) => block.key === spot.key)) return spot;
    // Words of an earlier step are numbered on from the page's own, in order.
    let left = (spot.key ?? -1) - page.next;
    for (const block of left < 0 ? [] : steps) {
      left -= block.step!.words?.length ?? 0;
      if (left < 0) return inStep(block);
    }
    return inStep(last);
  }
  const brought = [...steps].reverse().find((block) => (block.step!.blocks ?? []).some((one) => one.part === spot.part) || (block.step!.gone ?? []).includes(spot.part));
  if (brought) return inStep(brought);
  const own = page.blocks.find((block) => block.part === spot.part);
  return own ? inStep(own) : page.rest.some((block) => block.part === spot.part) ? { key: null, part: spot.part } : inStep(last);
}

/** Where a block that is dragged lands: what changes later stays under the rest. */
export function landsAt(blocks: Block[], over: number | null, later: boolean): number | null {
  const now = blocks.filter((block) => !block.step).length;
  if (over === -1) return over;
  if (later) return over === null ? null : Math.max(over, now);
  return over === null || over >= now ? (now === blocks.length ? null : now) : over;
}

/** A page as it is from a step on, to look at: 0 is now, 1 the first step. */
export function pageAt(page: PageStore, at: number): PageStore {
  const steps = page.blocks.filter((block) => block.step);
  if (at === 0 || steps.length === 0) return { ...page, blocks: nowBlocks(page.blocks) };
  const inside = insideOf(page, steps[Math.min(at, steps.length) - 1].part).page;
  // The words people signed stand in it too, where they stand now.
  const words = page.blocks.filter((block) => block.part === "words");
  // And so do those that came with the steps before it: they are nothing new by then.
  const came = steps.slice(0, Math.min(at, steps.length) - 1).flatMap((block) => block.step!.words ?? []).map(({ heading, text }, n): Placed => ({ part: "words", heading, text, says: [], key: page.next + n }));
  // Each has a key of its own: the words keep theirs, so the rest are numbered on from there.
  const rest = inside.blocks.filter((block) => block.part !== "words").map((block, n) => ({ ...block, key: page.next + came.length + n }));
  return { ...inside, blocks: [...rest, ...words, ...came, ...inside.blocks.filter((block) => block.part === "words").map((block, n) => ({ ...block, key: -1 - n }))] };
}
