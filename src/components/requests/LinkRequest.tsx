/**
 * An app or a site asks to connect to this identity. A website whose address
 * the app's maker has not vouched for is named by that address, which it
 * cannot choose; the app it asks to connect as comes second.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { linkAsk, type LinkAsk } from "~/lib/asks";
import { Ask } from "./Ask";

export interface LinkRequestInfo extends LinkAsk {
  id: string;
  logo_url: string | null;
  client_id?: string | null;
  /** A program asks under a site's address: the yes needs the password. */
  prove?: boolean;
}

interface Props {
  request: LinkRequestInfo;
  /** The person already uses this app on another of their devices. */
  usedElsewhere: boolean;
  /** The person's email, if the Vault holds one: shown beside the email scope. */
  email: string | null | undefined;
  onAnswer$: QRL<(approved: boolean) => void>;
}

export const LinkRequest = component$<Props>(({ request, usedElsewhere, email, onAnswer$ }) => (
  <Ask words={linkAsk(request, email, usedElsewhere)} ids={{ box: "link-dialog", no: "link-deny", yes: "link-allow", title: "link-title", warn: "link-elsewhere-warning" }} prove={request.prove ? request.id : null} onAnswer$={onAnswer$} />
));
