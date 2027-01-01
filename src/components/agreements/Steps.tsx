/**
 * Where a person is in making an agreement, and the way between the steps:
 * how to start, who is agreeing, what is agreed, check and send. A step
 * that can be gone to is a button; the others only show the place.
 */
import { component$, type QRL } from "@builder.io/qwik";

export const STEP_NAMES = [
  "Start",
  "Who is agreeing",
  "What is agreed",
  "Check and send",
] as const;

export const Steps = component$<{
  /** The step shown now, 1 to 4. */
  at: 1 | 2 | 3 | 4;
  /** The steps that can be gone to from here (never the one shown). */
  can?: number[];
  onGo$?: QRL<(step: 1 | 2 | 3 | 4) => void>;
  disabled?: boolean;
  /** Steps of another kind: their names, and what a test calls them. */
  names?: readonly string[];
  testid?: string;
}>(({ at, can = [], onGo$, disabled = false, names = STEP_NAMES, testid = "agreement-step" }) => (
  <ol
    class="flex flex-wrap items-center gap-2"
    aria-label="Steps"
    data-testid={`${testid}s`}
  >
    {names.map((name, i) => {
      const n = (i + 1) as 1 | 2 | 3 | 4;
      const here = n === at;
      const go = !here && can.includes(n) && !!onGo$;
      const done = n < at;
      // The one shown has a ring around it; the others a hairline. Never
      // color alone: a finished step has a tick where its number was.
      const look = here
        ? "font-semibold text-fg shadow-[inset_0_0_0_2px_var(--v-fg)]"
        : go
          ? "font-medium text-fg-2 shadow-[inset_0_0_0_1px_var(--v-inset-line)] hover:text-fg hover:shadow-[inset_0_0_0_1px_var(--v-control-line)]"
          : "font-medium text-fg-2 shadow-[inset_0_0_0_1px_var(--v-inset-line)]";
      const inside = (
        <>
          <span
            aria-hidden="true"
            class={[
              "flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-[14px] font-semibold",
              here
                ? "bg-accent text-on-accent"
                : done
                  ? "bg-inset text-ok"
                  : "bg-inset text-fg-2",
            ]}
          >
            {done ? (
              <svg
                class="h-[15px] w-[15px]"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                stroke-width="2.4"
                stroke-linecap="round"
                stroke-linejoin="round"
              >
                <path d="M5 12l5 5 9-10" />
              </svg>
            ) : (
              n
            )}
          </span>
          {/* In a narrow window only the step shown keeps its name. */}
          <span class={here ? "" : "max-[600px]:sr-only"}>
            {done && <span class="sr-only">Done: </span>}
            {name}
          </span>
        </>
      );
      const shape = `flex min-h-11 items-center gap-2 rounded-full py-1 pl-2 text-[15px] ${here ? "pr-[18px]" : "pr-[18px] max-[600px]:pr-2"}`;
      return (
        <li key={n} aria-current={here ? "step" : undefined}>
          {go ? (
            <button
              type="button"
              disabled={disabled}
              class={["v-focus transition-shadow", shape, look]}
              onClick$={() => onGo$?.(n)}
              data-testid={`${testid}-${n}`}
            >
              {inside}
            </button>
          ) : (
            <span class={[shape, look]} data-testid={`${testid}-${n}`}>
              {inside}
            </span>
          )}
        </li>
      );
    })}
  </ol>
));
