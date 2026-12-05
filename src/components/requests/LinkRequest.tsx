/**
 * An app or a site asks to connect to this identity. A website is named by
 * its address, which it cannot choose; the app it asks to connect as comes
 * second. A desktop app is named by its verified name.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { ToneIcon } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Inset } from "~/components/ui/Card";
import { Dialog } from "~/components/ui/Dialog";
import { Row } from "./Row";

export interface LinkRequestInfo {
  id: string;
  app_name: string;
  origin: string | null;
  organization_name: string | null;
  scopes: string[];
  description: string | null;
  logo_url: string | null;
  replacing_existing: boolean;
  origin_registered?: boolean | null;
  already_linked_from?: string | null;
  client_id?: string | null;
}

const SCOPES: Record<string, { label: string; elevated?: boolean }> = {
  did: { label: "Your permanent ID" },
  public_key: { label: "Public key" },
  email: { label: "Email address" },
  display_name: { label: "Display name" },
  username: { label: "Username" },
  profile_picture: { label: "Profile picture" },
  holochain: { label: "Your identity key, to sign in and back up as you" },
};

interface Props {
  request: LinkRequestInfo;
  /** The person already uses this app on another of their devices. */
  usedElsewhere: boolean;
  /** The person's email, if the Vault holds one: shown beside the email scope. */
  email: string | null | undefined;
  onAnswer$: QRL<(approved: boolean) => void>;
}

export const LinkRequest = component$<Props>(({ request, usedElsewhere, email, onAnswer$ }) => {
  const origin = request.origin ?? "";
  const website = /^https?:\/\//.test(origin) && !/^https?:\/\/tauri\.localhost/i.test(origin);
  return (
    <Dialog
      data-testid="link-dialog"
      titleTestId="link-title"
      title={
        website
          ? `${origin.replace(/^https?:\/\//, "")} wants to connect as ${request.app_name}`
          : `Connect ${request.app_name}?`
      }
      from={request.organization_name ? `by ${request.organization_name}` : undefined}
    >
      <div q:slot="mark" class="contents">
        <ToneIcon tone={request.already_linked_from ? "warn" : "info"} size={32} />
      </div>

      {request.origin && <Row label="From" value={request.origin} />}

      {request.already_linked_from && (
        <p
          class="rounded-[14px] border border-warn-line bg-warn-soft px-3.5 py-2.5 text-[13px] leading-relaxed text-fg"
          data-testid="link-elsewhere-warning"
        >
          {request.app_name} is already connected from {request.already_linked_from}. This request comes from somewhere
          else. Allow it only if you started it.
        </p>
      )}
      {request.origin && request.origin_registered === null && (
        <p class="text-[13px] text-fg-2" data-testid="link-origin-unverified">
          The maker of {request.app_name} has not said where it connects from, so this address is not checked.
        </p>
      )}
      {request.description && <p class="text-[13px] text-fg-2">{request.description}</p>}

      {request.replacing_existing && (
        <p class="text-[13px] text-warn">This app updated what it asks for. Approving updates your existing connection.</p>
      )}
      {usedElsewhere && (
        <p class="text-[13px] text-info" data-testid="link-used-elsewhere">
          You already use this app on another of your devices.
        </p>
      )}

      {request.scopes && request.scopes.length > 0 && (
        <Inset class="flex flex-col gap-2">
          <p class="text-[13px] font-bold text-fg-2">It can use:</p>
          <ul class="flex flex-col gap-1.5">
            {request.scopes
              .filter((s) => s !== "openid")
              .map((scope) => {
                const info = SCOPES[scope] || { label: scope };
                return (
                  <li key={scope} class={`flex items-start gap-2 text-sm ${info.elevated ? "text-warn" : "text-fg"}`}>
                    <span class={info.elevated ? "text-warn" : "text-ok"}>{info.elevated ? "\u26A0" : "\u2713"}</span>
                    <span>
                      {info.label}
                      {scope === "email" && (
                        <span class="block text-[13px] text-fg-2">
                          {email
                            ? `${email} - the app receives it as text it can keep, once you sign in to it.`
                            : "Shared once you sign in to the app, if your email is verified."}
                        </span>
                      )}
                    </span>
                  </li>
                );
              })}
          </ul>
        </Inset>
      )}

      <p class="text-[13px] text-fg-2">Your private key never leaves your Vault.</p>

      <div q:slot="actions" class="contents">
        <Button data-testid="link-deny" onClick$={() => onAnswer$(false)}>
          Deny
        </Button>
        <Button data-testid="link-allow" kind="primary" onClick$={() => onAnswer$(true)}>
          {request.replacing_existing ? "Update" : "Allow"}
        </Button>
      </div>
    </Dialog>
  );
});
