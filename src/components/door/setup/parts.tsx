/** What the steps of setup are made of. */
import { component$, Slot, useConstant, type QRL } from "@builder.io/qwik";
import { Button } from "~/components/ui/Button";
import { LineIcon, type LINES } from "~/components/ui/LineIcon";
import { StillWorking } from "~/components/ui/StillWorking";
import type { SetupAct } from "~/components/door/Setup";
import { wordCount, type SetupState, type SetupStep } from "~/lib/setup";

/** Go to another step. What was wrong at the last one is not said there. */
export const go = (s: SetupState, step: SetupStep) => {
  [s.problem, s.wrong, s.step] = ["", "", step];
};

export const Problem = component$<{ s: SetupState }>(({ s }) => (
  <p id="setup-problem" role="alert" class="m-0 font-semibold text-bad empty:hidden" data-testid="setup-problem">
    {s.problem}
  </p>
));

/** The two buttons at the foot of a step: back, and on. `does`: what the second one asks for, so only it turns. */
export const Foot = component$<{ s: SetupState; back?: SetupStep; backSays?: string; onBack$?: QRL<() => void>; next?: string; nextId?: string; does?: SetupAct }>(({ s, back, backSays = "Back", onBack$, next, nextId, does }) => (
  <>
  <StillWorking when={!!s.busy} />
  <div class="v-door-foot">
    <Slot />
    {(back || onBack$) && (
      <Button size={50} disabled={!!s.busy} data-testid="setup-back" onClick$={() => (onBack$ ? onBack$() : go(s, back!))}>
        {backSays}
      </Button>
    )}
    {next && (
      <Button size={50} kind="primary" type="submit" busy={!!s.busy && s.busy === does} disabled={!!s.busy} data-testid={nextId}>
        {next}
      </Button>
    )}
  </div>
  </>
));

/** One of two or three ways on, with a line that says what it is. */
export const Way = component$<{ icon: keyof typeof LINES; title: string; more: string; disabled?: boolean; busy?: boolean; onClick$: QRL<() => void>; "data-testid"?: string }>(({ icon, title, more, disabled = false, busy = false, onClick$, ...rest }) => (
  <button type="button" class="v-door-way" disabled={disabled} aria-busy={busy || undefined} data-testid={rest["data-testid"]} onClick$={onClick$}>
    <LineIcon of={icon} />
    <span class="min-w-0 flex-1">
      <b>{title}</b>
      <span class="text-fg-2">{more}</span>
    </span>
    {busy ? (
      <span aria-hidden="true" class="v-spin" />
    ) : (
      <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="flex-none text-fg-2">
        <path d="M9 5l7 7-7 7" />
      </svg>
    )}
  </button>
));

/** Where the person types their 24 words, with how many there are so far. */
export const PhraseBox = component$<{ s: SetupState; onInput$?: QRL<() => void> }>(({ s, onInput$ }) => {
  const first = useConstant(() => s.phrase);
  return (
    <label class="flex flex-col gap-[7px] text-left">
      <span class="text-[15px] font-semibold text-fg">The 24 words, with spaces between</span>
      <textarea
        value={first}
        autoCapitalize="none"
        spellcheck={false}
        autocomplete="off"
        disabled={!!s.busy}
        aria-invalid={s.wrong === "phrase" || undefined}
        aria-describedby="setup-problem"
        data-testid="phrase-typed"
        class="v-focus min-h-[120px] w-full resize-y rounded-[24px] border border-control-line bg-field px-5 py-4 text-base leading-normal text-fg disabled:opacity-45"
        onInput$={(_, el) => {
          [s.phrase, s.problem, s.wrong] = [el.value, "", ""];
          return onInput$?.();
        }}
      />
      <small class="min-h-[20px] text-[14.5px] text-fg-2" data-testid="phrase-count">
        {wordCount(s.phrase)}
      </small>
    </label>
  );
});
