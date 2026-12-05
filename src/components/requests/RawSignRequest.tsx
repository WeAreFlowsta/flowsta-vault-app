/**
 * A linked app asks for a signature over data of its own (the generic /sign
 * route). The Vault cannot say what the data means, so the dialog says how
 * much there is and asks the person to approve only what they expect.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { ToneIcon } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Inset } from "~/components/ui/Card";
import { Dialog } from "~/components/ui/Dialog";
import { Caution, Row } from "./Row";

export interface RawSignRequestInfo {
  id: string;
  app_name: string;
  origin: string | null;
  sign_type: string;
  payload_bytes: number;
}

export const RawSignRequest = component$<{ request: RawSignRequestInfo; onAnswer$: QRL<(approved: boolean) => void> }>(
  ({ request, onAnswer$ }) => (
    <Dialog data-testid="raw-sign-dialog" title="Signing Request" from="A linked app wants a signature">
      <div q:slot="mark" class="contents">
        <ToneIcon tone="warn" size={32} />
      </div>
      <Inset class="flex flex-col gap-3">
        <Row label="App" value={request.app_name} strong />
        <Row
          label="What"
          value={`Sign ${request.payload_bytes > 0 ? `${request.payload_bytes} bytes of data` : "data"} with your identity key`}
        />
      </Inset>
      <Caution>
        Only approve if you expect this app to be signing something right now. A signature made with your key speaks as
        you.
      </Caution>
      <div q:slot="actions" class="contents">
        <Button data-testid="raw-sign-deny" onClick$={() => onAnswer$(false)}>
          Deny
        </Button>
        <Button data-testid="raw-sign-approve" kind="primary" onClick$={() => onAnswer$(true)}>
          Approve
        </Button>
      </div>
    </Dialog>
  ),
);
