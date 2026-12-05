/**
 * The row above every page of the unlocked Vault, on the right: the
 * "Restart to update" button when an update is downloaded, and the identity
 * button (the person's name and their seal) with its menu: plan, signs used,
 * switch or add an identity, lock. The logo is in the side menu. The layout
 * owns the state and hands it in.
 */
import { component$, type QRL, type Signal } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-shell";
import { Seal } from "~/components/ui/Seal";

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
    <header class="relative z-40 flex justify-end">
        <div class="flex flex-wrap items-center justify-end gap-3">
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
            class="v-focus flex min-h-11 items-center gap-2 rounded-full border border-transparent bg-accent px-[18px] text-[15px] font-bold text-on-accent transition-colors hover:bg-accent-hover disabled:cursor-default disabled:opacity-80"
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
              <span class="h-3.5 w-3.5 animate-spin rounded-full border-2 border-on-accent border-t-transparent" />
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
              aria-haspopup="menu"
              aria-expanded={profileMenuOpen.value}
              data-testid="identity-button"
              class="v-focus flex min-h-11 items-center gap-2.5 rounded-full border border-line bg-transparent py-1 pl-4 pr-3 text-[15px] font-medium text-fg transition-colors hover:border-accent"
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
              <span>{displayName}</span>
              <Seal id={userProfile.did || displayName} size={30} label="" />
              <svg
                aria-hidden="true"
                class={["h-4 w-4 text-fg-2 transition-transform", profileMenuOpen.value ? "rotate-180" : ""].join(" ")}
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
                <div role="menu" class="v-raised-shadow absolute right-0 top-[52px] z-50 w-80 rounded-3xl border border-raised-line bg-raised p-4">
                  <div class="flex items-center gap-3">
                    {userProfile.profilePicture ? (
                      <img src={userProfile.profilePicture} alt="" class="h-11 w-11 rounded-full border border-line object-cover" width={44} height={44} />
                    ) : (
                      <Seal id={userProfile.did || displayName} size={44} label="" />
                    )}
                    <div class="min-w-0">
                  <p class="truncate text-[15px] font-bold text-fg">{displayName}</p>
                  {userProfile.email && (
                    <p class="mt-0.5 truncate text-xs text-fg-2">{userProfile.email}</p>
                  )}
                  <p class="mt-0.5 text-xs text-fg-2">
                    {userProfile.username ? `@${userProfile.username}` : "No username yet - claim one on Overview"}
                  </p>
                    </div>
                  </div>

                  <div class="mt-3 rounded-[18px] border border-inset-line bg-inset px-3.5 py-3">
                    <div class="flex items-center justify-between gap-3">
                      <span class="text-sm font-bold text-fg">
                        {planInfo.value
                          ? `${planInfo.value.tier === "free" ? "Free" : planInfo.value.tier.charAt(0).toUpperCase() + planInfo.value.tier.slice(1).replace("_", " ")} plan`
                          : "Plan"}
                      </span>
                      <button
                        type="button"
                        class="v-focus min-h-9 shrink-0 rounded-full border border-control-line bg-transparent px-3.5 text-[13px] font-medium text-fg transition-colors hover:border-accent"
                        onClick$={() => {
                          profileMenuOpen.value = false;
                          open(`${__WEB_URL__}/dashboard/premium/`);
                        }}
                      >
                        {planInfo.value && planInfo.value.tier !== "free" ? "Manage" : "Upgrade"}
                      </button>
                    </div>
                    <p class="mt-0.5 text-[13px] text-fg-2">
                      {planInfo.value
                        ? `${planInfo.value.used} of ${planInfo.value.limit} signs used this month`
                        : "Status unavailable offline"}
                    </p>
                    {planInfo.value && planInfo.value.tier !== "free" && (
                      <button
                        type="button"
                        class="v-focus mt-1.5 rounded text-[13px] font-bold text-link hover:text-link-hover"
                        onClick$={() => {
                          profileMenuOpen.value = false;
                          open(`${__WEB_URL__}/support/?ticket=1`);
                        }}
                      >
                        Priority support · Create a ticket
                      </button>
                    )}
                  </div>

                  <div class="mt-3 border-t border-line pt-3">
                    <p class="px-2 pb-1 text-xs font-bold uppercase tracking-[0.12em] text-label">
                      Identities on this device
                    </p>
                    {identityCount.value > 1 && (
                      <button
                        type="button"
                        role="menuitem"
                      class="v-focus flex min-h-11 w-full items-center gap-3 rounded-2xl px-2 py-2 text-left text-[15px] text-fg transition-colors hover:bg-inset"
                        onClick$={async () => {
                          profileMenuOpen.value = false;
                          await onLock$();
                        }}
                      >
                        <svg aria-hidden="true" class="h-[18px] w-[18px] shrink-0 text-fg-2" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={2}>
                          <path stroke-linecap="round" stroke-linejoin="round" d="M7 16V4m0 0L3 8m4-4l4 4M17 8v12m0 0l4-4m-4 4l-4-4" />
                        </svg>
                        <span class="flex-1">
                          Switch identity
                          <span class="block text-xs font-normal text-fg-2">Locks this Vault, then choose at unlock</span>
                        </span>
                        <span class="text-xs text-fg-2">{identityCount.value}</span>
                      </button>
                    )}
                    <button
                      type="button"
                      role="menuitem"
                      class="v-focus flex min-h-11 w-full items-center gap-3 rounded-2xl px-2 py-2 text-left text-[15px] text-fg transition-colors hover:bg-inset"
                      onClick$={async () => {
                        profileMenuOpen.value = false;
                        await onAddIdentity$();
                      }}
                    >
                      <svg aria-hidden="true" class="h-[18px] w-[18px] shrink-0 text-fg-2" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={2}>
                        <circle cx="12" cy="12" r="9" />
                        <path stroke-linecap="round" d="M12 8v8M8 12h8" />
                      </svg>
                      <span class="flex-1">
                        Add another identity
                        <span class="block text-xs font-normal text-fg-2">New, or from its recovery phrase</span>
                      </span>
                    </button>
                  </div>

                  <div class="mt-2 border-t border-line pt-2">
                    <button
                      type="button"
                      role="menuitem"
                      class="v-focus flex min-h-11 w-full items-center gap-3 rounded-2xl px-2 py-2 text-left text-[15px] text-fg transition-colors hover:bg-inset"
                      onClick$={async () => {
                        profileMenuOpen.value = false;
                        await onLock$();
                      }}
                    >
                      <svg aria-hidden="true" class="h-[18px] w-[18px] shrink-0 text-fg-2" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={2}>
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
    </header>
    );
  },
);
