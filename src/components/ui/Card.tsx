/**
 * The Vault 2.0 surfaces, from the theme tokens (src/theme.css):
 * - Card: a section of a page;
 * - Inset: a box inside a card (pass `selected` for the picked one of a group);
 * - SectionLabel: the title of a card or a part of a page, in sentence case.
 */
import { component$, Slot } from "@builder.io/qwik";

export const Card = component$<{ class?: string; "data-testid"?: string }>(({ class: extra = "", ...rest }) => (
  <div
    data-testid={rest["data-testid"]}
    class={`v-card flex flex-col gap-3.5 rounded-3xl px-[26px] py-6 ${extra}`}
  >
    <Slot />
  </div>
));

export const Inset = component$<{ selected?: boolean; class?: string; "data-testid"?: string }>(
  ({ selected = false, class: extra = "", ...rest }) => (
    <div
      data-testid={rest["data-testid"]}
      class={`rounded-[22px] bg-inset px-5 py-3.5 ${selected ? "shadow-[inset_0_0_0_2px_var(--v-selected-line)]" : ""} ${extra}`}
    >
      <Slot />
    </div>
  ),
);

export const SectionLabel = component$<{ class?: string }>(({ class: extra = "" }) => (
  <span class={`text-[17px] font-semibold leading-snug text-fg ${extra}`}>
    <Slot />
  </span>
));
