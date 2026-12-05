/**
 * A Flowsta page asks the Vault to change one of the person's published
 * signatures: revoke it, or give it a new preview image.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { ToneIcon } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Inset } from "~/components/ui/Card";
import { Dialog } from "~/components/ui/Dialog";
import { Row } from "./Row";

export interface CellOpRequestInfo {
  id: string;
  op: string;
  origin: string | null;
  detail: string | null;
}

export const CellOpRequest = component$<{ request: CellOpRequestInfo; onAnswer$: QRL<(approved: boolean) => void> }>(
  ({ request, onAnswer$ }) => {
    const revoke = request.op === "revoke";
    return (
      <Dialog
        data-testid="cell-op-dialog"
        title={revoke ? "Revoke Signature" : "Update Thumbnail"}
        from={request.origin || "A Flowsta page"}
      >
        <div q:slot="mark" class="contents">
          <ToneIcon tone={revoke ? "warn" : "info"} size={32} />
        </div>
        <p class="text-[13px] leading-relaxed text-fg-2">
          {revoke
            ? "This publicly and permanently marks your signature as revoked on the Sign It network."
            : "This attaches a new preview image to one of your published signatures."}
        </p>
        {revoke && request.detail && (
          <Inset>
            <Row label="Reason" value={request.detail} strong />
          </Inset>
        )}
        <div q:slot="actions" class="contents">
          <Button data-testid="cell-op-deny" onClick$={() => onAnswer$(false)}>
            Deny
          </Button>
          <Button data-testid="cell-op-approve" kind="primary" onClick$={() => onAnswer$(true)}>
            {revoke ? "Revoke" : "Update"}
          </Button>
        </div>
      </Dialog>
    );
  },
);
