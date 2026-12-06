import { component$, useSignal, useContext, useVisibleTask$, $ } from "@builder.io/qwik";
import Callout from "~/components/dashboard/Callout";
import { ContactCard } from "~/components/vault/ContactCard";
import { FindableCard } from "~/components/vault/FindableCard";
import { DevicesTab } from "~/components/vault/DevicesTab";
import type { DocumentHead } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { GlassButton } from "~/components/common/GlassButton";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { Tabs } from "~/components/ui/Tabs";
import { timeAgo } from "~/lib/activity";
import { THEME_CHOICES, THEME_LABEL, chooseTheme, readTheme, type ThemeChoice } from "~/lib/theme";
import { PasswordField } from "~/components/common/PasswordField";
import { autoLockContext } from "~/lib/context";
import { clearSignaturesCache } from "~/lib/signatures-cache";
import { PasswordStrength } from "~/components/vault/PasswordStrength";
import { checkVaultPassword } from "~/lib/password-strength";
import { normalizeEmail, isValidEmail, emailsMatch, EMAIL_INVALID, EMAIL_MISMATCH } from "~/lib/email";

declare const __API_URL__: string;

/** Flowsta's own pages and loopback callers never count as "knocking". */
function isFlowstaOrLocal(origin: string): boolean {
  try {
    const host = new URL(origin).hostname;
    return host === "localhost" || host === "127.0.0.1" || host === "[::1]" || host.endsWith("flowsta.com");
  } catch { return false; }
}

interface EmailChangeState {
  status: "pending" | "applied" | "current" | "expired" | "cancelled";
  email: string | null;
  expires_at: string | null;
}

declare const __APP_VERSION__: string;

const TABS = ["general", "devices", "about"] as const;

// Whole class strings: Tailwind only emits the classes it can read literally.
const CARD_TITLE = "text-xl font-extrabold leading-tight text-fg";
const CARD_TEXT = "text-[15px] leading-normal text-fg-2";
const FIELD_LABEL = "mb-1.5 block text-[13px] font-bold text-fg-2";
const HINT = "mt-1.5 text-xs text-fg-2";
const INPUT =
  "v-focus min-h-12 w-full rounded-full border border-control-line bg-field px-[18px] text-base text-fg placeholder:text-fg-2 placeholder:opacity-60 disabled:opacity-50";
const DANGER_CARD = "border-bad-line! bg-bad-soft!";
const SWITCH = "v-focus relative mt-1 inline-flex h-6 w-11 flex-shrink-0 items-center rounded-full p-0 transition-colors";
const SWITCH_KNOB = "inline-block h-4 w-4 transform rounded-full transition-transform";

export default component$(() => {
  const autoLockMinutes = useContext(autoLockContext);

  const activeTab = useSignal<"general" | "devices" | "about">("general");
  const theme = useSignal<ThemeChoice>("dark");
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => { theme.value = readTheme(); });
  const pickTheme = $((index: number) => {
    const choice = THEME_CHOICES[index] ?? "dark";
    theme.value = choice;
    chooseTheme(choice);
  });
  // The devices chip in the sidebar opens this page on its Devices tab.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    const open = () => {
      try {
        if (sessionStorage.getItem("settings-tab") === "devices") {
          sessionStorage.removeItem("settings-tab");
          activeTab.value = "devices";
        }
      } catch { /* no storage */ }
    };
    open();
    // Already on this page when the chip is clicked.
    window.addEventListener("open-devices-tab", open);
    cleanup(() => window.removeEventListener("open-devices-tab", open));
  });

  // Privacy: sites that reached this Vault's local port without holding any
  // permission. Traffic, not access - kept so nothing can talk to the Vault
  // without leaving a trace. Flowsta's own pages and trusted sites are
  // listed on Connections instead.
  interface KnockingSite { origin: string; last_request: number; request_count: number; last_action: string; has_authenticated: boolean; trusted: boolean }
  const knockingSites = useSignal<KnockingSite[]>([]);
  const loadKnocking = $(async () => {
    try {
      const sites = await invoke<KnockingSite[]>("get_connected_sites");
      knockingSites.value = sites.filter((s) => !s.trusted && !isFlowstaOrLocal(s.origin));
    } catch { /* locked */ }
  });
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    loadKnocking();
    const id = setInterval(loadKnocking, 5_000);
    cleanup(() => clearInterval(id));
  });
  const trustKnocking = $(async (origin: string) => {
    try { await invoke("toggle_site_trust", { origin, trusted: true }); await loadKnocking(); } catch (e) { console.error(e); }
  });
  const clearKnocking = $(async (origin: string) => {
    try { await invoke("revoke_site", { origin }); await loadKnocking(); } catch (e) { console.error(e); }
  });

  // Change password state
  const currentPassword = useSignal("");
  const newPassword = useSignal("");
  const confirmPassword = useSignal("");
  const changing = useSignal(false);
  const changeError = useSignal("");
  const changeSuccess = useSignal("");

  const showResetConfirm = useSignal(false);
  const resetting = useSignal(false);
  // How many identities this device holds: two or more offers "Remove this
  // identity" beside "Erase everything".
  const identityCount = useSignal(1);
  const showRemoveConfirm = useSignal(false);
  const removing = useSignal(false);
  const handleRemoveIdentity = $(async () => {
    removing.value = true;
    try {
      clearSignaturesCache();
      await invoke("reset_vault");
      // The Vault is locked and pointed at one of the remaining identities:
      // a reload lands on the unlock picker.
      window.location.reload();
    } catch (e) {
      removing.value = false;
      console.error("Failed to remove the identity:", e);
    }
  });

  // Change email (device-hosted identities only - the Vault IS the account).
  const identityHosting = useSignal<string | null>(null);
  const currentEmail = useSignal("");
  const pendingEmail = useSignal<string | null>(null);
  const newEmail = useSignal("");
  const newEmail2 = useSignal("");
  const emailBusy = useSignal(false);
  const emailError = useSignal("");
  const emailNotice = useSignal("");
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    try {
      const list = await invoke<unknown[]>("list_identities");
      identityCount.value = Array.isArray(list) ? list.length : 1;
    } catch { /* keep 1 */ }
  });
  const loadEmailState = $(async () => {
    try {
      const id = await invoke<{ hosting_model: string | null; web_email: string | null; pending_email: string | null }>("get_identity");
      identityHosting.value = id.hosting_model;
      currentEmail.value = id.web_email ?? "";
      pendingEmail.value = id.pending_email;
    } catch (err) {
      console.error("Failed to read identity:", err);
    }
  });
  const checkEmailChange = $(async (quiet: boolean) => {
    try {
      const r = await invoke<EmailChangeState>("check_email_change", { apiUrl: __API_URL__ });
      if (r.status === "applied") {
        emailNotice.value = `Done - your account email is now ${r.email}. Apps you've shared your email with get the new address the next time they ask.`;
        emailError.value = "";
      } else if (r.status === "expired" && pendingEmail.value) {
        emailError.value = "The verification link expired. Start the change again.";
      } else if (r.status === "cancelled" && pendingEmail.value) {
        emailNotice.value = "The email change was cancelled.";
      } else if (r.status === "pending" && !quiet) {
        emailNotice.value = "Not confirmed yet - click the link in the email we sent to the new address.";
      }
      await loadEmailState();
    } catch (err) {
      if (!quiet) emailError.value = String(err);
    }
  });
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ cleanup }) => {
    // Interval + cleanup registered BEFORE the first await: a cleanup added
    // after the component unmounted never runs, and the interval would
    // outlive the page. The tick is a no-op until a change is pending.
    // 60 s: every check reuses a cached session, but the challenge
    // endpoint behind a fresh one is rate-limited per IP.
    const timer = setInterval(() => {
      if (identityHosting.value === "device-hosted" && pendingEmail.value) checkEmailChange(true);
    }, 60_000);
    cleanup(() => clearInterval(timer));
    await loadEmailState();
    if (identityHosting.value !== "device-hosted") return;
    // One check on open (catches a link clicked while the Vault was closed
    // or a change made from the web).
    await checkEmailChange(true);
  });
  const emailValid = isValidEmail(newEmail.value);
  const emailsAgree = newEmail2.value.length > 0 && emailsMatch(newEmail.value, newEmail2.value);
  const emailDiffers = normalizeEmail(newEmail.value) !== normalizeEmail(currentEmail.value);
  const canRequestEmail = !emailBusy.value && emailValid && emailsAgree && emailDiffers;
  const handleRequestEmailChange = $(async () => {
    emailError.value = "";
    emailNotice.value = "";
    if (!isValidEmail(newEmail.value)) { emailError.value = EMAIL_INVALID; return; }
    if (!emailsMatch(newEmail.value, newEmail2.value)) { emailError.value = EMAIL_MISMATCH; return; }
    emailBusy.value = true;
    try {
      const r = await invoke<EmailChangeState>("request_email_change", { apiUrl: __API_URL__, newEmail: normalizeEmail(newEmail.value) });
      emailNotice.value = `We've emailed ${r.email ?? "the new address"}. Click the link there to confirm - your Vault notices on its own within a minute while it's open, or the next time you unlock it.`;
      newEmail.value = "";
      newEmail2.value = "";
      await loadEmailState();
    } catch (err) {
      emailError.value = String(err);
    } finally {
      emailBusy.value = false;
    }
  });
  const handleCancelEmailChange = $(async () => {
    emailBusy.value = true;
    emailError.value = "";
    try {
      await invoke("cancel_email_change", { apiUrl: __API_URL__ });
      emailNotice.value = "The email change was cancelled.";
      await loadEmailState();
    } catch (err) {
      emailError.value = String(err);
    } finally {
      emailBusy.value = false;
    }
  });

  // Start-at-login (default on for new installs). Optimistic default while
  // the real state loads.
  const autostartEnabled = useSignal(true);
  const autostartBusy = useSignal(false);
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    try {
      autostartEnabled.value = await invoke<boolean>("get_autostart_enabled");
    } catch (err) {
      console.error("Failed to read autostart state:", err);
    }
  });
  const toggleAutostart = $(async () => {
    autostartBusy.value = true;
    const next = !autostartEnabled.value;
    try {
      await invoke("set_autostart_enabled", { enabled: next });
      autostartEnabled.value = next;
    } catch (err) {
      console.error("Failed to change autostart:", err);
    } finally {
      autostartBusy.value = false;
    }
  });

  // The Vault's own updates: automatic (default) or off.
  const updates = useSignal<{ auto: boolean; version: string; notice: string | null; can_update: boolean } | null>(null);
  const updatesBusy = useSignal(false);
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    try {
      updates.value = await invoke("update_status");
    } catch (err) {
      console.error("Failed to read update settings:", err);
    }
  });
  const setUpdates = $(async (auto: boolean) => {
    updatesBusy.value = true;
    try {
      updates.value = await invoke("set_update_prefs", { auto });
    } catch (err) {
      console.error("Failed to change update settings:", err);
    } finally {
      updatesBusy.value = false;
    }
  });

  const passwordValid = checkVaultPassword(newPassword.value).valid;
  const passwordsMatch =
    newPassword.value.length > 0 &&
    newPassword.value === confirmPassword.value;
  const notSameAsOld =
    newPassword.value.length > 0 &&
    newPassword.value !== currentPassword.value;
  const canSubmit =
    !changing.value &&
    currentPassword.value.length > 0 &&
    passwordValid &&
    passwordsMatch &&
    notSameAsOld;

  const handleChangePassword = $(async () => {
    changeError.value = "";
    changeSuccess.value = "";
    changing.value = true;

    try {
      await invoke("change_vault_password", {
        currentPassword: currentPassword.value,
        newPassword: newPassword.value,
      });

      changeSuccess.value =
        "Password changed and your Vault reconnected with the new password.";
      currentPassword.value = "";
      newPassword.value = "";
      confirmPassword.value = "";
    } catch (e) {
      changeError.value = String(e);
    } finally {
      changing.value = false;
    }
  });

  const handleResetVault = $(async () => {
    resetting.value = true;
    try {
      // Wipe the localStorage signatures cache before deleting the vault.
      // Reset Vault means "wipe everything" from the user's perspective -
      // and the next identity that unlocks must not see the previous
      // user's signatures (the per-agent cache key would catch this even
      // without the explicit clear, but reset is the right moment to be
      // belt-and-suspenders).
      clearSignaturesCache();
      await invoke("erase_device");
      window.location.reload();
    } catch (e) {
      resetting.value = false;
      console.error("Failed to erase the device:", e);
    }
  });

  return (
    <div class="flex flex-col gap-5">
      <h1 class="text-[28px] font-extrabold leading-tight text-fg sm:text-4xl">Settings</h1>

      <Tabs
        items={["General", "Devices", "About"]}
        active={TABS.indexOf(activeTab.value)}
        onPick$={(i) => {
          activeTab.value = TABS[i] ?? "general";
        }}
      />

      {/* General tab */}
      {activeTab.value === "general" && (
        <div class="flex flex-col gap-5">
          {/* Change password */}
          <Card>
            <h3 class={CARD_TITLE}>
              Change Password
            </h3>
            <p class={CARD_TEXT}>
              Your password protects this vault on this device. Changing it
              happens entirely locally - no server is involved - and your
              Vault briefly restarts its network connection to apply it.
            </p>

            <div class="flex max-w-md flex-col gap-4">
              <div>
                <label class={FIELD_LABEL}>
                  Current password
                </label>
                <PasswordField
                  placeholder="Your current password"
                  autocomplete="current-password"
                  value={currentPassword.value}
                  onInput$={(v) => {
                    currentPassword.value = v;
                    changeError.value = "";
                  }}
                />
              </div>
              <div>
                <label class={FIELD_LABEL}>
                  New password
                </label>
                <PasswordField
                  class="mb-2"
                  placeholder="At least 10 characters"
                  autocomplete="new-password"
                  value={newPassword.value}
                  onInput$={(v) => {
                    newPassword.value = v;
                    changeError.value = "";
                  }}
                />
                <PasswordStrength password={newPassword.value} />
                {newPassword.value.length > 0 && !notSameAsOld && (
                  <p class={HINT}>
                    Must be different from your current password.
                  </p>
                )}
              </div>
              <div>
                <label class={FIELD_LABEL}>
                  Confirm new password
                </label>
                <PasswordField
                  placeholder="Repeat your new password"
                  autocomplete="new-password"
                  value={confirmPassword.value}
                  onInput$={(v) => {
                    confirmPassword.value = v;
                    changeError.value = "";
                  }}
                />
                {confirmPassword.value.length > 0 && !passwordsMatch && (
                  <p class={HINT}>
                    Passwords don't match.
                  </p>
                )}
              </div>

              {changeError.value && (
                <Callout intent="danger">{changeError.value}</Callout>
              )}
              {changeSuccess.value && (
                <Callout intent="success">{changeSuccess.value}</Callout>
              )}

              <div class="flex justify-end">
                <Button
                  kind="primary"
                  disabled={!canSubmit}
                  onClick$={handleChangePassword}
                >
                  {changing.value ? "Changing..." : "Change Password"}
                </Button>
              </div>

              <p class="text-xs text-fg-2">
                Your recovery phrase is unaffected - it can always restore
                this identity, whatever the password.
              </p>
            </div>
          </Card>

          {/* Change email - device-hosted identities only */}
          {identityHosting.value === "device-hosted" && (
            <Card>
              <h3 class={CARD_TITLE}>Change Email</h3>
              <p class={CARD_TEXT}>
                Flowsta keeps only a fingerprint of your email; this Vault holds
                the address itself. Changing it asks Flowsta to send a link to
                the new address - the change takes effect when you click it,
                and apps you've shared your email with get the new address the
                next time they ask.
              </p>

              <div class="flex max-w-md flex-col gap-4">
                {currentEmail.value && (
                  <p class="text-sm text-fg-2">
                    Current email: <span class="font-bold text-fg">{currentEmail.value}</span>
                  </p>
                )}

                {pendingEmail.value ? (
                  <div class="flex flex-col gap-3">
                    <Callout intent="info">
                      Waiting for you to confirm <span class="font-medium">{pendingEmail.value}</span> -
                      click the link in the email we sent there. Links last 72 hours.
                    </Callout>
                    <div class="flex flex-wrap justify-end gap-2">
                      <Button disabled={emailBusy.value} onClick$={handleCancelEmailChange}>
                        Cancel change
                      </Button>
                      <Button disabled={emailBusy.value} onClick$={() => checkEmailChange(false)}>
                        Check now
                      </Button>
                    </div>
                  </div>
                ) : (
                  <>
                    <div>
                      <label class={FIELD_LABEL}>New email</label>
                      <input
                        type="email"
                        autocomplete="email"
                        class={INPUT}
                        placeholder="you@example.com"
                        value={newEmail.value}
                        onInput$={(e) => { newEmail.value = (e.target as HTMLInputElement).value; emailError.value = ""; }}
                      />
                      {newEmail.value.length > 0 && !emailDiffers && (
                        <p class={HINT}>That is already the email on this account.</p>
                      )}
                    </div>
                    <div>
                      <label class={FIELD_LABEL}>Confirm new email</label>
                      <input
                        type="email"
                        autocomplete="off"
                        class={INPUT}
                        placeholder="Repeat your new email"
                        value={newEmail2.value}
                        onInput$={(e) => { newEmail2.value = (e.target as HTMLInputElement).value; emailError.value = ""; }}
                        onPaste$={(e) => e.preventDefault()}
                      />
                      {newEmail2.value.length > 0 && !emailsAgree && (
                        <p class={HINT}>Email addresses don't match.</p>
                      )}
                    </div>
                    <div class="flex justify-end">
                      <Button kind="primary" disabled={!canRequestEmail} onClick$={handleRequestEmailChange}>
                        {emailBusy.value ? "Sending..." : "Send Confirmation Link"}
                      </Button>
                    </div>
                  </>
                )}

                {emailError.value && <Callout intent="danger">{emailError.value}</Callout>}
                {emailNotice.value && <Callout intent="success">{emailNotice.value}</Callout>}

                <p class="text-xs text-fg-2">
                  Your username, recovery phrase and everything in this Vault stay
                  the same. Only your email changes: the address Flowsta reaches
                  you at, and the one you share with apps when you choose to.
                </p>
              </div>
            </Card>
          )}

          {/* Messages through the public profile page - device-hosted only */}
          {identityHosting.value === "device-hosted" && <ContactCard />}

          {/* Being found by username on the public identity network */}
          <FindableCard />

          {/* Privacy: who knocked */}
          <Card>
            <h3 class={CARD_TITLE}>Sites that tried to reach this Vault</h3>
            <p class={CARD_TEXT}>
              Your Vault listens on this device, so any page open in your browser can knock on its door. Nothing is
              answered without your approval. This is who knocked without holding any permission - Flowsta's own pages
              and the sites you connected are not listed here.
            </p>
            {knockingSites.value.length === 0 ? (
              <p class="text-sm text-fg-2">No one, so far.</p>
            ) : (
              <div class="flex flex-col gap-2.5">
                {knockingSites.value.map((site) => (
                  <Inset key={site.origin} class="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
                    <div class="min-w-0 flex-1">
                      <span class="block truncate text-[15px] font-bold text-fg">{site.origin}</span>
                      <div class="mt-0.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-[13px] text-fg-2">
                        <span>{site.request_count} request{site.request_count !== 1 ? "s" : ""}</span>
                        <span>Last: {timeAgo(site.last_request)}</span>
                        <span class="rounded-full border border-line px-2 py-0.5 text-[11px] text-fg-2">{site.last_action}</span>
                      </div>
                    </div>
                    <div class="flex items-center gap-2">
                      {site.has_authenticated && (
                        <Button title="Trust this site to sign you in without asking" onClick$={() => trustKnocking(site.origin)}>
                          Trust
                        </Button>
                      )}
                      <Button title="Forget this site" onClick$={() => clearKnocking(site.origin)}>
                        Clear
                      </Button>
                    </div>
                  </Inset>
                ))}
              </div>
            )}
          </Card>

          {/* Auto-lock */}
          <Card>
            <h3 class={CARD_TITLE}>Auto-Lock</h3>
            <p class={CARD_TEXT}>
              Automatically lock the vault after a period of inactivity.
            </p>

            <select
              value={String(autoLockMinutes.value)}
              onChange$={async (e) => {
                const val = Number((e.target as HTMLSelectElement).value);
                autoLockMinutes.value = val;
                try {
                  await invoke("set_auto_lock_minutes", { minutes: val });
                } catch (err) {
                  console.error("Failed to save auto-lock setting:", err);
                }
              }}
              class="v-focus min-h-11 self-start rounded-full border border-control-line bg-field px-[18px] text-[15px] text-fg"
            >
              <option value="5" selected={autoLockMinutes.value === 5}>5 minutes</option>
              <option value="15" selected={autoLockMinutes.value === 15}>15 minutes</option>
              <option value="30" selected={autoLockMinutes.value === 30}>30 minutes</option>
              <option value="60" selected={autoLockMinutes.value === 60}>1 hour</option>
              <option value="0" selected={autoLockMinutes.value === 0}>Never</option>
            </select>
          </Card>

          {/* The look: dark, light, or the system's */}
          <Card>
            <div class="flex flex-wrap items-center justify-between gap-4">
              <h3 class={CARD_TITLE}>Appearance</h3>
              <Tabs
                data-testid="theme-choice"
                items={THEME_CHOICES.map((c) => THEME_LABEL[c])}
                active={THEME_CHOICES.indexOf(theme.value)}
                onPick$={pickTheme}
              />
            </div>
          </Card>

          {/* Start at login */}
          <Card>
            <div class="flex items-start justify-between gap-4">
              <div class="flex flex-col gap-2">
                <h3 class={CARD_TITLE}>Start at Login</h3>
                <p class={CARD_TEXT}>
                  Open Flowsta Vault automatically when you sign in to this
                  device, so it's ready the moment a Flowsta app or website
                  needs it. It starts in the background, locked - nothing
                  unlocks until you enter your password.
                </p>
              </div>
              <button
                type="button"
                role="switch"
                aria-label="Start at Login"
                aria-checked={autostartEnabled.value}
                disabled={autostartBusy.value}
                onClick$={toggleAutostart}
                class={{
                  [SWITCH]: true,
                  "bg-accent": autostartEnabled.value,
                  "bg-track": !autostartEnabled.value,
                  "opacity-60": autostartBusy.value,
                }}
              >
                <span
                  class={{
                    [SWITCH_KNOB]: true,
                    "translate-x-6 bg-on-accent": autostartEnabled.value,
                    "translate-x-1 bg-fg": !autostartEnabled.value,
                  }}
                />
              </button>
            </div>
          </Card>

          {/* Updates */}
          {updates.value && (
            <Card>
              <div class="flex items-start justify-between gap-4">
                <div class="flex flex-col gap-2">
                  <h3 class={CARD_TITLE}>Updates</h3>
                  <p class={CARD_TEXT}>
                    Keep Flowsta Vault up to date automatically. A new version
                    downloads in the background and installs when you restart
                    the Vault or quit it.
                  </p>
                  <p class="text-xs text-fg-2">This is version {updates.value.version}.</p>
                  {!updates.value.can_update && !updates.value.notice && (
                    <p class="text-sm text-warn">
                      This copy was not installed from a package the Vault can replace, so it does not update itself. New versions are at flowsta.com.
                    </p>
                  )}
                  {updates.value.notice && <p class="text-sm text-warn">{updates.value.notice}</p>}
                </div>
                <button
                  type="button"
                  role="switch"
                  aria-label="Updates"
                  aria-checked={updates.value.auto}
                  disabled={updatesBusy.value}
                  onClick$={() => setUpdates(!updates.value!.auto)}
                  class={{
                    [SWITCH]: true,
                    "bg-accent": updates.value.auto,
                    "bg-track": !updates.value.auto,
                    "opacity-60": updatesBusy.value,
                  }}
                >
                  <span
                    class={{
                      [SWITCH_KNOB]: true,
                      "translate-x-6 bg-on-accent": updates.value.auto,
                      "translate-x-1 bg-fg": !updates.value.auto,
                    }}
                  />
                </button>
              </div>
            </Card>
          )}

          {/* Remove this identity - only when others remain on the device */}
          {identityCount.value > 1 && (
            <Card class={DANGER_CARD}>
              <h3 class={CARD_TITLE}>Remove this identity from this device</h3>
              <p class={CARD_TEXT}>
                Removes this identity's keys, private data, app links and saved backups
                from this device. Your other {identityCount.value - 1 === 1 ? "identity stays" : `${identityCount.value - 1} identities stay`}, and the Vault opens on the unlock screen
                with them. Its recovery phrase brings this identity back; its private data and
                app backups come back only from a data export.
              </p>
              {!showRemoveConfirm.value ? (
                <div class="flex justify-end">
                  <GlassButton variant="danger" onClick$={() => { showRemoveConfirm.value = true; }}>
                    Remove this identity
                  </GlassButton>
                </div>
              ) : (
                <div class="flex flex-col gap-3">
                  <p class="text-sm font-bold text-bad">
                    This removes the identity you are signed in as from this device. It cannot be
                    undone here; the recovery phrase and a data export bring it back.
                  </p>
                  <div class="flex flex-wrap justify-end gap-2">
                    <Button onClick$={() => { showRemoveConfirm.value = false; }}>
                      Cancel
                    </Button>
                    <GlassButton variant="danger" disabled={removing.value} onClick$={handleRemoveIdentity}>
                      {removing.value ? "Removing..." : "Yes, remove this identity"}
                    </GlassButton>
                  </div>
                </div>
              )}
            </Card>
          )}

          {/* Erase everything on this device */}
          <Card class={DANGER_CARD}>
            <h3 class={CARD_TITLE}>Erase everything on this device</h3>
            <p class={CARD_TEXT}>
              Erases {identityCount.value > 1 ? `all ${identityCount.value} identities` : "everything"} stored on this device - identity keys,
              network data, private data, and every connected app's
              links and saved backups. Your Flowsta account is not affected.
            </p>
            <p class={CARD_TEXT}>
              Two things bring your account back afterward:
              <span class="font-bold text-fg"> your recovery phrase</span> restores
              your identity and signatures, and
              <span class="font-bold text-fg"> a data export</span> restores your
              private data and your apps' backups. Before you reset, make sure
              you have your recovery phrase, and export your data from
              <a href="/your-data/" class="font-bold text-link hover:text-link-hover"> Your Data → Export All Data</a>
              (save the file somewhere outside this app). Without both, your
              private data and app backups can't be recovered.
            </p>

            {!showResetConfirm.value ? (
              <div class="flex justify-end">
                <GlassButton
                  variant="danger"
                  onClick$={() => {
                    showResetConfirm.value = true;
                  }}
                >
                  Erase everything
                </GlassButton>
              </div>
            ) : (
              <div class="flex flex-col gap-3">
                <p class="text-sm font-bold text-bad">
                  This permanently erases {identityCount.value > 1 ? `all ${identityCount.value} identities on this device` : "this device"} - private data,
                  connected apps, and their backups - and cannot be undone.
                  Your recovery phrase restores your identity and signatures;
                  your private data and app backups come back only from a data
                  export. Make sure you have both before you continue.
                </p>
                <div class="flex flex-wrap justify-end gap-2">
                  <Button
                    onClick$={() => {
                      showResetConfirm.value = false;
                    }}
                  >
                    Cancel
                  </Button>
                  <GlassButton
                    variant="danger"
                    disabled={resetting.value}
                    onClick$={handleResetVault}
                  >
                    {resetting.value ? "Erasing..." : "Yes, erase everything"}
                  </GlassButton>
                </div>
              </div>
            )}
          </Card>
        </div>
      )}

      {activeTab.value === "devices" && <DevicesTab />}

      {/* About tab */}
      {activeTab.value === "about" && (
        <Card>
          <h3 class={CARD_TITLE}>
            About Flowsta Vault
          </h3>

          <div class="flex flex-col gap-2.5 text-[15px]">
            <div class="flex justify-between gap-4">
              <span class="text-fg-2">Version</span>
              <span class="font-bold text-fg">{__APP_VERSION__}</span>
            </div>
            <div class="flex justify-between gap-4">
              <span class="text-fg-2">Framework</span>
              <span class="font-bold text-fg">Tauri v2</span>
            </div>
            <div class="flex justify-between gap-4">
              <span class="text-fg-2">Network</span>
              <span class="font-bold text-fg">Holochain 0.6.1</span>
            </div>
            <div class="flex justify-between gap-4">
              <span class="text-fg-2">Encryption</span>
              <span class="font-bold text-fg">AES-256-GCM + Argon2id</span>
            </div>
          </div>

          <Inset class="flex flex-col gap-3">
            <h4>
              <SectionLabel>How your identity stays safe</SectionLabel>
            </h4>
            <p class="text-sm leading-relaxed text-fg-2">
              Your <span class="font-bold text-fg">recovery phrase</span> is
              the root of your identity. During setup, your Vault used it to
              derive your{" "}
              <span class="font-bold text-fg">device key</span> - the
              cryptographic identity that signs as you - along with the keys
              that encrypt your data. The same phrase always re-creates the
              same identity, which is how it can restore you on another device.
            </p>
            <p class="text-sm leading-relaxed text-fg-2">
              The phrase itself is never saved - not to disk, and not kept
              after setup. Only the keys it derived stay on this device, locked
              behind your password with strong encryption.
            </p>
            <p class="text-sm leading-relaxed text-fg-2">
              So even if someone reached this device, they would still need
              your password to unlock anything - and they would never find your
              recovery phrase, because it isn't here. That is also why the
              phrase is yours to keep safe: it is the only way to recover your
              identity, and no one, including Flowsta, can bring it back for
              you.
            </p>
          </Inset>
        </Card>
      )}
    </div>
  );
});

export const head: DocumentHead = {
  title: "Settings - Flowsta Vault",
};
