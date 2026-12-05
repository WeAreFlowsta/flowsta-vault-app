/**
 * The parts of one page (Settings: General, Devices, About), as pills.
 * The chosen one is filled; `aria-pressed` says which.
 */
import { component$, type QRL } from "@builder.io/qwik";

interface TabsProps {
  items: string[];
  active: number;
  onPick$?: QRL<(index: number) => void>;
  class?: string;
  "data-testid"?: string;
}

export const Tabs = component$<TabsProps>(({ items, active, onPick$, class: extra = "", ...rest }) => (
  <div data-testid={rest["data-testid"]} class={`flex flex-wrap gap-2 ${extra}`}>
    {items.map((item, i) => (
      <button
        key={item}
        type="button"
        aria-pressed={i === active}
        onClick$={() => onPick$?.(i)}
        class={`v-focus min-h-11 rounded-full px-[18px] text-sm transition-colors ${
          i === active
            ? "border border-transparent bg-accent font-bold text-on-accent"
            : "border border-line bg-transparent font-medium text-fg hover:border-accent"
        }`}
      >
        {item}
      </button>
    ))}
  </div>
));
