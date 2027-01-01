/**
 * "How it works" of a team: its page of blocks, a change to it, and what
 * the change does before it is signed. Any number of edits are one new
 * version and one signature.
 */
import { $, component$, Slot, useSignal, useStore, useVisibleTask$, type QRL, type Signal } from "@builder.io/qwik";
import { type Person } from "~/components/teams/BlockFields";
import { BlockPage, ReadPage, WordsOnly } from "~/components/teams/BlockPage";
import { ChangedLines } from "~/components/teams/ChangeTeam";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, SectionLabel } from "~/components/ui/Card";
import { StillWorking } from "~/components/ui/StillWorking";
import { isWhole, pageChanges, pageOf, reviewParts, sentBlocks, unchanged, wordChanges, type Block, type PageStore, type PartChange, type TeamPageOut } from "~/lib/team-page";
import { askPage } from "~/lib/team-page-ask";
import { nameOf, type Changed } from "~/lib/teams";
import type { KnownPerson } from "~/lib/agreements";

/** What the Vault says a change does. */
export interface PageChanged {
  missing: { at: number | null; says: string }[];
  parts: string[];
  rules: PartChange[];
  changed: Changed | null;
  /** What this version takes, counted for it. */
  takes: string;
  seen: string;
}

/** What was looked over: the page as it was sent, and what the Vault said of it. What is signed is this. */
interface LookedOver {
  sent: { team: string; version: string; title: string; isA: string | null; blocks: Block[] };
  page: PageStore;
  change: PageChanged;
}

/** One text against the one before it: what is new is underlined, what is gone is struck out. */
const Against = component$<{ before: string | null; now: string | null }>(({ before, now }) => (
  <p class="m-0 whitespace-pre-wrap [overflow-wrap:anywhere]">
    {wordChanges(before ?? "", now ?? "").map((one, n) =>
      one.change === "added" ? (
        <ins key={n} class="rounded-[4px] bg-selected font-medium text-fg underline decoration-2 underline-offset-[3px]">
          <span class="sr-only">New: </span>
          {one.text}
        </ins>
      ) : one.change === "removed" ? (
        <del key={n} class="text-fg-2 line-through decoration-2">
          <span class="sr-only">Before: </span>
          {one.text}
        </del>
      ) : (
        <span key={n}>{one.text}</span>
      ),
    )}
  </p>
));

/** What a change does, part by part, and the signature under it. */
const LookOver = component$<{
  base: PageStore;
  page: PageStore;
  change: PageChanged;
  me: string;
  known: KnownPerson[];
  busy: boolean;
  /** The agreement is another one by now: this can't be signed. */
  moved: boolean;
  onBack$: QRL<() => void>;
  onSign$: QRL<() => void>;
}>(({ base, page, change, me, known, busy, moved, onBack$, onSign$ }) => {
  const changed = change.changed;
  const parts = reviewParts(base, page, change.rules, changed);
  const same = unchanged(base, page, parts);
  const name = (who: string | null | undefined) => (who ? nameOf(who, me, known) : null);
  return (
    <div class="v-read" data-testid="team-page-review">
      <section class="v-card flex min-w-0 flex-col rounded-3xl px-[clamp(20px,3.5vw,40px)] pb-3 pt-1 max-sm:px-[18px]" aria-label="What you change">
        <h2 class="m-0 border-b border-inset-line pb-3.5 pt-3 text-[14.5px] font-normal text-fg-2">What you change</h2>
        {parts.map((part, i) => (
          <div key={part.id} class="contents">
          {part.follows && !parts[i - 1]?.follows && (
            <div class={["pb-1 pt-4", i > 0 && "border-t border-inset-line"]} data-testid="team-page-follows">
              <b class="text-[17px] font-semibold text-fg">{i > 0 ? "This changes with it" : "This changes"}</b>
            </div>
          )}
          <div class={["flex flex-col gap-1.5 py-[9px]", i > 0 && part.follows === parts[i - 1].follows && "border-t border-inset-line"]} data-testid="team-page-review-part" data-part={part.id}>
            <div class="flex flex-wrap items-center justify-between gap-x-3">
              <h3 class="m-0 flex flex-wrap items-center gap-[9px] py-[7px] text-[18px] font-bold leading-[1.3] text-fg [overflow-wrap:anywhere]">
                {part.title}
                {part.words && <WordsOnly />}
              </h3>
              <span class="text-[15px] font-medium text-fg-2">{part.what}</span>
            </div>
            <div class="flex max-w-[66ch] flex-col gap-1.5 pb-1.5 text-[16.5px] leading-[1.55] text-fg">
              {part.lines.map((line, n) => (
                <Against key={n} before={line.before} now={line.now} />
              ))}
              {part.note && <p class="m-0 text-fg-2">{part.note}</p>}
              {part.words && part.what !== "Taken out" && <small class="text-sm text-fg-2">Words everyone signs. Flowsta Vault does not check them.</small>}
            </div>
          </div>
          </div>
        ))}
        {changed && (changed.held_more || changed.takes_over || changed.settles_ties) && (
          <div class="border-t border-inset-line py-3.5">
            <ChangedLines changed={{ ...changed, now: [], before: [], words: [], about: [], moved: [] }} tense="would" takesOver={name(changed.takes_over)} settlesTies={name(changed.settles_ties)} />
          </div>
        )}
        {same > 0 && <p class="m-0 border-t border-inset-line py-3.5 text-[15.5px] text-fg-2">{same === 1 ? "The other block stays as it is." : `The other ${same} blocks stay as they are.`}</p>}
      </section>
      <div class="v-read-side flex min-w-0 flex-col gap-4">
        <Card data-testid="team-page-sign-card">
          <SectionLabel>Sign the change</SectionLabel>
          <p class="m-0 text-fg" data-testid="team-page-takes">{change.takes}</p>
          <div class="flex gap-2.5 [&>button]:flex-1 [&>button]:px-3.5">
            <Button size={50} disabled={busy} data-testid="team-page-back" onClick$={onBack$}>
              Back
            </Button>
            <Button kind="primary" size={50} busy={busy} disabled={moved} data-testid="team-page-sign" onClick$={onSign$}>
              Sign
            </Button>
          </div>
        </Card>
      </div>
    </div>
  );
});

/**
 * The page of a team. Where its agreement holds more than a page of blocks
 * does, what is put inside is shown in its place.
 */
export const TeamPage = component$<{
  team: string;
  /** The version the team's page counts: the page is read again with it. */
  number: number;
  me: string;
  people: Person[];
  known: KnownPerson[];
  /** Whether a new version can be written now: one at a time. */
  can: boolean;
  /** The team a change is being written for: the page is kept while it is. */
  writing: Signal<string | null>;
  onDone$: QRL<(inForce: boolean) => void>;
}>(({ team, number, me, people, known, can, writing, onDone$ }) => {
  /** Not read yet; read, and there is none; or the page. */
  const given = useSignal<TeamPageOut | null | undefined>(undefined);
  const failed = useSignal<string | null>(null);
  const busy = useSignal(false);
  const open = useSignal<number | null>(null);
  const over = useSignal<LookedOver | null>(null);
  const moved = useSignal(false);
  /** The page as it is, and the one being written. */
  const at = useStore<{ base: PageStore | null; page: PageStore | null }>({ base: null, page: null });

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ track }) => {
    track(() => [team, number]);
    if (!at.page) writing.value = null;
    const page = await askPage<TeamPageOut | null>("team_page", { team }).catch((e) => {
      failed.value = String(e);
      return undefined;
    });
    if (page === undefined) return;
    failed.value = null;
    // Someone changed the agreement while a change was being written: what
    // was written stays, and says so. It can't be signed on the old one.
    if (at.page && given.value && page?.version !== given.value.version) {
      moved.value = true;
      return;
    }
    given.value = page;
    if (!at.page) at.base = page ? pageOf(page) : null;
  });

  const start = $(() => {
    if (!given.value) return;
    at.page = pageOf(given.value);
    writing.value = team;
    [open.value, over.value, moved.value, failed.value] = [null, null, false, null];
  });
  const leave = $(async () => {
    [open.value, over.value, failed.value, writing.value] = [null, null, null, null];
    at.page = null;
    if (!moved.value) return;
    moved.value = false;
    const page = await askPage<TeamPageOut | null>("team_page", { team }).catch(() => undefined);
    if (page === undefined) return;
    given.value = page;
    at.base = page ? pageOf(page) : null;
  });
  const look = $(async () => {
    if (!at.page || !given.value || busy.value) return;
    busy.value = true;
    failed.value = null;
    // A copy: what is typed after this is no part of what is looked over.
    const page = JSON.parse(JSON.stringify(at.page)) as PageStore;
    const sent = { team, version: given.value.version, title: page.title, isA: page.is_a, blocks: sentBlocks(page.blocks) };
    try {
      const out = await askPage<PageChanged>("team_page_preview", sent);
      if (out.missing.length > 0) failed.value = out.missing.map((one) => one.says).join(" ");
      else {
        open.value = null;
        over.value = { sent, page, change: out };
        window.scrollTo({ top: 0 });
      }
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });
  const sign = $(async () => {
    if (!at.page || !over.value || moved.value || busy.value) return;
    busy.value = true;
    failed.value = null;
    try {
      const inForce = await askPage<boolean>("team_page_change", { ...over.value.sent, seen: over.value.change.seen });
      [at.page, over.value, writing.value] = [null, null, null];
      busy.value = false;
      await onDone$(inForce);
      return;
    } catch (e) {
      // What it does can be another by now: back to the page, to look again.
      failed.value = String(e);
      over.value = null;
    }
    busy.value = false;
  });

  if (given.value === undefined) return failed.value ? <Alert tone="warn" title="This team's page can't be read" data-testid="team-page-failed">{failed.value}</Alert> : <StillWorking when />;
  if (given.value === null || !at.base) return <Slot />;

  const wrong = failed.value && (
    <Alert tone="warn" title="Not yet" data-testid="team-page-failed">
      {failed.value}
    </Alert>
  );
  const page = at.page;
  if (!page)
    return (
      <div class="flex flex-col gap-4" data-testid="team-works">
        {wrong}
        {given.value.i_may_change && can && (
          <div class="flex justify-end">
            <Button kind="primary" size={50} data-testid="team-page-change" onClick$={start}>
              Change
            </Button>
          </div>
        )}
        <ReadPage page={at.base} people={people} />
      </div>
    );

  const changes = pageChanges(at.base, page);
  return (
    <div class="flex flex-col gap-4" data-testid="team-works">
      <StillWorking when={busy.value} />
      {moved.value && (
        <Alert tone="warn" title="The agreement changed while you were writing" data-testid="team-page-moved">
          Someone else's change is in force now. Cancel to see it, and write yours on that.
        </Alert>
      )}
      {wrong}
      {over.value ? (
        <LookOver base={at.base} page={over.value.page} change={over.value.change} me={me} known={known} busy={busy.value} moved={moved.value} onBack$={() => (over.value = null)} onSign$={sign} />
      ) : (
        <BlockPage page={page} team={team} held={given.value.held} people={people} open={open}>
          {changes.length > 0 && (
            <div class="flex flex-col gap-1 border-t border-inset-line pt-3.5" data-testid="team-page-count">
              <b class="text-[15px] font-semibold text-fg">{changes.length === 1 ? "1 change" : `${changes.length} changes`}, one signature</b>
            </div>
          )}
          <div class="mt-1 flex gap-2.5 [&>button]:flex-1 [&>button]:px-3.5">
            <Button size={50} disabled={busy.value} data-testid="team-page-cancel" onClick$={leave}>
              Cancel
            </Button>
            <Button kind="primary" size={50} disabled={changes.length === 0 || !isWhole(page) || moved.value} busy={busy.value} data-testid="team-page-look" onClick$={look}>
              Look it over
            </Button>
          </div>
        </BlockPage>
      )}
    </div>
  );
});
