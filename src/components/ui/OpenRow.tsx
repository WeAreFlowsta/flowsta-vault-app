/**
 * A row of a list that opens in place, and what stands in it: a name and one
 * line; pressed, what is inside shows under it. The page keeps which one is
 * open, one at a time. Put it in `Rows` in a `Card` with `class="!p-3"`.
 * - OpenRow: the row. Slot `lead` is its picture, the default slot what is inside.
 * - Acts: the buttons at the end of what is inside.
 * - Letter: the picture of an app or a site that has none of its own.
 */
import { component$, Slot, type QRL } from "@builder.io/qwik";
import { RowNote, RowTitle } from "~/components/ui/Row";

export const OpenRow = component$<{ name: string; line: string; open: boolean; onFlip$: QRL<() => void>; "data-testid"?: string }>(({ name, line, open, onFlip$, ...rest }) => (
  <div class={`v-row relative flex flex-col ${open ? "my-1 rounded-[22px] bg-open" : ""}`} data-testid={rest["data-testid"]} data-name={name} data-open={open || undefined}>
    <button type="button" aria-expanded={open} onClick$={onFlip$} class={`v-focus flex w-full items-center gap-[15px] rounded-2xl px-3.5 py-[13px] text-left ${open ? "" : "hover:bg-hover"}`}>
      <Slot name="lead" />
      <span class="flex min-w-0 flex-1 flex-col">
        <RowTitle>{name}</RowTitle>
        <RowNote>{line}</RowNote>
      </span>
      <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class={`flex-none text-fg-2 motion-safe:transition-transform ${open ? "rotate-180" : ""}`}>
        <path d="M19 9l-7 7-7-7" />
      </svg>
    </button>
    {/* Always in the page, so the rows stay beside each other in it: what is closed is not shown. */}
    <div class={open ? "flex flex-col gap-3.5 px-3.5 pb-[18px] pt-0.5 text-[15.5px] text-fg min-[641px]:pl-[73px]" : "hidden"}>
      <Slot />
    </div>
  </div>
));

export const Acts = component$(() => (
  <div class="mt-1 flex flex-wrap gap-2.5 [&>button]:whitespace-nowrap max-[640px]:[&>button]:flex-1 max-[640px]:[&>button]:px-3">
    <Slot />
  </div>
));

export const Letter = component$<{ name: string }>(({ name }) => (
  <span aria-hidden="true" class="flex h-11 w-11 shrink-0 items-center justify-center rounded-[14px] bg-accent text-[19px] font-bold text-on-accent">
    {name.charAt(0).toUpperCase() || "?"}
  </span>
));
