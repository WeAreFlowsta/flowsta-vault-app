/**
 * A connected app asks, once, to seal things under the person's identity.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { ToneIcon } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Dialog } from "~/components/ui/Dialog";

export interface SealAccessRequestInfo {
  id: string;
  app_name: string;
  origin: string | null;
}

export const SealAccessRequest = component$<{
  request: SealAccessRequestInfo;
  onAnswer$: QRL<(approved: boolean) => void>;
}>(({ request, onAnswer$ }) => (
  <Dialog
    data-testid="seal-access-dialog"
    title={`Let ${request.app_name} put a public date on things for you?`}
    from={`${request.app_name} will be able to prove that you held something at a certain time. Your public record shows only that you sealed something, and when: not what it was, and not that it was for ${request.app_name}.`}
  >
    <div q:slot="mark" class="contents">
      <ToneIcon tone="info" size={32} />
    </div>
    <div q:slot="actions" class="contents">
      <Button data-testid="seal-access-deny" onClick$={() => onAnswer$(false)}>
        Not now
      </Button>
      <Button
        data-testid="seal-access-approve"
        kind="primary"
        onClick$={() => onAnswer$(true)}
      >
        Allow
      </Button>
    </div>
  </Dialog>
));
