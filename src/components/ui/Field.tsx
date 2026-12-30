/**
 * A labeled text field in the Vault 2.0 look. The label is always visible
 * (a placeholder is not a label). `mono` is for words of a recovery phrase,
 * codes and ids.
 */
import {
  component$,
  useConstant,
  useSignal,
  useTask$,
  type QRL,
} from "@builder.io/qwik";

interface FieldProps {
  label: string;
  /** The label is said to a screen reader and not shown: a heading above already asks. */
  hideLabel?: boolean;
  value?: string;
  type?: "text" | "password" | "email";
  mono?: boolean;
  placeholder?: string;
  autocomplete?: "off" | "email" | "name" | "current-password" | "new-password";
  disabled?: boolean;
  /** A line under the field that says what goes in it. */
  help?: string;
  /** What is wrong with what was typed: it takes the help line's place. */
  error?: string;
  /** The id of what says what is wrong, where that stands elsewhere. */
  wrongAt?: string;
  onInput$?: QRL<(value: string) => void>;
  class?: string;
  "data-testid"?: string;
}

export const Field = component$<FieldProps>((props) => {
  const box = useSignal<HTMLInputElement>();
  // What the field opens with. Later values are written by the task below,
  // never by the render: a render that lands between two keystrokes would
  // put back the text from before the second one, and that letter was lost.
  const first = useConstant(() => props.value ?? "");
  useTask$(({ track }) => {
    const value = track(() => props.value ?? "");
    const el = box.value;
    if (!el || el.value === value) return;
    // Ahead: the person has typed past this value while it was on its way.
    // An emptied field is always emptied.
    const ahead =
      value !== "" &&
      document.activeElement === el &&
      el.value.startsWith(value);
    if (!ahead) el.value = value;
  });
  return (
    <label class={`flex flex-col text-left ${props.hideLabel ? "" : "gap-[7px]"} ${props.class ?? ""}`}>
      <span class={props.hideLabel ? "sr-only" : "text-[15px] font-semibold text-fg"}>{props.label}</span>
      <input
        ref={box}
        type={props.type ?? "text"}
        value={first}
        placeholder={props.placeholder}
        autocomplete={props.autocomplete ?? "off"}
        disabled={props.disabled ?? false}
        data-testid={props["data-testid"]}
        onInput$={(_, el) => props.onInput$?.(el.value)}
        aria-invalid={props.error || props.wrongAt ? true : undefined}
        aria-describedby={props.wrongAt}
        class={`v-focus min-h-[50px] w-full rounded-full bg-field px-5 text-base text-fg placeholder:text-fg-2 disabled:opacity-45 ${props.error || props.wrongAt ? "border-2 border-bad" : "border border-control-line"} ${props.mono ? "font-mono" : ""}`}
      />
      {props.error ? (
        <small role="alert" class="text-sm font-medium text-bad">{props.error}</small>
      ) : (
        props.help && <small class="text-sm text-fg-2">{props.help}</small>
      )}
    </label>
  );
});
