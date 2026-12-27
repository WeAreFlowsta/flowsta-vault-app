/**
 * The full-size button the older pages use. Its name is from the glass look
 * it had before Vault 2.0; it now draws the same button as ui/Button, from
 * the theme tokens (src/theme.css), so every page that uses it follows the
 * theme. New code uses ui/Button.
 *
 * - primary: the one main action;
 * - secondary, warning, success, info: every other action, a soft fill
 *   (strong color is for states, not for buttons);
 * - danger: what cannot be undone, outlined.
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
  primary: "v-btn",
  secondary: "bg-inset text-fg hover:brightness-110",
  success: "bg-inset text-fg hover:brightness-110",
  danger: "bg-transparent text-bad shadow-[inset_0_0_0_1px_var(--v-bad)] hover:bg-bad-soft",
  warning: "bg-inset text-fg hover:brightness-110",
  info: "bg-inset text-fg hover:brightness-110",
};

export const GlassButton = component$<GlassButtonProps>(
  ({ variant = "primary", onClick$, class: className = "", disabled = false, type = "button", testId }) => (
    <button
      onClick$={onClick$}
      type={type}
      class={`v-focus flex min-h-11 items-center justify-center gap-2 rounded-full px-5 text-[15px] font-semibold transition-colors disabled:pointer-events-none disabled:cursor-not-allowed disabled:opacity-45 ${VARIANT[variant] ?? VARIANT.primary} ${className}`}
      disabled={disabled}
      data-testid={testId}
    >
      <Slot />
    </button>
  ),
);
