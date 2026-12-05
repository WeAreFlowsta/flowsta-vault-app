/**
 * The Vault 2.0 button. Three kinds:
 * - primary: the one main action of a card, row or dialog (it goes on the right);
 * - secondary: every other action;
 * - quiet: an action that reads as a link (no outline).
 * Colors come from the theme tokens (src/theme.css), so it works in both themes.
 * Never smaller than 44px tall: that is the smallest target a finger hits.
 */
import { component$, Slot, type QRL } from "@builder.io/qwik";

interface ButtonProps {
  kind?: "primary" | "secondary" | "quiet";
  /** 44 for a row or a card, 48 for the one action of a page. */
  size?: 44 | 48;
  /** Fills the width of its container, text centered. */
  wide?: boolean;
  onClick$?: QRL<() => void>;
  disabled?: boolean;
  type?: "button" | "submit" | "reset";
  title?: string;
  class?: string;
  "data-testid"?: string;
}

const KIND = {
  primary: "border border-transparent bg-accent text-on-accent font-bold hover:bg-accent-hover px-[22px]",
  secondary: "border border-control-line bg-transparent text-fg font-medium hover:border-accent px-[18px]",
  quiet: "border border-transparent bg-transparent text-link font-bold hover:text-link-hover px-3",
} as const;

export const Button = component$<ButtonProps>(
  ({ kind = "secondary", size = 44, wide = false, onClick$, disabled = false, type = "button", title, class: extra = "", ...rest }) => {
    const height = size === 48 ? "min-h-12" : "min-h-11";
    const width = wide ? "flex w-full justify-center" : "inline-flex";
    return (
      <button
        type={type}
        title={title}
        disabled={disabled}
        data-testid={rest["data-testid"]}
        onClick$={onClick$}
        class={`v-focus ${width} ${height} items-center gap-2 rounded-full text-[15px] transition-colors disabled:pointer-events-none disabled:opacity-50 ${KIND[kind]} ${extra}`}
      >
        <Slot />
      </button>
    );
  },
);
