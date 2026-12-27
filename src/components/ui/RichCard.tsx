/**
 * A large card that starts something: a title, one line, and a drawing on
 * its right. The whole card is the button. `over` is for a card that takes
 * dropped files, while files are held over the window.
 *
 * The drawings carry the person's own picture (a signed file, a signed
 * page). Their colors are the drawing itself, the same in both themes, so
 * this file is allowed raw colors (scripts/check-style-tokens.mjs). The
 * card's own styles are in src/theme.css (.v-rich ...).
 */
import { component$, type QRL } from "@builder.io/qwik";
import { pictureParts } from "~/lib/picture";

/** A person's picture, small, inside a drawing. */
const Mini = component$<{ id: string; x: number; y: number; size: number }>(({ id, x, y, size }) => {
  const parts = pictureParts(id);
  return (
    <svg x={x} y={y} width={size} height={size} viewBox="0 0 120 120">
      <circle cx="60" cy="60" r="59" fill={parts.ground} stroke="#ffffff66" stroke-width="2" />
      <g dangerouslySetInnerHTML={parts.outer} />
      <g dangerouslySetInnerHTML={parts.middle} />
      <g dangerouslySetInnerHTML={parts.inner} />
      <g dangerouslySetInnerHTML={parts.center} />
    </svg>
  );
});

const BARS = [14, 30, 52, 38, 66, 44, 74, 50, 60, 30, 46, 24, 12];

/** Three files, one of them a picture, with the person's picture on them. */
const CreationsArt = component$<{ id: string }>(({ id }) => (
  <svg class="v-rich-art" viewBox="0 0 250 190" preserveAspectRatio="xMaxYMid slice" aria-hidden="true">
    <defs>
      <linearGradient id="v-rich-dusk" x2="0" y2="1">
        <stop stop-color="#ffd08a" />
        <stop offset=".5" stop-color="#ff7a59" />
        <stop offset="1" stop-color="#5b2a86" />
      </linearGradient>
    </defs>
    <g transform="rotate(-13 120 100)">
      <rect x="66" y="52" width="92" height="112" rx="13" fill="#e9fbff" opacity=".35" />
    </g>
    <g transform="rotate(-2 150 90)">
      <rect x="98" y="38" width="98" height="118" rx="13" fill="#052c3f" />
      {BARS.map((h, i) => (
        <rect key={i} x={108 + i * 6} y={97 - h / 2} width="3.2" height={h} rx="1.6" fill="#6ff0ff" />
      ))}
    </g>
    <g transform="rotate(10 190 90)">
      <rect x="142" y="26" width="102" height="124" rx="13" fill="url(#v-rich-dusk)" />
      <circle cx="196" cy="84" r="15" fill="#fff3d6" />
      <path d="M142 118q26-22 52-6t50-8v33a13 13 0 0 1-13 13h-76a13 13 0 0 1-13-13z" fill="#2b1450" opacity=".8" />
    </g>
    <Mini id={id} x={126} y={118} size={52} />
  </svg>
));

/** A page with two places to sign: the person's picture on one, the other still open. */
const AgreementsArt = component$<{ id: string }>(({ id }) => (
  <svg class="v-rich-art" viewBox="0 0 250 190" preserveAspectRatio="xMaxYMid slice" aria-hidden="true">
    <g transform="rotate(-7 150 100)">
      <rect x="92" y="34" width="120" height="164" rx="13" fill="#d9d1ff" opacity=".35" />
    </g>
    <g transform="rotate(6 160 100)">
      <rect x="108" y="24" width="126" height="172" rx="13" fill="#fbfaff" />
      <rect x="124" y="42" width="62" height="9" rx="4.5" fill="#33288f" />
      {[94, 86, 94, 58].map((w, i) => (
        <rect key={i} x="124" y={64 + i * 13} width={w} height="5" rx="2.5" fill="#cfc9ee" />
      ))}
      <path d="M126 158h40M176 158h40" stroke="#b5acdf" stroke-width="2" />
      <Mini id={id} x={125} y={116} size={42} />
      <circle cx="196" cy="137" r="19" fill="none" stroke="#b5acdf" stroke-width="2" stroke-dasharray="4 5" />
    </g>
  </svg>
));

interface RichCardProps {
  color: "cyan" | "violet";
  art: "creations" | "agreements";
  /** Whose picture the drawing carries: the person's permanent ID. */
  id: string;
  title: string;
  note: string;
  over?: boolean;
  onClick$: QRL<() => void>;
  "data-testid"?: string;
}

export const RichCard = component$<RichCardProps>(({ color, art, id, title, note, over = false, onClick$, ...rest }) => (
  <button
    type="button"
    class="v-rich"
    data-color={color}
    data-over={over || undefined}
    data-testid={rest["data-testid"]}
    onClick$={onClick$}
  >
    {art === "creations" ? <CreationsArt id={id} /> : <AgreementsArt id={id} />}
    <span class="v-rich-title">{title}</span>
    <span class="v-rich-note">{note}</span>
  </button>
));
