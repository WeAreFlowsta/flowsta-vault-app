/**
 * Setting up, as it is seen: one step at a time in the middle of the door.
 * The steps are in ./setup; what each press does is SetupWizard's, which
 * hands `act$` in. A page only fills in the state and goes back.
 */
import { component$, useVisibleTask$, type QRL } from "@builder.io/qwik";
import { Door } from "~/components/door/Door";
import { CheckWords, Details, Email, Start, Words } from "~/components/door/setup/Create";
import { Ready, Work } from "~/components/door/setup/End";
import { Code, Have, Pair, Restore } from "~/components/door/setup/Have";
import { Confirm, OldPhrase, SignIn, TwoStep, WhichWords } from "~/components/door/setup/Move";
import { bars, largePicture, type SetupState } from "~/lib/setup";

/** What a press asks SetupWizard for. */
export type SetupAct =
  | "details"
  | "email"
  | "no-email"
  | "create"
  | "copy"
  | "save"
  | "show-code"
  | "leave-code"
  | "restore"
  | "move-by-phrase"
  | "signin"
  | "twofa"
  | "new-words"
  | "old-phrase"
  | "move"
  | "open"
  | "cancel";

export interface StepProps {
  s: SetupState;
  act$: QRL<(what: SetupAct) => void>;
  /** Another identity beside the ones here. */
  adding: boolean;
  /** An invite from an email waits for setup to end. */
  invited: boolean;
  /** What was just copied or saved. */
  done: "copy" | "save" | null;
}

export const Setup = component$<StepProps>((props) => {
  const { s } = props;
  // Each step starts at its first field, or with its heading where there is none to fill in.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track }) => {
    track(() => s.step);
    window.scrollTo(0, 0);
    // Said first, where there is something new to know.
    const notice = s.step === "restore" && s.older ? document.getElementById("older-notice") : null;
    const first = notice ?? document.querySelector<HTMLElement>(".v-door-form input:not([disabled]), .v-door-form textarea");
    (first ?? document.querySelector<HTMLElement>(".v-door-form h1"))?.focus();
  });
  const far = bars(s.step, s.flow);
  const ready = s.step === "ready";
  return (
    <Door id={ready && s.who ? s.who.id : "did:flowsta:not-yet"} plain={!ready} small={!largePicture(s.step)} wide={s.step === "phrase"} working={s.step === "work"} data-testid="setup">
      <div key={s.step} class="v-door-form" data-step={s.step}>
        {far && (
          <div class="v-door-bars" role="img" aria-label={`Step ${far[0]} of ${far[1]}`}>
            {Array.from({ length: far[1] }, (_, i) => (
              <i key={i} data-on={i < far[0] || undefined} />
            ))}
          </div>
        )}
        {s.step === "start" && <Start {...props} />}
        {s.step === "details" && <Details {...props} />}
        {s.step === "email" && <Email {...props} />}
        {s.step === "phrase" && <Words {...props} />}
        {s.step === "check" && <CheckWords {...props} />}
        {s.step === "have" && <Have {...props} />}
        {s.step === "pair" && <Pair {...props} />}
        {s.step === "code" && <Code {...props} />}
        {s.step === "restore" && <Restore {...props} />}
        {s.step === "signin" && <SignIn {...props} />}
        {s.step === "twofa" && <TwoStep {...props} />}
        {s.step === "words" && <WhichWords {...props} />}
        {s.step === "oldphrase" && <OldPhrase {...props} />}
        {s.step === "confirm" && <Confirm {...props} />}
        {s.step === "work" && <Work {...props} />}
        {ready && <Ready {...props} />}
      </div>
    </Door>
  );
});
