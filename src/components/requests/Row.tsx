/** One fact on a line, label left and value right: for the long lists of a manifest. */
import { component$ } from "@builder.io/qwik";

export const Fact = component$<{ label: string; value: string; mono?: boolean }>(({ label, value, mono = false }) => (
  <div class="flex items-baseline justify-between gap-4">
    <span class="shrink-0 text-[13px] text-label">{label}</span>
    <span class={`min-w-0 text-right text-sm text-fg [overflow-wrap:anywhere] ${mono ? "font-mono" : ""}`}>{value}</span>
  </div>
));
