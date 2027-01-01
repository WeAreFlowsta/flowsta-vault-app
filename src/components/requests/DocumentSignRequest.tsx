/**
 * A file to sign (Sign It). `commit` means the signature will be PUBLISHED
 * to the Sign It network, not just returned to the app that asked; the
 * window says which, and whose allowance pays for it.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { fileAsk, type FileAsk } from "~/lib/asks";
import { Ask } from "./Ask";
import { Shown } from "./Shown";

export interface DocumentSignRequestInfo extends FileAsk {
  id: string;
  file_hash: string;
  /** A program asked: a yes needs the Vault's password too. */
  prove?: boolean;
}

export const DocumentSignRequest = component$<{
  request: DocumentSignRequestInfo;
  onAnswer$: QRL<(approved: boolean) => void>;
}>(({ request, onAnswer$ }) => (
  <Ask words={fileAsk(request)} ids={{ box: "document-sign-dialog", no: "document-sign-deny", yes: "sign-approve" }} prove={request.prove ? request.id : null} onAnswer$={onAnswer$}>
    {request.commit && <Shown picture={request.picture} label="The small picture that is shown with your signature" />}
    <details class="v-ask-more">
      <summary class="v-focus">Details</summary>
      <p>
        The file's fingerprint: <code>{request.file_hash}</code>
      </p>
      {request.commit && request.look_alike && <p>How it looks or sounds, in short, is public too. A changed copy can be found by it.</p>}
    </details>
  </Ask>
));
