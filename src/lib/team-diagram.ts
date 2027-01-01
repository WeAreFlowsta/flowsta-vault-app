/**
 * A team's page as a diagram: each role a box, with who is in it, what it
 * decides and with whom, and a line down from whoever chooses its people or
 * lets them in. It is made from the blocks of the page alone, so it can't
 * say anything else than the page does.
 */
import { blockTitle, daysWords, DECISIONS, everyoneMay, howMany, isApp, powerSays, roleKey, roleOnPage, stepsSay, type Block, type BlockOut, type PageStore, type Taken } from "./team-page";
import { listed } from "./teams";

/** Where something stands on the page: a block by its key, or a usual answer by its part. */
export interface Spot {
  key: number | null;
  part: string;
}

/** What a role has a say in, or may do in an app. */
export interface Decides extends Spot {
  title: string;
  /** How many of them, and who else it takes. */
  line: string;
}

/** One role, as a box. */
export interface Box extends Spot {
  role: string;
  title: string;
  /** What it is there for, in the team's own words. */
  about: string | null;
  /** How someone comes to hold it. */
  how: string;
  /** What no decision says of it, in full. */
  says: string | null;
  decides: Decides[];
  /** The roles that choose its people, or let them in: a line comes down from each. */
  up: string[];
}

export interface Diagram {
  /** The boxes, row by row: nobody's box is above whoever chooses them. */
  rows: Box[][];
  /** What holds for everyone: every other block. */
  everyone: (Spot & { title: string; words: boolean })[];
}

type Placed = BlockOut & { key?: number };

export function diagramOf(page: Pick<PageStore, "blocks" | "rest" | "is_a">): Diagram {
  const blocks: Placed[] = page.blocks;
  const spot = (block: Placed): Spot => ({ key: block.key ?? null, part: block.part });
  const decisions: Placed[] = DECISIONS.flatMap((part) => [...blocks, ...page.rest].filter((block) => block.part === part).slice(0, 1));
  const stepsOf = (part: string): Taken[] => decisions.find((block) => block.part === part)?.steps ?? [];
  /** What a count says while it holds until a day only. */
  const until = (part: string): string => {
    const end = decisions.find((block) => block.part === part)?.answers?.[`ends.needed.${part}`] as { until?: string } | null | undefined;
    return end?.until ? `, until the end of ${end.until} (UTC)` : "";
  };
  const counted = (steps: Taken[]) => [...new Set(steps.flatMap((step) => step.of))];
  const choosing = counted(stepsOf("give_role"));
  // Someone who has a say in nothing is let in; a role with a say is given.
  const hasSay = (role: string) => decisions.some((block) => counted(block.steps ?? []).includes(role));

  // Where anyone with the link joins, the role they get: one with a say in nothing.
  const join = [...blocks, ...page.rest].find((block) => block.part === "join");
  const plain = blocks.flatMap((block) => roleKey(block.part) ?? []).filter((role) => !hasSay(role));
  const byLink = join?.answers?.join !== "anyone" ? null : plain.length === 1 ? plain[0] : (plain.find((role) => join.says.some((one) => one.says.includes(`with the role ${role.replaceAll("_", " ")}.`))) ?? null);

  const box = (block: Placed): Box => {
    const role = roleKey(block.part)!;
    const say = hasSay(role);
    const steps = stepsOf(say ? "give_role" : "add_member");
    const whole = steps.length > 0 && steps.every((step) => step.of.length > 0);
    const term = block.term ? ("days" in block.term ? `, for ${daysWords(block.term.days)} at a time` : `, until the end of ${block.term.until} (UTC)`) : "";
    return {
      ...spot(block),
      role,
      title: roleOnPage(blocks, role),
      about: block.about?.trim() || null,
      how: whole
        ? `${say ? "Chosen" : role === byLink ? "Anyone with the team's link joins by themselves. Others are let in" : "Let in"} by ${listed(stepsSay(steps, blocks))}${until(say ? "give_role" : "add_member")}${term}.`
        : `It is still to be said who ${say ? "chooses them" : "lets them in"}.`,
      says: block.short ?? null,
      decides: [
        ...decisions.flatMap((one) => {
          const step = one.steps?.find((step) => step.of.includes(role));
          return step ? [{ ...spot(one), title: blockTitle(one, blocks, page.is_a), line: `${shareOf(step, role, one.steps!, blocks)}${until(one.part)}` }] : [];
        }),
        ...blocks.filter(isApp).flatMap((one) => {
          // What everyone may stands once, with what holds for everyone.
          const may = (one.powers ?? []).filter((power) => power.of.includes(role) && !everyoneMay(power, blocks)).map((power) => powerSays(one, power));
          return may.length > 0 ? [{ ...spot(one), title: blockTitle(one, blocks, page.is_a), line: listed(may) }] : [];
        }),
      ],
      // Those who choose stand on top, whoever else among them has to agree.
      up: say ? (choosing.includes(role) ? [] : choosing) : counted(steps),
    };
  };
  const inBoxes = (block: Block) => (block.powers ?? []).some((power) => power.of.length > 0) && (block.powers ?? []).every((power) => !everyoneMay(power, blocks));
  const boxes = blocks.filter((block) => roleKey(block.part) !== null).map(box);
  const there = new Set(boxes.map((one) => one.role));
  for (const one of boxes) one.up = one.up.filter((role) => there.has(role) && role !== one.role);
  // A role with a say hangs at most from those who choose, and one with none from a role with a say: never in a ring.
  const row = (one: Box): number => (one.up.length === 0 ? 0 : 1 + Math.max(...one.up.map((role) => row(boxes.find((other) => other.role === role)!))));
  const rows: Box[][] = [];
  for (const one of boxes) (rows[row(one)] ??= []).push(one);
  return {
    rows: rows.filter(Boolean),
    everyone: blocks.filter((block) => roleKey(block.part) === null && !(isApp(block) && inBoxes(block)) && !DECISIONS.includes(block.part)).map((block) => ({ ...spot(block), title: blockTitle(block as Block, blocks, page.is_a), words: block.part === "words" })),
  };
}

/** What a decision takes of one role: how many of them, whom they are counted with, and who else has to agree. */
function shareOf(step: Taken, role: string, steps: Taken[], blocks: Block[]): string {
  const many = howMany(step.needed).find(([key]) => key === String(step.needed))![1];
  const others = step.of.filter((one) => one !== role).map((one) => roleOnPage(blocks, one));
  const rest = stepsSay(steps.filter((one) => one !== step), blocks).map((says) => says.replace("[whom?]", "people still to be picked"));
  return `${many} them${others.length > 0 ? ` and ${listed(others)}, counted together` : ""}${rest.length > 0 ? `, with ${listed(rest)}` : ""}`;
}

/** A line from one box down to another, with room for its arrow. Null where the lower one is not below. */
export function wire(from: { x: number; bottom: number }, to: { x: number; top: number }): { line: string; arrow: string } | null {
  if (to.top <= from.bottom) return null;
  const turn = Math.max(from.bottom, to.top - 22);
  return { line: `M${from.x} ${from.bottom}V${turn}H${to.x}V${to.top - 2}`, arrow: `M${to.x - 5} ${to.top - 8}l5 6 5-6` };
}
