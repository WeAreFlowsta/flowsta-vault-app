/** Example pages of blocks, and a stand-in for how the Vault reads them. Development build only. */
import { DECISIONS, pageChanges, pageOf, roleOnPage, shortWords, stepTitle, type Answer, type Block, type BlockOut, type Looked, type PageTemplate, type Sides, type TeamPageOut } from "./team-page";
import { listed, type PartChange } from "./teams";

const KEEPS: Record<string, Answer> = { "keeping.added": "team_keeps_and_copy", "keeping.received": "keep", "keeping.removed": null, "keeping.when_ended": "keep", "keeping.keep_days": "no_limit", leave_notice: "none" };
const many: Record<string, string> = { "1": "any one of", "2": "any two of", more_than_half: "more than half of", two_thirds: "two thirds of", three_quarters: "three quarters of", all: "all of" };

/** What a block says, in about the words the Vault has for it. */
function says(block: Block, blocks: Block[]): { id: string; says: string }[] {
  const has = (rule: string) => block.answers?.[rule];
  const line = (id: string, text: string) => ({ id, says: text });
  if (DECISIONS.includes(block.part)) return [line(`needed.${block.part}`, `Takes ${listed((block.steps ?? []).map((step) => `${many[String(step.needed)] ?? `any ${step.needed} of`} the role ${step.of.map((role) => roleOnPage(blocks, role)).join(" or ")}`))}.`)];
  switch (block.part) {
    case "join":
      return [line("join", has("join") === "invite" ? "People join when they are invited." : has("join") === "ask" ? "Anyone with the link can ask to join." : "Anyone with the link joins at once, in a role that decides nothing.")];
    case "objection":
      return [line("objection", "A change is shown to everyone for 2 days first. If someone objects, it waits 7 days.")];
    case "another_look":
      return [line("another_look", "If one in 10 of the people in the team ask, those who can change this agreement look at it again.")];
    case "who_can_be":
      return [line("who_can_be", `Who can be a member: ${(has("who_can_be") as { says: string } | undefined)?.says ?? ""}`)];
    case "cannot_act":
      return [line("cannot_act", "After 30 days the others can replace them.")];
    case "pause_ais":
      return [line("pause.ais", "Any person in the team can pause an AI.")];
    case "app.proof-poll":
      return (block.powers ?? []).filter((one) => one.of.length > 0).map((one) => line(`app.${one.power}`, `In the app proof-poll, ${one.of.length === blocks.filter((other) => other.part.startsWith("role.")).length ? "everyone in the team" : `whoever holds the role ${one.of.join(" or ")}`} can do this: "${one.says}" (${one.power}).`));
    case "remind_days":
      return [line("lengths.remind_days", "Those who can change this agreement are reminded 14 days before a rule or a role ends.")];
    case "keeping":
      return [
        line("keeping.added", has("keeping.added") === "team_keeps" ? "What someone added stays with the team, and they keep nothing." : "What someone added stays with the team, and they keep a copy."),
        line("keeping.received", has("keeping.received") === "keep" ? "They keep what others shared with them." : "They keep none of what others shared with them."),
      ];
    default:
      return [];
  }
}

const withSays = (blocks: Block[]): BlockOut[] => blocks.map((block) => ({ ...block, says: block.step ? laterSays(block, blocks) : says(block, blocks), short: shortOf(block, blocks), ...(block.step && { then: thenFrom(block, blocks) }) }));

/** The blocks just before a step, and from it on. */
function stepSides(block: Block, blocks: Block[]): { before: Block[]; then: Block[] } {
  const steps = blocks.filter((one) => one.step);
  let before: Block[] = [];
  let then = blocks.filter((one) => !one.step && one.part !== "words");
  for (const { step } of steps.slice(0, steps.indexOf(block) + 1)) {
    before = then;
    const own = step!.blocks ?? [];
    then = [...before.filter((one) => !step!.gone?.includes(one.part)).map((one) => own.find((other) => other.part === one.part) ?? one), ...own.filter((one) => !before.some((other) => other.part === one.part))];
  }
  return { before, then };
}
const changesNothing = ({ step }: Block) => !step!.blocks?.length && !step!.gone?.length && !step!.words?.length;
const thenFrom = (block: Block, blocks: Block[]): Sides | null => (changesNothing(block) ? null : (({ then }) => ({ blocks: withSays(then), rest: rest(then) }))(stepSides(block, blocks)));
function laterSays(block: Block, blocks: Block[]): { id: string; says: string }[] {
  const { before, then } = stepSides(block, blocks);
  const step = block.step!;
  const what = step.asks ? "those who change this agreement are asked to make this change." : "these rules change.";
  const all = blocks.every((one) => !one.part.startsWith("role.") || step.by?.includes(one.part.slice(5)));
  const when = step.event ? `When this has happened: \u201c${step.event}\u201d, confirmed by any one person ${all ? "in the team" : `with the role ${step.by?.join(" or ")}`}, ${what}` : `${stepTitle(step)}, ${what}`;
  const line = (part: string, text: string) => ({ id: `${block.part}${part}`, says: text });
  return [
    line("", when),
    ...(step.first ? [line(".first", `It waits until at least ${step.first.at_least} people hold the role ${step.first.role}. Someone away or suspended is not counted.`)] : []),
    line(".waits", "It waits while nobody in the team could change this agreement or let someone in then."),
    ...(step.blocks ?? []).flatMap((one) => says(one, then).map((says) => line(`.${says.id}`, `From then on: ${says.says}`))),
    ...before.filter((one) => step.gone?.includes(one.part)).map((one) => line(`.${one.part}`, `No longer: ${says(one, before)[0]?.says}`)),
    ...(step.words?.length ? [line(".words", "One written part is added to this agreement then.")] : []),
  ];
}
const shortOf = (block: Block, blocks: Block[]) => (DECISIONS.includes(block.part) ? shortWords(block, blocks) : null);

function rest(blocks: Block[]): BlockOut[] {
  const steps = blocks.find((block) => block.part === "change_agreement")?.steps ?? [];
  const usual: Block[] = [...["remove_member", "give_role", "sign", "end_team"].map((part) => ({ part, steps })), { part: "keeping", answers: KEEPS }, { part: "cannot_act", answers: { cannot_act: { the_others: true, after_days: 30 }, nobody_left: { the_rest: "three_quarters", after_days: 30 } } }, { part: "pause_ais", answers: { "pause.ais": "every_person" } }, { part: "join", answers: { join: "invite" } }, { part: "remind_days", answers: { "lengths.remind_days": 14 } }];
  return usual.filter((one) => !blocks.some((block) => block.part === one.part)).map((block) => ({ ...block, says: says(block, blocks), short: shortOf(block, blocks) }));
}

const CLUB: Block[] = [
  { part: "words", heading: "Purpose", text: "We come together to [what you do]." },
  { part: "role.committee", name: "Committee", about: "Looks after the club.", at_least: 1, term: { days: 365 } },
  { part: "role.member", name: "Member", about: "Takes part, sees what the club shares and adds to it." },
  { part: "join", answers: { join: "ask" } },
  { part: "add_member", steps: [{ needed: 1, of: ["committee"] }] },
  { part: "give_role", steps: [{ needed: "more_than_half", of: ["committee"] }] },
  { part: "change_agreement", steps: [{ needed: "more_than_half", of: ["committee"] }] },
  { part: "keeping", answers: KEEPS },
  { part: "objection", answers: { objection: { notice_days: 2, holds_days: 7 } } },
  { part: "another_look", answers: { another_look: { from: "every_person", one_in: 10 } } },
];
const SIMPLE: Block[] = [
  { part: "role.organizer", name: "Organizer", about: "Runs the team." },
  { part: "role.member", name: "Member", about: "Sees what the team shares and adds to it." },
  { part: "add_member", steps: [{ needed: 1, of: ["organizer"] }] },
  { part: "change_agreement", steps: [{ needed: "all", of: ["organizer"] }] },
  { part: "keeping", answers: KEEPS },
];
const COMPANY: Block[] = [
  { part: "role.manager", name: "Manager", about: "Looks after the team and its apps." },
  { part: "role.staff", name: "Staff", about: "Sees what is shared and adds to it." },
  { part: "add_member", steps: [{ needed: 1, of: ["manager"] }] },
  { part: "change_agreement", steps: [{ needed: "all", of: ["manager"] }] },
  { part: "keeping", answers: { ...KEEPS, "keeping.added": "team_keeps", "keeping.received": "no_rights" } },
];

const template = (id: string, name: string, line: string, is_a: string | null, blocks: Block[], mine: number[], ready: PageTemplate["ready"] = []): PageTemplate => ({ id, name, line, is_a, blocks: withSays(blocks), rest: rest(blocks), ready, mine });

export const SAMPLE_TEMPLATES: PageTemplate[] = [
  template("simple", "Start simple", "You decide for now. Invite people, and change anything later.", null, SIMPLE, [0]),
  template("club", "Club", "A committee looks after it, a year at a time. Anyone with the link can ask to join.", "a club", CLUB, [1], [
    { heading: "Purpose", text: "We come together to [what you do]." },
    { heading: "Dues", text: "Each member pays [amount] a year." },
  ]),
  template("company", "Company", "Just its people for now: managers and staff. It says nothing about who owns it.", "a company", COMPANY, [0]),
];

// As the Vault gives a team's own: a role by its part alone.
const OWN: Block[] = [
  ...CLUB.map((block) => (block.part === "words" ? { ...block, text: "We come together to grow vegetables on the corner of Hill Street." } : { ...block, name: undefined })),
  { part: "app.proof-poll", powers: [{ power: "app:proof-poll:create", says: "Create a poll", of: ["committee"] }, { power: "app:proof-poll:vote", says: "Vote in a poll", of: ["committee", "member"] }] },
  { part: "later.step_1", step: { event: "we open a second garden", by: ["committee"], needed: 1, blocks: [{ part: "add_member", steps: [{ needed: 2, of: ["committee", "member"] }] }], words: [{ heading: "The second garden", text: "Its keys are with whoever opens it that day." }] } },
  { part: "later.step_2", step: { people: 50, first: { role: "member", at_least: 5 }, blocks: [{ part: "change_agreement", steps: [{ needed: "more_than_half", of: ["member"] }] }] } },
];
export const SAMPLE_PAGE: TeamPageOut = { title: "Garden Club", is_a: "a club", blocks: withSays(OWN), rest: rest(OWN), version: "v1", i_may_change: true, held: ["committee", "member"], made_at: "2026-10-12T09:30:00Z", signed_by: [] };

const missing = (blocks: Block[]): Looked["missing"] =>
  blocks.flatMap((block, at) => {
    if (block.step) {
      if (block.step.event === "") return [{ at, says: "Say what has to happen." }];
      if (block.step.people === 0) return [{ at, says: "Say how many people: 2 to 500." }];
      if (block.step.day === "") return [{ at, says: "Say the day it comes." }];
      if (block.step.event && !block.step.by?.length) return [{ at, says: "Say who confirms that it happened." }];
      const wrong = (block.step.blocks ?? []).find((one) => one.steps?.some((step) => step.of.length === 0));
      if (wrong) return [{ at, within: wrong.part, says: "Say who decides this." }];
      return changesNothing(block) ? [{ at, says: "Say what changes then." }] : [];
    }
    if (block.steps && block.steps.some((step) => step.of.length === 0)) return [{ at, says: "Say who decides this." }];
    if (block.part.startsWith("role.new_") && !block.name?.trim()) return [{ at, says: "Say what this role is called." }];
    if (block.powers?.every((one) => one.of.length === 0)) return [{ at, says: "Say who can do something in this app, or take it off the page." }];
    if (block.part !== "words") return [];
    const gaps = [...`${block.heading ?? ""} ${block.text ?? ""}`.matchAll(/\[([^\][]+)\]/g)].map((found) => found[1]);
    return !block.text?.trim() ? [{ at, says: "Nothing is written here yet." }] : gaps.length > 0 ? [{ at, says: `\u201c${gaps[0]}\u201d is still to be filled in.` }] : [];
  });

/** What the Vault would answer, near enough to look at. */
export function sampleAnswer(command: string, args: Record<string, unknown>): unknown {
  const blocks = (args.blocks ?? []) as Block[];
  if (command === "team_page_templates") return SAMPLE_TEMPLATES;
  if (command === "team_page") return SAMPLE_PAGE;
  if (command === "agreement_print") return window.print();
  if (command === "team_page_look") return { says: withSays(blocks).map((block) => block.says), short: withSays(blocks).map((block) => block.short ?? null), then: withSays(blocks).map((block) => block.then ?? null), rest: rest(blocks), missing: missing(blocks), mine: args.team ? [] : blocks.flatMap((block, at) => (blocks.find((one) => one.part === "change_agreement")?.steps?.some((step) => `role.${step.of[0]}` === block.part) ? [at] : [])) } satisfies Looked;
  if (command === "team_page_preview") {
    const base = pageOf(SAMPLE_PAGE);
    const now = withSays(blocks);
    const line = (block?: BlockOut) => block?.says.map((one) => one.says).join(" ") || null;
    const rules: PartChange[] = [...new Set([...base.blocks, ...now].filter((block) => block.part !== "words").map((block) => block.part))].map((part) => ({ part, before: line(base.blocks.find((block) => block.part === part)), now: line(now.find((block) => block.part === part)) })).filter((one) => one.before !== one.now);
    const was = base.blocks.filter((block) => block.part === "words");
    const words = now.filter((block) => block.part === "words").flatMap((block, at) => {
      const before = was[at];
      return before && before.text === block.text && before.heading === block.heading ? [] : [{ before: before ? { heading: before.heading ?? null, text: before.text ?? "" } : null, now: { heading: block.heading ?? null, text: block.text ?? "" }, after: null }];
    });
    return { missing: [], parts: rules.map((one) => one.part), rules, changed: { now: [], before: [], takes_over: null, words, unreadable: false }, takes: "It takes 2 signatures, yours among them.", seen: String(pageChanges(base, pageOf({ ...SAMPLE_PAGE, blocks: now })).length) };
  }
  throw new Error("Not in the example pages.");
}
