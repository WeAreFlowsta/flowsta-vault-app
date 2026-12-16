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
}>(({ at, can = [], onGo$, disabled = false }) => (
  <ol
    class="flex flex-wrap items-center gap-2"
    aria-label="Steps"
    data-testid="agreement-steps"
  >
    {STEP_NAMES.map((name, i) => {
      const n = (i + 1) as 1 | 2 | 3 | 4;
      const here = n === at;
      const go = !here && can.includes(n) && !!onGo$;
      const look = here
        ? "border-selected-line bg-selected font-bold text-fg"
        : go
          ? "border-control-line bg-transparent font-medium text-fg hover:border-accent"
          : "border-inset-line bg-transparent font-medium text-fg-2";
      const inside = (
        <>
          <span
            class={[
              "flex h-6 w-6 shrink-0 items-center justify-center rounded-full border text-[13px] font-bold",
              here ? "border-selected-line" : "border-inset-line",
            ]}
          >
            {n}
          </span>
          <span>{name}</span>
        </>
      );
      return (
        <li key={n} aria-current={here ? "step" : undefined}>
          {go ? (
            <button
              type="button"
              disabled={disabled}
              class={[
                "v-focus flex min-h-11 items-center gap-2 rounded-full border py-1 pl-2 pr-4 text-[15px] transition-colors",
                look,
              ]}
              onClick$={() => onGo$?.(n)}
              data-testid={`agreement-step-${n}`}
            >
              {inside}
            </button>
          ) : (
            <span
              class={[
                "flex min-h-11 items-center gap-2 rounded-full border py-1 pl-2 pr-4 text-[15px]",
                look,
              ]}
              data-testid={`agreement-step-${n}`}
            >
              {inside}
            </span>
          )}
        </li>
      );
    })}
  </ol>
));
