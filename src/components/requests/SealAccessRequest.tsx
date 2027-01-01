/**
 * A connected app asks, once, to seal things under the person's identity.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { sealAsk } from "~/lib/asks";
import { Ask } from "./Ask";

export interface SealAccessRequestInfo {
  id: string;
  app_name: string;
  origin: string | null;
  /** A program asked: a yes needs the Vault's password too. */
  prove?: boolean;
}

export const SealAccessRequest = component$<{
  request: SealAccessRequestInfo;
  onAnswer$: QRL<(approved: boolean) => void>;
}>(({ request, onAnswer$ }) => (
  <Ask words={sealAsk(request)} ids={{ box: "seal-access-dialog", no: "seal-access-deny", yes: "seal-access-approve" }} prove={request.prove ? request.id : null} onAnswer$={onAnswer$} />
));
