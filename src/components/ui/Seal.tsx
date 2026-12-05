/**
 * The seal of one identity, drawn from its permanent ID by the rule in
 * src/lib/seal.ts. It also shows state:
 * - `locked`: a padlock in its center;
 * - `devices`: one green dot on the rim for each device in sync (up to six).
 * `label` is what a screen reader says; pass the person's name and the state.
 *
 * The colors here are the drawing itself, the same in both themes, so this
 * file is allowed raw colors (scripts/check-style-tokens.mjs).
 */
import { component$ } from "@builder.io/qwik";
import { deviceDots, sealOf, type SealRing } from "~/lib/seal";

interface SealProps {
  /** The identity's permanent ID (its DID). */
  id: string;
  size?: number;
  locked?: boolean;
  devices?: number;
  label: string;
  class?: string;
}

const Ring = component$<{ ring: SealRing; radius: number; mark: number }>(({ ring, radius, mark }) => {
  const y = 60 - radius;
  const half = mark / 2;
  return (
    <>
      {Array.from({ length: ring.count }, (_, i) => {
        const angle = ring.turn + (360 / ring.count) * i;
        const fill = ring.colors[i % 2];
        if (ring.shape === "round") {
          return <circle key={i} cx="60" cy={y} r={half} fill={fill} transform={`rotate(${angle} 60 60)`} />;
        }
        const spin = ring.shape === "diamond" ? ` rotate(45 60 ${y})` : "";
        return (
          <rect
            key={i}
            x={60 - half}
            y={y - half}
            width={mark}
            height={mark}
            rx="2"
            fill={fill}
            transform={`rotate(${angle} 60 60)${spin}`}
          />
        );
      })}
    </>
  );
});

export const Seal = component$<SealProps>(({ id, size = 96, locked = false, devices = 0, label, class: extra = "" }) => {
  const spec = sealOf(id);
  return (
    <svg role="img" aria-label={label} width={size} height={size} viewBox="0 0 120 120" class={`shrink-0 ${extra}`}>
      {/* Its own navy ground, so the seal is the same mark on a dark page and a light one. */}
      <circle cx="60" cy="60" r="56" fill="#062238" stroke="#0284c7" stroke-width="1" />
      <Ring ring={spec.outer} radius={39} mark={spec.outer.count > 12 ? 7.5 : 9} />
      <Ring ring={spec.inner} radius={24} mark={spec.inner.count > 8 ? 6.5 : 8} />
      <circle cx="60" cy="60" r="12" fill="#ffffff" />
      {locked && (
        <g fill="none" stroke="#082f49" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
          <rect x="55" y="59" width="10" height="7.5" rx="1.5" />
          <path d="M57 59v-2.5a3 3 0 0 1 6 0V59" />
        </g>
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
});
