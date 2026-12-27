/**
 * The picture of one identity (a person or a team): its pattern, drawn from
 * its permanent ID by the frozen rule in src/lib/picture.ts, the same on
 * every device and every Flowsta site. On screen it is "your picture",
 * never a "seal": that word is the public proof on an agreement.
 *
 * It also shows state:
 * - `locked`: a padlock in its center;
 * - `devices`: one green dot on the rim for each device in sync (up to six);
 * - `turning`: the two rings turn slowly, opposite ways. For the one large
 *   picture of a page only; it stands still when less motion is asked for.
 * `label` is what a screen reader says: the name and the state. With "" the
 * picture is hidden from it (the name stands beside).
 *
 * The colors here are the drawing itself, the same in both themes, so this
 * file is allowed raw colors (scripts/check-style-tokens.mjs).
 */
import { component$ } from "@builder.io/qwik";
import { deviceDots, pictureParts } from "~/lib/picture";

interface PictureProps {
  /** The identity's permanent ID (its DID). */
  id: string;
  size?: number;
  locked?: boolean;
  devices?: number;
  turning?: boolean;
  label: string;
  class?: string;
}

export const Picture = component$<PictureProps>(
  ({ id, size = 96, locked = false, devices = 0, turning = false, label, class: extra = "" }) => {
    const parts = pictureParts(id);
    return (
      <svg
        role={label ? "img" : undefined}
        aria-label={label || undefined}
        aria-hidden={label ? undefined : "true"}
        width={size}
        height={size}
        viewBox="0 0 120 120"
        class={`shrink-0 ${turning ? "v-picture-turning" : ""} ${extra}`}
      >
        {/* Its own dark ground, so it is the same picture on a dark page and a light one. */}
        <circle cx="60" cy="60" r="59" fill={parts.ground} stroke="#ffffff1f" stroke-width="1" />
        <g class="v-picture-outer" dangerouslySetInnerHTML={parts.outer} />
        <g dangerouslySetInnerHTML={parts.middle} />
        <g class="v-picture-inner" dangerouslySetInnerHTML={parts.inner} />
        {locked ? (
          <>
            <circle cx="60" cy="60" r="12" fill="#ffffff" />
            <g fill="none" stroke="#082f49" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
              <rect x="55" y="59" width="10" height="7.5" rx="1.5" />
              <path d="M57 59v-2.5a3 3 0 0 1 6 0V59" />
            </g>
          </>
        ) : (
          <g dangerouslySetInnerHTML={parts.center} />
        )}
        {!locked &&
          deviceDots(devices).map((angle) => (
            <circle
              key={angle}
              cx="60"
              cy="4"
              r="5"
              fill="#34d399"
              stroke="var(--v-page)"
              stroke-width="2"
              transform={`rotate(${angle} 60 60)`}
            />
          ))}
      </svg>
    );
  },
);
