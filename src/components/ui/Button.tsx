/**
 * The Vault 2.0 button. Five kinds:
 * - primary: the one main action of a card, row or dialog (it goes on the right);
 * - secondary: every other action, a soft fill;
 * - quiet: an action that reads as a link;
 * - danger: what cannot be undone, outlined on a page;
 * - danger-filled: the same, as the main button of the dialog that asks.
 * `busy` shows the turning ring and takes no press until the work is done.
 * Colors come from the theme tokens (src/theme.css), so it works in both themes.
 * Never smaller than 44px tall: that is the smallest target a finger hits.
 */
import { component$, Slot, type QRL } from "@builder.io/qwik";

interface ButtonProps {
  kind?: "primary" | "secondary" | "quiet" | "danger" | "danger-filled";
  /** 44 for a row or a card, 50 for a page's own buttons (48 is the same). */
  size?: 44 | 48 | 50;
  /** Fills the width of its container, text centered. */
  wide?: boolean;
  /** The work is going: a turning ring, and no press. */
  busy?: boolean;
  onClick$?: QRL<() => void>;
  disabled?: boolean;
  type?: "button" | "submit" | "reset";
  title?: string;
  /** What a screen reader says, where the same word is on more than one button. */
  label?: string;
  class?: string;
  "data-testid"?: string;
}

const KIND = {
  primary: "v-btn",
  secondary: "bg-inset text-fg hover:brightness-110",
  quiet: "bg-transparent text-link hover:text-link-hover",
  danger: "bg-transparent text-bad shadow-[inset_0_0_0_1px_var(--v-bad)] hover:bg-bad-soft",
  "danger-filled": "bg-danger text-on-danger v-danger-shadow hover:brightness-110",
} as const;

export const Button = component$<ButtonProps>(
  ({ kind = "secondary", size = 44, wide = false, busy = false, onClick$, disabled = false, type = "button", title, label, class: extra = "", ...rest }) => {
    const big = size !== 44;
    const height = big ? "min-h-[50px] text-base" : "min-h-11 text-[15px]";
    const pad = kind === "quiet" ? "px-3" : big ? "px-6" : "px-5";
    const width = wide ? "flex w-full" : "inline-flex";
    return (
      <button
        type={type}
        title={title}
        aria-label={label}
        disabled={disabled || busy}
        aria-busy={busy || undefined}
        data-testid={rest["data-testid"]}
        onClick$={onClick$}
        class={`v-focus ${width} ${height} ${pad} flex-none items-center justify-center gap-[9px] rounded-full font-semibold transition-colors disabled:pointer-events-none ${busy ? "" : "disabled:opacity-45"} ${KIND[kind]} ${extra}`}
      >
        {busy && <span aria-hidden="true" class="v-spin" />}
        <Slot />
      </button>
    );
  },
);
