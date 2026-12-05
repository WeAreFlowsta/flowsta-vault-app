import { $, component$, useSignal, useStore, useVisibleTask$, type QRL } from "@builder.io/qwik";
import { PasswordField } from "~/components/common/PasswordField";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "~/components/ui/Button";
import { Card } from "~/components/ui/Card";
import { Dialog } from "~/components/ui/Dialog";

declare const __API_URL__: string;

interface UpgradeAccountCardProps {
  /** Current vault hosting model (null/undefined = custodial-linked era). */
  hostingModel: string | null;
  /** Account email if known - prefills the password fallback. */
  webEmail: string | null;
  /** Called after a completed upgrade (the world changed - refetch). */
  onUpgraded$: QRL<() => void>;
}

// Whole class strings: Tailwind only emits the classes it can read literally.
const TITLE = "text-xl font-extrabold leading-tight text-fg";
const TEXT = "text-[15px] leading-normal text-fg-2";
const NOTE = "text-[13px] text-fg-2";
const ERROR = "text-sm text-bad";
const INPUT =
  "v-focus min-h-12 w-full rounded-full border border-control-line bg-field px-[18px] text-base text-fg placeholder:text-fg-2 placeholder:opacity-60";
const AREA =
  "v-focus w-full resize-none rounded-2xl border border-control-line bg-field px-[18px] py-3 text-[15px] text-fg placeholder:text-fg-2 placeholder:opacity-60";
const ACTIONS = "flex flex-wrap justify-between gap-2";

type FlowStep = "card" | "phrase" | "password" | "twofa" | "confirm" | "progress" | "done";

/** Turn a raw sign-in error into user copy. The one that matters here:
 *  device_hosted_account means the account is ALREADY upgraded (e.g. an
 *  earlier attempt finished in the background) - never a real failure. */
function friendlyAuthError(msg: string): string {
  if (msg.includes("device_hosted_account") || msg.includes("not a custodial")) {
    return "This account is already on this device. Close and reopen Vault to finish - no need to sign in again.";
  }
  if (msg.includes("password_login_disabled")) {
    return "This account has already been upgraded. Close and reopen Vault to finish.";
  }
  if (msg.includes("account_blocked")) {
    return "This account is blocked. Contact support at flowsta.com/support.";
  }
  if (msg.includes("rate_limited") || msg.includes("Too many")) {
    return "Too many attempts from this network - wait 15 minutes and try again.";
  }
  return msg;
}

/**
 * In-place account upgrade for a vault that predates device hosting, and
 * resume entry for an upgrade that was interrupted after the vault side
 * finished. Shows itself only when the account bound to this vault's
 * phrase is still web-hosted; runs the standard migration pipeline
 * against the already-unlocked vault (which keeps its own password).
 */
export const UpgradeAccountCard = component$<UpgradeAccountCardProps>((props) => {
  const visible = useSignal(false);
  const step = useSignal<FlowStep>("card");
  const error = useSignal("");
  const loading = useSignal(false);
  const progressMessage = useSignal("");

  const mnemonic = useSignal("");
  const email = useSignal(props.webEmail ?? "");
  const password = useSignal("");
  const twofaCode = useSignal("");
  const tempToken = useSignal("");

  // Set once a sign-in door succeeded.
  const session = useStore({ jwt: "", accountPassword: "", email: "" });
  const summary = useStore({ records: 0, email: "", did: "", totpSkipped: false });

  // Show the card only when there is genuinely an upgrade to run. The
  // probe resolves where the account bound to this vault's phrase lives:
  // "web" → upgrade needed (custodial-era vault, or an upgrade interrupted
  // before the flip); "device" → already upgraded (possibly from another
  // device - same phrase, same identity), nothing to do; "unknown" → only
  // a custodial-era vault still qualifies (its binding may predate the
  // lookup hash; the flow's password door covers it).
  useVisibleTask$(async () => {
    const isLegacy = props.hostingModel !== "device-hosted";
    try {
      const where = await invoke<string>("check_account_hosting", { apiUrl: __API_URL__ });
      visible.value = where === "web" || (where === "unknown" && isLegacy);
    } catch {
      // API unreachable - the upgrade needs it anyway; a custodial-era
      // vault keeps its card so the doorway stays discoverable.
      visible.value = isLegacy;
    }
  });

  const startPhraseDoor = $(async () => {
    error.value = "";
    const trimmed = mnemonic.value.trim().toLowerCase().replace(/\s+/g, " ");
    mnemonic.value = trimmed;
    if (!trimmed) return;
    loading.value = true;
    try {
      const matches = await invoke<boolean>("phrase_matches_vault", { mnemonic: trimmed });
      if (!matches) {
        error.value =
          "This isn't the recovery phrase this Vault was created from. The upgrade keeps your existing identity, so only that phrase works. If your account's phrase changed since, reset the Vault and start fresh from the new phrase instead.";
        return;
      }
      // Phrase-first sign-in: the phrase alone proves account ownership.
      const res = await invoke<{ token: string; email: string; password: string }>(
        "phrase_migration_login",
        { apiUrl: __API_URL__, phrase: trimmed }
      );
      session.jwt = res.token;
      session.accountPassword = res.password;
      session.email = res.email;
      step.value = "confirm";
    } catch (e) {
      const msg = String(e);
      if (msg.includes("no_account_for_phrase")) {
        error.value =
          "No account matched this phrase directly - sign in with your email and password instead.";
        step.value = "password";
      } else if (msg.includes("Invalid recovery phrase")) {
        error.value = "Invalid recovery phrase. Please check your words.";
      } else {
        // Accounts whose phrase was saved before phrase sign-in existed
        // land here - the password door covers them.
        error.value = "";
        step.value = "password";
      }
    } finally {
      loading.value = false;
    }
  });

  const passwordSignIn = $(async () => {
    error.value = "";
    loading.value = true;
    try {
      const auth = await invoke<{
        requires_2fa: boolean;
        temp_token: string | null;
        token: string | null;
        email: string | null;
      }>("authenticate_web_account", {
        apiUrl: __API_URL__,
        emailOrUsername: email.value,
        password: password.value,
      });
      if (auth.requires_2fa) {
        tempToken.value = auth.temp_token ?? "";
        step.value = "twofa";
        return;
      }
      session.jwt = auth.token ?? "";
      session.accountPassword = password.value;
      session.email = auth.email ?? email.value;
      step.value = "confirm";
    } catch (e) {
      error.value = friendlyAuthError(String(e));
    } finally {
      loading.value = false;
    }
  });

  const twofaSignIn = $(async () => {
    error.value = "";
    loading.value = true;
    try {
      const auth = await invoke<{ token: string | null; email: string | null }>(
        "authenticate_2fa",
        { apiUrl: __API_URL__, tempToken: tempToken.value, code: twofaCode.value }
      );
      session.jwt = auth.token ?? "";
      session.accountPassword = password.value;
      session.email = auth.email ?? email.value;
      step.value = "confirm";
    } catch (e) {
      error.value = friendlyAuthError(String(e));
    } finally {
      loading.value = false;
    }
  });

  const runUpgrade = $(async () => {
    error.value = "";
    loading.value = true;
    step.value = "progress";
    progressMessage.value = "Starting your account upgrade…";

    const { listen } = await import("@tauri-apps/api/event");
    const unlisten = await listen<{ stage: string; message: string }>(
      "migration-progress",
      (event) => {
        progressMessage.value = event.payload.message;
      }
    );

    try {
      const result = await invoke<{
        records_migrated: number;
        email: string;
        did: string;
        totp_skipped: boolean;
      }>("migrate_custodial_account", {
        apiUrl: __API_URL__,
        jwt: session.jwt,
        password: session.accountPassword,
        mnemonic: mnemonic.value,
        // Existing vault: the command uses the cached unlock passphrase.
        vaultPassword: null,
      });
      summary.records = result.records_migrated;
      summary.email = result.email;
      summary.did = result.did;
      summary.totpSkipped = result.totp_skipped;
      mnemonic.value = "";
      password.value = "";
      session.accountPassword = "";
      step.value = "done";
    } catch (e) {
      const msg = String(e);
      if (msg.includes("vault_phrase_mismatch")) {
        error.value = "This isn't the recovery phrase this Vault was created from.";
        step.value = "phrase";
      } else {
        error.value = msg;
        step.value = "confirm";
      }
    } finally {
      unlisten();
      loading.value = false;
    }
  });

  if (!visible.value) return null;

  // While the upgrade is actually running, take over the whole window. The
  // backend migration completes regardless of the frontend, so navigating
  // away mid-flip would orphan this card and then present a confusing
  // re-sign-in that errors (the account is device-hosted by then). A
  // full-screen, non-dismissable overlay keeps the user here until it's done.
  if (step.value === "progress") {
    return (
      <Dialog title="Upgrading your account">
        <div q:slot="mark" class="h-8 w-8 shrink-0 animate-spin rounded-full border-2 border-accent border-t-transparent" />
        <p class="text-[15px] text-fg">{progressMessage.value}</p>
        <p class={NOTE}>
          This takes a few minutes and your Vault restarts once along the
          way. Please keep Vault open and don't navigate away until it
          finishes.
        </p>
      </Dialog>
    );
  }

  return (
    <Card class="mb-6">
      {/* ── Entry card ── */}
      {step.value === "card" && (
        <>
          <h3 class={TITLE}>Upgrade your account to this Vault</h3>
          <p class={TEXT}>
            Your Flowsta account still lives on Flowsta's servers. Upgrading
            moves it into this Vault - your data on this device, sign-ins
            approved here, no password. Your identity, username, and
            signatures stay exactly as they are.
          </p>
          <Button
            kind="primary"
            onClick$={() => {
              error.value = "";
              step.value = "phrase";
            }}
          >
            Upgrade to this device
          </Button>
        </>
      )}

      {/* ── Phrase door ── */}
      {step.value === "phrase" && (
        <>
          <h3 class={TITLE}>Enter your recovery phrase</h3>
          <p class={TEXT}>
            The 24-word phrase this Vault was created from proves the account
            is yours and seeds its encryption. It never leaves this device.
          </p>
          <textarea
            class={AREA}
            rows={3}
            placeholder="word1 word2 word3 ... word24"
            value={mnemonic.value}
            onInput$={(e) => {
              mnemonic.value = (e.target as HTMLTextAreaElement).value;
              error.value = "";
            }}
          />
          {error.value && <p class={ERROR}>{error.value}</p>}
          <div class={ACTIONS}>
            <Button
              kind="secondary"
              onClick$={() => {
                error.value = "";
                step.value = "card";
              }}
            >
              Back
            </Button>
            <Button kind="primary" disabled={loading.value || !mnemonic.value.trim()} onClick$={startPhraseDoor}>
              {loading.value ? "Verifying..." : "Continue"}
            </Button>
          </div>
        </>
      )}

      {/* ── Password fallback door ── */}
      {step.value === "password" && (
        <>
          <h3 class={TITLE}>Sign in to your account</h3>
          <p class={TEXT}>
            Sign in once with your Flowsta email and password to authorize the
            upgrade. Your phrase from the previous step still seeds the vault.
          </p>
          <input
            type="email"
            class={INPUT}
            placeholder="you@example.com"
            value={email.value}
            onInput$={(e) => {
              email.value = (e.target as HTMLInputElement).value;
              error.value = "";
            }}
          />
          <PasswordField
            variant="blue"
            placeholder="Your Flowsta password"
            autocomplete="current-password"
            value={password.value}
            onInput$={(v) => {
              password.value = v;
              error.value = "";
            }}
          />
          {error.value && <p class={ERROR}>{error.value}</p>}
          <div class={ACTIONS}>
            <Button
              kind="secondary"
              onClick$={() => {
                error.value = "";
                step.value = "phrase";
              }}
            >
              Back
            </Button>
            <Button
            kind="primary"
              disabled={loading.value || !email.value.trim() || !password.value}
              onClick$={passwordSignIn}
            >
              {loading.value ? "Signing in..." : "Sign in"}
            </Button>
          </div>
        </>
      )}

      {/* ── 2FA ── */}
      {step.value === "twofa" && (
        <>
          <h3 class={TITLE}>Two-factor code</h3>
          <p class={TEXT}>Enter the 6-digit code from your authenticator app.</p>
          <input
            type="text"
            inputMode="numeric"
            maxLength={8}
            class={INPUT}
            placeholder="123456"
            value={twofaCode.value}
            onInput$={(e) => {
              twofaCode.value = (e.target as HTMLInputElement).value;
              error.value = "";
            }}
          />
          {error.value && <p class={ERROR}>{error.value}</p>}
          <div class={ACTIONS}>
            <Button
              kind="secondary"
              onClick$={() => {
                error.value = "";
                step.value = "password";
              }}
            >
              Back
            </Button>
            <Button kind="primary" disabled={loading.value || !twofaCode.value.trim()} onClick$={twofaSignIn}>
              {loading.value ? "Verifying..." : "Continue"}
            </Button>
          </div>
        </>
      )}

      {/* ── Consent ── */}
      {step.value === "confirm" && (
        <>
          <h3 class={TITLE}>Ready to upgrade</h3>
          <ul class="list-disc space-y-1 pl-5 text-[15px] text-fg-2">
            <li>Your personal data moves into this Vault's encrypted private cell.</li>
            <li>Your identity, signatures, and username stay exactly as they are.</li>
            <li>Sign-in switches from your password to this Vault.</li>
            <li>Your recovery phrase becomes the one key to your account - keep it safe.</li>
          </ul>
          <p class={NOTE}>
            Nothing changes until the final step, and everything before it can
            be safely retried. Your Vault restarts once along the way.
          </p>
          {error.value && <p class={ERROR}>{error.value}</p>}
          <div class={ACTIONS}>
            <Button
              kind="secondary"
              onClick$={() => {
                error.value = "";
                step.value = "phrase";
              }}
            >
              Back
            </Button>
            <Button kind="primary" disabled={loading.value} onClick$={runUpgrade}>
              {loading.value ? "Upgrading..." : "Upgrade my account"}
            </Button>
          </div>
        </>
      )}

      {/* Progress is rendered as a full-screen overlay above (before the
          card return), so nothing for it here. */}

      {/* ── Done ── */}
      {step.value === "done" && (
        <div class="flex flex-col items-center gap-3 text-center">
          <h3 class={TITLE}>This Vault is your account now</h3>
          <p class={TEXT}>
            {summary.records} records moved{summary.email ? ` · ${summary.email}` : ""}. Sign-ins
            everywhere are approved from this Vault; your password no longer
            signs you in anywhere.
          </p>
          {summary.totpSkipped && (
            <p class={NOTE}>
              Your old 2FA settings couldn't be carried over - that's fine:
              approving sign-ins from this Vault replaces 2FA.
            </p>
          )}
          <p class="text-[13px] font-bold text-warn">
            Your recovery phrase is now the one key to your account - no one,
            including Flowsta, can recover it for you.
          </p>
          <Button kind="primary" onClick$={props.onUpgraded$}>Continue</Button>
        </div>
      )}
    </Card>
  );
});
