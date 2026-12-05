/**
 * A labeled text field in the Vault 2.0 look. The label is always visible
 * (a placeholder is not a label). `mono` is for words of a recovery phrase,
 * codes and ids.
 */
import { component$, type QRL } from "@builder.io/qwik";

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

export const Field = component$<FieldProps>(
  ({ label, value = "", type = "text", mono = false, placeholder, autocomplete = "off", disabled = false, onInput$, class: extra = "", ...rest }) => (
    <label class={`flex flex-col gap-1.5 ${extra}`}>
      <span class="text-[13px] font-bold text-fg-2">{label}</span>
      <input
        type={type}
        value={value}
        placeholder={placeholder}
        autocomplete={autocomplete}
        disabled={disabled}
        data-testid={rest["data-testid"]}
        onInput$={(_, el) => onInput$?.(el.value)}
        class={`v-focus min-h-12 w-full rounded-full border border-control-line bg-field px-[18px] text-base text-fg placeholder:text-fg-2 disabled:opacity-50 ${mono ? "font-mono" : ""}`}
      />
    </label>
  ),
);
