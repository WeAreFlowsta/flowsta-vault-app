/**
 * The seal: the picture of one identity, drawn from its permanent ID.
 *
 * The same ID always gives the same seal, on any device and with no server,
 * so a person learns to know their own at a glance. It is an aid to the eye
 * and not a proof: there are 1,728 different seals, so two identities
 * can share one. What proves an identity is its ID and its signatures.
 *
 * This file is the whole rule. Anything else that draws a seal (the website,
 * another app) follows it, and seal.test.ts holds fixed examples so a second
 * implementation can be checked against this one.
 */

export type SealShape = "diamond" | "round" | "square";

export interface SealRing {
  /** How many marks, evenly spaced. */
  count: number;
  shape: SealShape;
  /** Degrees the whole ring is turned. */
  turn: number;
  /** Two colors, alternating around the ring. */
  colors: [string, string];
}

export interface SealSpec {
  outer: SealRing;
  inner: SealRing;
}

/** Color families, all from the logo's blues and their near neighbors. */
const PALETTES: Array<{ outer: [string, string]; inner: [string, string] }> = [
  { outer: ["#22d3ee", "#3b82f6"], inner: ["#818cf8", "#6366f1"] },
  { outer: ["#38bdf8", "#6366f1"], inner: ["#22d3ee", "#0ea5e9"] },
  { outer: ["#2dd4bf", "#0ea5e9"], inner: ["#60a5fa", "#3b82f6"] },
  { outer: ["#818cf8", "#a78bfa"], inner: ["#22d3ee", "#38bdf8"] },
  { outer: ["#34d399", "#22d3ee"], inner: ["#3b82f6", "#6366f1"] },
  { outer: ["#60a5fa", "#c084fc"], inner: ["#2dd4bf", "#22d3ee"] },
  { outer: ["#f472b6", "#818cf8"], inner: ["#38bdf8", "#22d3ee"] },
  { outer: ["#fbbf24", "#22d3ee"], inner: ["#3b82f6", "#818cf8"] },
];
const SHAPES: SealShape[] = ["diamond", "round", "square"];
const OUTER_COUNTS = [10, 12, 14, 16];
const INNER_COUNTS = [6, 8, 10];

/** FNV-1a, 32 bits: small, the same everywhere, and good enough to spread IDs. */
function hash32(text: string, salt: number): number {
  let h = (0x811c9dc5 ^ salt) >>> 0;
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  // A final mix so that IDs differing only at the end still spread.
  h ^= h >>> 16;
  h = Math.imul(h, 0x85ebca6b) >>> 0;
  h ^= h >>> 13;
  h = Math.imul(h, 0xc2b2ae35) >>> 0;
  h ^= h >>> 16;
  return h >>> 0;
}

/** The seal of one identity. `id` is its permanent ID (the DID), as text. */
export function sealOf(id: string): SealSpec {
  const pick = <T>(list: T[], salt: number): T => list[hash32(id, salt) % list.length];
  const palette = pick(PALETTES, 1);
  const outerCount = pick(OUTER_COUNTS, 2);
  const innerCount = pick(INNER_COUNTS, 3);
  return {
    outer: {
      count: outerCount,
      shape: pick(SHAPES, 4),
      turn: 0,
      colors: palette.outer,
    },
    inner: {
      count: innerCount,
      shape: pick(SHAPES, 5),
      // Either lined up with the outer ring or half a step off it.
      turn: hash32(id, 6) % 2 === 0 ? 0 : 180 / innerCount,
      colors: palette.inner,
    },
  };
}

/**
 * Where the dots for devices in sync sit on the rim, in degrees from the top.
 * At most six are drawn; more than six devices still shows six.
 */
export function deviceDots(devices: number): number[] {
  const n = Math.max(0, Math.min(6, Math.floor(devices)));
  const places = [50, 230, 140, 320, 95, 275];
  return places.slice(0, n);
}
