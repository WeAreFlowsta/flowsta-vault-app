/** Setting up a new identity: who, the email if they like, and the 24 words. */
import { component$, useConstant, useSignal } from "@builder.io/qwik";
import { PasswordBox } from "~/components/door/PasswordBox";
import type { StepProps } from "~/components/door/Setup";
import { Foot, go, Problem } from "~/components/door/setup/parts";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Field } from "~/components/ui/Field";
import { begin } from "~/lib/setup";

export const Start = component$<StepProps>(({ s, act$, adding }) => (
  <>
    <h1 tabIndex={-1} data-testid="wizard-welcome">
      {adding ? "Add another identity" : "Welcome to Flowsta Vault"}
    </h1>
    <p>{adding ? "It gets its own keys, data and apps on this device. One is unlocked at a time." : "Your identity is made here and lives on your own device. Nobody else can sign in as you, Flowsta included."}</p>
    <div class="v-door-ways">
      <Button
        size={50}
        kind="primary"
        wide
        data-testid="wizard-create"
        onClick$={() => {
          begin(s, "create");
          go(s, "details");
        }}
      >
        Create my identity
      </Button>
      <Button size={50} wide data-testid="wizard-existing" onClick$={() => { begin(s, "restore"); go(s, "have"); }}>
        I already have one
      </Button>
    </div>
    {adding ? (
      <Button kind="quiet" class="justify-self-center" data-testid="setup-cancel" onClick$={() => act$("cancel")}>
        Cancel
      </Button>
    ) : (
      <p>
        Made an account on flowsta.com before July 2026?{" "}
        <button
          type="button"
          class="v-focus rounded text-link underline underline-offset-4"
          data-testid="wizard-move"
          onClick$={() => {
            begin(s, "move");
            go(s, "signin");
          }}
        >
          Move it into this Vault
        </button>
      </p>
    )}
  </>
));

export const Details = component$<StepProps>(({ s, act$, invited }) => (
  <form preventdefault:submit onSubmit$={() => act$("details")}>
    <h1 tabIndex={-1}>About you</h1>
    {invited && <Alert tone="info" title="Your invite opens when you finish" data-testid="setup-invite-held" />}
    <Field label="Your name (optional)" autocomplete="name" value={s.name} help="What others see. Your own name, a nickname, or nothing." onInput$={(value) => { s.name = value; }} data-testid="create-name" />
    <PasswordBox label="A password for this Vault" fresh value={s.password} wrong={s.wrong === "password"} help="It unlocks the Vault on this device. Flowsta never sees it." onInput$={(value) => { [s.password, s.problem, s.wrong] = [value, "", ""]; }} data-testid="create-password" />
    <Problem s={s} />
    <Foot s={s} back="start" next="Next" nextId="create-continue" does="details" />
  </form>
));

export const Email = component$<StepProps>(({ s, act$, invited }) => (
  <form noValidate preventdefault:submit onSubmit$={() => act$("email")}>
    <h1 tabIndex={-1}>Add your email?</h1>
    <p>
      Your identity works without one.
      <br />
      Apps and websites see it only if you share it.
    </p>
    {invited && (
      <Alert tone="info" title="You came from an invite" data-testid="setup-invite-email">
        Use the address it was sent to.
      </Alert>
    )}
    <div class="v-door-with">
      <b>With an email you can</b>
      <ul>
        {["Pick a username, so people can find you", "Invite people by email", "Sign in to apps that ask for one"].map((what) => (
          <li key={what}>
            <svg aria-hidden="true" width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" class="flex-none text-ok">
              <path d="M5 12.500l4.500 4.500L19 7.500" />
            </svg>
            {what}
          </li>
        ))}
      </ul>
    </div>
    <Field label="Email" type="email" autocomplete="email" placeholder="you@example.com" value={s.email} disabled={!!s.busy} wrongAt={s.wrong === "email" ? "setup-problem" : undefined} onInput$={(value) => { [s.email, s.problem, s.wrong] = [value, "", ""]; }} data-testid="create-email" />
    <Problem s={s} />
    <Foot s={s} next="Add email" nextId="email-add" does="email">
      <Button size={50} busy={s.busy === "no-email"} disabled={!!s.busy} data-testid="email-skip" onClick$={() => act$("no-email")}>
        Not now
      </Button>
    </Foot>
    <Button kind="quiet" class="justify-self-center" disabled={!!s.busy} data-testid="setup-back" onClick$={() => go(s, "details")}>
      Back
    </Button>
  </form>
));

export const Words = component$<StepProps>(({ s, act$, done }) => {
  // Said for as long as they stand here: "Copied" on the button goes again.
  const copied = useSignal(false);
  return (
  <>
    <h1 tabIndex={-1}>Write down these 24 words</h1>
    <Alert tone="warn" title="Keep these words somewhere safe" class="mx-auto max-w-[560px]">
      {s.flow === "move" && s.hasWords && "They take the place of your old ones. "}If you lose them, you can lose access for good. Anyone else who has them can pretend to be you.
    </Alert>
    <ol class="v-door-words">
      {s.words.split(" ").map((word, i) => (
        <li key={i}>
          <small>{i + 1}</small>
          <span data-testid="phrase-word">{word}</span>
        </li>
      ))}
    </ol>
    <div class="flex flex-wrap justify-center gap-2.5">
      <Button data-testid="phrase-copy" onClick$={async () => { await act$("copy"); copied.value = !s.problem; }}>
        {done === "copy" ? "Copied" : "Copy"}
      </Button>
      <Button data-testid="phrase-save" onClick$={() => act$("save")}>
        {done === "save" ? "Saved" : "Save as a file"}
      </Button>
    </div>
    {copied.value && (
      <p role="status" class="text-[14.5px]">
        Paste them somewhere safe, then copy something else. Other programs can read what was copied last.
      </p>
    )}
    <Problem s={s} />
    <div class="v-door-foot">
      <Button size={50} data-testid="setup-back" onClick$={() => go(s, s.flow === "move" ? (s.hasWords ? "words" : "signin") : "email")}>
        Back
      </Button>
      <Button size={50} kind="primary" data-testid="phrase-saved" onClick$={() => go(s, "check")}>
        I wrote them down
      </Button>
    </div>
  </>
  );
});

export const CheckWords = component$<StepProps>(({ s, act$ }) => {
  // Written once: a later render must not put back what stood before the last key.
  const first = useConstant(() => [...s.typed]);
  return (
  <form preventdefault:submit onSubmit$={() => act$("create")}>
    <h1 tabIndex={-1}>Check what you wrote</h1>
    <p>Type these three words.</p>
    {s.asked.map((at, i) => (
      <label key={at} class="flex flex-col gap-[7px] text-left">
        <span class="text-[15px] font-semibold text-fg">Word {at + 1}</span>
        <input
          type="text"
          autocomplete="off"
          autoCapitalize="none"
          spellcheck={false}
          value={first[i]}
          data-testid="verify-word"
          data-word={at}
          class="v-focus min-h-[54px] w-full rounded-full border border-control-line bg-field px-5 text-base text-fg"
          onInput$={(_, el) => {
            s.typed[i] = el.value;
            s.problem = "";
          }}
        />
      </label>
    ))}
    <Problem s={s} />
    <Foot s={s} back="phrase" backSays="See the words again" next={s.flow === "move" ? "Next" : "Create my identity"} nextId="create-finish" does="create" />
  </form>
  );
});
