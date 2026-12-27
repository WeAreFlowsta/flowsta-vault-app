/**
 * The row above every page of the unlocked Vault, on the right: the
 * "Restart to update" button when an update is downloaded, the plan (on
 * Free: what is left this month, and Upgrade; it opens "Your plan"), and
 * the identity button with its menu: the public profile, change username,
 * switch or add an identity. On Home the button is the picture alone, since
 * the name stands large on the page. Lock Vault is in the side menu. The
 * layout owns the state and hands it in.
 *
 * In a window under 800 wide there is no side menu, so this row is slim and
 * carries the logo on the left; the status shows here only when something
 * is not right, and "Restart to update" is a button the full width below.
 */
import { component$, type QRL, type Signal } from "@builder.io/qwik";
import { useLocation, useNavigate } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-shell";
import { Logo } from "~/components/ui/Logo";
import { Picture } from "~/components/ui/Picture";
import { isPaid, planButton, type PlanInfo } from "~/lib/plan";
import type { StatusLine } from "~/lib/status-line";

/** Where the menu leaves word for Home that the person wants another username. */
export const CHANGE_USERNAME = "vault.home.change-username";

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
  planInfo: Signal<PlanInfo | null>;
  updateReady: Signal<{ version: string; notes_url: string; changes_line: boolean; asks_password: boolean } | null>;
  updateStage: Signal<"password" | "installing" | "restarting" | "failed" | null>;
  /** The menu's one status line: shown here in a narrow window when it is not "All working". */
  status: StatusLine;
  refreshIdentityCount: QRL<() => void>;
  refreshPlan: QRL<() => void>;
  /** Locks the Vault and shows the unlock screen. */
  onLock$: QRL<() => void>;
  /** Locks the Vault and opens "add another identity". */
  onAddIdentity$: QRL<() => void>;
}

const TONE_DOT: Record<StatusLine["tone"], string> = {
  ok: "bg-ok",
  busy: "bg-info",
  warn: "bg-warn",
  bad: "bg-bad",
  off: "bg-fg-2",
};

export const TopBar = component$<TopBarProps>(
  ({ displayName, userProfile, profileMenuOpen, identityCount, planInfo, updateReady, updateStage, status, refreshIdentityCount, refreshPlan, onLock$, onAddIdentity$ }) => {
    const nav = useNavigate();
    const onHome = useLocation().url.pathname === "/";
    const plan = planButton(planInfo.value);
    return (
    <header class="relative z-40 flex flex-wrap items-center justify-end gap-x-3 gap-y-2.5">
        {/* In a span: the logo sets its own display, so it cannot hide itself. */}
        <span class="mr-auto flex min-[800px]:hidden">
          <Logo whole size={30} label="Flowsta Vault" class="text-brand" />
        </span>
        {status.tone !== "ok" && (
          <span
            role="status"
            data-testid="top-status"
            data-tone={status.tone}
            class="flex min-w-0 items-center gap-2 text-sm font-semibold text-fg min-[800px]:hidden"
          >
            <span class={`h-2.5 w-2.5 shrink-0 rounded-full ${TONE_DOT[status.tone]}`} />
            <span class="truncate">{status.words}</span>
          </span>
        )}
        <div class="flex flex-wrap items-center justify-end gap-3 max-[799px]:contents">
        {updateReady.value && (
          <button
            type="button"
            data-testid="update-button"
            disabled={updateStage.value !== null && updateStage.value !== "failed"}
            title={
              updateReady.value.asks_password
                ? `Installs Flowsta Vault ${updateReady.value.version}, then closes and opens the Vault again. Your device asks for your password first.`
                : `Installs Flowsta Vault ${updateReady.value.version}, then closes and opens the Vault again.`
            }
            class="v-btn v-focus flex min-h-11 items-center justify-center gap-[9px] rounded-full px-5 text-[15px] font-semibold disabled:cursor-default disabled:opacity-80 max-[799px]:order-last max-[799px]:w-full"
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
              <span aria-hidden="true" class="v-spin" />
            )}
            {updateStage.value === "restarting"
              ? "Reopening…"
              : updateStage.value !== null && updateStage.value !== "failed"
                ? "Installing…"
                : "Restart to update"}
          </button>
        )}
        {plan && (
          <button
            type="button"
            data-testid="plan-button"
            title="Your plan"
            class="v-focus flex min-h-11 items-center gap-2.5 rounded-full bg-transparent px-[18px] text-[15px] font-semibold text-fg shadow-[inset_0_0_0_1px_var(--v-line)] hover:shadow-[inset_0_0_0_1px_var(--v-fg-2)]"
            onClick$={() => nav("/plan/")}
          >
            <span class={plan.upgrade ? "max-[519px]:hidden" : ""}>{plan.name}</span>
            {plan.left && <span class="font-medium text-fg-2">{plan.left}</span>}
            {plan.upgrade && <span class="text-link">Upgrade</span>}
          </button>
        )}
        {displayName && (
          <div class="relative">
            <button
              type="button"
              aria-haspopup="menu"
              aria-expanded={profileMenuOpen.value}
              data-testid="identity-button"
              aria-label={`${displayName}, your identity`}
              class={`v-focus flex min-h-11 items-center gap-2.5 rounded-full bg-transparent py-1 pr-3 text-[15px] font-medium text-fg max-[799px]:pl-1.5 ${onHome ? "pl-1.5" : "pl-4"} shadow-[inset_0_0_0_1px_var(--v-line)] hover:shadow-[inset_0_0_0_1px_var(--v-fg-2)]`}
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
              {!onHome && <span class="max-[799px]:hidden">{displayName}</span>}
              <Picture id={userProfile.did || displayName} size={30} label="" />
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
                <div role="menu" class="v-pop-shadow absolute right-0 top-[52px] z-50 w-80 rounded-[26px] bg-pop p-4">
                  <div class="flex items-center gap-3">
                    {userProfile.profilePicture ? (
                      <img src={userProfile.profilePicture} alt="" class="h-11 w-11 rounded-full border border-line object-cover" width={44} height={44} />
                    ) : (
                      <Picture id={userProfile.did || displayName} size={44} label="" />
                    )}
                    <div class="min-w-0">
                  <p class="truncate text-[15px] font-bold text-fg">{displayName}</p>
                  {userProfile.email && (
                    <p class="mt-0.5 truncate text-xs text-fg-2">{userProfile.email}</p>
                  )}
                  <p class="mt-0.5 text-xs text-fg-2">
                    {userProfile.username ? `@${userProfile.username}` : "No username yet. Pick one on Home."}
                  </p>
                    </div>
                  </div>

                  {userProfile.username && (
                    <div class="mt-3 border-t border-line pt-2">
                      <button
                        type="button"
                        role="menuitem"
                        data-testid="menu-public-profile"
                        class="v-focus flex min-h-11 w-full items-center gap-3 rounded-2xl px-2 py-2 text-left text-[15px] text-fg transition-colors hover:bg-inset"
                        onClick$={() => {
                          profileMenuOpen.value = false;
                          open(`${__WEB_URL__}/${userProfile.username}`);
                        }}
                      >
                        See your public profile
                      </button>
                      <button
                        type="button"
                        role="menuitem"
                        data-testid="menu-change-username"
                        class="v-focus flex min-h-11 w-full items-center gap-3 rounded-2xl px-2 py-2 text-left text-[15px] text-fg transition-colors hover:bg-inset"
                        onClick$={async () => {
                          profileMenuOpen.value = false;
                          try { sessionStorage.setItem(CHANGE_USERNAME, "1"); } catch { /* no storage */ }
                          await nav("/");
                          window.dispatchEvent(new Event(CHANGE_USERNAME));
                        }}
                      >
                        Change username
                      </button>
                    </div>
                  )}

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

                  {planInfo.value && isPaid(planInfo.value.tier) && (
                    <div class="mt-2 border-t border-line pt-2">
                      <button
                        type="button"
                        role="menuitem"
                        class="v-focus flex min-h-11 w-full items-center gap-3 rounded-2xl px-2 py-2 text-left text-[15px] text-fg transition-colors hover:bg-inset"
                        onClick$={() => {
                          profileMenuOpen.value = false;
                          open(`${__WEB_URL__}/support/?ticket=1`);
                        }}
                      >
                        Priority support
                      </button>
                    </div>
                  )}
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
