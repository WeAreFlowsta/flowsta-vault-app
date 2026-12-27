/**
 * Callout - the notice the older pages use. It now draws the Vault 2.0
 * alert (ui/Alert): a tinted box in one of four tones, with the tone's own
 * shape as its icon so the tone reads without color.
 *
 *   info, premium -> info · success -> ok · warning -> warn · danger -> bad
 *
 * The title says what happened; the body is the default slot. The optional
 * action is a button in the matching look; a notice that asks for one thing
 * shows it as the primary button.
 *
 *   <Callout intent="info" title="What 'Disconnect' Does"> ...body... </Callout>
 */
import { component$, Slot, type QRL } from "@builder.io/qwik";
import { GlassButton } from "~/components/common/GlassButton";
import { ToneIcon, type Tone } from "~/components/ui/Alert";

export type CalloutIntent = "info" | "success" | "warning" | "danger" | "premium";

interface CalloutProps {
  intent: CalloutIntent;
  title?: string;
  /** Override the default per-intent icon with an outline-svg `d` path. */
  iconPath?: string;
  /** Top-of-page banner spacing (mb-6). Visual is otherwise identical. */
  banner?: boolean;
  /** Primary CTA - rendered as an intent-matched GlassButton. */
  actionLabel?: string;
  onAction$?: QRL<() => void>;
  /** Secondary "Later" / "Dismiss" text link. */
  dismissLabel?: string;
  /** Show a close (×) button top-right. Also fires onDismiss$. */
  dismissible?: boolean;
  onDismiss$?: QRL<() => void>;
  class?: string;
  /** For the UI tests: lands on the root as data-testid. */
  testId?: string;
}

type BtnVariant = "primary" | "info" | "success" | "warning" | "danger";

interface IntentCfg {
  /** the box: tint and border */
  wrap: string;
  /** the tone whose icon and ink it takes */
  tone: Tone;
  /** icon color, for a caller's own icon */
  icon: string;
  /** matching GlassButton variant */
  btn: BtnVariant;
}

// Whole class strings per intent: Tailwind only emits classes it can read
// literally, so these must NOT be built by interpolation.
const INTENT: Record<CalloutIntent, IntentCfg> = {
  // The action of info and premium is a primary button: a notice asks for
  // one thing, and it should look like every other primary action.
  info: { wrap: "shadow-[inset_0_0_0_1px_var(--v-info-line)] bg-info-soft", tone: "info", icon: "text-info", btn: "primary" },
  success: { wrap: "shadow-[inset_0_0_0_1px_var(--v-ok-line)] bg-ok-soft", tone: "ok", icon: "text-ok", btn: "success" },
  warning: { wrap: "shadow-[inset_0_0_0_1px_var(--v-warn-line)] bg-warn-soft", tone: "warn", icon: "text-warn", btn: "warning" },
  danger: { wrap: "shadow-[inset_0_0_0_1px_var(--v-bad-line)] bg-bad-soft", tone: "bad", icon: "text-bad", btn: "danger" },
  premium: { wrap: "shadow-[inset_0_0_0_1px_var(--v-info-line)] bg-info-soft", tone: "info", icon: "text-info", btn: "primary" },
};

export default component$<CalloutProps>((props) => {
  const {
    intent,
    title,
    iconPath,
    banner,
    actionLabel,
    onAction$,
    dismissLabel,
    dismissible,
    onDismiss$,
    class: className = "",
    testId,
  } = props;
  const c = INTENT[intent];

  return (
    <div
      class={`rounded-[22px] py-4 pl-5 pr-[18px] ${c.wrap} ${banner ? "mb-6" : ""} ${className}`}
      data-testid={testId}
    >
      <div class="flex items-start gap-3.5">
        {iconPath ? (
          <svg aria-hidden="true" class={`mt-px h-[22px] w-[22px] shrink-0 ${c.icon}`} fill="none" stroke="currentColor" viewBox="0 0 24 24">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d={iconPath} />
          </svg>
        ) : (
          <ToneIcon tone={c.tone} />
        )}

        <div class="min-w-0 flex-1">
          {title && <h3 class="text-base font-semibold leading-snug text-fg">{title}</h3>}
          <div class={`text-[15px] leading-normal text-fg-2 ${title ? "mt-[3px]" : ""}`}>
            <Slot />
          </div>

          {(actionLabel || dismissLabel) && (
            <div class="mt-3 flex flex-wrap items-center justify-end gap-2">
              {dismissLabel && (
                <button
                  type="button"
                  onClick$={onDismiss$}
                  class="v-focus min-h-11 rounded-full px-3 text-[15px] font-bold text-link transition-colors hover:text-link-hover"
                >
                  {dismissLabel}
                </button>
              )}
              {actionLabel && (
                <GlassButton variant={c.btn} onClick$={onAction$}>
                  {actionLabel}
                </GlassButton>
              )}
            </div>
          )}
        </div>

        {dismissible && (
          <button
            type="button"
            onClick$={onDismiss$}
            aria-label="Dismiss"
            class="v-focus shrink-0 rounded text-fg-2 transition-colors hover:text-fg"
          >
            <svg class="w-5 h-5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path
                stroke-linecap="round"
                stroke-linejoin="round"
                stroke-width="2"
                d="M6 18L18 6M6 6l12 12"
              />
            </svg>
          </button>
        )}
      </div>
    </div>
  );
});
