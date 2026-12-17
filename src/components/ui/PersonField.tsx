/**
 * A field that asks for one person, by username or by identity (with or
 * without "did:flowsta:" in front). What is typed is looked up after a
 * short pause, and the line under the field says who it names, so the
 * person is seen before anything is sent to them.
 */
import {
  component$,
  isBrowser,
  useStore,
  useTask$,
  type QRL,
} from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Field } from "~/components/ui/Field";
import type { Person } from "~/lib/agreements";
import { lookupKey, personLine, type Looked } from "~/lib/people";

export const PersonField = component$<{
  label: string;
  value: string;
  placeholder?: string;
  /** True where an email address may be typed in place of a username. */
  email?: boolean;
  /** What is said when the person typed is the one typing. */
  mine: string;
  onInput$: QRL<(value: string) => void>;
  "data-testid"?: string;
}>(({ label, value, placeholder, email = false, mine, onInput$, ...rest }) => {
  const looked = useStore<Looked>({});
  useTask$(({ track, cleanup }) => {
    const typed = track(() => value);
    if (!isBrowser) return;
    if (email && typed.includes("@") && !typed.trim().startsWith("@")) return;
    const key = lookupKey(typed);
    if (!key || (looked[key] && looked[key] !== "failed")) return;
    const timer = setTimeout(() => {
      looked[key] = "looking";
      invoke<Person | null>("find_person", { who: key })
        .then((found) => (looked[key] = found ?? "nobody"))
        .catch(() => (looked[key] = "failed"));
    }, 500);
    cleanup(() => clearTimeout(timer));
  });
  const line = personLine(value, looked, mine, email);
  return (
    <div class="flex flex-col gap-1.5">
      <Field
        label={label}
        value={value}
        placeholder={placeholder}
        onInput$={onInput$}
        data-testid={rest["data-testid"]}
      />
      {line && (
        <span
          class="text-[13px] text-fg-2"
          data-testid={`${rest["data-testid"] ?? "person"}-found`}
        >
          {line}
        </span>
      )}
    </div>
  );
});
