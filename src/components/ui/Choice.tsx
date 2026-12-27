/**
 * A few choices, all shown: four or fewer are never hidden in a drop-down.
 * The picked one has a ring and a filled dot, never color alone.
 * Arrow keys move the pick, as in any group of radio buttons.
 *
 * For a test: the group carries the `data-testid` and `data-value`; each
 * choice is `<testid>-<value>`.
 */
import { $, component$, sync$, type QRL } from "@builder.io/qwik";

export interface ChoiceItem {
  value: string;
  label: string;
  /** A second line that says what picking it means. */
  note?: string;
}

interface ChoiceProps {
  /** What is being picked: said to a screen reader, shown above when `shown`. */
  label: string;
  /** Show the label above the choices. */
  shown?: boolean;
  value: string;
  choices: ChoiceItem[];
  onPick$: QRL<(value: string) => void>;
  disabled?: boolean;
  class?: string;
  "data-testid"?: string;
}

export const Choice = component$<ChoiceProps>((props) => {
  const id = props["data-testid"] ?? "choice";
  // With nothing picked, the first one takes the Tab key.
  const stop = props.choices.some((c) => c.value === props.value)
    ? props.value
    : props.choices[0]?.value;
  return (
    <div class={`flex flex-col gap-[7px] ${props.class ?? ""}`}>
      {props.shown && (
        <span class="text-[15px] font-semibold text-fg">{props.label}</span>
      )}
      <div
        role="radiogroup"
        aria-label={props.label}
        data-testid={id}
        data-value={props.value}
        class="grid gap-2.5"
        onKeyDown$={[
          sync$((event: KeyboardEvent) => {
            if (["ArrowDown", "ArrowUp", "ArrowLeft", "ArrowRight"].includes(event.key))
              event.preventDefault();
          }),
          $(async (event: KeyboardEvent, group: HTMLElement) => {
            const by = ["ArrowDown", "ArrowRight"].includes(event.key)
              ? 1
              : ["ArrowUp", "ArrowLeft"].includes(event.key)
                ? -1
                : 0;
            if (!by || props.disabled) return;
            const all = Array.from(group.querySelectorAll<HTMLElement>('[role="radio"]'));
            const at = all.indexOf(event.target as HTMLElement);
            const to = all[(at + by + all.length) % all.length];
            to?.focus();
            const value = to?.dataset.value;
            if (value !== undefined && value !== props.value) await props.onPick$(value);
          }),
        ]}
      >
        {props.choices.map((choice) => {
          const on = choice.value === props.value;
          return (
            <button
              key={choice.value}
              type="button"
              role="radio"
              aria-checked={on}
              tabIndex={choice.value === stop ? 0 : -1}
              disabled={props.disabled ?? false}
              data-testid={`${id}-${choice.value}`}
              data-value={choice.value}
              onClick$={() => {
                if (!on) return props.onPick$(choice.value);
              }}
              class={`v-focus flex min-h-[62px] items-center gap-3.5 rounded-[22px] bg-inset px-5 py-2.5 text-left disabled:opacity-45 ${on ? "shadow-[inset_0_0_0_2px_var(--v-selected-line)]" : ""}`}
            >
              <span
                aria-hidden="true"
                class={`h-[22px] w-[22px] flex-none rounded-full ${on ? "border-[7px] border-accent bg-knob" : "border-2 border-control-line"}`}
              />
              <span class="flex min-w-0 flex-col">
                <span class="font-semibold text-fg">{choice.label}</span>
                {choice.note && (
                  <span class="text-[14.5px] text-fg-2">{choice.note}</span>
                )}
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
});
