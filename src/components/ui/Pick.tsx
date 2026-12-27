/**
 * One answer picked from a few: the part to reach for in a form. Four
 * choices or fewer are all shown (`Choice`); more open in the `DropDown`.
 * Each choice is `[value, words]`.
 *
 * For a test, either way: `pick(testid, value)` in the UI specs' helpers.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { Choice } from "~/components/ui/Choice";
import { DropDown } from "~/components/ui/DropDown";
import { SHOWN_UP_TO } from "~/lib/dropdown";

export const Pick = component$<{
  label: string;
  value: string;
  choices: [string, string][];
  testid: string;
  onPick$: QRL<(value: string) => void>;
  /** Shown in the drop-down when nothing is picked. */
  placeholder?: string;
  disabled?: boolean;
  class?: string;
}>(({ label, value, choices, testid, onPick$, placeholder, disabled, class: extra }) => {
  const items = choices.map(([key, words]) => ({ value: key, label: words }));
  return items.length <= SHOWN_UP_TO ? (
    <Choice label={label} shown compact value={value} choices={items} onPick$={onPick$} disabled={disabled} class={extra} data-testid={testid} />
  ) : (
    <DropDown label={label} value={value} choices={items} onPick$={onPick$} placeholder={placeholder} disabled={disabled} class={extra} data-testid={testid} />
  );
});
