import {
  component$,
  useSignal,
  useVisibleTask$,
  $,
  type QRL,
} from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Logo } from "~/components/ui/Logo";
import { GlassButton } from "~/components/common/GlassButton";
import { PasswordField } from "~/components/common/PasswordField";
import Callout from "~/components/dashboard/Callout";

/** One identity this Vault holds (see src-tauri/src/identities.rs). */
interface IdentityEntry {
  key: string;
  root: string;
  active: boolean;
  label: {
    agent_pub_key: string;
    display_name: string | null;
    username: string | null;
    profile_picture: string | null;
    email: string | null;
  } | null;
  display_email: string | null;
}

function identityTitle(e: IdentityEntry): string {
  return (
    e.label?.display_name ||
    (e.label?.username ? `@${e.label.username}` : null) ||
    e.label?.email ||
    e.display_email ||
    (e.key === "legacy" ? "Identity on this device" : `Identity …${e.key.slice(-6)}`)
  );
}

function identitySubtitle(e: IdentityEntry): string {
  const parts: string[] = [];
  if (e.label?.display_name && e.label?.username) parts.push(`@${e.label.username}`);
  const email = e.label?.email || e.display_email;
  if (email && email !== identityTitle(e)) parts.push(email);
  return parts.join(" · ");
}

interface UnlockScreenProps {
  onUnlock$: QRL<(password: string) => void>;
  onResetVault$: QRL<() => void>;
  /** Restore another identity from its recovery phrase, beside this one. */
  onAddIdentity$?: QRL<() => void>;
  /** Something is waiting on the unlock (a page's sign-in, a relay code). */
  notice?: { title: string; body: string } | null;
  initialError?: string;
}

export const UnlockScreen = component$<UnlockScreenProps>((props) => {
  const password = useSignal("");
  const error = useSignal(props.initialError ?? "");
  const loading = useSignal(false);
  const displayEmail = useSignal("");
  // The identities this Vault holds; a picker shows when there are two or
  // more. Choosing one repoints the locked Vault, the password then unlocks
  // that one.
  const identities = useSignal<IdentityEntry[]>([]);
  // "Forgot password?" removes the SELECTED identity from this device and
  // restores it from its phrase; a confirm names it, because with two or
  // more identities the wrong one must never go.
  const showForgotConfirm = useSignal(false);
  const switching = useSignal(false);
  // Locked, with this identity's devices still syncing.
  const stillSyncing = useSignal(false);
  // This device was removed from the selected identity.
  const removed = useSignal(false);
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    const check = async () => {
      try {
        const status = await invoke<{ syncing_while_locked?: boolean; removed?: boolean }>("get_vault_status");
        stillSyncing.value = !!status.syncing_while_locked;
        removed.value = !!status.removed;
      } catch { /* the page is closing */ }
    };
    check();
    const id = setInterval(check, 5_000);
    cleanup(() => clearInterval(id));
  });

  const loadDisplayInfo = $(async () => {
    try {
      const info = await invoke<{ display_email: string | null }>(
        "get_vault_display_info"
      );
      displayEmail.value = info.display_email || "";
    } catch {
      displayEmail.value = "";
    }
  });

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    await loadDisplayInfo();
    try {
      identities.value = await invoke<IdentityEntry[]>("list_identities");
    } catch {
      identities.value = [];
    }
  });

  // Choosing an identity is the first half of unlocking it: the password
  // field takes focus so the person just types.
  const focusPassword = $(() => {
    requestAnimationFrame(() => {
      document.querySelector<HTMLInputElement>('[data-testid="unlock-password"]')?.focus();
    });
  });

  const chooseIdentity = $(async (key: string) => {
    if (switching.value || loading.value) return;
    const current = identities.value.find((e) => e.active);
    if (current?.key === key) {
      await focusPassword();
      return;
    }
    switching.value = true;
    error.value = "";
    try {
      await invoke("select_identity", { key });
      identities.value = identities.value.map((e) => ({ ...e, active: e.key === key }));
      password.value = "";
      await loadDisplayInfo();
    } catch (e) {
      error.value = String(e);
    } finally {
      switching.value = false;
      await focusPassword();
    }
  });

  const handleUnlock = $(async () => {
    error.value = "";
    loading.value = true;
    try {
      await props.onUnlock$(password.value);
    } catch (e) {
      error.value = String(e);
    } finally {
      loading.value = false;
    }
  });

  return (
    <div class="v-page flex min-h-screen items-center justify-center p-8">
      <div class="w-full max-w-sm">
        <div class="mb-8 text-center">
          {/* Logo + VAULT badge */}
          <div class="mb-6 flex items-center justify-center">
            <Logo size={44} label="Flowsta" class="text-fg" />
            <div class="ml-3 flex items-center justify-center rounded-full border border-control-line px-2.5 py-0.5">
              <span class="text-xs font-bold tracking-[0.12em] text-fg-2">
                VAULT
              </span>
            </div>
          </div>
          {displayEmail.value ? (
            <p class="mt-1 text-sm text-fg-2">
              Welcome back,{" "}
              <span class="text-fg">{displayEmail.value}</span>
            </p>
          ) : (
            <p class="mt-1 text-sm text-fg-2">
              Enter your Flowsta password to unlock
            </p>
          )}
        </div>

        {props.notice && (
          <Callout intent="warning" title={props.notice.title} class="mb-4">
            {props.notice.body}
          </Callout>
        )}

        {identities.value.length > 1 && (
          <div class="v-surface-shadow mb-4 rounded-3xl border border-surface-line bg-surface p-3">
            <p class="mb-2 px-2 pt-1 text-xs font-bold uppercase tracking-[0.12em] text-label">
              Identities in your Vault
            </p>
            <div class="flex flex-col gap-1">
              {identities.value.map((e) => (
                <button
                  key={e.key}
                  type="button"
                  disabled={switching.value || loading.value}
                  onClick$={() => chooseIdentity(e.key)}
                  data-testid="identity-row"
                  data-name={e.label?.display_name ?? ""}
                  class={[
                    "v-focus flex w-full items-center gap-3 rounded-[18px] border px-3 py-2 text-left transition-colors",
                    e.active
                      ? "border-selected-line bg-selected"
                      : "border-transparent hover:bg-inset",
                  ].join(" ")}
                >
                  {e.label?.profile_picture ? (
                    <img
                      src={e.label.profile_picture}
                      alt=""
                      width={32}
                      height={32}
                      class="h-8 w-8 shrink-0 rounded-full object-cover"
                    />
                  ) : (
                    <span class="flex h-8 w-8 shrink-0 items-center justify-center rounded-full border border-inset-line bg-inset text-sm font-semibold text-fg">
                      {identityTitle(e).replace(/^@/, "").charAt(0).toUpperCase()}
                    </span>
                  )}
                  <span class="min-w-0 flex-1">
                    <span class="block truncate text-sm text-fg">{identityTitle(e)}</span>
                    {identitySubtitle(e) && (
                      <span class="block truncate text-xs text-fg-2">{identitySubtitle(e)}</span>
                    )}
                  </span>
                  {e.active && (
                    <span class="text-xs font-bold text-fg-2">Unlocking</span>
                  )}
                </button>
              ))}
            </div>
          </div>
        )}

        <div class="v-surface-shadow rounded-3xl border border-surface-line bg-surface p-6">
          {removed.value && (
            <div class="rounded-[18px] border border-warn-line bg-warn-soft p-4 text-left">
              <p class="mb-1 text-sm font-bold text-fg">This device was removed</p>
              <p class="mb-4 text-sm text-fg">
                It no longer signs in or syncs for this identity. What it holds stays here until you choose.
              </p>
              <div class="flex flex-col gap-2">
                <GlassButton class="w-full" onClick$={props.onResetVault$}>
                  Add this device back
                </GlassButton>
                <p class="text-center text-xs text-fg-2">
                  Sets it up again with your recovery phrase or another device. Your data returns from your other devices.
                </p>
                <GlassButton class="w-full" variant="danger" onClick$={props.onResetVault$}>
                  Erase this device's copy
                </GlassButton>
              </div>
            </div>
          )}
          <form preventdefault:submit onSubmit$={handleUnlock} class={removed.value ? "hidden" : ""}>
            <PasswordField
              class="mb-4"
              placeholder="Password"
              autocomplete="current-password"
              testId="unlock-password"
              value={password.value}
              autoFocus
              disabled={loading.value}
              onInput$={(v) => {
                password.value = v;
                error.value = "";
              }}
            />

            {error.value && (
              <div class="mb-4">
                <p class="text-sm text-bad">{error.value}</p>
              </div>
            )}

            <GlassButton
              testId="unlock-submit"
              type="submit"
              class="w-full"
              disabled={loading.value || password.value.length === 0}
            >
              <span id="unlock-btn-text">
                {loading.value ? "Unlocking..." : "Unlock"}
              </span>
            </GlassButton>
          </form>

          {showForgotConfirm.value && (
            <div class="mt-4 rounded-[18px] border border-bad-line bg-bad-soft p-4 text-left">
              <p class="text-sm text-fg">
                {identities.value.length > 1
                  ? `This removes ${identityTitle(identities.value.find((e) => e.active) || identities.value[0])} from this device. Its recovery phrase brings it back. Your other identities stay.`
                  : "This removes your identity from this device. Your recovery phrase brings back your identity and signatures; your private data and app backups come back only from a data export."}
              </p>
              <div class="mt-3 flex flex-wrap justify-end gap-3">
                <GlassButton variant="secondary" onClick$={() => { showForgotConfirm.value = false; }}>
                  Cancel
                </GlassButton>
                <GlassButton variant="danger" onClick$={props.onResetVault$}>
                  Remove and re-enter the phrase
                </GlassButton>
              </div>
            </div>
          )}
          {stillSyncing.value && (
            <div class="mt-4 flex items-center justify-between gap-3 rounded-[18px] border border-inset-line bg-inset px-3 py-2">
              <div>
                <p class="flex items-center gap-2 text-xs text-fg">
                  <span class="h-2 w-2 shrink-0 rounded-full bg-ok" />
                  Locked - still syncing
                </p>
                <p class="mt-1 pl-4 text-xs text-fg-2">Your apps' backups keep passing between your devices.</p>
              </div>
              <button
                type="button"
                class="v-focus shrink-0 rounded text-xs text-link underline underline-offset-2 hover:text-link-hover"
                onClick$={async () => { await invoke("stop_syncing").catch(() => {}); stillSyncing.value = false; }}
              >
                Lock and stop syncing
              </button>
            </div>
          )}
          <div class="mt-4 flex flex-col items-center gap-2 text-center">
            <button
              type="button"
              class="v-focus rounded text-xs text-fg-2 underline-offset-2 transition-colors hover:text-fg hover:underline"
              onClick$={() => { showForgotConfirm.value = true; }}
            >
              Forgot password? Re-enter recovery phrase
            </button>
            {props.onAddIdentity$ && (
              <button
                type="button"
                class="v-focus rounded text-xs text-fg-2 underline-offset-2 transition-colors hover:text-fg hover:underline"
                data-testid="identity-add"
                onClick$={props.onAddIdentity$}
              >
                Add another identity
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
});
