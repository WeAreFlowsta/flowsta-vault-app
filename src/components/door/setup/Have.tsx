/** Bringing an identity the person has already: from another device, or with its 24 words. */
import { component$ } from "@builder.io/qwik";
import { PasswordBox } from "~/components/door/PasswordBox";
import type { StepProps } from "~/components/door/Setup";
import { Foot, go, PhraseBox, Problem, Way } from "~/components/door/setup/parts";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { StillWorking } from "~/components/ui/StillWorking";
import { begin } from "~/lib/setup";

export const Have = component$<StepProps>(({ s }) => (
  <>
    <h1 tabIndex={-1}>Bring your identity here</h1>
    <div class="flex flex-col gap-3">
      <Way
        icon="phone"
        title="Use another device"
        more="One that has your Vault and is at hand"
        data-testid="have-device"
        onClick$={() => {
          begin(s, "pair");
          go(s, "pair");
        }}
      />
      <Way
        icon="key"
        title="Use my recovery phrase"
        more="Your 24 words"
        data-testid="have-phrase"
        onClick$={() => {
          begin(s, "restore");
          go(s, "restore");
        }}
      />
    </div>
    <Foot s={s} back="start" />
  </>
));

export const Pair = component$<StepProps>(({ s, act$ }) => (
  <form preventdefault:submit onSubmit$={() => act$("show-code")}>
    <h1 tabIndex={-1}>A password for this device</h1>
    <p>It unlocks the Vault here. It can be the same as on your other device.</p>
    <PasswordBox label="Password" fresh value={s.password} wrong={s.wrong === "password"} disabled={!!s.busy} onInput$={(value) => { [s.password, s.problem, s.wrong] = [value, "", ""]; }} data-testid="pair-password" />
    <Problem s={s} />
    <Foot s={s} back="have" next="Show my code" nextId="pair-show" does="show-code" />
  </form>
));

export const Code = component$<StepProps>(({ s, act$ }) => (
  <>
    <h1 tabIndex={-1}>Type this on your other device</h1>
    {s.code && (
      <div class="v-door-code" aria-label="Your code" data-testid="pair-code">
        {s.code}
      </div>
    )}
    <ol class="m-0 flex list-decimal flex-col gap-1.5 pl-[22px] text-left leading-normal">
      <li>Open Flowsta Vault there.</li>
      <li>Go to Settings, then Devices.</li>
      <li>Choose Add a device and type the code.</li>
    </ol>
    {s.code && (
      <p role="status" class="flex items-center justify-center gap-3" data-testid="pair-says">
        <span aria-hidden="true" class="v-spin" />
        {s.codeSeen ? "Code received. Choose Add device there, and the rest goes by itself." : "Waiting for your other device. The code works for 5 minutes."}
      </p>
    )}
    <StillWorking when={!!s.busy} />
    <Problem s={s} />
    <div class="v-door-foot">
      <Button size={50} disabled={!!s.busy} data-testid="setup-back" onClick$={() => act$("leave-code")}>
        Back
      </Button>
      <Button size={50} kind={s.code ? "secondary" : "primary"} busy={!!s.busy} data-testid="pair-new-code" onClick$={() => act$("show-code")}>
        Get a new code
      </Button>
    </div>
  </>
));

export const Restore = component$<StepProps>(({ s, act$, adding }) => (
  <form preventdefault:submit onSubmit$={() => act$("restore")}>
    <h1 tabIndex={-1}>Your recovery phrase</h1>
    <PhraseBox
      s={s}
      onInput$={() => {
        s.older = false;
      }}
    />
    {s.older && (
      <div id="older-notice" tabIndex={-1} class="rounded-[22px] outline-none">
      <Alert tone="warn" title={adding ? "No identity in Flowsta has these words" : "These words belong to no identity made in a Vault"} data-testid="phrase-older">
        {adding ? "If they are from a flowsta.com account made before the Vault, that account moves in on a device with no identity on it yet." : "They may be from a flowsta.com account made before the Vault. It can move in now, with your signatures."}
        {!adding && (
          <Button q:slot="actions" kind="primary" busy={s.busy === "move-by-phrase"} disabled={!!s.busy} data-testid="phrase-move" onClick$={() => act$("move-by-phrase")}>
            Move it
          </Button>
        )}
      </Alert>
      </div>
    )}
    <PasswordBox label="A password for this Vault" fresh value={s.password} wrong={s.wrong === "password"} disabled={!!s.busy} onInput$={(value) => { [s.password, s.problem, s.wrong] = [value, "", ""]; }} data-testid="restore-password" />
    <Problem s={s} />
    <Foot s={s} back="have" next="Bring it back" nextId="restore-go" does="restore" />
  </form>
));
