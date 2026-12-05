/**
 * The Flowsta logo, drawn in the color of the text around it so it shows in
 * both themes. By itself it is the symbol, for a square space; `whole` is the
 * symbol with the drawn word "flowsta" beside it, `size` then being its
 * height. `label` names it for a screen reader.
 */
import { component$ } from "@builder.io/qwik";

/** Width over height of the whole logo's drawing (public/logo-dark.svg). */
const WHOLE_RATIO = 258.43619 / 81.900398;

export const Logo = component$<{ size?: number; label?: string; class?: string; whole?: boolean }>(({ size = 44, label, class: extra = "", whole = false }) => (
  <span
    role={label ? "img" : undefined}
    aria-label={label}
    aria-hidden={label ? undefined : "true"}
    class={`v-logo ${whole ? "v-logo-whole" : ""} ${extra}`}
    style={{ width: `${Math.round(size * (whole ? WHOLE_RATIO : 1))}px`, height: `${size}px` }}
  />
));

/**
 * The whole logo with the word VAULT in a filled block beside it: the app's
 * name as it is shown at the top of the side menu and on the pages without
 * one. `menu` uses the side menu's colors.
 */
export const VaultLogo = component$<{ size?: number; menu?: boolean; class?: string }>(({ size = 40, menu = false, class: extra = "" }) => (
  <div class={`flex items-center gap-2 ${extra}`}>
    <Logo whole size={size} label="Flowsta" class={menu ? "text-menu-fg" : "text-brand"} />
    <span class={`rounded-md px-2 py-0.5 text-xs font-bold tracking-wider ${menu ? "bg-menu-fg text-menu-on-accent" : "bg-brand text-on-brand"}`}>VAULT</span>
  </div>
));
