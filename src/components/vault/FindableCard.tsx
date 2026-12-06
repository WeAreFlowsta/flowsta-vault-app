/**
 * FindableCard - "People can find me by my username". Lives in Settings.
 * On: this identity's signed statement of its username is on the public
 * identity network, so anyone's Vault can find the person by it. Off: the
 * identity releases the name there. On until the person turns it off.
 * Shown only once a username exists.
 */
import { component$, useSignal, useVisibleTask$, $ } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";

type Findable = { name: string | null; on: boolean };

export const FindableCard = component$(() => {
  const name = useSignal<string | null>(null);
  const on = useSignal(true);
  const busy = useSignal(false);
  const note = useSignal("");

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    try {
      const f = await invoke<Findable>("name_findable");
      name.value = f.name;
      on.value = f.on;
    } catch { /* locked - the card stays away */ }
  });

  const toggle = $(async () => {
    if (busy.value) return;
    busy.value = true;
    note.value = "";
    try {
      const f = await invoke<Findable>("name_set_findable", { on: !on.value });
      on.value = f.on;
    } catch (e) {
      note.value = `${e}`;
    } finally {
      busy.value = false;
    }
  });

  if (!name.value) return null;
  return (
    <div class="v-surface-shadow rounded-3xl border border-surface-line bg-surface px-[22px] py-5" data-testid="findable-card">
      <div class="flex items-start justify-between gap-4">
        <div class="min-w-0">
          <h3 class="text-lg font-extrabold text-fg">People can find me by my username</h3>
          <p class="mt-1 text-sm text-fg-2">
            Someone who types @{name.value} in their Vault finds you, with or without Flowsta's servers. Your username
            is then on a public network, and what a public network has held cannot be erased from it.
          </p>
          {note.value && <p class="mt-2 text-[13px] text-bad">{note.value}</p>}
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={on.value}
          aria-label="People can find me by my username"
          disabled={busy.value}
          onClick$={toggle}
          class={{
            "v-focus relative mt-1 inline-flex h-7 w-12 flex-shrink-0 items-center rounded-full border p-0 transition-colors": true,
            "border-transparent bg-accent": on.value,
            "border-control-line bg-track": !on.value,
            "opacity-60": busy.value,
          }}
        >
          <span
            class={{
              "inline-block h-5 w-5 transform rounded-full transition-transform": true,
              "translate-x-6 bg-on-accent": on.value,
              "translate-x-1 bg-fg-2": !on.value,
            }}
          />
        </button>
      </div>
    </div>
  );
});
