import {
  $,
  component$,
  useSignal,
  useVisibleTask$,
  type QRL,
} from "@builder.io/qwik";
import { StillWorking } from "~/components/ui/StillWorking";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Choice } from "~/components/ui/Choice";
import { Field } from "~/components/ui/Field";
import { AllSentences, FactRows } from "~/components/teams/RuleRows";
import type { RuleFact } from "~/lib/teams";

/** What a team can start from: a name, one line, and the sentences it fills in. */
export interface Template {
  id: string;
  name: string;
  line: string;
  sentences: { id: string; says: string }[];
  /** The few rules shown first, each in a few words. */
  facts: RuleFact[];
}

/**
 * Start a team: its name, and what it starts from. "Start simple" is
 * picked already, so a name and Create is enough. A template only fills
 * in how the team works; every sentence can be changed afterward from
 * the team's own page, where people are invited too.
 */
export const NewTeam = component$<{
  /** The new team's id, or nothing when it was not made. */
  onDone$: QRL<(team: string | null) => void>;
  /** For the style page: templates to show without asking the Vault. */
  sample?: Template[];
}>(({ onDone$, sample }) => {
  const title = useSignal("");
  const busy = useSignal(false);
  const failed = useSignal<string | null>(null);
  const templates = useSignal<Template[]>(sample ?? []);
  const picked = useSignal(0);
  /** The Vault is still starting: the team is made by itself once it can be. */
  const starting = useSignal(false);

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    if (sample) return;
    templates.value = await invoke<Template[]>("team_templates").catch(
      () => [],
    );
  });

  const start = $(async () => {
    if (busy.value) return;
    if (!title.value.trim()) {
      failed.value = "Give the team a name.";
      return;
    }
    busy.value = true;
    failed.value = null;
    // Pressed before the Vault has finished starting: no error, the team
    // is made by itself once the Vault can make it. Three minutes at
    // most, then it says so.
    for (let tries = 0; ; tries++) {
      try {
        const team = await invoke<string>("team_new", {
          title: title.value,
          people: [],
          template: templates.value[picked.value]?.id ?? "simple",
        });
        // The round that gives the team its home: the page opens on it after.
        await invoke("agreements_deliver_now").catch(() => {});
        [starting.value, busy.value] = [false, false];
        await onDone$(team);
        return;
      } catch (e) {
        const ready = await invoke<boolean>("cells_ready").catch(() => true);
        const notYet = !ready || /conductor not running/i.test(String(e));
        if (notYet && tries < 90) {
          starting.value = true;
          await new Promise((done) => setTimeout(done, 2000));
          continue;
        }
        starting.value = false;
        failed.value = notYet
          ? "Your Vault is taking longer than usual to start. Try again in a minute."
          : String(e);
        break;
      }
    }
    busy.value = false;
  });

  const chosen = templates.value[picked.value];

  return (
    <div class="flex max-w-3xl flex-col gap-5" data-testid="team-new">
      <h1 class="m-0 text-[clamp(30px,4vw,40px)] font-bold leading-tight tracking-[-0.03em] text-fg">New team</h1>
      <StillWorking when={busy.value} />
      {failed.value && (
        <Alert tone="warn" title="Not yet" data-testid="team-new-failed">
          {failed.value}
        </Alert>
      )}
      <section class="v-card flex flex-col gap-7 rounded-3xl px-[30px] py-7 max-[700px]:px-5 max-[700px]:py-[22px]">
        <Field
          label="What is it called?"
          value={title.value}
          placeholder="Garden Club"
          onInput$={(value) => (title.value = value)}
          data-testid="team-new-title"
        />
        {templates.value.length > 0 && (
          <div class="flex flex-col gap-[9px]">
            <span class="text-base font-semibold text-fg">How do you want to start?</span>
            <Choice
              label="How do you want to start?"
              across
              value={String(picked.value)}
              choices={templates.value.map((one, index) => ({ value: String(index), label: one.name, testid: `team-template-${one.id}` }))}
              onPick$={(value) => {
                picked.value = Number(value);
              }}
              disabled={busy.value}
              data-testid="team-new-templates"
            />
            {chosen && (
              <p class="mt-1 text-fg-2" data-testid="team-new-line">
                {chosen.line}
              </p>
            )}
            {chosen && (
              <div class="mt-1.5 flex flex-col gap-3" data-testid="team-new-filled">
                <FactRows key={chosen.id} facts={chosen.facts} />
                <AllSentences key={chosen.id} sentences={chosen.sentences} />
              </div>
            )}
          </div>
        )}
        {starting.value && (
          <p class="text-right text-[14px] text-fg-2" data-testid="team-new-starting">
            Your Vault is still starting. This continues by itself in a moment.
          </p>
        )}
        <div class="flex flex-wrap items-center justify-end gap-3 max-[700px]:[&>button]:flex-1">
          <span class="min-w-0 flex-[1_1_200px] text-fg-2 max-[700px]:basis-full">You can change all of it later.</span>
          <Button size={50} disabled={busy.value} data-testid="team-new-cancel" onClick$={() => onDone$(null)}>
            Cancel
          </Button>
          <Button kind="primary" size={50} disabled={busy.value} data-testid="team-new-start" onClick$={start}>
            {busy.value ? "Creating…" : "Create team"}
          </Button>
        </div>
      </section>
    </div>
  );
});
