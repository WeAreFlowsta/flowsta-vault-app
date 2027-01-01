import {
  $,
  component$,
  useSignal,
  useTask$,
  useVisibleTask$,
  type QRL,
} from "@builder.io/qwik";
import { StillWorking } from "~/components/ui/StillWorking";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Inset, SectionLabel } from "~/components/ui/Card";
import { type KnownPerson } from "~/lib/agreements";
import {
  MAX_STEPS,
  nameOf,
  stepsOut,
  type ChangeAnswers,
  type Changed,
  type Setup,
} from "~/lib/teams";
import { PartRows } from "./PartRows";
import { Pick } from "./Pick";
import { SetupRules } from "./SetupRules";
import { Steps } from "./Steps";
import { reviewParts } from "~/lib/team-page";
import { namedLine } from "~/lib/team-words";
import { WordsChanges } from "./TeamWords";

/** The answers as the Vault takes them. */
function answersOut(setup: Setup): object {
  return { ...setup, owners: [], later: stepsOut(setup.later) };
}

/**
 * Change how a team works, once it exists: the answers it has now,
 * filled in; the steps still to come, kept unless taken out; and, before
 * anything is signed, what the new version would say that the agreement
 * does not say now. Signing proposes it: it holds once everyone the
 * agreement asks has signed.
 */
export const ChangeTeam = component$<{
  team: string;
  me: string;
  known: KnownPerson[];
  onDone$: QRL<(signed: boolean, inForce: boolean) => void>;
}>(({ team, me, known, onDone$ }) => {
  const stands = useSignal<ChangeAnswers | null | undefined>(undefined);
  const setup = useSignal<Setup | null>(null);
  const keep = useSignal<string[]>([]);
  const changed = useSignal<Changed | null>(null);
  const problem = useSignal<string | null>(null);
  const failed = useSignal<string | null>(null);
  const busy = useSignal(false);
  const asked = useSignal(0);
  const set = $((change: Partial<Setup>) => {
    if (setup.value) setup.value = { ...setup.value, ...change };
  });

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    try {
      const answers = await invoke<ChangeAnswers | null>("team_change_open", {
        team,
      });
      stands.value = answers;
      if (answers) {
        setup.value = { ...answers.setup, later: [] };
        keep.value = answers.steps.map((step) => step.id);
      }
    } catch (e) {
      stands.value = null;
      failed.value = String(e);
    }
  });

  // What the answers would change, in the agreement's own sentences.
  useTask$(async ({ track }) => {
    const [answers, kept] = [track(() => setup.value), track(() => keep.value)];
    if (!answers) return;
    const mine = ++asked.value;
    try {
      const next = await invoke<Changed>("team_change_preview", {
        team,
        setup: answersOut(answers),
        keep: kept,
      });
      if (mine !== asked.value) return;
      [changed.value, problem.value] = [next, null];
    } catch (e) {
      if (mine !== asked.value) return;
      const why = String(e);
      [changed.value, problem.value] = [
        null,
        why === "Nothing is changed yet." ? null : why,
      ];
    }
  });

  const sign = $(async () => {
    if (busy.value || !setup.value) return;
    busy.value = true;
    failed.value = null;
    try {
      const inForce = await invoke<boolean>("team_change_agreement", {
        team,
        setup: answersOut(setup.value),
        keep: keep.value,
      });
      busy.value = false;
      await onDone$(true, inForce);
      return;
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });

  const answers = stands.value;
  const now = setup.value;
  if (answers === undefined) return <span class="text-sm text-fg-2">…</span>;
  if (!answers || !now) {
    return (
      <div class="flex flex-col gap-3" data-testid="team-change-not-here">
        <span class="text-sm text-fg">
          {failed.value ??
            "This team's agreement was written another way, so it is not changed from this screen."}
        </span>
        <div class="flex justify-end">
          <Button kind="secondary" onClick$={() => onDone$(false, false)}>
            Close
          </Button>
        </div>
      </div>
    );
  }
  const takeover = answers.successors.map((did) => ({
    did,
    name: nameOf(did, me, known),
  }));
  const was = answers.setup.kind;
  return (
    <div class="flex flex-col gap-3" data-testid="team-change">
      <SectionLabel>Change how this team works</SectionLabel>
      <StillWorking when={busy.value} />
      {failed.value && (
        <Alert tone="warn" title="Not yet" data-testid="team-change-failed">
          {failed.value}
        </Alert>
      )}
      {was !== "everyone" && (
        <Pick
          label="Who runs it"
          value={now.kind}
          testid="team-change-kind"
          choices={[
            [was, was === "owner" ? "Its owner" : "Its owners"],
            ["everyone", "Everyone in the team, together"],
          ]}
          onPick$={(v) =>
            set({
              kind: v as Setup["kind"],
              // Everyone running it starts from a share of the team.
              decide: v === "everyone" ? "two_thirds" : answers.setup.decide,
            })
          }
        />
      )}
      <SetupRules
        setup={now}
        takeover={takeover}
        testid="team-change"
        onSet$={set}
      />
      {answers.steps.length > 0 && (
        <div class="flex flex-col gap-2.5" data-testid="team-change-kept">
          <span class="text-[13px] font-bold text-fg-2">
            Still to come, as the agreement says now
          </span>
          {answers.steps.map((step) => {
            const [id, kept] = [step.id, keep.value.includes(step.id)];
            return (
              <Inset key={step.id}>
                <div class="flex flex-wrap items-center justify-between gap-4">
                  <span
                    class={`min-w-0 flex-1 text-sm ${kept ? "text-fg" : "text-fg-2 line-through"}`}
                  >
                    {step.says}
                  </span>
                  <Button
                    kind="quiet"
                    disabled={busy.value}
                    data-testid="team-change-step-toggle"
                    onClick$={() =>
                      (keep.value = kept
                        ? keep.value.filter((other) => other !== id)
                        : answers.steps
                            .map((other) => other.id)
                            .filter(
                              (other) =>
                                other === id || keep.value.includes(other),
                            ))
                    }
                  >
                    {kept ? "Take out" : "Keep"}
                  </Button>
                </div>
              </Inset>
            );
          })}
        </div>
      )}
      <Steps
        steps={now.later}
        everyone={
          now.kind === "everyone" ||
          answers.steps.some(
            (step) => step.everyone && keep.value.includes(step.id),
          )
        }
        people={answers.people}
        room={MAX_STEPS - keep.value.length - now.later.length}
        testid="team-change-later"
        disabled={busy.value}
        onSteps$={(later) => set({ later })}
      />
      {problem.value && (
        <span class="text-[13px] text-fg-2" data-testid="team-change-problem">
          {problem.value}
        </span>
      )}
      {changed.value && (
        <Inset data-testid="team-change-preview">
          <ChangedLines
            changed={changed.value}
            tense="would"
            takesOver={
              changed.value.takes_over
                ? nameOf(changed.value.takes_over, me, known)
                : null
            }
          />
        </Inset>
      )}
      <div class="flex flex-wrap justify-end gap-2.5">
        <Button
          kind="secondary"
          disabled={busy.value}
          data-testid="team-change-cancel"
          onClick$={() => onDone$(false, false)}
        >
          Cancel
        </Button>
        <Button
          kind="primary"
          disabled={busy.value || !changed.value}
          data-testid="team-change-sign-new"
          onClick$={sign}
        >
          {busy.value ? "Signing…" : "Sign the change"}
        </Button>
      </div>
    </div>
  );
});

/**
 * What a new version of the agreement changes, in the agreement's own
 * sentences: what it says that the one before did not, and what it no
 * longer says. "would": not signed by everyone yet. "did": in the history.
 */
export const ChangedLines = component$<{
  changed: Changed;
  tense: "would" | "did";
  /** The name of whoever it names to take over, when that changes. */
  takesOver: string | null;
  /** The name of whoever it names to settle a tie, when that changes. */
  settlesTies?: string | null;
}>(({ changed, tense, takesOver, settlesTies }) => (
  <div class="flex flex-col gap-2" data-testid="team-changed-lines">
    {changed.unreadable && (
      <span class="text-sm text-fg">
        {tense === "would"
          ? "This new version of the agreement was written another way, so Flowsta Vault cannot show what it changes and does not sign it."
          : "This version of the agreement was written another way, so what it changed cannot be shown here."}
      </span>
    )}
    {takesOver && (
      <span class="text-sm text-fg">
        {tense === "would"
          ? `${takesOver} would take over if whoever runs the team can no longer take part.`
          : namedLine("takes_over", takesOver)}
      </span>
    )}
    {settlesTies && (
      <span class="text-sm text-fg">
        {tense === "would" ? `${settlesTies} would settle a tie.` : namedLine("settles_ties", settlesTies)}
      </span>
    )}
    {changed.held_more && !changed.unreadable && (
      <span class="text-sm text-fg" data-testid="team-changed-held-more">
        The version before held more than can be shown here. Everything the new one says is listed as new.
      </span>
    )}
    {/* Part by part where the agreement is a page of blocks, as whoever wrote it saw it. */}
    {changed.parts && changed.parts.length > 0 ? (
      <div class="flex flex-col">
        <PartRows small parts={reviewParts(null, null, changed.parts, changed)} />
      </div>
    ) : (
      <>
        <WordsChanges changed={changed} tense={tense} />
        {changed.now.length > 0 && (
          <div class="flex flex-col gap-1">
            <span class="text-[13px] font-bold text-fg-2">
              {tense === "would" ? "It would say" : "It says since then"}
            </span>
            {changed.now.map((sentence) => (
              <span key={sentence} class="text-sm text-fg">
                {sentence}
              </span>
            ))}
          </div>
        )}
        {changed.before.length > 0 && (
          <div class="flex flex-col gap-1">
            <span class="text-[13px] font-bold text-fg-2">
              {tense === "would" ? "It would no longer say" : "It no longer says"}
            </span>
            {changed.before.map((sentence) => (
              <span key={sentence} class="text-sm text-fg-2">
                {sentence}
              </span>
            ))}
          </div>
        )}
      </>
    )}
  </div>
));
