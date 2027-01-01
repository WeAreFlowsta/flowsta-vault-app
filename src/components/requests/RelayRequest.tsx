/**
 * A sign-in somewhere else: the window that takes the code another device
 * shows, and the one that asks about the sign-in it stands for. There is no
 * "without asking me" here, on purpose: each one is looked at.
 */
import { component$, type QRL, type Signal } from "@builder.io/qwik";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Dialog } from "~/components/ui/Dialog";
import { StillWorking } from "~/components/ui/StillWorking";
import { relayAsk, type RelayAsk } from "~/lib/asks";
import { Ask } from "./Ask";

export interface RelayClaimInfo extends RelayAsk {
  id: string;
  expires_in: number;
  app_client_id: string | null;
}

export const RelayRequest = component$<{ claim: RelayClaimInfo; here: boolean; onAnswer$: QRL<(approved: boolean) => void> }>(({ claim, here, onAnswer$ }) => (
  <Ask words={relayAsk(claim, here)} ids={{ box: "relay-dialog", no: "relay-deny", yes: "relay-allow" }} onAnswer$={onAnswer$} />
));

/** A code is eight letters or digits, however it is typed. */
const whole = (code: string) => code.replace(/[^a-z0-9]/gi, "").length >= 8;

export const RelayCode = component$<{ code: Signal<string>; busy: boolean; problem: string | null; onCode$: QRL<() => void>; onCancel$: QRL<() => void> }>(({ code, busy, problem, onCode$, onCancel$ }) => (
  <Dialog data-testid="relay-code-modal" title="Approve a sign-in">
    <p class="m-0 text-[15.5px] leading-normal text-fg-2">Signing in on a phone or another device? Type the code it shows.</p>
    <form
      preventdefault:submit
      class="contents"
      onSubmit$={() => {
        if (whole(code.value) && !busy) onCode$();
      }}
    >
      <input
        type="text"
        value={code.value}
        placeholder="XXXX-XXXX"
        aria-label="Code"
        autocomplete="off"
        autoCapitalize="characters"
        spellcheck={false}
        maxLength={9}
        autoFocus
        data-testid="relay-code"
        class="v-focus min-h-[58px] w-full rounded-full border border-control-line bg-field px-5 text-center text-[22px] font-semibold tracking-[0.12em] text-fg placeholder:text-label"
        onInput$={(_, el) => {
          code.value = el.value;
        }}
      />
      {problem && <Alert tone="bad" title={problem} data-testid="relay-code-problem" />}
      <StillWorking when={busy} />
    </form>
    <div q:slot="actions" class="v-ask-end">
      <Button size={50} data-testid="relay-code-cancel" onClick$={onCancel$}>
        Cancel
      </Button>
      <Button size={50} kind="primary" busy={busy} disabled={!whole(code.value)} data-testid="relay-code-next" onClick$={onCode$}>
        Next
      </Button>
    </div>
  </Dialog>
));
