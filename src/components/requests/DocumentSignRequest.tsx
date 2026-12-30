/**
 * A file to sign (Sign It). `commit` means the signature will be PUBLISHED
 * to the Sign It network, not just returned to the app that asked; the
 * window says which, and whose allowance pays for it.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { fileAsk, type FileAsk } from "~/lib/asks";
import { Ask } from "./Ask";

export interface DocumentSignRequestInfo extends FileAsk {
  id: string;
  file_hash: string;
}

export const DocumentSignRequest = component$<{
  request: DocumentSignRequestInfo;
  onAnswer$: QRL<(approved: boolean) => void>;
}>(({ request, onAnswer$ }) => (
  <Ask words={fileAsk(request)} ids={{ box: "document-sign-dialog", no: "document-sign-deny", yes: "sign-approve" }} onAnswer$={onAnswer$}>
    <details class="v-ask-more">
      <summary class="v-focus">Details</summary>
      <p>
        The file's fingerprint: <code>{request.file_hash}</code>
      </p>
    </details>
  </Ask>
));
