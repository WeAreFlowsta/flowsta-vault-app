/**
 * An app or a site asks the person to sign in as them. Shown from the
 * request queue, one at a time. Where it asks for an email and there is
 * none to share, the window asks for that first; the sign-in itself does
 * not wait for a link in a mail to be opened, so the person signs in again
 * after, or goes on without one.
 */
import { $, component$, useConstant, useSignal, type QRL, type Signal } from "@builder.io/qwik";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Field } from "~/components/ui/Field";
import { emailAsk, isShare, signInAsk, type EmailGiven, type SignInAsk } from "~/lib/asks";
import { emailProblem } from "~/lib/setup";
import { Ask } from "./Ask";

export interface SignInRequestInfo extends SignInAsk {
  id: string;
  client_id?: string | null;
  /** A program asked: a yes needs the Vault's password too. */
  prove?: boolean;
  /** It asks for an email, and the one held here is not confirmed. */
  email_unverified?: boolean;
  /** It asks for an email, and none is held here. */
  email_missing?: boolean;
}

interface Props {
  request: SignInRequestInfo;
  /** The person already uses this app on another of their devices. */
  usedElsewhere: boolean;
  /** "Sign in here without asking me". */
  remember: Signal<boolean>;
  /** The email held here, confirmed or not. */
  email: string | null;
  /** `emailFirst`: not a no, a link was sent and they sign in again after. */
  onAnswer$: QRL<(approved: boolean, emailFirst?: boolean) => void>;
  /** Sends the link, to an address typed here or (`again`) to the one held; answers what became of it, or what went wrong. */
  onEmail$: QRL<(email: string, again: boolean) => Promise<EmailGiven | string>>;
  /** An address is being given: the window stays, even when the app has stopped waiting. */
  stays: Signal<boolean>;
}

const IDS = { box: "auth-dialog", no: "auth-deny", yes: "auth-allow", title: "auth-title" };

export const SignInRequest = component$<Props>(({ request, usedElsewhere, remember, email, stays, onAnswer$, onEmail$ }) => {
  const without = useSignal(false);
  const typed = useSignal("");
  const given = useSignal<EmailGiven | null>(null);
  const problem = useSignal("");
  const busy = useSignal(false);
  // What the window showed as it opened: an address that arrives meanwhile
  // must not take the place of the one that is typed.
  const held = useConstant(() => (request.email_unverified ? email : null));
  const send = $(async () => {
    const to = held ?? typed.value.trim();
    problem.value = emailProblem(to) ?? "";
    if (problem.value) return;
    busy.value = true;
    stays.value = true;
    const answer = await onEmail$(to, !!held);
    busy.value = false;
    if (typeof answer === "string") problem.value = answer;
    else given.value = answer;
  });
  if (!(request.email_missing || request.email_unverified) || without.value)
    return (
      <Ask
        words={signInAsk(request, usedElsewhere)}
        ids={IDS}
        choice={request.can_remember && !isShare(request) ? { label: "Sign in here without asking me", note: "While your Vault is unlocked", on: remember, id: "auth-remember" } : undefined}
        prove={request.prove ? request.id : null}
        onAnswer$={onAnswer$}
      />
    );
  return (
    <Ask
      words={emailAsk(request, held, given.value)}
      ids={{ ...IDS, yes: "auth-email-send" }}
      busy={busy.value}
      notYet={!given.value && !held && !typed.value.trim()}
      only={!!given.value}
      onAnswer$={async (yes) => {
        if (yes && !given.value) await send();
        else await onAnswer$(false, !!given.value);
      }}
    >
      {!given.value && (
        <form noValidate preventdefault:submit onSubmit$={send} class="contents">
          {!held && <Field label="Your email" hideLabel type="email" autocomplete="email" placeholder="you@example.com" value={typed.value} disabled={busy.value} onInput$={(value) => { [typed.value, problem.value, stays.value] = [value, "", !!value]; }} data-testid="auth-email" />}
          {problem.value && <Alert tone="bad" title={problem.value} data-testid="auth-email-problem" />}
          {!isShare(request) && (
            <Button kind="quiet" class="self-start !px-0" data-testid="auth-without" onClick$={() => { [without.value, stays.value] = [true, false]; }}>
              Sign in without it
            </Button>
          )}
        </form>
      )}
    </Ask>
  );
});
