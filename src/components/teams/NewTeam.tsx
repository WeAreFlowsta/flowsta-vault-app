import { $, component$, useSignal, useStore, useVisibleTask$, type QRL } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Steps } from "~/components/agreements/Steps";
import { BlockPage } from "~/components/teams/BlockPage";
import { Alert } from "~/components/ui/Alert";
import { toTop } from "~/components/ui/Blocks";
import { Button } from "~/components/ui/Button";
import { Choice } from "~/components/ui/Choice";
import { Field } from "~/components/ui/Field";
import { StillWorking } from "~/components/ui/StillWorking";
import { blockTitle, hasGap, isWhole, pageOf, sentBlocks, startAtOnce, thingOf, type Block, type PageStore, type PageTemplate } from "~/lib/team-page";
import { askPage } from "~/lib/team-page-ask";
import { closeInside } from "~/lib/team-steps";
import { listed } from "~/lib/teams";

const STEPS = ["Start", "How it works"] as const;

/**
 * Start a team: its name, and the blocks it starts with. "Start the team"
 * works at once; "See its blocks" opens them to be changed first. All of it
 * can be changed afterward from the team's own page, where people are
 * invited too.
 */
export const NewTeam = component$<{
  /** The new team's id, or nothing when it was not made. */
  onDone$: QRL<(team: string | null) => void>;
}>(({ onDone$ }) => {
  const title = useSignal("");
  const busy = useSignal(false);
  const failed = useSignal<string | null>(null);
  const templates = useSignal<PageTemplate[]>([]);
  const picked = useSignal("");
  const step = useSignal<1 | 2>(1);
  const open = useSignal<number | null>(null);
  /** The page being written, and the template it was made from. */
  const at = useStore<{ page: PageStore | null; from: string }>({ page: null, from: "" });
  /** The Vault is still starting: the team is made by itself once it can be. */
  const starting = useSignal(false);

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    try {
      templates.value = await askPage<PageTemplate[]>("team_page_templates");
      picked.value = templates.value[0]?.id ?? "";
    } catch (e) {
      failed.value = String(e);
    }
  });

  const make = $(async (is_a: string | null, blocks: Block[]) => {
    if (busy.value) return;
    if (!title.value.trim()) {
      failed.value = "Give the team a name.";
      return;
    }
    busy.value = true;
    failed.value = null;
    // What is started is the page as it was when this was pressed, however
    // long the Vault takes and whatever is typed meanwhile.
    const sent = { title: title.value, isA: is_a, blocks: sentBlocks(blocks) };
    // Pressed before the Vault has finished starting: no error, the team
    // is made by itself once the Vault can make it. Three minutes at
    // most, then it says so.
    for (let tries = 0; ; tries++) {
      const ready = await invoke<boolean>("cells_ready").catch(() => true);
      try {
        if (!ready) throw new Error("conductor not running");
        const team = await invoke<string>("team_page_start", sent);
        // The round that gives the team its home: the page opens on it after.
        await invoke("agreements_deliver_now").catch(() => {});
        [starting.value, busy.value] = [false, false];
        await onDone$(team);
        return;
      } catch (e) {
        const notYet = /conductor not running/i.test(String(e));
        if (notYet && tries < 90) {
          starting.value = true;
          await new Promise((done) => setTimeout(done, 2000));
          continue;
        }
        starting.value = false;
        failed.value = notYet ? "Your Vault is taking longer than usual to start. Try again in a minute." : String(e);
        break;
      }
    }
    busy.value = false;
  });

  const chosen = templates.value.find((one) => one.id === picked.value);
  /** To the blocks: what was written is kept while the same start is picked. */
  const see = $(() => {
    const from = templates.value.find((one) => one.id === picked.value);
    if (!from) return;
    if (!at.page || at.from !== from.id) {
      at.page = pageOf({ ...from, title: title.value });
      at.from = from.id;
      open.value = null;
    }
    at.page.title = title.value;
    failed.value = null;
    step.value = 2;
    return toTop();
  });
  const startNow = $(async () => {
    const from = templates.value.find((one) => one.id === picked.value);
    if (!from) return;
    // Blocks written on the second step are what is started, while the same start is picked.
    if (at.page?.inside) closeInside(at.page);
    if (at.page && at.from === from.id) return make(at.page.is_a, startAtOnce(at.page.blocks));
    return make(from.is_a, startAtOnce(from.blocks));
  });

  const messages = (
    <>
      <StillWorking when={busy.value} />
      {failed.value && (
        <Alert tone="warn" title="Not yet" data-testid="team-new-failed">
          {failed.value}
        </Alert>
      )}
    </>
  );
  const waiting = starting.value && (
    <p class="m-0 text-[14px] text-fg-2" data-testid="team-new-starting">
      Your Vault is still starting. This continues by itself in a moment.
    </p>
  );

  if (step.value === 2 && at.page) {
    const page = at.page;
    return (
      <div class="flex flex-col gap-5" data-testid="team-new">
        {/* The page of a step stands by itself, as on a team's own page. */}
        {!page.inside && <input
          aria-label="Name"
          placeholder="Give it a name"
          autocomplete="off"
          value={page.title}
          data-testid="team-new-title"
          onInput$={(_, el) => {
            title.value = el.value;
            page.title = el.value;
          }}
          class="v-focus w-full min-w-0 rounded-[14px] bg-transparent text-[clamp(30px,4vw,40px)] font-bold leading-tight tracking-[-0.03em] text-fg placeholder:text-fg-2"
        />}
        {!page.inside && <Steps at={2} can={[1]} names={STEPS} testid="team-new-step" disabled={busy.value} onGo$={() => (step.value = 1)} />}
        {messages}
        <BlockPage page={page} team={null} ready={templates.value.find((one) => one.id === at.from)?.ready} open={open} nameAt="team-new-title">
          {waiting}
          <div class="mt-1 flex gap-2.5 [&>button]:flex-1 [&>button]:px-3.5">
            <Button size={50} disabled={busy.value} data-testid="team-new-back" onClick$={() => (step.value = 1)}>
              Back
            </Button>
            <Button kind="primary" size={50} busy={busy.value} disabled={!isWhole(page) || !title.value.trim()} data-testid="team-new-start" onClick$={() => make(page.is_a, page.blocks)}>
              Start the {thingOf(page.is_a)}
            </Button>
          </div>
        </BlockPage>
      </div>
    );
  }

  // What it starts with: what was written already, or what the start gives.
  const blocks: Block[] = at.page && at.from === picked.value ? at.page.blocks : (chosen?.blocks ?? []);
  const shown = startAtOnce(blocks);
  const gaps = blocks.filter(hasGap);
  const written = !!at.page && at.from === picked.value;
  return (
    <div class="flex max-w-3xl flex-col gap-5" data-testid="team-new">
      <h1 class="m-0 text-[clamp(30px,4vw,40px)] font-bold leading-tight tracking-[-0.03em] text-fg">New team</h1>
      <Steps at={1} can={chosen ? [2] : []} names={STEPS} testid="team-new-step" disabled={busy.value} onGo$={see} />
      {messages}
      <section class="v-card flex flex-col gap-7 rounded-3xl px-[30px] py-7 max-[700px]:px-5 max-[700px]:py-[22px]">
        <Field
          label="What is it called?"
          value={title.value}
          placeholder="Garden Club"
          onInput$={(value) => {
            title.value = value;
          }}
          data-testid="team-new-title"
        />
        {templates.value.length > 0 && (
          <div class="flex flex-col gap-[9px]">
            <span class="text-base font-semibold text-fg">How do you want to start?</span>
            <Choice
              label="How do you want to start?"
              across
              value={picked.value}
              choices={templates.value.map((one) => ({ value: one.id, label: one.name, testid: `team-template-${one.id}` }))}
              onPick$={(value) => {
                picked.value = value;
              }}
              disabled={busy.value}
              data-testid="team-new-templates"
            />
            {chosen && (
              <p class="m-0 mt-1 text-fg-2" data-testid="team-new-line">
                {chosen.line}
              </p>
            )}
          </div>
        )}
        {chosen && (
          <div class="flex flex-col gap-[9px]" data-testid="team-new-blocks">
            <span class="text-base font-semibold text-fg">
              It starts with {shown.length} {shown.length === 1 ? "block" : "blocks"}
            </span>
            <ul class="m-0 flex list-none flex-wrap gap-2 p-0">
              {shown.map((block, index) => (
                <li key={index} class="rounded-full bg-inset px-3.5 py-2 text-[15px] leading-tight text-fg [overflow-wrap:anywhere]" data-testid="team-new-block">
                  {blockTitle(block, blocks, written ? at.page!.is_a : chosen.is_a)}
                </li>
              ))}
            </ul>
            {gaps.length > 0 && (
              <p class="m-0 text-[14.5px] text-fg-2" data-testid="team-new-gaps">
                {listed(gaps.map((block) => blockTitle(block, blocks, chosen.is_a)))} {gaps.length === 1 ? "has" : "have"} a place to fill in, so {gaps.length === 1 ? "it is" : "they are"} left out until then.
              </p>
            )}
          </div>
        )}
        {waiting}
        <div class="flex flex-wrap items-center justify-end gap-3 max-[700px]:[&>button]:flex-1">
          <Button kind="quiet" size={50} disabled={busy.value} data-testid="team-new-cancel" onClick$={() => onDone$(null)}>
            Cancel
          </Button>
          <Button size={50} disabled={busy.value || !chosen} data-testid="team-new-see" onClick$={see}>
            See its blocks
          </Button>
          <Button kind="primary" size={50} busy={busy.value} disabled={!chosen} data-testid="team-new-start" onClick$={startNow}>
            Start the team
          </Button>
        </div>
      </section>
    </div>
  );
});
