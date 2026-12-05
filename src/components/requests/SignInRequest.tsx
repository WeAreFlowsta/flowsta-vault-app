/**
 * The sign-in request: an app or a site asks the person to sign in as them.
 * Shown from the request queue, one at a time; `request` is what the Vault
 * itself worked out about the asker (its name, where it asked from, what
 * would be shared), never the asker's own description of itself.
 */
import { component$, type QRL, type Signal } from "@builder.io/qwik";
import { ToneIcon } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Inset } from "~/components/ui/Card";
import { Dialog } from "~/components/ui/Dialog";

export interface SignInRequestInfo {
  id: string;
  app_name: string;
  origin: string | null;
  reason: string | null;
  client_id?: string | null;
  scopes?: string[];
  share_email?: string | null;
  email_unverified?: boolean;
}

interface Props {
  request: SignInRequestInfo;
  /** The person already uses this app on another of their devices. */
  usedElsewhere: boolean;
  /** "Approve this app without asking next time". */
  remember: Signal<boolean>;
  onAnswer$: QRL<(approved: boolean) => void>;
}

const Row = component$<{ label: string; value: string; strong?: boolean }>(({ label, value, strong = false }) => (
  <div class="flex flex-col gap-0.5">
    <span class="text-xs font-bold uppercase tracking-[0.12em] text-label">{label}</span>
    <span class={`text-[15px] [overflow-wrap:anywhere] ${strong ? "font-bold text-fg" : "text-fg-2"}`}>{value}</span>
  </div>
));

export const SignInRequest = component$<Props>(({ request, usedElsewhere, remember, onAnswer$ }) => (
  <Dialog data-testid="auth-dialog" title="Sign-in request" from={`${request.app_name} wants to sign you in`}>
    <div q:slot="mark" class="contents">
      <ToneIcon tone="info" size={32} />
    </div>

    <Inset class="flex flex-col gap-3">
      <Row label="App" value={request.app_name} strong />
      {request.origin && <Row label="From" value={request.origin} />}
      {request.reason && <Row label="Reason" value={request.reason} />}
      {request.share_email && <Row label="Email shared" value={request.share_email} strong />}
      {usedElsewhere && <span class="text-[13px] text-info">You already use this app on another of your devices.</span>}
    </Inset>

    {request.share_email ? (
      <p class="text-[13px] leading-relaxed text-fg-2">
        Allow shares your permanent ID, public key and email address. {request.app_name} receives the address as text it
        can keep and use to contact you. You can stop sharing it in Connections; that stops future access, it does not
        unsend. Your private key never leaves your Vault.
      </p>
    ) : (
      <p class="text-[13px] leading-relaxed text-fg-2">
        Shares your permanent ID and public key.
        {request.email_unverified
          ? " The app also asked for your email, but yours isn't verified yet, so it won't be shared."
          : ""}{" "}
        Your private key never leaves your Vault.
      </p>
    )}

    <label class="flex min-h-11 cursor-pointer items-center gap-2.5">
      <input
        data-testid="auth-remember"
        type="checkbox"
        checked={remember.value}
        onChange$={(e) => {
          remember.value = (e.target as HTMLInputElement).checked;
        }}
        class="v-focus h-5 w-5 rounded accent-accent"
      />
      <span class="text-sm text-fg-2">Approve this app without asking next time</span>
    </label>

    <div q:slot="actions" class="contents">
      <Button data-testid="auth-deny" onClick$={() => onAnswer$(false)}>
        Deny
      </Button>
      <Button data-testid="auth-allow" kind="primary" onClick$={() => onAnswer$(true)}>
        Allow
      </Button>
    </div>
  </Dialog>
));
