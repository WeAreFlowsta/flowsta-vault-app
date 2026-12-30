/** Moving an account made on flowsta.com before the Vault. */
import { component$, useConstant } from "@builder.io/qwik";
import { PasswordBox } from "~/components/door/PasswordBox";
import type { StepProps } from "~/components/door/Setup";
import { Foot, go, PhraseBox, Problem, Way } from "~/components/door/setup/parts";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Field } from "~/components/ui/Field";

export const SignIn = component$<StepProps>(({ s, act$ }) => (
  <form preventdefault:submit onSubmit$={() => act$("signin")}>
    <h1 tabIndex={-1}>Move your account here</h1>
    <p>Your keys and data come from Flowsta’s servers to this device, and only you can unlock them. Your username and signatures stay the same.</p>
    <Field label="Email or username" value={s.login} disabled={!!s.busy} wrongAt={s.wrong === "login" ? "setup-problem" : undefined} onInput$={(value) => { [s.login, s.problem, s.wrong] = [value, "", ""]; }} data-testid="move-login" />
    <PasswordBox label="Your flowsta.com password" value={s.loginPassword} wrong={s.wrong === "password"} disabled={!!s.busy} help="It becomes the password for this Vault." onInput$={(value) => { [s.loginPassword, s.problem, s.wrong] = [value, "", ""]; }} data-testid="move-password" />
    <Problem s={s} />
    <Foot s={s} back="start" next="Next" nextId="move-next" does="signin" />
  </form>
));

export const TwoStep = component$<StepProps>(({ s, act$ }) => {
  const first = useConstant(() => s.digits);
  return (
  <form preventdefault:submit onSubmit$={() => act$("twofa")}>
    <h1 tabIndex={-1}>Your two-factor code</h1>
    <p>The 6 digits your authenticator app shows for Flowsta.</p>
    <label class="flex flex-col">
      <span class="sr-only">Two-factor code</span>
      <input
        type="text"
        inputMode="numeric"
        autocomplete="one-time-code"
        maxLength={6}
        value={first}
        disabled={!!s.busy}
        aria-invalid={s.wrong === "digits" || undefined}
        aria-describedby="setup-problem"
        data-testid="move-digits"
        class="v-focus min-h-[60px] w-full rounded-full border border-control-line bg-field px-5 text-center font-mono text-2xl tracking-[0.4em] text-fg"
        onInput$={(_, el) => {
          [s.digits, s.problem, s.wrong] = [el.value, "", ""];
        }}
      />
    </label>
    <Problem s={s} />
    <Foot s={s} back="signin" next="Next" nextId="move-digits-next" does="twofa" />
  </form>
  );
});

export const WhichWords = component$<StepProps>(({ s, act$ }) => (
  <>
    <h1 tabIndex={-1}>Do you have your 24 words?</h1>
    <p>They become the one key to your account.</p>
    <div class="flex flex-col gap-3">
      <Way icon="key" title="I have them" more="The recovery phrase you saved on flowsta.com" disabled={!!s.busy} data-testid="words-have" onClick$={() => go(s, "oldphrase")} />
      <Way icon="creation" title="Make new words" more="Your old ones stop working. For when you no longer have them" busy={s.busy === "new-words"} disabled={!!s.busy} data-testid="words-new" onClick$={() => act$("new-words")} />
    </div>
    <Problem s={s} />
    <Foot s={s} back="signin" />
  </>
));

export const OldPhrase = component$<StepProps>(({ s, act$ }) => (
  <form preventdefault:submit onSubmit$={() => act$("old-phrase")}>
    <h1 tabIndex={-1}>Your recovery phrase</h1>
    <p>It is checked against your account before anything changes.</p>
    <PhraseBox s={s} />
    <Problem s={s} />
    <Foot s={s} back="words" next="Next" nextId="words-next" does="old-phrase" />
    <Button kind="quiet" class="justify-self-center" busy={s.busy === "new-words"} disabled={!!s.busy} data-testid="words-lost" onClick$={() => act$("new-words")}>
      Make new words
    </Button>
  </form>
));

export const Confirm = component$<StepProps>(({ s, act$ }) => (
  <form preventdefault:submit onSubmit$={() => act$("move")}>
    <h1 tabIndex={-1}>Ready to move</h1>
    <ol class="m-0 flex list-decimal flex-col gap-1.5 pl-[22px] text-left leading-normal">
      <li>Your data comes to this device and is opened here, nowhere else.</li>
      <li>It is locked again so that only your 24 words open it.</li>
      <li>A copy of everything is kept on this device.</li>
      <li>Signing in changes from your password to this Vault.</li>
    </ol>
    {s.older ? (
      <Alert tone="warn" title="Your flowsta.com password stops working when this starts">
        If something stops it, nothing is lost: start again with your 24 words.
      </Alert>
    ) : (
      <Alert tone="info" title="You sign in as before until the last step">
        If something stops it, nothing is lost and you can start again. Afterward your password only unlocks this Vault.
      </Alert>
    )}
    <Problem s={s} />
    <Foot s={s} onBack$={() => {
        if (s.older) s.flow = "restore";
        go(s, s.older ? "restore" : s.words ? "check" : "oldphrase");
      }} next="Move my account" nextId="move-go" does="move" />
  </form>
));
