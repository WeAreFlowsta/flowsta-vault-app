/**
 * A connected app asks, once, to see the person's teams that use it.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { ToneIcon } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Dialog } from "~/components/ui/Dialog";

export interface TeamAccessRequestInfo {
  id: string;
  app_name: string;
  origin: string | null;
}

export const TeamAccessRequest = component$<{
  request: TeamAccessRequestInfo;
  onAnswer$: QRL<(approved: boolean) => void>;
}>(({ request, onAnswer$ }) => (
  <Dialog
    data-testid="team-access-dialog"
    title={`Let ${request.app_name} see your teams that use it?`}
    from={`${request.app_name} will see the name of each team that added it, your role there and what you can do in ${request.app_name}. It will not see your other teams, or who else is in a team.`}
  >
    <div q:slot="mark" class="contents">
      <ToneIcon tone="info" size={32} />
    </div>
    <div q:slot="actions" class="contents">
      <Button data-testid="team-access-deny" onClick$={() => onAnswer$(false)}>
        Not now
      </Button>
      <Button
        data-testid="team-access-approve"
        kind="primary"
        onClick$={() => onAnswer$(true)}
      >
        Allow
      </Button>
    </div>
  </Dialog>
));
