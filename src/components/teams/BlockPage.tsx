/**
 * How a team works, as a page of blocks: the one page a new team is made
 * on, a team is read on, and a change is written on. Every rule on it is
 * said by the Vault, from the whole page as it is now; "And the rest" says
 * what holds where the page has no block for it, so nothing is unsaid.
 *
 * Put the buttons of the page inside: they stand in the card beside it.
 */
import { $, component$, Slot, useSignal, useVisibleTask$, type QRL, type Signal } from "@builder.io/qwik";
import { BlockFields, type Person } from "~/components/teams/BlockFields";
import { Holders } from "~/components/teams/Holders";
import { TeamDiagram } from "~/components/teams/TeamDiagram";
import { WordsPart } from "~/components/teams/TeamWords";
import { AddRow, DragName, dragged, DropLine, focusBlock, focusOpen, GRIP, Line, PENCIL, ROUND, SIDE, ToFill, toTop, TRASH, useBlockDrag, WORDS, WordsOnly } from "~/components/ui/Blocks";
import { Button } from "~/components/ui/Button";
import { Card, SectionLabel } from "~/components/ui/Card";
import { Field } from "~/components/ui/Field";
import { Tabs } from "~/components/ui/Tabs";
import { movedTo } from "~/lib/builder";
import type { Spot } from "~/lib/team-diagram";
import { askPage } from "~/lib/team-page-ask";
import { asBefore, canPutBack, closeInside, insideAsked, insideOf, isFixed, landsAt, lookedInside, MAX_LATER, newStep, pageAt, putBack, STEP_KINDS, stepChanges, stepInShort } from "~/lib/team-steps";
import {
  addedBlock,
  blockTitle,
  decisionLine,
  isApp,
  liftedBlock,
  lookedAt,
  openTitle,
  palette,
  readyLeft,
  restRows,
  restSays,
  roleKey,
  sentBlocks,
  shownSays,
  nowBlocks,
  stays,
  stepsLast,
  stepTitle,
  stillMissing,
  withGaps,
  withNewRole,
  withoutRole,
  type Block,
  type BlockOut,
  type Looked,
  type PageStore,
  type Placed,
  type Words,
} from "~/lib/team-page";

export const LEGEND = "Flowsta Vault holds everyone to these. Blocks marked Words only are promises people sign.";
/** How long a pause in typing is, before the page is read again. */
const PAUSE_MS = 250;

const CLOCK = "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 7v5l3 2";
const BACK = "M9 14L4 9l5-5M4 9h10a6 6 0 0 1 0 12h-3";

const COLUMNS = "grid grid-cols-[30px_minmax(0,1fr)_92px] gap-x-2 max-sm:grid-cols-[22px_minmax(0,1fr)_92px] max-sm:gap-x-1.5";
const BODY = "col-span-2 col-start-2 flex min-w-0 flex-col max-sm:col-span-3 max-sm:col-start-1";

/** A text with its places to fill in marked. `rule`: a rule's own sentence, where only whom it is still to ask for is one. */
const Gaps = component$<{ text: string; rule?: boolean }>(({ text, rule }) => (
  <>
    {(rule && !text.includes("[whom?]") ? [{ text, gap: false }] : withGaps(text)).map((piece, n) =>
      piece.gap ? (
        <mark key={n} class="rounded-[6px] bg-selected px-1.5 text-fg">
          {piece.text}
        </mark>
      ) : (
        <span key={n}>{piece.text}</span>
      ),
    )}
  </>
));

/** In every line that says how many must hold a role before a step comes. */
const HOLD = " hold the role ";

/** A step while it is not open: who confirms it, what it changes, and what it waits for. */
const StepShort = component$<{ page: PageStore; block: BlockOut; /** How many are still missing is said under it. */ counted?: boolean; settled?: boolean; folded?: boolean }>(({ page, block, counted, settled, folded }) => {
  const { who, comes, parts, follow, words, waits } = stepInShort(page, block, settled);
  const nothing = parts.length + words.length === 0;
  return (
    <>
      {who && <p class="m-0 text-fg [overflow-wrap:anywhere]"><Gaps rule text={who} /></p>}
      <p class="m-0 text-fg-2">{nothing ? "Nothing changes yet" : comes}</p>
      {!folded &&
        parts.map((one, n) => (
          <div key={n} class="flex flex-col" data-testid="team-page-step-part">
            <b class="font-semibold text-fg [overflow-wrap:anywhere]">{one.title}</b>
            {one.lines.map((line, m) => (
              <span key={m} class="text-fg [overflow-wrap:anywhere]"><Gaps rule text={line} /></span>
            ))}
          </div>
        ))}
      {!folded && follow.length > 0 && <p class="m-0 text-fg-2">Because of that, {follow.length === 1 ? "this changes" : "these change"} too:</p>}
      {!folded &&
        follow.map((one, n) => (
          <div key={`f${n}`} class="flex flex-col" data-testid="team-page-step-follows">
            <b class="font-semibold text-fg [overflow-wrap:anywhere]">{one.title}</b>
            {one.lines.map((line, m) => (
              <span key={m} class="text-fg [overflow-wrap:anywhere]"><Gaps rule text={line} /></span>
            ))}
          </div>
        ))}
      {/* Words that come with a step are signed now: all of them are here. */}
      {!folded && words.map((one, n) => <WordsPart key={`w${n}`} part={{ heading: one.heading || null, text: one.text, step: null }} />)}
      {!folded && waits.filter((line) => !counted || !line.includes(HOLD)).map((line) => <p key={line} class="m-0 text-fg-2 [overflow-wrap:anywhere]">{line}</p>)}
    </>
  );
});

/** What a block says, while it is not open: in short, or all of it. `folded`: two lines at most. */
export const BlockBody = component$<{ block: BlockOut; blocks: Block[]; /** The page it is on: a step says what differs from it. */ on?: PageStore; counted?: boolean; all?: boolean; settled?: boolean; folded?: boolean }>(({ block, blocks, on, counted, all, settled, folded }) => {
  if (block.part === "words")
    return block.text?.trim() ? (
      <>
        <p class={`m-0 whitespace-pre-wrap text-fg [overflow-wrap:anywhere] ${folded ? "line-clamp-2" : ""}`}>
          <Gaps text={block.text} />
        </p>
        {/* Said again at the end: what stands above is the team's own words, however long it is. */}
        <span class="sr-only">End of words only.</span>
      </>
    ) : (
      <p class="m-0 text-fg-2">Nothing written yet</p>
    );
  if (block.step && on && !all) return <StepShort page={on} block={block} settled={settled} folded={folded} />;
  const says = shownSays(block, blocks, all, settled);
  const about = roleKey(block.part) !== null ? block.about?.trim() : "";
  return (
    <>
      {about && <p class="m-0 text-fg [overflow-wrap:anywhere]">{`\u201c${about}\u201d`}</p>}
      {(folded ? says.slice(0, 2) : says).map((line, n) => (
        <p key={n} class="m-0 text-fg [overflow-wrap:anywhere]">
          <Gaps rule text={line} />
        </p>
      ))}
      {/* Words that come with a step are signed now: all of them are here. */}
      {block.step && says.length > 0 && (block.step.words ?? []).filter((one) => one.text.trim()).map((one, n) => <WordsPart key={`w${n}`} part={{ heading: one.heading || null, text: one.text, step: block.part }} />)}
    </>
  );
});

const Heading = component$<{ block: Block; title: string; id?: string }>(({ block, title, id }) => (
  <h2 id={id} class="m-0 flex flex-wrap items-center gap-[9px] py-[9.5px] text-[18px] font-bold leading-[1.3] text-fg [overflow-wrap:anywhere]">
    {/* A place to fill in stands in one piece with the words around it. */}
    {block.part === "words" ? <span><Gaps text={title} /></span> : title}
    {block.part === "words" && <WordsOnly />}
  </h2>
));

/** What holds without a block of its own, and a way to change it. */
const Rest = component$<{ page: PageStore; can: boolean; all: Signal<boolean>; /** On the page of a step: what is for the whole agreement can't be changed there. */ fixed?: boolean; onLift$: (part: string) => void }>(({ page, can, all, fixed, onLift$ }) => {
  const { first, more } = restRows(page.rest);
  const rows = all.value ? [...first, ...more] : first;
  return (
    <section class="v-card flex flex-col rounded-3xl px-[clamp(20px,3.5vw,40px)] pb-3 pt-[18px] max-sm:px-[18px]" aria-label="And the rest" data-testid="team-page-rest">
      {first.length + more.length > 0 && (
        <>
          <SectionLabel class="!text-[19px]">And the rest</SectionLabel>
          <p class="mb-2 mt-1 text-[15.5px] text-fg-2">{can ? "What every team needs to have said. Change one and it becomes a block above." : "What every team needs to have said."}</p>
        </>
      )}
      {rows.map((block) => (
        <div key={block.part} tabIndex={-1} class="v-focus flex items-center gap-3.5 border-t border-inset-line py-[11px]" data-testid={`team-page-rest-${block.part}`}>
          <div class="flex min-w-0 flex-1 flex-col">
            <b class="text-[16px] font-semibold text-fg">{blockTitle(block, page.blocks, page.is_a)}</b>
            {restSays(block, page.blocks, all.value).map((line, n) => (
              <span key={n} class="text-[15.5px] text-fg-2 [overflow-wrap:anywhere]">
                <Gaps rule text={line} />
              </span>
            ))}
          </div>
          {can && !(fixed && isFixed(block)) && (
            <Button label={`Change: ${blockTitle(block, page.blocks, page.is_a)}`} data-testid={`team-page-lift-${block.part}`} onClick$={() => onLift$(block.part)}>
              Change
            </Button>
          )}
        </div>
      ))}
      {/* Every sentence of every rule, in the blocks above too. */}
      <div class="border-t border-inset-line py-1 first:border-t-0">
        <Button kind="quiet" class="-ml-3" data-testid="team-page-rest-more" onClick$={() => (all.value = !all.value)}>
          {all.value ? "Show less" : "Show everything"}
        </Button>
      </div>
    </section>
  );
});

/** The page of a team, or the same as a diagram. */
export const PageViews = component$<{ view: Signal<number> }>(({ view }) => <Tabs items={["Page", "Diagram"]} active={view.value} label="How to see it" onPick$={(index) => (view.value = index)} data-testid="team-page-view" />);

/** Shows where something of the diagram stands on the page. */
const goTo = $((page: PageStore, spot: Spot) => {
  const at = page.blocks.findIndex((block) => block.key === spot.key);
  setTimeout(() => {
    const found = at < 0 ? document.querySelector<HTMLElement>(`[data-testid="team-page-rest-${spot.part}"]`) : document.querySelectorAll<HTMLElement>('[data-testid="team-page-block"]')[at];
    found?.scrollIntoView({ block: "center" });
    found?.focus({ preventScroll: true });
    // Pressed with a mouse, focus alone shows nothing.
    found?.classList.add("v-hit");
    setTimeout(() => found?.classList.remove("v-hit"), 1800);
  }, 80);
});

/** Where a step stands now, and what whoever is here can do about it. */
export interface StepNow {
  /** What it waits for, or that it has come. */
  lines: string[];
  /** They can say that it happened. */
  confirm: boolean;
  /** It happened, and they can write the version it asks for. */
  write: boolean;
}

/** A team's page as it is, to read. */
export const ReadPage = component$<{
  page: PageStore;
  people?: Person[];
  view?: Signal<number>;
  /** By the step's part. */
  steps?: Record<string, StepNow>;
  busy?: boolean;
  onHappened$?: QRL<(part: string) => void>;
  onWrite$?: QRL<(part: string) => void>;
  /** The step whose page is shown in place of this one, for whoever shows something above it. */
  then?: Signal<string | null>;
}>(({ page, people = [], view, steps = {}, busy = false, onHappened$, onWrite$, then: shown }) => {
  const all = useSignal(false);
  const held = useSignal<string | null>(null);
  const then = shown ?? held;
  /** That page, or the same as a diagram. */
  const thenView = useSignal(0);
  /** The step someone is about to say happened. */
  const sure = useSignal<string | null>(null);
  const later = page.blocks.filter((block) => block.step);
  const at = later.findIndex((block) => block.part === then.value) + 1;
  if (at > 0)
    return (
      <div tabIndex={-1} class="flex min-w-0 flex-col gap-4 outline-none" data-testid="team-page-then">
        <StepHead
          page={page}
          part={later[at - 1].part}
          onBack$={() => {
            const block = page.blocks.findIndex((one) => one.part === then.value);
            then.value = null;
            return focusBlock(block);
          }}
        />
        <PageViews view={thenView} />
        <ReadPage page={pageAt(page, at)} people={people} view={thenView} />
      </div>
    );
  if (view?.value === 1)
    return (
      <div tabIndex={-1} class="outline-none" data-testid="team-page-read">
        <TeamDiagram
          page={page}
          people={people}
          onGo$={(spot) => {
            view.value = 0;
            return goTo(page, spot);
          }}
        />
      </div>
    );
  return (
  <div tabIndex={-1} class="flex min-w-0 flex-col gap-5 outline-none" data-testid="team-page-read">
    <section aria-label="How it works" class="v-card flex min-w-0 flex-col rounded-3xl px-[clamp(20px,3.5vw,40px)] pb-3 pt-1 max-sm:px-[18px]">
      <p class="m-0 border-b border-inset-line pb-3.5 pt-3 text-[14.5px] text-fg-2">{LEGEND}</p>
      {page.blocks.map((block, i) => (
        <div key={block.key} tabIndex={-1} data-block-at={i} class={["v-focus focus:rounded-[14px] grid grid-cols-[30px_minmax(0,1fr)] gap-x-2 py-[9px] max-sm:grid-cols-[22px_minmax(0,1fr)] max-sm:gap-x-1.5", i > 0 && "border-t border-inset-line"]} data-testid="team-page-block" data-part={block.part}>
          <span class="font-semibold tabular-nums leading-[44px] text-fg-2">{i + 1}</span>
          <Heading block={block} title={blockTitle(block, page.blocks, page.is_a)} />
          <div class="col-start-2 flex min-w-0 max-w-[66ch] flex-col gap-1.5 pb-1.5 text-[16.5px] leading-[1.55] max-sm:col-span-2 max-sm:col-start-1">
            <BlockBody block={block} blocks={page.blocks} on={page} counted={(steps[block.part]?.lines ?? []).some((line) => line.includes(HOLD))} all={all.value} />
            {roleKey(block.part) !== null && <Holders role={roleKey(block.part)!} people={people} />}
            {block.step && (
              <div class="flex flex-col gap-2.5 pt-1" data-testid="team-page-step">
                {(steps[block.part]?.lines ?? []).map((line) => (
                  <p key={line} class="m-0 text-[15.5px] text-fg-2 [overflow-wrap:anywhere]" data-testid="team-page-step-line">
                    {line}
                  </p>
                ))}
                {sure.value === block.part && steps[block.part]?.confirm && (
                  <div role="group" tabIndex={-1} aria-label="Has it happened?" class="v-focus flex flex-col gap-2.5 rounded-2xl bg-inset px-4 py-3" data-testid="team-page-step-sure">
                    <p class="m-0 text-fg [overflow-wrap:anywhere]">{block.step.asks ? "You sign that it has happened. Those who change the agreement are asked to make the change then." : `You sign that it has happened. ${String(block.step.needed ?? 1) === "1" && !block.step.first ? "That is enough: the rules change" : "Once enough have, the rules change"}, and this can't be taken back.`}</p>
                    <div class="flex flex-wrap gap-2.5">
                      <Button kind="primary" disabled={busy} data-testid="team-page-step-yes" onClick$={async () => {
                        sure.value = null;
                        await onHappened$?.(block.part);
                        return focusBlock(i);
                      }}>
                        Yes, it has happened
                      </Button>
                      <Button data-testid="team-page-step-no" onClick$={() => {
                        sure.value = null;
                        return focusBlock(i);
                      }}>
                        Not yet
                      </Button>
                    </div>
                  </div>
                )}
                <div class="-ml-3 flex flex-wrap gap-x-1 gap-y-2">
                  <Button
                    kind="quiet"
                    data-testid="team-page-step-see"
                    onClick$={() => {
                      [then.value, thenView.value] = [block.part, 0];
                      return focusOpen("team-page-then");
                    }}
                  >
                    See how it works then
                  </Button>
                  {steps[block.part]?.confirm && sure.value !== block.part && (
                    <Button kind="quiet" disabled={busy} data-testid="team-page-step-happened" onClick$={() => {
                      sure.value = block.part;
                      return focusOpen("team-page-step-sure");
                    }}>
                      It has happened
                    </Button>
                  )}
                  {steps[block.part]?.write && (
                    <Button kind="primary" disabled={busy} data-testid="team-page-step-write" onClick$={async () => void (await onWrite$?.(block.part))}>
                      See what would change
                    </Button>
                  )}
                </div>
              </div>
            )}
          </div>
        </div>
      ))}
    </section>
    <Rest page={page} can={false} all={all} onLift$={() => {}} />
  </div>
  );
});

/** Over the page of a step: when it comes, and the way back. */
const StepHead = component$<{ page: PageStore; part: string; onBack$: QRL<() => unknown> }>(({ page, part, onBack$ }) => (
  <div class="flex flex-col gap-1">
    <div>
      <button type="button" data-testid="team-page-then-back" class="v-focus -ml-2 flex min-h-11 max-w-full items-center gap-1 rounded-full px-2 text-left text-[15.5px] font-medium text-fg-2 hover:text-fg [overflow-wrap:anywhere]" onClick$={async () => void (await onBack$())}>
        <Line d="M15 5l-7 7 7 7" />
        {page.title.trim() || "Back"}
      </button>
    </div>
    <h2 class="m-0 text-[24px] font-bold leading-[1.3] text-fg [overflow-wrap:anywhere]">{stepTitle(page.blocks.find((block) => block.part === part)?.step ?? {})}</h2>
    <p class="m-0 text-[15.5px] text-fg-2 [overflow-wrap:anywhere]">{`How ${page.title.trim() || "the team"} works from then on`}</p>
  </div>
));

/** A team's page while it is written. */
export const BlockPage = component$<{
  page: PageStore;
  /** The team it is the page of. None for one being started. */
  team: string | null;
  /** The roles that stay: someone holds them. */
  held?: string[];
  /** Words that are ready to add. */
  ready?: Words[];
  /** Who can be named for something: the people in the team. */
  people?: Person[];
  /** Everyone who holds a role, those nobody names for anything too. */
  everyone?: Person[];
  /** The block that is open, by its key. */
  open: Signal<number | null>;
  /** Where the team's name is typed, by its test id, for a page that needs one still. */
  nameAt?: string;
  /** This is the page of a step: the page that step is on. */
  of?: PageStore;
}>(({ page, team, held = [], ready = [], people = [], everyone = people, open, nameAt, of }) => {
  const tab = useSignal(0);
  const all = useSignal(false);

  const view = useSignal(0);

  const openBlock = $((key: number) => {
    [open.value, view.value] = [key, 0];
    return focusOpen("team-page-open");
  });
  /** Puts a block in at a place, or at the end, and opens it. */
  const put = $((block: Omit<Placed, "key"> | null, at: number | null) => {
    if (!block) return;
    const placed: Placed = { ...block, key: page.next++ };
    const role = roleKey(block.part);
    if (role !== null) withNewRole(page.blocks, role);
    const index = at === null || at > page.blocks.length ? page.blocks.length : at;
    page.blocks = stepsLast([...page.blocks.slice(0, index), placed, ...page.blocks.slice(index)]);
    // What it says is read by the Vault; until then it does not stand in both places.
    page.rest = page.rest.filter((one) => one.part !== block.part);
    return openBlock(placed.key);
  });
  /** Pressed: after the block that is open, or at the end. Dragged: where it was let go. */
  const add = $((what: string, at?: number | null) => {
    const opened = page.blocks.findIndex((block) => block.key === open.value);
    if (what.startsWith("later:")) return put(newStep(what.slice(6), page.blocks), at ?? null);
    return put(addedBlock(what, page, ready), at !== undefined ? at : opened < 0 ? null : opened + 1);
  });
  const lift = $((part: string) => put(liftedBlock(part, page), null));
  const takeOut = $((key: number) => {
    const at = page.blocks.findIndex((block) => block.key === key);
    const gone = page.blocks[at];
    if (!gone) return;
    open.value = null;
    page.blocks = page.blocks.filter((block) => block.key !== key);
    const role = roleKey(gone.part);
    if (role !== null) withoutRole(page.blocks, role);
    return focusBlock(at);
  });

  const dragging = useBlockDrag({
    onAdd$: add,
    onMove$: $((from, to) => {
      open.value = null;
      page.blocks = stepsLast(movedTo(page.blocks, from, to === null ? page.blocks.length : to));
    }),
    onOpen$: $((at) => {
      if (page.blocks[at]) return openBlock(page.blocks[at].key);
    }),
  });

  /** Opens the page of a step in place of this one. */
  const into = $((part: string) => {
    open.value = null;
    page.inside = insideOf(page, part);
    return toTop();
  });
  /** Back to the page the step is on, with what was changed in it. */
  const out = $(() => {
    if (!of) return;
    open.value = closeInside(of);
    return focusOpen("team-page-open");
  });

  // The Vault reads the whole page again after every change, once the
  // typing pauses. Only the answer to the newest page counts.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track }) => {
    const now = track(() => (!of ? JSON.stringify({ title: page.title, isA: page.is_a, blocks: sentBlocks(page.blocks) }) : of.inside ? JSON.stringify(insideAsked(of, of.inside.part, of.inside)) : null));
    if (now === null) return;
    const read = page as PageStore & { read?: string };
    // A team's page was read by the Vault as it was given.
    if (read.read === undefined && team !== null) read.read = now;
    if (read.read === now) return;
    read.read = now;
    if (of?.inside && stepChanges(of.inside).length === 0) return asBefore(of.inside);
    page.settled = false;
    const keys = page.blocks.map((block) => block.key);
    setTimeout(async () => {
      if (read.read !== now) return;
      const asked = JSON.parse(now) as { title: string; isA: string | null; blocks: Block[] };
      const looked = await askPage<Looked>("team_page_look", { team, ...asked }).catch((e) => String(e));
      if (read.read !== now) return;
      if (typeof looked === "string") page.missing = [{ key: null, says: looked }];
      else if (!of) lookedAt(page, looked, keys);
      else if (of.inside) lookedInside(of, of.inside, looked, asked.blocks);
      page.settled = true;
    }, PAUSE_MS);
  });

  const from = page.inside;
  if (from)
    return (
      <div class="flex min-w-0 flex-col gap-4">
        <BlockPage key={`step-${from.part}`} page={from.page} of={page} team={team} ready={ready} people={people} everyone={everyone} open={open} />
        {/* Kept in place while it is not shown: left out, a dead copy of it stays behind for good. */}
        <div hidden>
          <Slot />
        </div>
      </div>
    );
  if (of && !of.inside) return null;
  const inside = of?.inside ?? null;
  const changes = inside ? stepChanges(inside) : [];
  const later = page.blocks.filter((block) => block.step).length;
  const drag = dragging.value;
  const line = drag?.moved ? landsAt(page.blocks, drag.over, drag.from !== undefined ? !!page.blocks[drag.from]?.step : !!drag.adds?.startsWith("later:")) : -1;
  const folded = !!drag?.moved && drag.from === undefined;
  const missing = stillMissing(page);
  const words = readyLeft(ready, page.blocks);
  const unnamed = !!nameAt && !page.title.trim();
  const toFill = missing.length + (unnamed ? 1 : 0);

  return (
    <>
    {of && inside && <StepHead page={of} part={inside.part} onBack$={out} />}
    <div class="v-read" data-testid={inside ? "team-page-inside" : "team-page-edit"} data-settled={page.settled ? "yes" : "no"}>
      <div class="flex min-w-0 flex-col gap-5">
        {/* A team being started has its name over the whole page. */}
        {team !== null && !inside && (
          <section aria-label="What it is called" class="v-card grid min-w-0 gap-4 rounded-3xl px-[clamp(20px,3.5vw,40px)] py-5 min-[700px]:grid-cols-2 max-sm:px-[18px]">
            <Field
              label="Name"
              value={page.title}
              data-testid="team-page-name"
              onInput$={(value) => {
                page.title = value;
              }}
            />
            <Field
              label="What it is (optional)"
              value={page.is_a ?? ""}
              placeholder="a club"
              data-testid="team-page-is"
              onInput$={(value) => {
                page.is_a = value.trim() ? value : null;
              }}
            />
          </section>
        )}
        <PageViews view={view} />
        {view.value === 1 && (
          <TeamDiagram
            page={page}
            people={everyone}
            onGo$={(spot) => {
              if (spot.key !== null) return openBlock(spot.key);
              view.value = 0;
              return goTo(page, spot);
            }}
          />
        )}
        <section aria-label="How it works" class={["v-card flex min-w-0 flex-col rounded-3xl px-[clamp(20px,3.5vw,40px)] pb-3 pt-1 max-sm:px-[18px]", view.value === 1 && "hidden"]}>
          <p class="m-0 border-b border-inset-line pb-3.5 pt-3 text-[14.5px] text-fg-2">{LEGEND}</p>
          <div class="flex flex-col" data-drop-end>
            {page.blocks.map((block, i) => {
              const is = open.value === block.key && !folded;
              const title = blockTitle(block, page.blocks, page.is_a);
              const label = `${i + 1}. ${title}${block.part === "words" ? ", words only" : ""}`;
              return (
                <div
                  key={block.key}
                  data-drop-at={i}
                  data-testid="team-page-block"
                  data-part={block.part}
                  class={["flex flex-col", i > 0 && !is && open.value !== page.blocks[i - 1].key && "border-t border-inset-line", drag?.moved && drag.from === i && "opacity-50"]}
                >
                  {line === i && <DropLine testid="team-page-drop-line" />}
                  {is ? (
                    <div role="group" tabIndex={-1} aria-labelledby={`team-block-${block.key}`} class={`v-focus scroll-my-5 my-1.5 -mx-[clamp(8px,1.5vw,18px)] rounded-[22px] bg-open px-[clamp(8px,1.5vw,18px)] pb-5 pt-3 shadow-[inset_0_0_0_1px_var(--v-control-line)] ${COLUMNS}`} data-testid="team-page-open">
                      <span class="font-semibold tabular-nums leading-[44px] text-fg-2">{i + 1}</span>
                      <Heading id={`team-block-${block.key}`} block={block} title={openTitle(block, page.blocks, page.is_a)} />
                      <div class="-mr-2.5 flex justify-end">
                        {inside && canPutBack(inside, block) && (
                          <button
                            type="button"
                            title="Put it back as it was"
                            aria-label={`Put this block back as it was: ${title}`}
                            class={`v-focus ${ROUND}`}
                            onClick$={() => {
                              open.value = null;
                              if (of?.inside) putBack(of.inside, block.key);
                              return focusBlock(i);
                            }}
                            data-testid="team-page-put-back"
                          >
                            <Line d={BACK} />
                          </button>
                        )}
                        {(inside ? block.part === "words" || isApp(block) || !inside.before.blocks.some((was) => was.part === block.part) : !stays(block, page.blocks, held)) && (
                          <button type="button" title="Remove" aria-label={`Remove this block: ${title}`} class={`v-focus ${ROUND}`} onClick$={() => takeOut(block.key)} data-testid="team-page-remove">
                            <Line d={TRASH} />
                          </button>
                        )}
                        {!inside && (
                          <span class={`v-focus cursor-grab touch-none select-none ${ROUND}`} title="Drag to move" tabIndex={0} role="button" aria-label={`Move this block: ${label}. Arrow up or arrow down.`} data-testid="team-page-handle" data-move-block={i} data-block-name={title}>
                            <Line d={GRIP} />
                          </span>
                        )}
                      </div>
                      <div class={`gap-4 text-[16px] leading-[1.5] ${BODY}`} data-open-fields>
                        {block.steps && (
                          <p class="m-0 text-[17px] font-medium text-fg [overflow-wrap:anywhere]" data-testid="team-page-says">
                            <Gaps rule text={decisionLine(block, page.blocks, page.settled)} />
                          </p>
                        )}
                        <BlockFields key={`${block.key}-${block.part}`} page={page} block={block} people={people} testid="team-block" stays={inside?.before.blocks.some((was) => was.part === block.part)} onInside$={() => into(block.part)} />
                        {missing
                          .filter((one) => one.key === block.key)
                          .map((one) => (
                            <p key={one.says} role="status" class="m-0 text-[15px] font-medium text-warn" data-testid="team-page-wrong">
                              {one.says}
                            </p>
                          ))}
                        <div class="flex justify-end">
                          <Button kind="primary" class="px-6" onClick$={() => {
                              open.value = null;
                              return focusBlock(i);
                            }} data-testid="team-page-done">
                            Done
                          </Button>
                        </div>
                      </div>
                    </div>
                  ) : inside && isFixed(block) ? (
                    <div tabIndex={-1} class={`v-focus rounded-[18px] py-[9px] ${COLUMNS}`} data-testid="team-page-fixed" data-block-at={i}>
                      <span class="font-semibold tabular-nums leading-[44px] text-fg-2">{i + 1}</span>
                      <Heading block={block} title={title} />
                      <div class={`max-w-[66ch] gap-1.5 pb-1.5 text-[16.5px] leading-[1.55] ${BODY}`}>
                        <BlockBody block={block} blocks={page.blocks} all={all.value} settled={page.settled} />
                        <Holders role={roleKey(block.part) ?? ""} people={everyone} />
                      </div>
                    </div>
                  ) : (
                    <div
                      role="button"
                      tabIndex={0}
                      aria-label={`${label}. Press to change it.${inside ? "" : " Arrow up or arrow down moves it."}`}
                      aria-describedby={`team-block-says-${block.key}`}
                      class={`v-focus relative isolate cursor-pointer select-none ${inside ? "" : "touch-none"} rounded-[18px] py-[9px] before:absolute before:-inset-x-3.5 before:inset-y-1 before:-z-10 before:rounded-[18px] hover:before:bg-hover ${COLUMNS}`}
                      data-testid="team-page-closed"
                      data-move-block={inside ? undefined : i}
                      data-block-at={inside ? i : undefined}
                      data-block-name={title}
                      onClick$={() => {
                        // A press with the mouse is read from the pointer; this is the key and the driver's click.
                        if (Date.now() - dragged.at > 400) return openBlock(block.key);
                      }}
                      onKeyDown$={(event) => {
                        if (event.key === "Enter" || event.key === " ") return openBlock(block.key);
                      }}
                    >
                      <span class="font-semibold tabular-nums leading-[44px] text-fg-2">{i + 1}</span>
                      <Heading block={block} title={title} />
                      <span class="-mr-2.5 flex justify-end" aria-hidden="true">
                        <span class={ROUND} title="Edit">
                          <Line d={PENCIL} />
                        </span>
                        {!inside && (
                          <span class={`cursor-grab ${ROUND}`} title="Drag to move">
                            <Line d={GRIP} />
                          </span>
                        )}
                      </span>
                      <div id={`team-block-says-${block.key}`} class={`max-w-[66ch] gap-1.5 pb-1.5 text-[16.5px] leading-[1.55] ${BODY}`}>
                        <BlockBody block={block} blocks={page.blocks} on={page} all={all.value} settled={page.settled} folded={folded && open.value === block.key} />
                        {roleKey(block.part) !== null && <Holders role={roleKey(block.part)!} people={everyone} />}
                      </div>
                    </div>
                  )}
                </div>
              );
            })}
            {line === null && page.blocks.length > 0 && <DropLine testid="team-page-drop-line" />}
          </div>
        </section>
        {view.value === 0 && <Rest page={page} can all={all} fixed={!!inside} onLift$={lift} />}
      </div>

      <div class="v-read-side flex min-w-0 flex-col gap-4">
        <Card class={SIDE} data-testid="team-page-card">
          <SectionLabel>Add a block</SectionLabel>
          <Tabs items={inside ? ["Rules", "Words"] : ["Rules", "Words", "Later"]} active={tab.value} label="Kind of block" onPick$={(index) => (tab.value = index)} data-testid="team-page-tabs" />
          <div class="-mx-2.5 flex flex-col gap-0.5">
            {tab.value === 0 ? (
              palette(page.blocks).filter((one) => !inside || (one.what !== "role" && one.what !== "another_look")).map((one) => <AddRow key={one.what} {...one} testid={`team-page-add-${one.what}`} onPress$={(what) => add(what)} />)
) : tab.value === 2 ? (
              later >= MAX_LATER ? (
                <p class="m-0 px-2.5 text-[15.5px] text-fg-2">Eight is the most.</p>
              ) : (
                STEP_KINDS.map((one) => <AddRow key={one.kind} what={`later:${one.kind}`} name={one.name} about={one.confirmed ? "People you name confirm it" : "It comes by itself"} line={CLOCK} testid={`team-page-add-later-${one.kind}`} onPress$={(what) => add(what)} />)
              )
            ) : (
              <>
                <AddRow key="words" what="words" name="Words" about="Anything in your own words" line={WORDS} testid="team-page-add-words" onPress$={(what) => add(what)} />
                {words.length > 0 && <h3 class="m-0 px-2.5 pb-1 pt-3 text-[15px] font-semibold text-fg">Ready to use</h3>}
                {words.map((one) => (
                  <AddRow key={one.what} what={one.what} name={one.heading} about={one.about} line={WORDS} testid={`team-page-add-${one.what}`} onPress$={(what) => add(what)} />
                ))}
              </>
            )}
          </div>
          {toFill > 0 && (
            <div class="flex flex-col gap-1 border-t border-inset-line pt-3.5" role="group" aria-label="Still to fill in" data-testid="team-page-missing">
              <span class="text-[15px] font-semibold text-fg">Still to fill in</span>
              {unnamed && (
                <ToFill testid="team-page-missing-one" onOpen$={() => document.querySelector<HTMLElement>(`[data-testid="${nameAt}"]`)?.focus()}>
                  Its name
                </ToFill>
              )}
              {missing.slice(0, unnamed ? 2 : 3).map((one) => {
                const block = page.blocks.find((have) => have.key === one.key);
                return block ? (
                  <ToFill key={`${one.key}${one.says}`} testid="team-page-missing-one" onOpen$={() => openBlock(block.key)}>
                    {`${blockTitle(block, page.blocks, page.is_a)}: ${one.says}`}
                  </ToFill>
                ) : (
                  <ToFill key={one.says} testid="team-page-missing-one">
                    {one.says}
                  </ToFill>
                );
              })}
              {toFill > 3 && <small class="text-sm text-fg-2">and {toFill - 3} more</small>}
            </div>
          )}
          {inside && (
            <div class="flex flex-col gap-3 border-t border-inset-line pt-3.5" data-testid="team-page-inside-count">
              <b class="text-[15px] font-semibold text-fg">{changes.length === 0 ? "Nothing changes yet" : changes.length === 1 ? "1 block changes then" : `${changes.length} blocks change then`}</b>
              {changes.slice(0, 4).map((one, n) => (
                <span key={n} class="text-[14.5px] text-fg-2 [overflow-wrap:anywhere]">
                  {one.title}
                </span>
              ))}
              <Button kind="primary" size={50} data-testid="team-page-inside-done" onClick$={out}>
                Done
              </Button>
            </div>
          )}
          <Slot />
        </Card>
      </div>
      <DragName drag={drag} />
    </div>
    </>
  );
});
