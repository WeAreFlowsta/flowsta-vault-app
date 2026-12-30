/**
 * A program on this computer asks to be run with one of a team's secrets.
 * The person sees the exact command and the folder; the Vault starts it.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { ToneIcon } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Inset } from "~/components/ui/Card";
import { Dialog } from "~/components/ui/Dialog";
import { minutesWords } from "~/lib/teams";
import { Fact } from "./Row";

export interface SecretUseRequestInfo {
  id: string;
  app_name: string;
  origin: string | null;
  team: string;
  secret: string;
  command: string;
  cwd: string;
  env_name: string;
  /** How many minutes a yes for this exact command can stand, as the team's agreement says; 0 where it cannot. */
  stand_minutes?: number;
}

export const SecretUseRequest = component$<{
  request: SecretUseRequestInfo;
  onAnswer$: QRL<(approved: boolean, again?: boolean) => void>;
}>(({ request, onAnswer$ }) => (
  <Dialog
    data-testid="secret-use-dialog"
    title={`Run this with ${request.team}'s secret ${request.secret}?`}
    from={`${request.app_name} asks. Flowsta Vault starts the command and gives it the secret; ${request.app_name} gets what it prints, with the secret blanked out. The team's record will say you used it.`}
  >
    <div q:slot="mark" class="contents">
      <ToneIcon tone="warn" size={32} />
    </div>
    <Inset class="flex flex-col gap-2.5">
      <p
        data-testid="secret-use-command"
        class="break-all font-mono text-[13px]"
      >
        {request.command}
      </p>
      <Fact label="In" value={request.cwd} />
      <Fact label="Asked by" value={request.app_name} />
    </Inset>
    <div q:slot="actions" class="contents">
      <Button data-testid="secret-use-deny" onClick$={() => onAnswer$(false)}>
        Not now
      </Button>
      {!!request.stand_minutes && (
        <Button
          data-testid="secret-use-stand"
          kind="secondary"
          onClick$={() => onAnswer$(true, true)}
        >
          {`Don't ask for ${minutesWords(request.stand_minutes)}`}
        </Button>
      )}
      <Button
        data-testid="secret-use-approve"
        kind="primary"
        onClick$={() => onAnswer$(true)}
      >
        Run it
      </Button>
    </div>
  </Dialog>
));
