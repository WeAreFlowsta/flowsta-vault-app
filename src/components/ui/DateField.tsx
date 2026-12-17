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
  today,
  weeksOf,
} from "~/lib/calendar";

const WEEKDAYS = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];
const STEP =
  "v-focus flex h-9 w-9 items-center justify-center rounded-full text-lg text-fg hover:bg-selected";

export const DateField = component$<{
  label: string;
  /** "2026-12-29", or "" for none. */
  value: string;
  onPick$: QRL<(value: string) => void>;
  "data-testid"?: string;
}>(({ label, value, onPick$, ...rest }) => {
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
      class="relative flex min-w-0 flex-1 flex-col gap-1.5"
      onKeyDown$={(event) => {
        if (event.key === "Escape") open.value = false;
      }}
    >
      <span class="text-[13px] font-bold text-fg-2">{label}</span>
      <button
        type="button"
        class={`v-focus flex min-h-12 w-full items-center rounded-full border border-control-line bg-field px-[18px] text-left text-base ${value ? "text-fg" : "text-fg-2"}`}
        aria-haspopup="dialog"
        aria-expanded={open.value}
        onClick$={toggle}
        data-testid={id}
        data-value={value}
      >
        {dayInWords(value) || "Pick a date"}
      </button>
      {open.value && (
        <div
          role="dialog"
          aria-label={label}
          class="absolute left-0 top-full z-30 mt-1.5 flex w-[308px] flex-col gap-2 rounded-[18px] border border-raised-line bg-raised p-3 shadow-lg"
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
              class="text-[15px] font-bold text-fg"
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
              <span key={name} class="py-1 text-[12px] font-bold text-fg-2">
                {name}
              </span>
            ))}
            {weeksOf(year.value, month.value)
              .flat()
              .map((day) => (
                <button
                  key={day.iso}
                  type="button"
                  class={[
                    "v-focus flex h-9 items-center justify-center rounded-full text-[14px] tabular-nums",
                    day.iso === value
                      ? "bg-accent font-bold text-on-accent"
                      : day.inMonth
                        ? "text-fg hover:bg-selected"
                        : "text-fg-2 opacity-60 hover:bg-selected",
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
            <div class="flex justify-end">
              <button
                type="button"
                class="v-focus rounded-full px-3 py-1.5 text-[14px] font-bold text-link hover:text-link-hover"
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
