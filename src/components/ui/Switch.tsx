/**
 * A switch: on or off, and it acts at once (no Save beside it).
 * The whole row is the button, so the words can be pressed too.
 */
import { component$, type QRL } from "@builder.io/qwik";

interface SwitchProps {
  label: string;
  /** A second line that says what it does. */
  note?: string;
  on: boolean;
  onFlip$: QRL<(on: boolean) => void>;
  disabled?: boolean;
  class?: string;
  "data-testid"?: string;
}

export const Switch = component$<SwitchProps>((props) => (
  <button
    type="button"
    role="switch"
    aria-checked={props.on}
    disabled={props.disabled ?? false}
    data-testid={props["data-testid"]}
    onClick$={() => props.onFlip$(!props.on)}
    class={`v-focus flex min-h-[50px] w-full items-center gap-4 rounded-2xl py-2 text-left disabled:opacity-45 ${props.class ?? ""}`}
  >
    <span class="flex min-w-0 flex-1 flex-col text-fg">
      {props.label}
      {props.note && <span class="text-[14.5px] text-fg-2">{props.note}</span>}
    </span>
    <span
      aria-hidden="true"
      class={`h-[31px] w-[52px] flex-none rounded-full p-[3px] motion-safe:transition-colors ${props.on ? "bg-accent" : "bg-control-line"}`}
    >
      <span
        class={`block h-[25px] w-[25px] rounded-full bg-knob motion-safe:transition-transform ${props.on ? "translate-x-[21px]" : ""}`}
      />
    </span>
  </button>
));
