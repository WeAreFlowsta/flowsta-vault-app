/**
 * A linked app asks for a signature over data of its own (the generic /sign
 * route). The Vault cannot say what the data means, so the window says how
 * much there is and asks the person to say yes only to what they expect.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { rawSignAsk } from "~/lib/asks";
import { Ask } from "./Ask";

export interface RawSignRequestInfo {
  id: string;
  app_name: string;
  origin: string | null;
  sign_type: string;
  payload_bytes: number;
  /** A program asked: a yes needs the Vault's password too. */
  prove?: boolean;
}

export const RawSignRequest = component$<{ request: RawSignRequestInfo; onAnswer$: QRL<(approved: boolean) => void> }>(({ request, onAnswer$ }) => (
  <Ask words={rawSignAsk(request)} ids={{ box: "raw-sign-dialog", no: "raw-sign-deny", yes: "raw-sign-approve" }} prove={request.prove ? request.id : null} onAnswer$={onAnswer$} />
));
