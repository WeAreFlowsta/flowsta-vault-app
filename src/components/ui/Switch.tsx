/**
 * A switch: on or off, and it acts at once (no Save beside it).
 * The whole row is the button, so the words can be pressed too. With
 * `icon` it is a row of a list (Settings): put it in `Rows`.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { LineIcon, type LINES } from "~/components/ui/LineIcon";

interface SwitchProps {
  label: string;
  /** A second line that says what it does. */
  note?: string;
  on: boolean;
  onFlip$: QRL<(on: boolean) => void>;
  disabled?: boolean;
  /** It is being changed: it dims, and stays where the keyboard is. */
  busy?: boolean;
  /** What it is about, for a row of a list. */
  icon?: keyof typeof LINES;
  class?: string;
  "data-testid"?: string;
}

export const Switch = component$<SwitchProps>((props) => (
  <button
    type="button"
    role="switch"
    aria-checked={props.on}
    disabled={props.disabled ?? false}
    aria-busy={props.busy || undefined}
    data-testid={props["data-testid"]}
    onClick$={() => props.onFlip$(!props.on)}
    class={`v-focus flex min-h-[50px] w-full items-center rounded-2xl text-left disabled:opacity-45 ${props.icon ? "v-row relative gap-[15px] px-3.5 py-[13px] hover:bg-hover" : "gap-4 py-2"} ${props.class ?? ""}`}
  >
    {props.icon && <LineIcon of={props.icon} />}
    <span class={`flex min-w-0 flex-1 flex-col text-fg ${props.icon ? "text-[16.5px] font-semibold" : ""}`}>
      {props.label}
      {props.note && <span class="text-[14.5px] font-normal text-fg-2">{props.note}</span>}
    </span>
    <span
      aria-hidden="true"
      class={`h-[31px] w-[52px] flex-none rounded-full p-[3px] motion-safe:transition ${props.busy ? "opacity-50" : ""} ${props.on ? "bg-accent" : "bg-control-line"}`}
    >
      <span
        class={`block h-[25px] w-[25px] rounded-full bg-knob motion-safe:transition-transform ${props.on ? "translate-x-[21px]" : ""}`}
      />
    </span>
  </button>
));
