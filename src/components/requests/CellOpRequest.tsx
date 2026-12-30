/**
 * A Flowsta page asks the Vault to change one of the person's published
 * signatures: withdraw it, or give it a new picture.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { changeSignatureAsk } from "~/lib/asks";
import { Ask } from "./Ask";

export interface CellOpRequestInfo {
  id: string;
  op: string;
  origin: string | null;
  detail: string | null;
}

export const CellOpRequest = component$<{ request: CellOpRequestInfo; onAnswer$: QRL<(approved: boolean) => void> }>(({ request, onAnswer$ }) => (
  <Ask words={changeSignatureAsk(request)} ids={{ box: "cell-op-dialog", no: "cell-op-deny", yes: "cell-op-approve" }} onAnswer$={onAnswer$} />
));
