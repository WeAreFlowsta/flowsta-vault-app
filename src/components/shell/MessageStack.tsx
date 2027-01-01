/**
 * The Vault's messages, one stack at the bottom right: what changed after an
 * update, the steps of "Restart to update", a sign-in approved without a
 * dialog, and what the Vault is doing for an app or just did. Each is the
 * Vault 2.0 alert in one of its four tones, on a solid raised ground so the
 * page behind does not show through. The layout owns the state and hands
 * it in.
 */
import { component$, type Signal } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-shell";
import { ToneIcon, type Tone } from "~/components/ui/Alert";

/** The solid ground every message sits on. */
const GROUND = "v-raised-shadow pointer-events-auto overflow-hidden rounded-[18px] bg-raised";
/** The tinted box inside it, by tone. Whole strings, so Tailwind sees them. */
const BOX: Record<Tone | "quiet", string> = {
  info: "border-info-line bg-info-soft",
  ok: "border-ok-line bg-ok-soft",
  warn: "border-warn-line bg-warn-soft",
  bad: "border-bad-line bg-bad-soft",
  quiet: "border-raised-line bg-transparent",
};
const INNER = "flex items-start gap-3 rounded-[18px] border px-4 py-3.5";
const TITLE = "text-[15px] font-bold text-fg";
const LINE = "mt-0.5 text-[13px] text-fg-2";
const CLOSE = "v-focus shrink-0 rounded px-1 text-lg leading-none text-fg-2 hover:text-fg";
const SPIN = "mt-0.5 h-[18px] w-[18px] shrink-0 animate-spin rounded-full border-2 border-accent border-t-transparent";

interface MessageStackProps {
  updatedFrom: Signal<{ version: string; to: string; notes_url: string } | null>;
  updateReady: Signal<{ version: string; notes_url: string; changes_line: boolean; asks_password: boolean } | null>;
  updateStage: Signal<"password" | "installing" | "restarting" | "failed" | null>;
  autoApprovedNotice: Signal<string | null>;
  relayApprovedFlash: Signal<boolean>;
  /** A request went away before it was answered. */
  tooLate: Signal<boolean | "passwords">;
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  opActivity: Signal<any | null>;
  opRecent: Signal<any[]>;
  opRecentOpen: Signal<boolean>;
}

export const MessageStack = component$<MessageStackProps>(
  ({ updatedFrom, updateReady, updateStage, autoApprovedNotice, relayApprovedFlash, tooLate, opActivity, opRecent, opRecentOpen }) => {
    return (
      <>
        {/* The Vault's messages, one stack at the bottom right (clear of the
            sidebar), each on a solid panel so nothing behind shows through.
            Dialogs (z-50) cover it. */}
        <div data-noprint class="pointer-events-none fixed bottom-6 right-6 z-40 flex w-80 flex-col gap-3">
        {/* Once after an update: what changed */}
        {updatedFrom.value && (
          <div class={GROUND}>
          <div class={`${INNER} ${BOX.ok}`}>
            <ToneIcon tone="ok" />
            <div class="min-w-0 flex-1">
              <p class={TITLE}>Updated to Flowsta Vault {updatedFrom.value.to}</p>
              {updatedFrom.value.notes_url && (
                <button type="button" class="v-focus mt-0.5 rounded text-[13px] font-bold text-link underline hover:text-link-hover" onClick$={() => open(updatedFrom.value!.notes_url)}>
                  What changed
                </button>
              )}
            </div>
            <button
              type="button"
              aria-label="Dismiss"
              class={CLOSE}
              onClick$={async () => {
                updatedFrom.value = null;
                await invoke("dismiss_updated").catch(() => {});
              }}
            >
              ×
            </button>
          </div>
          </div>
        )}

        {/* "Restart to update" under way: what happens next */}
        {updateReady.value && updateStage.value && (
          <div data-testid="update-panel" class={GROUND}>
          <div class={`${INNER} ${updateStage.value === "failed" ? BOX.bad : BOX.info}`}>
            {updateStage.value !== "failed" ? <div class={SPIN} /> : <ToneIcon tone="bad" />}
            <div class="min-w-0 flex-1">
              {updateStage.value === "password" ? (
                <>
                  <p class={TITLE}>Installing Flowsta Vault {updateReady.value.version}</p>
                  <p class={LINE}>Your device asks for your password to install it. Then the Vault closes and opens again.</p>
                </>
              ) : updateStage.value === "installing" ? (
                <>
                  <p class={TITLE}>Installing Flowsta Vault {updateReady.value.version}</p>
                  <p class={LINE}>Then the Vault closes and opens again.</p>
                </>
              ) : updateStage.value === "restarting" ? (
                <>
                  <p class={TITLE}>Installed. The Vault is closing and opening again.</p>
                  <p class={LINE}>Unlock it again when it opens.</p>
                </>
              ) : (
                <>
                  <p class={TITLE}>Flowsta Vault {updateReady.value.version} was not installed</p>
                  <p class={LINE}>Nothing changed. Press Restart to update to try again.</p>
                </>
              )}
            </div>
            {updateStage.value === "failed" && (
              <button type="button" aria-label="Dismiss" class={CLOSE} onClick$={() => (updateStage.value = null)}>
                ×
              </button>
            )}
          </div>
          </div>
        )}

        {/* Auto-approved authentication notice */}
        {autoApprovedNotice.value && (
          <div class={GROUND}>
          <div class={`${INNER} ${BOX.info}`}>
            <ToneIcon tone="info" />
            <p class={TITLE}>
              You signed in to {autoApprovedNotice.value} without being asked, as you chose.
            </p>
          </div>
          </div>
        )}

        {/* Relay login: success flash */}
        {relayApprovedFlash.value && (
          <div class={GROUND}>
          <div class={`${INNER} ${BOX.ok}`}>
            <ToneIcon tone="ok" />
            <p class={TITLE}>
              Approved. You are signed in there now.
            </p>
          </div>
          </div>
        )}

        {/* A window that asked is gone: its time ran out, or whoever asked stopped */}
        {tooLate.value && (
          <div data-testid="ask-too-late" class={GROUND}>
          <div class={`${INNER} ${BOX.info}`}>
            <ToneIcon tone="info" />
            <div class="min-w-0 flex-1">
              <p class={TITLE}>{tooLate.value === "passwords" ? "Answered with a no" : "That request is no longer waiting"}</p>
              <p class={LINE}>{tooLate.value === "passwords" ? "The password was wrong five times, so nothing was done. Start it again where it came from." : "It ran out of time or was stopped, and nothing was done. Start it again where it came from."}</p>
            </div>
            <button type="button" aria-label="Dismiss" class={CLOSE} onClick$={() => (tooLate.value = false)}>
              ×
            </button>
          </div>
          </div>
        )}

        {/* Bridge-operation activity: what the Vault is doing / just did */}
        {opActivity.value && (
          <div class={GROUND}>
          <div
            class={`rounded-[18px] border px-4 py-3.5 ${
              opActivity.value.stage === "ok"
                ? BOX.ok
                : opActivity.value.stage === "failed"
                  ? BOX.bad
                  : opActivity.value.stage === "denied"
                    ? BOX.quiet
                    : BOX.info
            }`}
          >
            <div class="flex items-start gap-3">
              {opActivity.value.stage === "working" ? (
                <div class={SPIN} />
              ) : opActivity.value.stage === "ok" ? (
                <ToneIcon tone="ok" />
              ) : opActivity.value.stage === "failed" ? (
                <ToneIcon tone="bad" />
              ) : (
                <svg aria-hidden="true" class="mt-0.5 h-[18px] w-[18px] shrink-0 text-fg-2" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={2}>
                  <path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" />
                </svg>
              )}
              <div class="min-w-0 flex-1">
                <p class={TITLE}>
                  {opActivity.value.title}
                </p>
                <p class="mt-0.5 truncate text-[13px] text-fg-2">
                  {opActivity.value.label ? `${opActivity.value.label} · ` : ""}
                  requested by {(opActivity.value.origin || "an app").replace(/^https?:\/\//, "")}
                </p>
                {opActivity.value.stage === "failed" && opActivity.value.description && (
                  <p class="mt-1 text-[13px] text-fg-2">{opActivity.value.description}</p>
                )}
                {opRecent.value.length > 1 && (
                  <button
                    class="v-focus mt-1.5 rounded text-[13px] font-bold text-link underline-offset-2 hover:underline"
                    onClick$={() => (opRecentOpen.value = !opRecentOpen.value)}
                  >
                    {opRecentOpen.value ? "Hide recent activity" : `Recent activity (${opRecent.value.length})`}
                  </button>
                )}
                {opRecentOpen.value && (
                  <ul class="mt-1.5 space-y-1 border-t border-line pt-1.5">
                    {opRecent.value.map((r: any, i: number) => (
                      <li key={i} class="truncate text-xs text-fg-2">
                        <span
                          class={
                            r.stage === "ok"
                              ? "text-ok"
                              : r.stage === "failed"
                                ? "text-bad"
                                : "text-fg-2"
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
                class={CLOSE}
                aria-label="Dismiss"
                onClick$={() => (opActivity.value = null)}
              >
                ×
              </button>
            </div>
          </div>
          </div>
        )}
        </div>
      </>
    );
  },
);
