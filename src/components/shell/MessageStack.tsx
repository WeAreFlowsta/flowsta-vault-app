/**
 * The Vault's messages, one stack at the bottom right: what changed after an
 * update, the steps of "Restart to update", a sign-in approved without a
 * dialog, and what the Vault is doing for an app or just did. Moved out of
 * routes/layout.tsx unchanged (Vault 2.0, the layout split); the layout
 * still owns the state and hands it in.
 */
import { component$, type Signal } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-shell";

interface MessageStackProps {
  updatedFrom: Signal<{ version: string; to: string; notes_url: string } | null>;
  updateReady: Signal<{ version: string; notes_url: string; changes_line: boolean; asks_password: boolean } | null>;
  updateStage: Signal<"password" | "installing" | "restarting" | "failed" | null>;
  autoApprovedNotice: Signal<string | null>;
  relayApprovedFlash: Signal<boolean>;
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  opActivity: Signal<any | null>;
  opRecent: Signal<any[]>;
  opRecentOpen: Signal<boolean>;
}

export const MessageStack = component$<MessageStackProps>(
  ({ updatedFrom, updateReady, updateStage, autoApprovedNotice, relayApprovedFlash, opActivity, opRecent, opRecentOpen }) => {
    return (
      <>
        {/* The Vault's messages, one stack at the bottom right (clear of the
            sidebar), each on a solid panel so nothing behind shows through.
            Dialogs (z-50) cover it. */}
        <div class="pointer-events-none fixed bottom-6 right-6 z-40 flex w-80 flex-col gap-3">
        {/* Once after an update: what changed */}
        {updatedFrom.value && (
          <div class="pointer-events-auto flex items-start gap-3 rounded-lg border border-sky-500/40 bg-sky-950 px-4 py-3 shadow-xl">
            <div class="min-w-0 flex-1">
              <p class="text-sm text-sky-200">Updated to Flowsta Vault {updatedFrom.value.to}</p>
              {updatedFrom.value.notes_url && (
                <button type="button" class="mt-0.5 text-sm font-medium text-sky-300 underline hover:text-sky-200" onClick$={() => open(updatedFrom.value!.notes_url)}>
                  What changed
                </button>
              )}
            </div>
            <button
              type="button"
              aria-label="Dismiss"
              class="shrink-0 text-sky-300 hover:text-white"
              onClick$={async () => {
                updatedFrom.value = null;
                await invoke("dismiss_updated").catch(() => {});
              }}
            >
              ×
            </button>
          </div>
        )}

        {/* "Restart to update" under way: what happens next */}
        {updateReady.value && updateStage.value && (
          <div
            data-testid="update-panel"
            class={`pointer-events-auto flex items-start gap-2.5 rounded-lg border px-4 py-3 shadow-xl ${
              updateStage.value === "failed" ? "border-red-500/40 bg-red-950" : "border-amber-500/40 bg-gray-800"
            }`}
          >
            {updateStage.value !== "failed" && (
              <div class="mt-0.5 h-4 w-4 shrink-0 animate-spin rounded-full border-2 border-amber-400 border-t-transparent" />
            )}
            <div class="min-w-0 flex-1">
              {updateStage.value === "password" ? (
                <>
                  <p class="text-sm text-gray-100">Installing Flowsta Vault {updateReady.value.version}</p>
                  <p class="mt-0.5 text-xs text-gray-400">Your computer asks for your password to install it. Then the Vault closes and opens again.</p>
                </>
              ) : updateStage.value === "installing" ? (
                <>
                  <p class="text-sm text-gray-100">Installing Flowsta Vault {updateReady.value.version}</p>
                  <p class="mt-0.5 text-xs text-gray-400">Then the Vault closes and opens again.</p>
                </>
              ) : updateStage.value === "restarting" ? (
                <>
                  <p class="text-sm text-gray-100">Installed. The Vault is closing and opening again.</p>
                  <p class="mt-0.5 text-xs text-gray-400">Unlock it again when it opens.</p>
                </>
              ) : (
                <>
                  <p class="text-sm text-red-200">Flowsta Vault {updateReady.value.version} was not installed</p>
                  <p class="mt-0.5 text-xs text-gray-400">Nothing changed. Press Restart to update to try again.</p>
                </>
              )}
            </div>
            {updateStage.value === "failed" && (
              <button type="button" aria-label="Dismiss" class="shrink-0 text-gray-400 hover:text-white" onClick$={() => (updateStage.value = null)}>
                ×
              </button>
            )}
          </div>
        )}

        {/* Auto-approved authentication notice */}
        {autoApprovedNotice.value && (
          <div class="pointer-events-auto rounded-lg border border-sky-500/40 bg-sky-950 px-4 py-3 shadow-xl">
            <p class="text-sm text-sky-200">
              {autoApprovedNotice.value} signed in with your identity (remembered app).
            </p>
          </div>
        )}

        {/* Relay login: success flash */}
        {relayApprovedFlash.value && (
          <div class="pointer-events-auto rounded-lg border border-green-500/40 bg-green-950 px-4 py-3 shadow-xl">
            <p class="text-sm text-green-200">
              Approved - your other device is now signed in.
            </p>
          </div>
        )}

        {/* Bridge-operation activity: what the Vault is doing / just did */}
        {opActivity.value && (
          <div
            class={`pointer-events-auto rounded-lg border px-4 py-3 shadow-xl ${
              opActivity.value.stage === "ok"
                ? "border-green-500/40 bg-green-950"
                : opActivity.value.stage === "failed"
                  ? "border-red-500/40 bg-red-950"
                  : opActivity.value.stage === "denied"
                    ? "border-gray-500/40 bg-gray-800"
                    : "border-sky-500/40 bg-sky-950"
            }`}
          >
            <div class="flex items-start gap-2.5">
              {opActivity.value.stage === "working" ? (
                <div class="mt-0.5 h-4 w-4 shrink-0 animate-spin rounded-full border-2 border-sky-400 border-t-transparent" />
              ) : opActivity.value.stage === "ok" ? (
                <svg class="mt-0.5 h-4 w-4 shrink-0 text-green-400" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={2}>
                  <path stroke-linecap="round" stroke-linejoin="round" d="M4.5 12.75l6 6 9-13.5" />
                </svg>
              ) : (
                <svg
                  class={`mt-0.5 h-4 w-4 shrink-0 ${opActivity.value.stage === "failed" ? "text-red-400" : "text-gray-400"}`}
                  fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={2}
                >
                  <path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" />
                </svg>
              )}
              <div class="min-w-0 flex-1">
                <p
                  class={`text-sm ${
                    opActivity.value.stage === "ok"
                      ? "text-green-200"
                      : opActivity.value.stage === "failed"
                        ? "text-red-200"
                        : opActivity.value.stage === "denied"
                          ? "text-gray-300"
                          : "text-sky-200"
                  }`}
                >
                  {opActivity.value.title}
                </p>
                <p class="mt-0.5 truncate text-xs text-gray-400">
                  {opActivity.value.label ? `${opActivity.value.label} · ` : ""}
                  requested by {(opActivity.value.origin || "an app").replace(/^https?:\/\//, "")}
                </p>
                {opActivity.value.stage === "failed" && opActivity.value.description && (
                  <p class="mt-1 text-xs text-red-200/80">{opActivity.value.description}</p>
                )}
                {opRecent.value.length > 1 && (
                  <button
                    class="mt-1.5 text-xs text-gray-400 underline-offset-2 hover:underline"
                    onClick$={() => (opRecentOpen.value = !opRecentOpen.value)}
                  >
                    {opRecentOpen.value ? "Hide recent activity" : `Recent activity (${opRecent.value.length})`}
                  </button>
                )}
                {opRecentOpen.value && (
                  <ul class="mt-1.5 space-y-1 border-t border-white/10 pt-1.5">
                    {opRecent.value.map((r: any, i: number) => (
                      <li key={i} class="truncate text-xs text-gray-400">
                        <span
                          class={
                            r.stage === "ok"
                              ? "text-green-400"
                              : r.stage === "failed"
                                ? "text-red-400"
                                : "text-gray-500"
                          }
                        >
                          {r.stage === "ok" ? "✓" : r.stage === "failed" ? "✕" : "-"}
                        </span>{" "}
                        {r.title}
                        {r.label ? ` · ${r.label}` : ""} ·{" "}
                        {(r.origin || "app").replace(/^https?:\/\//, "")}
                      </li>
                    ))}
                  </ul>
                )}
              </div>
              <button
                class="shrink-0 text-gray-400 hover:text-white"
                aria-label="Dismiss"
                onClick$={() => (opActivity.value = null)}
              >
                ×
              </button>
            </div>
          </div>
        )}
        </div>
      </>
    );
  },
);
