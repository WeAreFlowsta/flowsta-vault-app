/**
 * The band at the top of an overview page: who or what the page is about,
 * with its picture large on the right, turning slowly.
 *
 * The picture is the identity's own (the frozen rule in src/lib/picture.ts),
 * with its outer ring repeated around it in white, fainter each time
 * (echoRing). The
 * default slot is what stands on the left: a name, a line, what is asked.
 *
 * The colors are the drawing itself, the same in both themes, so this file
 * is allowed raw colors (scripts/check-style-tokens.mjs). The band's own
 * styles are in src/theme.css (.v-band ...).
 */
import { component$, Slot } from "@builder.io/qwik";
import { echoRing, pictureParts } from "~/lib/picture";

/** The faint rings, from the outside in: how far out, how large its marks, how faint, which way it turns. */
const ECHOES: { radius: number; size: number; opacity: number; way: "outer" | "inner"; between: boolean }[] = [
  { radius: 163, size: 19, opacity: 0.1, way: "outer", between: true },
  { radius: 127, size: 16, opacity: 0.17, way: "inner", between: false },
  { radius: 93, size: 13, opacity: 0.34, way: "outer", between: true },
];
const WHITE: [string, string] = ["#ffffff", "#a5e9ff"];

export const BandPicture = component$<{ id: string }>(({ id }) => {
  const parts = pictureParts(id);
  return (
    <svg aria-hidden="true" viewBox="-120 -120 360 360" class="v-band-picture v-picture-turning">
      <defs>
        <radialGradient id="v-band-glow">
          <stop offset=".3" stop-color="#9be4ff" stop-opacity=".55" />
          <stop offset=".55" stop-color="#7fd8ff" stop-opacity=".16" />
          <stop offset="1" stop-color="#7fd8ff" stop-opacity="0" />
        </radialGradient>
      </defs>
      <circle cx="60" cy="60" r="141" fill="url(#v-band-glow)" />
      {ECHOES.map((e) => (
        <g
          key={e.radius}
          class={`v-picture-${e.way}`}
          opacity={e.opacity}
          dangerouslySetInnerHTML={echoRing(id, e.radius, e.size, WHITE, e.between)}
        />
      ))}
      <circle cx="60" cy="60" r="59.5" fill={parts.ground} stroke="#ffffff59" stroke-width="0.6" />
      <g class="v-picture-outer" dangerouslySetInnerHTML={parts.outer} />
      <g dangerouslySetInnerHTML={parts.middle} />
      <g class="v-picture-inner" dangerouslySetInnerHTML={parts.inner} />
      <g dangerouslySetInnerHTML={parts.center} />
    </svg>
  );
});

export const Band = component$<{ id: string; class?: string; "data-testid"?: string }>(({ id, class: extra = "", ...rest }) => (
  <section data-testid={rest["data-testid"]} class={`v-band ${extra}`}>
    <BandPicture id={id} />
    <div class="v-band-body">
      <Slot />
    </div>
  </section>
));

/** Where each screen stands in the picture, for one, two, and three or more: x, y, width, height. */
const SCREENS: [number, number, number, number][][] = [
  [[76, 24, 148, 102]],
  [[8, 40, 122, 84], [172, 40, 122, 84]],
  [[98, 8, 104, 74], [4, 96, 104, 70], [192, 96, 104, 70]],
];
const BETWEEN = ["", "M134 82h34", "M96 128L120 104M204 128L180 104"];

/** The person's devices with their picture on each, for the band of Your Data. */
export const DevicesPicture = component$<{ id: string; devices: number }>(({ id, devices }) => {
  const at = Math.min(Math.max(devices, 1), 3) - 1;
  const parts = pictureParts(id);
  return (
    <svg aria-hidden="true" viewBox="0 0 300 190" fill="none" class="v-band-devices">
      {BETWEEN[at] && <path d={BETWEEN[at]} stroke="#7fe3ff" stroke-width="3" stroke-linecap="round" stroke-dasharray="1 9" />}
      {SCREENS[at].map(([x, y, w, h]) => (
        <g key={x} transform={`translate(${x} ${y})`}>
          <rect width={w} height={h} rx="12" fill="#061a33" stroke="#ffffff" stroke-opacity=".75" stroke-width="2.5" />
          <g transform={`translate(${w / 2 - 24} ${h / 2 - 24}) scale(.4)`}>
            <circle cx="60" cy="60" r="59" fill={parts.ground} />
            <g dangerouslySetInnerHTML={parts.outer} />
            <g dangerouslySetInnerHTML={parts.middle} />
            <g dangerouslySetInnerHTML={parts.inner} />
            <g dangerouslySetInnerHTML={parts.center} />
          </g>
          <path d={`M${w / 2 - 22} ${h + 16}h44M${w / 2} ${h}v16`} stroke="#ffffff" stroke-opacity=".75" stroke-width="2.5" stroke-linecap="round" />
        </g>
      ))}
    </svg>
  );
});
