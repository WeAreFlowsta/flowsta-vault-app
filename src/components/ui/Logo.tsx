/**
 * The Flowsta mark, drawn in the color of the text around it so it shows in
 * both themes. `label` names it for a screen reader where it stands alone;
 * leave it out where the word "Flowsta" sits beside it.
 */
import { component$ } from "@builder.io/qwik";

export const Logo = component$<{ size?: number; label?: string; class?: string }>(({ size = 44, label, class: extra = "" }) => (
  <span
    role={label ? "img" : undefined}
    aria-label={label}
    aria-hidden={label ? undefined : "true"}
    class={`v-logo ${extra}`}
    style={{ width: `${size}px`, height: `${size}px` }}
  />
));
