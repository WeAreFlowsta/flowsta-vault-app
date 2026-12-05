/**
 * ContactCard - "Let people contact me through Flowsta". Off by default.
 * Lives in Settings (the Overview keeps its space); the public profile
 * page offers "Turn on" to the owner while it is off. The page shows a
 * Contact button only when this is on AND Flowsta holds an address it can
 * relay to (an email grant to flowsta.com); the relay never reveals the
 * address. Device-hosted identities only (the setting lives on the account).
 */
import { component$, useSignal, useVisibleTask$, $ } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";

declare const __API_URL__: string;

export const ContactCard = component$(() => {
  const enabled = useSignal(false);
  const deliverable = useSignal(true);
  const busy = useSignal(false);
  const loaded = useSignal(false);
  const note = useSignal("");

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    try {
      const p = await invoke<{ enabled: boolean; deliverable: boolean }>("get_contact_preference", { apiUrl: __API_URL__ });
      enabled.value = p.enabled;
      deliverable.value = p.deliverable;
    } catch { /* offline - the card stays quiet */ }
    finally { loaded.value = true; }
  });

  const toggle = $(async () => {
    if (busy.value) return;
    busy.value = true;
    note.value = "";
    try {
      const p = await invoke<{ enabled: boolean; deliverable: boolean }>("set_contact_preference", {
        apiUrl: __API_URL__,
        enabled: !enabled.value,
      });
      enabled.value = p.enabled;
      deliverable.value = p.deliverable;
    } catch (e) {
      note.value = `${e}`;
    } finally {
      busy.value = false;
    }
  });

  const off = busy.value || !loaded.value || (!enabled.value && !deliverable.value);
  return (
    <div class="v-surface-shadow rounded-3xl border border-surface-line bg-surface px-[22px] py-5">
      <div class="flex items-start justify-between gap-4">
        <div class="min-w-0">
          <h3 class="text-lg font-extrabold text-fg">Messages through your page</h3>
          <p class="mt-1 text-sm text-fg-2">
            Let people write to you from your profile page. Messages reach you by email; your address is never shown to them.
          </p>
          {!deliverable.value && (
            <p class="mt-2 text-[13px] text-fg-2">
              Share your email with flowsta.com first so messages have somewhere to go.
            </p>
          )}
          {note.value && <p class="mt-2 text-[13px] text-bad">{note.value}</p>}
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={enabled.value}
          aria-label="Let people contact me through Flowsta"
          disabled={off}
          onClick$={toggle}
          class={{
            "v-focus relative mt-1 inline-flex h-7 w-12 flex-shrink-0 items-center rounded-full border p-0 transition-colors": true,
            "border-transparent bg-accent": enabled.value,
            "border-control-line bg-track": !enabled.value,
            "opacity-60": off,
          }}
        >
          <span
            class={{
              "inline-block h-5 w-5 transform rounded-full transition-transform": true,
              "translate-x-6 bg-on-accent": enabled.value,
              "translate-x-1 bg-fg-2": !enabled.value,
            }}
          />
        </button>
      </div>
    </div>
  );
});
