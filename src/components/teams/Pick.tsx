import { component$, type QRL } from "@builder.io/qwik";

export const PICK =
  "v-focus min-h-12 w-full rounded-full border border-control-line bg-field px-[18px] text-base text-fg";

/** One answer of a team's setup: a label and its choices. */
export const Pick = component$<{
  label: string;
  value: string;
  choices: [string, string][];
  testid: string;
  onPick$: QRL<(value: string) => void>;
}>(({ label, value, choices, testid, onPick$ }) => (
  <label class="flex flex-col gap-1.5">
    <span class="text-[13px] font-bold text-fg-2">{label}</span>
    <select
      class={PICK}
      data-testid={testid}
      onChange$={(_, el) => onPick$(el.value)}
    >
      {choices.map(([key, words]) => (
        <option key={key} value={key} selected={key === value}>
          {words}
        </option>
      ))}
    </select>
  </label>
));
