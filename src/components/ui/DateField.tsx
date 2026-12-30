/**
 * A day picked from a calendar that is part of the page. The system's own
 * date pop-up is not used: on Linux it stays open after a day is picked
 * and takes the next click. This one closes when a day is picked, and a
 * click anywhere else closes it and still does what that click was for.
 */
import {
  component$,
  useOnDocument,
  useSignal,
  $,
  type QRL,
} from "@builder.io/qwik";
import {
  MONTHS,
  dayInWords,
  monthMoved,
  partsOf,
  pickable,
  today,
  weeksOf,
} from "~/lib/calendar";

const WEEKDAYS = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];
const STEP =
  "v-focus flex h-11 w-11 items-center justify-center rounded-full text-xl text-fg hover:bg-inset";

export const DateField = component$<{
  label: string;
  /** "2026-12-29", or "" for none. */
  value: string;
  /** The first day that can be picked, where a past day makes no sense. */
  first?: string;
  onPick$: QRL<(value: string) => void>;
  "data-testid"?: string;
}>(({ label, value, first, onPick$, ...rest }) => {
  const id = rest["data-testid"] ?? "date";
  const root = useSignal<HTMLElement>();
  const open = useSignal(false);
  const year = useSignal(0);
  const month = useSignal(1);

  // A press anywhere outside closes it, and goes on to what was pressed.
  useOnDocument(
    "pointerdown",
    $((event) => {
      if (open.value && !root.value?.contains(event.target as Node))
        open.value = false;
    }),
  );

  const toggle = $(() => {
    if (!open.value) {
      const at = partsOf(value) ?? partsOf(today())!;
      year.value = at.year;
      month.value = at.month;
    }
    open.value = !open.value;
  });
  const move = $((by: number) => {
    const to = monthMoved(year.value, month.value, by);
    year.value = to.year;
    month.value = to.month;
  });
  const pick = $(async (iso: string) => {
    open.value = false;
    await onPick$(iso);
  });
  const now = today();

  return (
    <div
      ref={root}
      class="relative flex min-w-0 flex-1 flex-col gap-[7px]"
      onKeyDown$={(event) => {
        if (event.key === "Escape") open.value = false;
      }}
    >
      <span class="text-[15px] font-semibold text-fg">{label}</span>
      <button
        type="button"
        class={`v-focus flex min-h-[50px] w-full items-center gap-[11px] rounded-full bg-field pl-5 pr-4 text-left text-base font-medium ${open.value ? "shadow-[inset_0_0_0_1.5px_var(--v-fg)]" : "shadow-[inset_0_0_0_1px_var(--v-control-line)] hover:shadow-[inset_0_0_0_1.5px_var(--v-fg)]"} ${value ? "text-fg" : "text-fg-2"}`}
        aria-haspopup="dialog"
        aria-expanded={open.value}
        onClick$={toggle}
        data-testid={id}
        data-value={value}
      >
        <span class="min-w-0 flex-1 truncate">{dayInWords(value) || "Pick a date"}</span>
        <svg aria-hidden="true" width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="flex-none text-fg-2">
          <rect x="3.5" y="5" width="17" height="15.5" rx="3" />
          <path d="M3.5 10h17M8 3v4M16 3v4" />
        </svg>
      </button>
      {open.value && (
        <div
          role="dialog"
          aria-label={label}
          class="v-pop-shadow absolute left-0 top-[calc(100%+8px)] z-30 flex w-[322px] max-w-[calc(100vw-32px)] flex-col gap-1 rounded-[26px] bg-pop p-3"
          data-testid={`${id}-calendar`}
        >
          <div class="flex items-center justify-between gap-1">
            <button
              type="button"
              class={STEP}
              aria-label="The month before"
              onClick$={() => move(-1)}
              data-testid={`${id}-before`}
            >
              ‹
            </button>
            <span
              class="font-semibold text-fg"
              data-testid={`${id}-month`}
            >
              {MONTHS[month.value - 1]} {year.value}
            </span>
            <button
              type="button"
              class={STEP}
              aria-label="The month after"
              onClick$={() => move(1)}
              data-testid={`${id}-after`}
            >
              ›
            </button>
          </div>
          <div class="grid grid-cols-7 gap-0.5 text-center">
            {WEEKDAYS.map((name) => (
              <span key={name} class="py-1 text-[13px] text-fg-2">
                {name}
              </span>
            ))}
            {weeksOf(year.value, month.value)
              .flat()
              .map((day) => (
                <button
                  key={day.iso}
                  type="button"
                  disabled={!pickable(day.iso, first)}
                  class={[
                    "v-focus mx-auto flex h-[42px] w-[42px] items-center justify-center rounded-full text-[15px] tabular-nums",
                    day.iso === value
                      ? "bg-accent font-semibold text-on-accent"
                      : !pickable(day.iso, first)
                        ? "text-fg-2 opacity-40"
                        : day.inMonth
                        ? "text-fg hover:bg-inset"
                        : "text-fg-2 hover:bg-inset",
                    day.iso === now && day.iso !== value
                      ? "border border-control-line"
                      : "border border-transparent",
                  ].join(" ")}
                  aria-label={dayInWords(day.iso)}
                  aria-pressed={day.iso === value}
                  onClick$={() => pick(day.iso)}
                  data-testid={`${id}-day`}
                  data-day={day.iso}
                >
                  {day.day}
                </button>
              ))}
          </div>
          {value && (
            <div class="mt-1.5 flex">
              <button
                type="button"
                class="v-focus min-h-11 flex-1 rounded-full font-semibold text-link hover:bg-inset"
                onClick$={() => pick("")}
                data-testid={`${id}-clear`}
              >
                No date
              </button>
            </div>
          )}
        </div>
      )}
    </div>
  );
});
