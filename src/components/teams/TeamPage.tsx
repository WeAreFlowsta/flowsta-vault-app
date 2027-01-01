/**
 * "How it works" of a team: its page of blocks, a change to it, and what
 * the change does before it is signed. Any number of edits are one new
 * version and one signature.
 */
import { $, component$, Slot, useSignal, useVisibleTask$, type QRL } from "@builder.io/qwik";
import { type Person } from "~/components/teams/BlockFields";
import { BlockPage, ReadPage, WordsOnly } from "~/components/teams/BlockPage";
import { ChangedLines } from "~/components/teams/ChangeTeam";
import { Alert } from "~/components/ui/Alert";
import { focusOn } from "~/components/ui/Blocks";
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
  /** The agreement is another one by now, or another change waits: this can't be signed. */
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
        <h2 tabIndex={-1} class="m-0 border-b border-inset-line pb-3.5 pt-3 text-[14.5px] font-normal text-fg-2 outline-none" data-testid="team-page-review-title">What you change</h2>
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

/** A change being written to a team's page, and the page it is written on. */
export interface Writing {
  given: TeamPageOut;
  base: PageStore;
  page: PageStore;
  /** It is being signed: what the team's page says next is this change. */
  signing: boolean;
}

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
  /** The changes being written, by team. Held by the page around this one, so that looking elsewhere loses nothing. */
  writing: Record<string, Writing>;
  onDone$: QRL<(inForce: boolean) => void>;
}>(({ team, number, me, people, known, can, writing, onDone$ }) => {
  /** The newest the Vault gave: not read yet; read, and there is none; or the page. */
  const newest = useSignal<{ given: TeamPageOut | null; base: PageStore | null } | undefined>(undefined);
  const failed = useSignal<string | null>(null);
  const busy = useSignal(false);
  const open = useSignal<number | null>(null);
  const over = useSignal<LookedOver | null>(null);

  const read = $(async () => {
    const given = await askPage<TeamPageOut | null>("team_page", { team });
    newest.value = { given, base: given ? pageOf(given) : null };
  });
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ track }) => {
    track(() => [team, number]);
    await read().then(
      () => (failed.value = null),
      (e) => (failed.value = String(e)),
    );
  });

  const start = $(() => {
    const given = newest.value?.given;
    if (!given) return;
    writing[team] = { given, base: pageOf(given), page: pageOf(given), signing: false };
    [open.value, over.value, failed.value] = [null, null, null];
    return focusOn("team-page-closed");
  });
  const leave = $(() => {
    [open.value, over.value, failed.value] = [null, null, null];
    delete writing[team];
    return focusOn("team-page-change");
  });
  const look = $(async () => {
    const now = writing[team];
    if (!now || busy.value) return;
    busy.value = true;
    failed.value = null;
    // A copy: what is typed after this is no part of what is looked over.
    const page = JSON.parse(JSON.stringify(now.page)) as PageStore;
    const sent = { team, version: now.given.version, title: page.title, isA: page.is_a, blocks: sentBlocks(page.blocks) };
    try {
      const out = await askPage<PageChanged>("team_page_preview", sent);
      if (out.missing.length > 0) failed.value = out.missing.map((one) => one.says).join(" ");
      else {
        open.value = null;
        over.value = { sent, page, change: out };
        window.scrollTo({ top: 0 });
        await focusOn("team-page-review-title");
      }
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });
  const back = $(() => {
    over.value = null;
    return focusOn("team-page-look");
  });
  const sign = $(async () => {
    const now = writing[team];
    if (!now || !over.value || busy.value) return;
    [busy.value, now.signing, failed.value] = [true, true, null];
    try {
      const inForce = await askPage<boolean>("team_page_change", { ...over.value.sent, seen: over.value.change.seen });
      await onDone$(inForce);
      // The page as it is from now, before the one that was written goes.
      await read().catch((e) => ([newest.value, failed.value] = [undefined, String(e)]));
      delete writing[team];
      over.value = null;
      await focusOn("team-page-change");
    } catch (e) {
      // What it does can be another by now: back to the page, to look again.
      failed.value = String(e);
      over.value = null;
      now.signing = false;
    }
    busy.value = false;
  });

  const now = writing[team];
  const given = now?.given ?? newest.value?.given;
  const base = now?.base ?? newest.value?.base;
  if (!now && newest.value === undefined) return failed.value ? <Alert tone="warn" title="This team's page can't be read" data-testid="team-page-failed">{failed.value}</Alert> : <StillWorking when />;
  if (!given || !base) return <Slot />;

  const wrong = failed.value && (
    <Alert tone="warn" title="Not yet" data-testid="team-page-failed">
      {failed.value}
    </Alert>
  );
  if (!now)
    return (
      <div class="flex flex-col gap-4" data-testid="team-works">
        {wrong}
        {given.i_may_change && can && (
          <div class="flex justify-end">
            <Button kind="primary" size={50} data-testid="team-page-change" onClick$={start}>
              Change
            </Button>
          </div>
        )}
        <ReadPage page={base} people={people} />
      </div>
    );

  const page = now.page;
  // Someone changed the agreement while this was being written: what was
  // written stays, and says so. It can't be signed on the old one.
  const moved = !now.signing && newest.value !== undefined && newest.value.given?.version !== given.version;
  const waits = !now.signing && !moved && !can;
  const working = busy.value || now.signing;
  const changes = pageChanges(base, page);
  return (
    <div class="flex flex-col gap-4" data-testid="team-works">
      <StillWorking when={working} />
      {moved && (
        <Alert tone="warn" title="The agreement changed while you were writing" data-testid="team-page-moved">
          {`Someone else's change is in force now. ${over.value ? "Go back, then cancel" : "Cancel"} to see it, and write yours on that.`}
        </Alert>
      )}
      {waits && (
        <Alert tone="warn" title="You can't change the agreement right now" data-testid="team-page-waits">
          Only one change to it can wait for signatures at a time. If another one is waiting, yours stays here until that one is settled.
        </Alert>
      )}
      {wrong}
      {over.value ? (
        <LookOver base={base} page={over.value.page} change={over.value.change} me={me} known={known} busy={working} moved={moved || waits} onBack$={back} onSign$={sign} />
      ) : (
        <BlockPage page={page} team={team} held={given.held} people={people} open={open}>
          {changes.length > 0 && (
            <div class="flex flex-col gap-1 border-t border-inset-line pt-3.5" data-testid="team-page-count">
              <b class="text-[15px] font-semibold text-fg">{changes.length === 1 ? "1 change" : `${changes.length} changes`}, one signature</b>
            </div>
          )}
          <div class="mt-1 flex gap-2.5 [&>button]:flex-1 [&>button]:px-3.5">
            <Button size={50} disabled={working} data-testid="team-page-cancel" onClick$={leave}>
              Cancel
            </Button>
            <Button kind="primary" size={50} disabled={changes.length === 0 || !isWhole(page) || moved || waits} busy={working} data-testid="team-page-look" onClick$={look}>
              Look it over
            </Button>
          </div>
        </BlockPage>
      )}
    </div>
  );
});
