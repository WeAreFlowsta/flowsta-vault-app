/**
 * A state said in a few words, with a shape as well as a color so it reads
 * without color: a circle (fine), a diamond (waiting), a triangle (needs
 * care), a square (off or ended). Used for an agreement's state, a device's
 * sync state, and the three lights at the bottom of the menu.
 */
import { component$, Slot } from "@builder.io/qwik";

export type Mark = "ok" | "wait" | "warn" | "off";

const INK: Record<Mark, string> = { ok: "text-ok", wait: "text-info", warn: "text-warn", off: "text-fg-2" };

export const StateMark = component$<{ mark?: Mark; class?: string; "data-testid"?: string }>(({ mark = "ok", class: extra = "", "data-testid": testId }) => (
  <span data-testid={testId} class={`inline-flex items-center gap-2 whitespace-nowrap text-[14.5px] font-semibold text-fg ${extra}`}>
    <svg aria-hidden="true" width="12" height="12" viewBox="0 0 12 12" fill="currentColor" class={`shrink-0 ${INK[mark]}`}>
      {mark === "ok" && <circle cx="6" cy="6" r="5" />}
      {mark === "wait" && <rect x="1.5" y="1.5" width="9" height="9" rx="2" transform="rotate(45 6 6)" />}
      {mark === "warn" && <path d="M6 1l5 9.5H1z" />}
      {mark === "off" && <rect x="1.5" y="1.5" width="9" height="9" rx="1" />}
    </svg>
    <Slot />
  </span>
));
