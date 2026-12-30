/**
 * The door: what stands before the Vault is open, unlocking and setting up.
 * The whole window is Home's bright band with everything in the middle.
 * - `id`: whose picture stands above it; an example while there is none yet.
 * - `plain`: the picture without its colors, while an identity is being made.
 * - `small`: the picture stands back while something is filled in.
 * - `wide`: room for the 24 words.
 * - `working`: the picture breathes while the work goes on.
 * Its styles are in src/theme.css (.v-door ...). A dialog goes beside the
 * door, not in it: inside, the door's own colors are worn.
 */
import { component$, Slot } from "@builder.io/qwik";
import { BandPicture } from "~/components/ui/Band";
import { VaultLogo } from "~/components/ui/Logo";

export const Door = component$<{ id: string; plain?: boolean; small?: boolean; wide?: boolean; working?: boolean; "data-testid"?: string }>(({ id, plain = false, small = false, wide = false, working = false, ...rest }) => (
  <div class="v-door" data-testid={rest["data-testid"]} data-plain={plain || undefined} data-small={small || undefined} data-wide={wide || undefined} data-working={working || undefined}>
    <VaultLogo class="v-door-logo" />
    <div class="v-door-in">
      <div class="v-door-picture">
        <BandPicture key={id} id={id} />
      </div>
      <Slot />
    </div>
  </div>
));
