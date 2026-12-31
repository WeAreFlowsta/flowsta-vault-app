/**
 * A list inside a card: rows with a thin divider between them, in place of
 * a box around each one.
 * - Rows: the list. Put it in a `Card` with `class="!p-3"`, or straight on a page.
 * - Row: one line of it. With `onClick$` or `href` the whole row is pressed
 *   and takes a hover ground; without, it is only read. `open` gives it the
 *   ground of what is open in a list.
 * Slots: `lead` (a picture or an icon, 44 across), the default slot (a title
 * and a second line: use `RowTitle` and `RowNote`), `end` (a state, a button).
 */
import { component$, Slot, type QRL } from "@builder.io/qwik";
import { StillWorking } from "./StillWorking";

export const Rows = component$<{ class?: string; "data-testid"?: string }>(
  ({ class: extra = "", ...rest }) => (
    <div data-testid={rest["data-testid"]} class={`v-rows flex flex-col ${extra}`}>
      <Slot />
    </div>
  ),
);

interface RowProps {
  onClick$?: QRL<() => void>;
  href?: string;
  open?: boolean;
  /** In a narrow window what is at the end goes under the words, which keep their width. */
  wrap?: boolean;
  class?: string;
  "data-testid"?: string;
}

/** For a state at the end of a row: in a narrow window it stands under the words, in line with them. The row needs `wrap`. */
export const UNDER = "shrink-0 max-[480px]:-mt-2 max-[480px]:w-full max-[480px]:pl-[59px]";

const BASE =
  "v-row relative flex w-full items-center gap-[15px] rounded-2xl px-3.5 py-[13px] text-left";

export const Row = component$<RowProps>(({ onClick$, href, open = false, wrap = false, class: extra = "", ...rest }) => {
  const ground = `${open ? "bg-open" : ""} ${wrap ? "max-[640px]:flex-wrap" : ""}`;
  const inside = (
    <>
      <Slot name="lead" />
      <div class={`flex min-w-0 flex-1 flex-col ${wrap ? "max-[640px]:min-w-[min(180px,60%)]" : ""}`}>
        <Slot />
      </div>
      <Slot name="end" />
    </>
  );
  if (href)
    return (
      <a href={href} data-testid={rest["data-testid"]} class={`${BASE} v-focus hover:bg-hover ${ground} ${extra}`}>
        {inside}
      </a>
    );
  if (onClick$)
    return (
      <button type="button" onClick$={onClick$} data-testid={rest["data-testid"]} class={`${BASE} v-focus hover:bg-hover ${ground} ${extra}`}>
        {inside}
      </button>
    );
  return (
    <div data-testid={rest["data-testid"]} class={`${BASE} ${ground} ${extra}`}>
      {inside}
    </div>
  );
});

export const RowTitle = component$<{ class?: string }>(({ class: extra = "" }) => (
  <span class={`text-[16.5px] font-semibold text-fg [overflow-wrap:anywhere] ${extra}`}>
    <Slot />
  </span>
));

export const RowNote = component$<{ class?: string }>(({ class: extra = "" }) => (
  <span class={`text-[14.5px] text-fg-2 [overflow-wrap:anywhere] ${extra}`}>
    <Slot />
  </span>
));

/** Nothing here yet: a picture (the default slot), one line, and what to do about it. */
export const Empty = component$<{ title: string; class?: string; "data-testid"?: string }>(
  ({ title, class: extra = "", ...rest }) => (
    <div data-testid={rest["data-testid"]} class={`flex flex-col items-center gap-3 px-6 py-10 text-center ${extra}`}>
      <Slot />
      <span class="text-[19px] font-semibold text-fg">{title}</span>
      <span class="max-w-[46ch] text-[15px] text-fg-2 empty:hidden">
        <Slot name="note" />
      </span>
      <div class="flex flex-wrap justify-center gap-3 empty:hidden">
        <Slot name="actions" />
      </div>
    </div>
  ),
);

/** Lines standing in for words that are on their way. */
export const Skeleton = component$<{ lines?: number; class?: string }>(
  ({ lines = 3, class: extra = "" }) => (
    <div aria-hidden="true" class={`flex flex-col gap-3.5 ${extra}`}>
      {Array.from({ length: lines }, (_, i) => (
        <span
          key={i}
          class="block h-3.5 rounded-[9px] bg-inset"
          style={{ width: `${[72, 94, 58, 86, 66][i % 5]}%` }}
        />
      ))}
    </div>
  ),
);

/**
 * A list that is on its way: rows of the list's own shape (a picture and two
 * lines) and a line that says what is being read, so the page never shows
 * bare bars. `words` is said to a screen reader as well.
 */
export const Loading = component$<{ words: string; rows?: number; explained?: boolean; "data-testid"?: string }>(
  ({ words, rows = 3, explained = false, ...rest }) => (
    <div role="status" data-testid={rest["data-testid"]} class="flex flex-col">
      <span class="px-3.5 pb-1 pt-2 text-[14.5px] text-fg-2">{words}</span>
      {/* `explained`: the words already say how long it can take. */}
      {!explained && (
        <span class="px-3.5 empty:hidden">
          <StillWorking when line="Still getting it. It shows up here by itself." />
        </span>
      )}
      <div aria-hidden="true" class="v-rows flex animate-pulse flex-col motion-reduce:animate-none">
        {Array.from({ length: rows }, (_, i) => (
          <div key={i} class="v-row flex items-center gap-[15px] px-3.5 py-[13px]">
            <span class="block h-11 w-11 shrink-0 rounded-full bg-inset" />
            <span class="flex min-w-0 flex-1 flex-col gap-2.5">
              <span class="block h-3.5 rounded-[9px] bg-inset" style={{ width: `${[38, 52, 30][i % 3]}%` }} />
              <span class="block h-3 rounded-[9px] bg-inset" style={{ width: `${[64, 46, 58][i % 3]}%` }} />
            </span>
          </div>
        ))}
      </div>
    </div>
  ),
);
