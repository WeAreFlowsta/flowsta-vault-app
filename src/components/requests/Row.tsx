/**
 * The parts request dialogs share:
 * - Row: one fact, a small label over its value;
 * - Fact: one fact on a line, label left and value right;
 * - Caution: the line that says what approving costs.
 */
import { component$, Slot } from "@builder.io/qwik";

export const Row = component$<{ label: string; value: string; strong?: boolean }>(({ label, value, strong = false }) => (
  <div class="flex flex-col gap-0.5">
    <span class="text-xs font-bold uppercase tracking-[0.12em] text-label">{label}</span>
    <span class={`text-[15px] [overflow-wrap:anywhere] ${strong ? "font-bold text-fg" : "text-fg-2"}`}>{value}</span>
  </div>
));

export const Fact = component$<{ label: string; value: string; mono?: boolean }>(({ label, value, mono = false }) => (
  <div class="flex items-baseline justify-between gap-4">
    <span class="shrink-0 text-[13px] text-label">{label}</span>
    <span class={`min-w-0 text-right text-sm text-fg [overflow-wrap:anywhere] ${mono ? "font-mono" : ""}`}>{value}</span>
  </div>
));

export const Caution = component$(() => (
  <p class="rounded-[14px] border border-warn-line bg-warn-soft px-3.5 py-2.5 text-[13px] leading-relaxed text-fg">
    <Slot />
  </p>
));
