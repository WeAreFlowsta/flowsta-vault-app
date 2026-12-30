/**
 * The parts of one page (Settings: General, Devices, About), on one track.
 * The picked one is raised; `aria-pressed` says which. In a narrow window a
 * row too long for it stands two by two, so no part is out of sight.
 */
import { component$, type QRL } from "@builder.io/qwik";

/** More letters than this do not fit side by side in a window 400 wide. */
const FITS = 36;

interface TabsProps {
  items: string[];
  active: number;
  /** What is being picked, for a screen reader. */
  label?: string;
  onPick$?: QRL<(index: number) => void>;
  class?: string;
  "data-testid"?: string;
}

export const Tabs = component$<TabsProps>(({ items, active, label, onPick$, class: extra = "", ...rest }) => (
  <div data-testid={rest["data-testid"]} role={label ? "group" : undefined} aria-label={label} class={`inline-flex max-w-full self-start overflow-x-auto rounded-full bg-inset p-1 ${items.join("").length > FITS ? "max-[480px]:grid max-[480px]:w-full max-[480px]:grid-cols-2 max-[480px]:rounded-[26px]" : ""} ${extra}`}>
    {items.map((item, i) => (
      <button
        key={item}
        type="button"
        aria-pressed={i === active}
        onClick$={() => onPick$?.(i)}
        class={`v-focus min-h-11 flex-none rounded-full px-[18px] text-[15px] max-[480px]:px-3 font-semibold transition-colors ${
          i === active ? "v-btn" : "bg-transparent text-fg-2 hover:text-fg"
        }`}
      >
        {item}
      </button>
    ))}
  </div>
));
