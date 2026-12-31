/** The end of setting up: the work, and then who it is. */
import { component$ } from "@builder.io/qwik";
import type { StepProps } from "~/components/door/Setup";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { StillWorking } from "~/components/ui/StillWorking";
import { readySays, readyTitle } from "~/lib/setup";

export const Work = component$<StepProps>(({ s }) => (
  <>
    <h1 tabIndex={-1}>{s.flow === "create" ? "Making your identity" : s.flow === "move" ? "Moving your account" : "Bringing your identity back"}</h1>
    <p role="status" data-testid="setup-doing">
      {s.doing}
    </p>
    {s.flow === "move" && <p>{s.older ? "If it stops, nothing is lost: start again with your 24 words." : "You sign in as before until the last step."}</p>}
    <StillWorking when line={s.flow === "move" ? "This can take a few minutes. Keep the Vault open." : "This can take up to a minute. Keep the Vault open."} />
  </>
));

export const Ready = component$<StepProps>(({ s, act$ }) => (
  <>
    <h1 tabIndex={-1} data-testid="wizard-done">
      {readyTitle(s)}
    </h1>
    <p>{readySays(s)}</p>
    {s.moved && (
      <Alert tone="info" title="Your 24 words are now the one key to your account" data-testid="setup-moved">
        Keep them somewhere safe: nobody can get them back for you, Flowsta included. {s.moved.ownPassword ? "The password you chose" : "Your flowsta.com password"} now only unlocks this Vault.{s.moved.codes ? " Your two-factor codes did not come along: saying yes here takes their place." : ""}
      </Alert>
    )}
    <Button size={50} kind="primary" class="min-w-[220px] justify-self-center" data-testid="wizard-finish" onClick$={() => act$("open")}>
      Open my Vault
    </Button>
  </>
));
