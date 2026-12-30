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
}

export const SealAccessRequest = component$<{
  request: SealAccessRequestInfo;
  onAnswer$: QRL<(approved: boolean) => void>;
}>(({ request, onAnswer$ }) => (
  <Ask words={sealAsk(request)} ids={{ box: "seal-access-dialog", no: "seal-access-deny", yes: "seal-access-approve" }} onAnswer$={onAnswer$} />
));
