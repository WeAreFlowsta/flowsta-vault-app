/**
 * PillButton - the compact companion to GlassButton, for the actions in a
 * row (Edit thumbnail / Amend / Revoke). GlassButton for full-size actions;
 * PillButton for inline, row-level ones. Primary is filled; secondary is
 * outlined, and its hover accent says the intent (amber = edit, sky =
 * view/act, red = destructive, green = grant). Colors are theme tokens.
 */
import { component$, Slot, type QRL } from "@builder.io/qwik";

interface PillButtonProps {
  variant?: "primary" | "secondary" | "danger";
  /** Hover accent for secondary pills. */
  accent?: "amber" | "sky" | "red" | "green" | "none";
  onClick$?: QRL<() => void>;
  class?: string;
  disabled?: boolean;
  title?: string;
  type?: "button" | "submit" | "reset";
}

const ACCENT_HOVER: Record<string, string> = {
  amber: "hover:border-warn hover:text-warn",
  sky: "hover:border-info hover:text-info",
  red: "hover:border-bad hover:text-bad",
  green: "hover:border-ok hover:text-ok",
  none: "hover:border-accent",
};

export const PillButton = component$<PillButtonProps>(
  ({ variant = "secondary", accent = "none", onClick$, class: className = "", disabled = false, title, type = "button" }) => {
    const base =
      "v-focus inline-flex min-h-8 items-center gap-1.5 rounded-full px-3 py-1 text-xs font-medium transition-colors disabled:opacity-50 disabled:pointer-events-none";
    const look =
      variant === "primary"
        ? "border border-transparent bg-accent font-bold text-on-accent hover:bg-accent-hover"
        : variant === "danger"
          ? "border border-bad-line bg-bad-soft text-bad hover:border-bad"
          : `border border-control-line bg-transparent text-fg ${ACCENT_HOVER[accent]}`;
    return (
      <button
        type={type}
        title={title}
        disabled={disabled}
        class={`${base} ${look} ${className}`}
        onClick$={onClick$}
      >
        <Slot />
      </button>
    );
  },
);
