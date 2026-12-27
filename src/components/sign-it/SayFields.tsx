/**
 * "What you say about it": the questions asked when a file is signed and
 * when what is said is changed. They stay open on the page, with every
 * answer shown; only the license is a list. Nothing is picked to begin
 * with, and pressing a picked answer takes it back.
 */
import { component$ } from "@builder.io/qwik";
import { DropDown } from "~/components/ui/DropDown";
import { answered, LICENSES, QUESTIONS, type Say } from "~/lib/creations";

const Tick = component$(() => (
  <svg aria-hidden="true" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round">
    <path d="M5 12.5l4.5 4.5L19 7" />
  </svg>
));

const Question = component$<{ say: Say; at: number; testid: string }>(({ say, at, testid }) => {
  const q = QUESTIONS[at];
  return (
    <div class="flex flex-col gap-2">
      <span class="text-[15.5px] font-semibold text-fg">{q.ask}</span>
      <div role="group" aria-label={q.ask} class="flex flex-wrap gap-2" data-testid={`${testid}-${q.field}`} data-value={say[q.field]}>
        {q.answers.map((answer) => {
          const picked = say[q.field] === answer.value;
          return (
            <button
              key={answer.value}
              type="button"
              aria-pressed={picked}
              data-testid={`${testid}-${q.field}-${answer.value}`}
              class={[
                "v-focus flex min-h-11 items-center gap-1.5 rounded-full px-4 text-[15px] font-medium",
                picked ? "bg-selected text-fg shadow-[inset_0_0_0_2px_var(--v-selected-line)]" : "bg-inset text-fg hover:brightness-110",
              ]}
              onClick$={() => answered(say, q.field, answer.value)}
            >
              {answer.label}
              {picked && <Tick />}
            </button>
          );
        })}
      </div>
      {q.help && <small class="text-[13.5px] text-fg-2">{q.help}</small>}
    </div>
  );
});

export const SayFields = component$<{ say: Say; many?: boolean; testid?: string }>(({ say, many = false, testid = "say" }) => (
  <section class="v-card flex flex-col gap-5 rounded-3xl p-6" data-testid={testid}>
    <div class="flex flex-col gap-1">
      <h2 class="font-display text-[22px] font-bold tracking-[-0.02em] text-fg">What you say about {many ? "them" : "it"}</h2>
      <p class="text-[15px] text-fg-2">All of it is optional and public.{many ? " It goes with every file." : ""}</p>
    </div>
    <Question say={say} at={0} testid={testid} />
    <div class="flex flex-col gap-2">
      <span class="text-[15.5px] font-semibold text-fg">How may others use it?</span>
      <DropDown
        label="How may others use it?"
        bare
        placeholder="Not said"
        value={say.license}
        choices={[{ value: "", label: "Not said" }, ...LICENSES.map((l) => ({ value: l.value, label: l.name, note: l.line }))]}
        onPick$={(value) => {
          say.license = value;
        }}
        data-testid={`${testid}-license`}
      />
    </div>
    <Question say={say} at={1} testid={testid} />
    <Question say={say} at={2} testid={testid} />
    <Question say={say} at={3} testid={testid} />
    <label class="flex flex-col gap-2">
      <span class="flex items-baseline justify-between gap-3">
        <span class="text-[15.5px] font-semibold text-fg">A note</span>
        {say.comment.length > 200 && <span class="text-[13px] text-fg-2">{say.comment.length} of 280</span>}
      </span>
      <textarea
        rows={3}
        maxLength={280}
        placeholder="Its name, who made it, anything you want kept with it"
        class="v-focus w-full resize-y rounded-[18px] bg-field px-4 py-3 text-[15.5px] text-fg shadow-[inset_0_0_0_1px_var(--v-control-line)] placeholder:text-fg-2"
        value={say.comment}
        onInput$={(_, el) => (say.comment = el.value)}
        data-testid={`${testid}-note`}
      />
    </label>
  </section>
));
