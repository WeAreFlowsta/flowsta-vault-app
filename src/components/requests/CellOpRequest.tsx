/**
 * A Flowsta page asks the Vault to change one of the person's published
 * signatures: withdraw it, or give it a new picture.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { changeSignatureAsk, type ChangeAsk } from "~/lib/asks";
import type { Creation } from "~/lib/creations";
import { Ask } from "./Ask";
import { Shown } from "./Shown";

export interface CellOpRequestInfo extends ChangeAsk {
  id: string;
  /** A program asked: a yes needs the Vault's password too. */
  prove?: boolean;
}

export const CellOpRequest = component$<{ request: CellOpRequestInfo; creation?: Creation | null; onAnswer$: QRL<(approved: boolean) => void> }>(({ request, creation, onAnswer$ }) => (
  <Ask words={changeSignatureAsk(request, creation)} ids={{ box: "cell-op-dialog", no: "cell-op-deny", yes: "cell-op-approve" }} prove={request.prove ? request.id : null} onAnswer$={onAnswer$}>
    <Shown picture={request.picture} label="The new picture" />
  </Ask>
));
