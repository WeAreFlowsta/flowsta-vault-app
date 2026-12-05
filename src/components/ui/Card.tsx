/**
 * The Vault 2.0 surfaces, from the theme tokens (src/theme.css):
 * - Card: a section of a page;
 * - Inset: a row or a box inside a card (pass `selected` for the chosen one of a group);
 * - SectionLabel: the small capital label that names a card's content.
 */
import { component$, Slot } from "@builder.io/qwik";

export const Card = component$<{ class?: string; "data-testid"?: string }>(({ class: extra = "", ...rest }) => (
  <div
    data-testid={rest["data-testid"]}
    class={`v-surface-shadow flex flex-col gap-3.5 rounded-3xl border border-surface-line bg-surface px-[22px] py-5 ${extra}`}
  >
    <Slot />
  </div>
));

export const Inset = component$<{ selected?: boolean; class?: string; "data-testid"?: string }>(
  ({ selected = false, class: extra = "", ...rest }) => (
    <div
      data-testid={rest["data-testid"]}
      class={`rounded-[18px] px-4 py-3.5 ${selected ? "border-2 border-selected-line bg-selected" : "border border-inset-line bg-inset"} ${extra}`}
    >
      <Slot />
    </div>
  ),
);

export const SectionLabel = component$<{ class?: string }>(({ class: extra = "" }) => (
  <span class={`text-xs font-bold uppercase tracking-[0.12em] text-label ${extra}`}>
    <Slot />
  </span>
));
