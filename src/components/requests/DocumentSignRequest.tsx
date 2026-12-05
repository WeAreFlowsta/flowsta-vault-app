/**
 * A file to sign (Sign It). `commit` means the signature will be PUBLISHED
 * to the Sign It network, not just returned to the app that asked; the
 * dialog says which, and whose allowance pays for it.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { ToneIcon } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Inset } from "~/components/ui/Card";
import { Dialog } from "~/components/ui/Dialog";
import { Fact } from "./Row";

export interface DocumentSignRequestInfo {
  id: string;
  app_name: string;
  file_hash: string;
  label: string | null;
  origin: string | null;
  commit?: boolean;
  amends?: boolean;
  sponsored_by?: string | null;
  sponsor_exhausted?: boolean;
  quota_remaining?: number | null;
}

export const DocumentSignRequest = component$<{
  request: DocumentSignRequestInfo;
  onAnswer$: QRL<(approved: boolean) => void>;
}>(({ request, onAnswer$ }) => (
  <Dialog data-testid="document-sign-dialog" title="Sign Document" from={request.app_name}>
    <div q:slot="mark" class="contents">
      <ToneIcon tone="info" size={32} />
    </div>

    <Inset class="flex flex-col gap-2.5">
      {request.label && <Fact label="File" value={request.label} />}
      <Fact label="Hash" value={`${request.file_hash.slice(0, 16)}...`} mono />
      {request.origin && <Fact label="From" value={request.origin} />}
    </Inset>

    {request.commit && request.sponsored_by && (
      <p class="text-[13px] text-ok">
        Sponsored by {request.sponsored_by} - this signature doesn't use your personal quota.
      </p>
    )}
    {request.commit && request.sponsor_exhausted && (
      <p class="text-[13px] text-warn">
        {request.app_name}'s signing pool is used up for this period - this signature will use your personal quota.
      </p>
    )}
    {request.commit && !request.sponsored_by && typeof request.quota_remaining === "number" && (
      <p class="text-[13px] text-fg-2">
        {request.quota_remaining <= 1
          ? "This uses your last remaining signature for this period."
          : `This uses 1 of your ${request.quota_remaining} remaining signatures for this period.`}
      </p>
    )}
    <p class="text-[13px] leading-relaxed text-fg-2">
      {request.commit
        ? request.amends
          ? "This publishes an updated signature that replaces an earlier one you made - the original stays visible in its history."
          : "This will publish a signature from this device to the signing network - publicly verifiable, and it speaks as you."
        : "This signs the file for the app that asked: the signature goes back to that app, not to the signing network, and it speaks as you."}
    </p>

    <div q:slot="actions" class="contents">
      <Button data-testid="document-sign-deny" onClick$={() => onAnswer$(false)}>
        Deny
      </Button>
      <Button data-testid="sign-approve" kind="primary" onClick$={() => onAnswer$(true)}>
        {request.commit ? "Sign & publish" : "Sign"}
      </Button>
    </div>
  </Dialog>
));
