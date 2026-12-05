/**
 * The full-size button the older pages use. Its name is from the glass look
 * it had before Vault 2.0; it now draws the same button as ui/Button, from
 * the theme tokens (src/theme.css), so every page that uses it follows the
 * theme. New code uses ui/Button.
 *
 * - primary: the one main action (filled);
 * - secondary: every other action (outlined);
 * - danger, warning, success, info: an action in that tone (tinted).
 */

import { component$, Slot, type QRL } from "@builder.io/qwik";

interface GlassButtonProps {
  variant?:
    | "primary"
    | "secondary"
    | "success"
    | "danger"
    | "warning"
    | "info";
  onClick$?: QRL<() => void>;
  class?: string;
  disabled?: boolean;
  type?: "button" | "submit" | "reset";
  /** For the UI tests: a stable name that does not change with the copy. */
  testId?: string;
}

// Whole class strings: Tailwind only emits the classes it can read literally.
const VARIANT: Record<NonNullable<GlassButtonProps["variant"]>, string> = {
  primary: "border border-transparent bg-accent font-bold text-on-accent hover:bg-accent-hover",
  secondary: "border border-control-line bg-transparent font-medium text-fg hover:border-accent",
  success: "border border-ok-line bg-ok-soft font-medium text-fg hover:border-ok",
  danger: "border border-bad-line bg-bad-soft font-medium text-fg hover:border-bad",
  warning: "border border-warn-line bg-warn-soft font-medium text-fg hover:border-warn",
  info: "border border-info-line bg-info-soft font-medium text-fg hover:border-info",
};

export const GlassButton = component$<GlassButtonProps>(
  ({ variant = "primary", onClick$, class: className = "", disabled = false, type = "button", testId }) => (
    <button
      onClick$={onClick$}
      type={type}
      class={`v-focus flex min-h-11 items-center justify-center gap-2 rounded-full px-[18px] text-[15px] transition-colors disabled:pointer-events-none disabled:cursor-not-allowed disabled:opacity-50 ${VARIANT[variant] ?? VARIANT.primary} ${className}`}
      disabled={disabled}
      data-testid={testId}
    >
      <Slot />
    </button>
  ),
);
