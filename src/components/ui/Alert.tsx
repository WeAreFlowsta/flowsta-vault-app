/**
 * The one alert of Vault 2.0. It replaces the amber bar, the blue bar, the
 * red corner box and the orange pill.
 *
 * Four tones, each with its own shape as well as its color, so the tone
 * reads without color:
 * - info: something to know or do, no hurry (a circle with an i);
 * - ok:   something the person was waiting on has finished (a circle with a tick);
 * - warn: something that costs the person if they miss it (a triangle);
 * - bad:  something failed (an octagon with a cross). Says what happened,
 *         what did not change, and what to do next.
 *
 * The title says what happened. The default slot is one optional line.
 * The "actions" slot holds at most two buttons, the main one last (on the right).
 */
import { component$, Slot } from "@builder.io/qwik";

export type Tone = "info" | "ok" | "warn" | "bad";

const BOX: Record<Tone, string> = {
  info: "shadow-[inset_0_0_0_1px_var(--v-info-line)] bg-info-soft",
  ok: "shadow-[inset_0_0_0_1px_var(--v-ok-line)] bg-ok-soft",
  warn: "shadow-[inset_0_0_0_1px_var(--v-warn-line)] bg-warn-soft",
  bad: "shadow-[inset_0_0_0_1px_var(--v-bad-line)] bg-bad-soft",
};
const INK: Record<Tone, string> = { info: "text-info", ok: "text-ok", warn: "text-warn", bad: "text-bad" };

export const ToneIcon = component$<{ tone: Tone; size?: number }>(({ tone, size = 22 }) => (
  <svg
    aria-hidden="true"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="2"
    stroke-linecap="round"
    stroke-linejoin="round"
    class={`mt-px shrink-0 ${INK[tone]}`}
  >
    {tone === "info" && (
      <>
        <circle cx="12" cy="12" r="9" />
        <path d="M12 11v5" />
        <path d="M12 7.5v.5" />
      </>
    )}
    {tone === "ok" && (
      <>
        <circle cx="12" cy="12" r="9" />
        <path d="M8.5 12.5l2.5 2.5 4.5-5" />
      </>
    )}
    {tone === "warn" && (
      <>
        <path d="M12 4l9 15.5H3z" />
        <path d="M12 10v4.5" />
        <path d="M12 17v.5" />
      </>
    )}
    {tone === "bad" && (
      <>
        <path d="M8.3 3h7.4L21 8.3v7.4L15.7 21H8.3L3 15.7V8.3z" />
        <path d="M9 9l6 6" />
        <path d="M15 9l-6 6" />
      </>
    )}
  </svg>
));

interface AlertProps {
  tone: Tone;
  title: string;
  class?: string;
  "data-testid"?: string;
}

export const Alert = component$<AlertProps>(({ tone, title, class: extra = "", ...rest }) => (
  <div
    role={tone === "bad" ? "alert" : "status"}
    data-testid={rest["data-testid"]}
    data-tone={tone}
    class={`flex items-start gap-3.5 text-left rounded-[22px] py-4 pl-5 pr-[18px] ${BOX[tone]} ${extra}`}
  >
    <ToneIcon tone={tone} />
    <div class="flex min-w-0 flex-1 flex-col gap-[3px]">
      <span class="text-base font-semibold leading-snug text-fg">{title}</span>
      <span class="text-[15px] leading-normal text-fg-2 empty:hidden">
        <Slot />
      </span>
      <div class="mt-1.5 flex flex-wrap justify-end gap-2 empty:hidden">
        <Slot name="actions" />
      </div>
    </div>
  </div>
));
