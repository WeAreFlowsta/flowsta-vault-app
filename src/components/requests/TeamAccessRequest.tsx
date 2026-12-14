/**
 * A connected app asks, once, to see the person's teams that use it.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { ToneIcon } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Dialog } from "~/components/ui/Dialog";
import { teamAccessWords, type TeamAccessRequestInfo } from "~/lib/teams";

export type { TeamAccessRequestInfo };

export const TeamAccessRequest = component$<{
  request: TeamAccessRequestInfo;
  onAnswer$: QRL<(approved: boolean) => void>;
}>(({ request, onAnswer$ }) => {
  const words = teamAccessWords(request);
  return (
    <Dialog
      data-testid="team-access-dialog"
      title={words.title}
      from={words.from}
    >
      <div q:slot="mark" class="contents">
        <ToneIcon tone="info" size={32} />
      </div>
      <div q:slot="actions" class="contents">
        <Button
          data-testid="team-access-deny"
          onClick$={() => onAnswer$(false)}
        >
          Not now
        </Button>
        <Button
          data-testid="team-access-approve"
          kind="primary"
          onClick$={() => onAnswer$(true)}
        >
          {words.yes}
        </Button>
      </div>
    </Dialog>
  );
});
