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
  value?: string;
  type?: "text" | "password" | "email";
  mono?: boolean;
  placeholder?: string;
  autocomplete?: "off" | "email" | "name" | "current-password" | "new-password";
  disabled?: boolean;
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
    <label class={`flex flex-col gap-1.5 ${props.class ?? ""}`}>
      <span class="text-[13px] font-bold text-fg-2">{props.label}</span>
      <input
        ref={box}
        type={props.type ?? "text"}
        value={first}
        placeholder={props.placeholder}
        autocomplete={props.autocomplete ?? "off"}
        disabled={props.disabled ?? false}
        data-testid={props["data-testid"]}
        onInput$={(_, el) => props.onInput$?.(el.value)}
        class={`v-focus min-h-12 w-full rounded-full border border-control-line bg-field px-[18px] text-base text-fg placeholder:text-fg-2 disabled:opacity-50 ${props.mono ? "font-mono" : ""}`}
      />
    </label>
  );
});
