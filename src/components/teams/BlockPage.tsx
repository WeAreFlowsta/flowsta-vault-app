/**
 * How a team works, as a page of blocks: the one page a new team is made
 * on, a team is read on, and a change is written on. Every rule on it is
 * said by the Vault, from the whole page as it is now; "And the rest" says
 * what holds where the page has no block for it, so nothing is unsaid.
 *
 * Put the buttons of the page inside: they stand in the card beside it.
 */
import { $, component$, Slot, useSignal, useVisibleTask$, type Signal } from "@builder.io/qwik";
import { BlockFields, type Person } from "~/components/teams/BlockFields";
import { Holders } from "~/components/teams/Holders";
import { TeamDiagram } from "~/components/teams/TeamDiagram";
import { AddRow, DragName, dragged, DropLine, focusBlock, focusOpen, GRIP, Line, PENCIL, ROUND, SIDE, ToFill, TRASH, useBlockDrag, WORDS, WordsOnly } from "~/components/ui/Blocks";
import { Button } from "~/components/ui/Button";
import { Card, SectionLabel } from "~/components/ui/Card";
import { Field } from "~/components/ui/Field";
import { Tabs } from "~/components/ui/Tabs";
import { movedTo } from "~/lib/builder";
import type { Spot } from "~/lib/team-diagram";
import { askPage } from "~/lib/team-page-ask";
import {
  addedBlock,
  blockTitle,
  decisionLine,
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
  stays,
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

/** What a block says, while it is not open: in short, or all of it. `folded`: two lines at most. */
export const BlockBody = component$<{ block: BlockOut; blocks: Block[]; all?: boolean; settled?: boolean; folded?: boolean }>(({ block, blocks, all, settled, folded }) => {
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
const Rest = component$<{ page: PageStore; can: boolean; all: Signal<boolean>; onLift$: (part: string) => void }>(({ page, can, all, onLift$ }) => {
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
          {can && (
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

/** A team's page as it is, to read. */
export const ReadPage = component$<{ page: PageStore; people?: Person[]; view?: Signal<number> }>(({ page, people = [], view }) => {
  const all = useSignal(false);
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
        <div key={block.key} tabIndex={-1} class={["v-focus focus:rounded-[14px] grid grid-cols-[30px_minmax(0,1fr)] gap-x-2 py-[9px] max-sm:grid-cols-[22px_minmax(0,1fr)] max-sm:gap-x-1.5", i > 0 && "border-t border-inset-line"]} data-testid="team-page-block" data-part={block.part}>
          <span class="font-semibold tabular-nums leading-[44px] text-fg-2">{i + 1}</span>
          <Heading block={block} title={blockTitle(block, page.blocks, page.is_a)} />
          <div class="col-start-2 flex min-w-0 max-w-[66ch] flex-col gap-1.5 pb-1.5 text-[16.5px] leading-[1.55] max-sm:col-span-2 max-sm:col-start-1">
            <BlockBody block={block} blocks={page.blocks} all={all.value} />
            {roleKey(block.part) !== null && <Holders role={roleKey(block.part)!} people={people} />}
          </div>
        </div>
      ))}
    </section>
    <Rest page={page} can={false} all={all} onLift$={() => {}} />
  </div>
  );
});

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
}>(({ page, team, held = [], ready = [], people = [], everyone = people, open, nameAt }) => {
  const tab = useSignal(0);
  const all = useSignal(false);

  const view = useSignal(0);

  const openBlock = $((key: number) => {
    [open.value, view.value] = [key, 0];
    return focusOpen("team-page-open");
  });
  /** Puts a block in at a place, or at the end, and opens it. */
  const put = $((block: BlockOut | null, at: number | null) => {
    if (!block) return;
    const placed: Placed = { ...block, key: page.next++ };
    const role = roleKey(block.part);
    if (role !== null) withNewRole(page.blocks, role);
    const index = at === null || at > page.blocks.length ? page.blocks.length : at;
    page.blocks = [...page.blocks.slice(0, index), placed, ...page.blocks.slice(index)];
    // What it says is read by the Vault; until then it does not stand in both places.
    page.rest = page.rest.filter((one) => one.part !== block.part);
    return openBlock(placed.key);
  });
  /** Pressed: after the block that is open, or at the end. Dragged: where it was let go. */
  const add = $((what: string, at?: number | null) => {
    const opened = page.blocks.findIndex((block) => block.key === open.value);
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
      page.blocks = movedTo(page.blocks, from, to === null ? page.blocks.length : to);
    }),
    onOpen$: $((at) => {
      if (page.blocks[at]) return openBlock(page.blocks[at].key);
    }),
  });

  // The Vault reads the whole page again after every change, once the
  // typing pauses. Only the answer to the newest page counts.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track }) => {
    const now = track(() => JSON.stringify({ title: page.title, isA: page.is_a, blocks: sentBlocks(page.blocks) }));
    const read = page as PageStore & { read?: string };
    // A team's page was read by the Vault as it was given.
    if (read.read === undefined && team !== null) read.read = now;
    if (read.read === now) return;
    read.read = now;
    page.settled = false;
    const keys = page.blocks.map((block) => block.key);
    setTimeout(async () => {
      if (read.read !== now) return;
      const asked = JSON.parse(now) as { title: string; isA: string | null; blocks: Block[] };
      const looked = await askPage<Looked>("team_page_look", { team, ...asked }).catch((e) => String(e));
      if (read.read !== now) return;
      if (typeof looked === "string") page.missing = [{ key: null, says: looked }];
      else lookedAt(page, looked, keys);
      page.settled = true;
    }, PAUSE_MS);
  });

  const drag = dragging.value;
  const folded = !!drag?.moved && drag.from === undefined;
  const missing = stillMissing(page);
  const words = readyLeft(ready, page.blocks);
  const unnamed = !!nameAt && !page.title.trim();
  const toFill = missing.length + (unnamed ? 1 : 0);

  return (
    <div class="v-read" data-testid="team-page-edit" data-settled={page.settled ? "yes" : "no"}>
      <div class="flex min-w-0 flex-col gap-5">
        {/* A team being started has its name over the whole page. */}
        {team !== null && (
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
                  {drag?.moved && drag.over === i && <DropLine testid="team-page-drop-line" />}
                  {is ? (
                    <div role="group" tabIndex={-1} aria-labelledby={`team-block-${block.key}`} class={`v-focus scroll-my-5 my-1.5 -mx-[clamp(8px,1.5vw,18px)] rounded-[22px] bg-open px-[clamp(8px,1.5vw,18px)] pb-5 pt-3 shadow-[inset_0_0_0_1px_var(--v-control-line)] ${COLUMNS}`} data-testid="team-page-open">
                      <span class="font-semibold tabular-nums leading-[44px] text-fg-2">{i + 1}</span>
                      <Heading id={`team-block-${block.key}`} block={block} title={openTitle(block, page.blocks, page.is_a)} />
                      <div class="-mr-2.5 flex justify-end">
                        {!stays(block, page.blocks, held) && (
                          <button type="button" title="Remove" aria-label={`Remove this block: ${title}`} class={`v-focus ${ROUND}`} onClick$={() => takeOut(block.key)} data-testid="team-page-remove">
                            <Line d={TRASH} />
                          </button>
                        )}
                        <span class={`v-focus cursor-grab touch-none select-none ${ROUND}`} title="Drag to move" tabIndex={0} role="button" aria-label={`Move this block: ${label}. Arrow up or arrow down.`} data-testid="team-page-handle" data-move-block={i} data-block-name={title}>
                          <Line d={GRIP} />
                        </span>
                      </div>
                      <div class={`gap-4 text-[16px] leading-[1.5] ${BODY}`} data-open-fields>
                        {block.steps && (
                          <p class="m-0 text-[17px] font-medium text-fg [overflow-wrap:anywhere]" data-testid="team-page-says">
                            <Gaps rule text={decisionLine(block, page.blocks, page.settled)} />
                          </p>
                        )}
                        <BlockFields key={`${block.key}-${block.part}`} page={page} block={block} people={people} testid="team-block" />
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
                  ) : (
                    <div
                      role="button"
                      tabIndex={0}
                      aria-label={`${label}. Press to change it. Arrow up or arrow down moves it.`}
                      aria-describedby={`team-block-says-${block.key}`}
                      class={`v-focus relative isolate cursor-pointer touch-none select-none rounded-[18px] py-[9px] before:absolute before:-inset-x-3.5 before:inset-y-1 before:-z-10 before:rounded-[18px] hover:before:bg-hover ${COLUMNS}`}
                      data-testid="team-page-closed"
                      data-move-block={i}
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
                        <span class={`cursor-grab ${ROUND}`} title="Drag to move">
                          <Line d={GRIP} />
                        </span>
                      </span>
                      <div id={`team-block-says-${block.key}`} class={`max-w-[66ch] gap-1.5 pb-1.5 text-[16.5px] leading-[1.55] ${BODY}`}>
                        <BlockBody block={block} blocks={page.blocks} all={all.value} settled={page.settled} folded={folded && open.value === block.key} />
                        {roleKey(block.part) !== null && <Holders role={roleKey(block.part)!} people={everyone} />}
                      </div>
                    </div>
                  )}
                </div>
              );
            })}
            {drag?.moved && drag.over === null && page.blocks.length > 0 && <DropLine testid="team-page-drop-line" />}
          </div>
        </section>
        {view.value === 0 && <Rest page={page} can all={all} onLift$={lift} />}
      </div>

      <div class="v-read-side flex min-w-0 flex-col gap-4">
        <Card class={SIDE} data-testid="team-page-card">
          <SectionLabel>Add a block</SectionLabel>
          <Tabs items={["Rules", "Words"]} active={tab.value} label="Kind of block" onPick$={(index) => (tab.value = index)} data-testid="team-page-tabs" />
          <div class="-mx-2.5 flex flex-col gap-0.5">
            {tab.value === 0 ? (
              palette(page.blocks).map((one) => <AddRow key={one.what} {...one} testid={`team-page-add-${one.what}`} onPress$={(what) => add(what)} />)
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
          <Slot />
        </Card>
      </div>
      <DragName drag={drag} />
    </div>
  );
});
