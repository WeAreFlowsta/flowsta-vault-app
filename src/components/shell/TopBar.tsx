/**
 * The bar across the top of the unlocked Vault: the logo, the "Restart to
 * update" button when an update is downloaded, and the identity button with
 * its menu (plan, signs used, switch or add an identity, lock). Moved out of
 * routes/layout.tsx unchanged (Vault 2.0, the layout split); the layout
 * still owns the state and hands it in.
 */
import { component$, type QRL, type Signal } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-shell";

declare const __WEB_URL__: string;

export interface UserProfile {
  displayName: string;
  profilePicture: string;
  email: string;
  username: string;
  did: string;
  agentKey: string;
}

interface TopBarProps {
  displayName: string;
  userProfile: UserProfile;
  profileMenuOpen: Signal<boolean>;
  identityCount: Signal<number>;
  planInfo: Signal<{ tier: string; used: number; limit: number } | null>;
  updateReady: Signal<{ version: string; notes_url: string; changes_line: boolean; asks_password: boolean } | null>;
  updateStage: Signal<"password" | "installing" | "restarting" | "failed" | null>;
  refreshIdentityCount: QRL<() => void>;
  refreshPlan: QRL<() => void>;
  /** Locks the Vault and shows the unlock screen. */
  onLock$: QRL<() => void>;
  /** Locks the Vault and opens "add another identity". */
  onAddIdentity$: QRL<() => void>;
}

export const TopBar = component$<TopBarProps>(
  ({ displayName, userProfile, profileMenuOpen, identityCount, planInfo, updateReady, updateStage, refreshIdentityCount, refreshPlan, onLock$, onAddIdentity$ }) => {
    return (
    <header class="sticky top-0 z-40 w-full bg-gray-900">
      <div class="flex items-center justify-between py-3 px-6">
        {/* Left: Logo + VAULT badge */}
        <div class="flex items-center">
          <img src="/logo-dark.svg" alt="Flowsta" class="h-10" />
          <div class="ml-2 rounded-md bg-white px-2 py-0.5 flex items-center justify-center">
            <span class="text-xs font-bold tracking-wider text-gray-900">
              VAULT
            </span>
          </div>
        </div>

        {/* Right: a downloaded update's restart, then the identity chip →
            dropdown (identity lives HERE, not duplicated on Overview) */}
        <div class="flex items-center gap-3">
        {updateReady.value && (
          <button
            type="button"
            data-testid="update-button"
            disabled={updateStage.value !== null && updateStage.value !== "failed"}
            title={
              updateReady.value.asks_password
                ? `Installs Flowsta Vault ${updateReady.value.version}, then closes and opens the Vault again. Your computer asks for your password first.`
                : `Installs Flowsta Vault ${updateReady.value.version}, then closes and opens the Vault again.`
            }
            class="flex items-center gap-2 rounded-full bg-amber-500 px-3 py-1 text-sm font-medium text-gray-900 transition-colors hover:bg-amber-400 disabled:cursor-default disabled:bg-amber-500/80"
            onClick$={async () => {
              // Said at once, before the password prompt or the lines' stop.
              updateStage.value = updateReady.value!.asks_password ? "password" : "installing";
              try {
                await invoke("restart_to_update");
              } catch (e) {
                console.error("Update did not install:", e);
                updateStage.value = "failed";
              }
            }}
          >
            {updateStage.value !== null && updateStage.value !== "failed" && (
              <span class="h-3.5 w-3.5 animate-spin rounded-full border-2 border-gray-900 border-t-transparent" />
            )}
            {updateStage.value === "restarting"
              ? "Reopening…"
              : updateStage.value !== null && updateStage.value !== "failed"
                ? "Installing…"
                : "Restart to update"}
          </button>
        )}
        {displayName && (
          <div class="relative">
            <button
              type="button"
              class="flex items-center gap-2 rounded-full py-1 pl-3 pr-1.5 transition-colors hover:bg-gray-800"
              onClick$={() => {
                profileMenuOpen.value = !profileMenuOpen.value;
                if (profileMenuOpen.value) refreshIdentityCount();
                // The plan loads once with the identity; if that fetch ran
                // offline it stayed empty ("Status unavailable offline")
                // even after connectivity returned. Opening the menu is
                // the moment the answer matters - retry then.
                if (profileMenuOpen.value && !planInfo.value) refreshPlan();
              }}
            >
              <span class="text-sm text-gray-300">{displayName}</span>
              {userProfile.profilePicture ? (
                <img
                  src={userProfile.profilePicture}
                  alt="Profile"
                  class="h-8 w-8 rounded-full object-cover border border-gray-600"
                  width={32}
                  height={32}
                />
              ) : (
                <div class="flex h-8 w-8 items-center justify-center rounded-full bg-blue-600 text-sm font-medium text-white">
                  {displayName.charAt(0).toUpperCase()}
                </div>
              )}
              <svg
                class={[
                  "h-3.5 w-3.5 text-gray-500 transition-transform",
                  profileMenuOpen.value ? "rotate-180" : "",
                ].join(" ")}
                fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={2}
              >
                <path stroke-linecap="round" stroke-linejoin="round" d="M19.5 8.25l-7.5 7.5-7.5-7.5" />
              </svg>
            </button>

            {profileMenuOpen.value && (
              <>
                {/* click-away backdrop */}
                <div
                  class="fixed inset-0 z-40"
                  onClick$={() => (profileMenuOpen.value = false)}
                />
                <div class="absolute right-0 top-12 z-50 w-72 rounded-xl border border-white/10 bg-gray-900 p-4 shadow-2xl">
                  <p class="text-sm font-semibold text-white">{displayName}</p>
                  {userProfile.email && (
                    <p class="mt-0.5 truncate text-xs text-gray-400">{userProfile.email}</p>
                  )}
                  <p class="mt-0.5 text-xs text-gray-500">
                    {userProfile.username ? `@${userProfile.username}` : "No username yet - claim one on Overview"}
                  </p>

                  <div class="mt-3 rounded-lg bg-white/[0.06] px-3 py-2">
                    <div class="flex items-center justify-between gap-3">
                      <span class="text-xs font-medium text-gray-200">
                        {planInfo.value
                          ? `${planInfo.value.tier === "free" ? "Free" : planInfo.value.tier.charAt(0).toUpperCase() + planInfo.value.tier.slice(1).replace("_", " ")} plan`
                          : "Plan"}
                      </span>
                      <button
                        type="button"
                        class="shrink-0 rounded-md border border-sky-500/40 bg-sky-500/10 px-2.5 py-1 text-xs font-medium text-sky-300 transition-colors hover:bg-sky-500/20"
                        onClick$={() => {
                          profileMenuOpen.value = false;
                          open(`${__WEB_URL__}/dashboard/premium/`);
                        }}
                      >
                        {planInfo.value && planInfo.value.tier !== "free" ? "Manage" : "Upgrade"}
                      </button>
                    </div>
                    <p class="mt-0.5 text-xs text-gray-400">
                      {planInfo.value
                        ? `${planInfo.value.used} of ${planInfo.value.limit} signs used this month`
                        : "Status unavailable offline"}
                    </p>
                    {planInfo.value && planInfo.value.tier !== "free" && (
                      <button
                        type="button"
                        class="mt-1.5 text-xs text-sky-300 hover:text-sky-200"
                        onClick$={() => {
                          profileMenuOpen.value = false;
                          open(`${__WEB_URL__}/support/?ticket=1`);
                        }}
                      >
                        Priority support · Create a ticket
                      </button>
                    )}
                  </div>

                  <div class="mt-3 border-t border-white/10 pt-3">
                    <p class="px-1 pb-1 text-[11px] font-medium uppercase tracking-wider text-gray-500">
                      Identities on this device
                    </p>
                    {identityCount.value > 1 && (
                      <button
                        type="button"
                        class="flex w-full items-center gap-3 rounded-lg px-2 py-2 text-left text-sm text-white transition-colors hover:bg-white/[0.06]"
                        onClick$={async () => {
                          profileMenuOpen.value = false;
                          await onLock$();
                        }}
                      >
                        <svg class="h-4 w-4 shrink-0 text-gray-400" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={2}>
                          <path stroke-linecap="round" stroke-linejoin="round" d="M7 16V4m0 0L3 8m4-4l4 4M17 8v12m0 0l4-4m-4 4l-4-4" />
                        </svg>
                        <span class="flex-1">
                          Switch identity
                          <span class="block text-xs font-normal text-gray-400">Locks this Vault, then choose at unlock</span>
                        </span>
                        <span class="text-xs text-gray-400">{identityCount.value}</span>
                      </button>
                    )}
                    <button
                      type="button"
                      class="flex w-full items-center gap-3 rounded-lg px-2 py-2 text-left text-sm text-white transition-colors hover:bg-white/[0.06]"
                      onClick$={async () => {
                        profileMenuOpen.value = false;
                        await onAddIdentity$();
                      }}
                    >
                      <svg class="h-4 w-4 shrink-0 text-gray-400" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={2}>
                        <circle cx="12" cy="12" r="9" />
                        <path stroke-linecap="round" d="M12 8v8M8 12h8" />
                      </svg>
                      <span class="flex-1">
                        Add another identity
                        <span class="block text-xs font-normal text-gray-400">New, or from its recovery phrase</span>
                      </span>
                    </button>
                  </div>

                  <div class="mt-2 border-t border-white/10 pt-2">
                    <button
                      type="button"
                      class="flex w-full items-center gap-3 rounded-lg px-2 py-2 text-left text-sm text-white transition-colors hover:bg-white/[0.06]"
                      onClick$={async () => {
                        profileMenuOpen.value = false;
                        await onLock$();
                      }}
                    >
                      <svg class="h-4 w-4 shrink-0 text-gray-400" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={2}>
                        <path stroke-linecap="round" stroke-linejoin="round" d="M12 15v2m-6 4h12a2 2 0 002-2v-6a2 2 0 00-2-2H6a2 2 0 00-2 2v6a2 2 0 002 2zm10-10V7a4 4 0 00-8 0v4h8z" />
                      </svg>
                      Lock Vault
                    </button>
                  </div>
                </div>
              </>
            )}
          </div>
        )}
        </div>
      </div>
    </header>
    );
  },
);
