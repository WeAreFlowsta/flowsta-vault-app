/**
 * A release manifest to sign: what every install of an app on a channel
 * updates to. The dialog lists the version and every file with its hash.
 * The list scrolls, and "Sign and publish" waits until its end has been in
 * view (`read`, set here on scroll and by the layout for a short list).
 */
import { component$, type QRL, type Signal } from "@builder.io/qwik";
import { ToneIcon } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Dialog } from "~/components/ui/Dialog";
import { Caution, Fact } from "./Row";

/** A /sign-release-manifest request: what every install of an app on a channel updates to. */
export interface ReleaseManifestSign {
  id: string;
  app_name: string;
  origin: string | null;
  summary: {
    kind: "release";
    app: string;
    channel: string;
    sequence: number;
    issued_at: string;
    version: string;
    from_version: string | null;
    notes_url: string;
    lines: string[];
    changes_line: boolean;
    rollout_percent: number;
    files: { platform: string; kind: string; name: string; size: number; sha256: string }[];
    kit: { line: string; target: string; sidecar: string; sha256: string }[];
    /** Further downloads the release needs beside the app itself. */
    parts?: { name: string; target: string; version: string; size: number; sha256: string }[];
    statement: string;
  };
}

export const ReleaseManifestRequest = component$<{
  request: ReleaseManifestSign;
  /** The whole list has been in view. */
  read: Signal<boolean>;
  onAnswer$: QRL<(approved: boolean) => void>;
}>(({ request, read, onAnswer$ }) => (
  <Dialog
    wide
    data-testid="release-manifest-dialog"
    title="Publish a release"
    from={`${request.app_name} asks you to sign what every install of ${request.summary.app} on the ${request.summary.channel} channel updates to`}
  >
    <div q:slot="mark" class="contents">
      <ToneIcon tone="warn" size={32} />
    </div>
    <div
      class="flex max-h-[45vh] flex-col gap-3 overflow-y-auto rounded-[18px] border border-inset-line bg-inset px-4 py-3.5"
      data-testid="release-sign-details"
      onScroll$={(_, el) => {
        if (el.scrollTop + el.clientHeight >= el.scrollHeight - 8) read.value = true;
      }}
    >
      <Fact
        label="Version"
        value={`${request.summary.version}${request.summary.from_version ? ` (from ${request.summary.from_version} or later)` : ""}`}
        mono
      />
      <Fact label="Channel · sequence" value={`${request.summary.channel} #${request.summary.sequence}`} mono />
      {request.summary.lines.length > 0 && <Fact label="Holochain" value={request.summary.lines.join(", ")} />}
      {request.summary.changes_line && (
        <p class="text-[13px] text-warn">
          This release moves people's data to another Holochain line; its first start says so.
        </p>
      )}
      <Fact label="Rollout" value={`${request.summary.rollout_percent}% of installs`} />
      <div class="flex flex-col gap-1.5">
        <span class="text-[13px] text-label">Files</span>
        {request.summary.files.map((f) => (
          <div key={f.platform + f.kind + f.name} class="flex flex-col gap-0.5 rounded-[14px] border border-line px-3 py-2.5">
            <p class="break-all text-[13px] text-fg">{f.name}</p>
            <p class="text-[13px] text-fg-2 [overflow-wrap:anywhere]">
              {f.platform} · {f.kind} · {(f.size / 1048576).toFixed(1)} MB · <span class="font-mono">{f.sha256}</span>
            </p>
          </div>
        ))}
      </div>
      {request.summary.kit.length > 0 && (
        <div class="flex flex-col gap-1">
          <span class="text-[13px] text-label">Holochain programs it carries</span>
          {request.summary.kit.map((k) => (
            <p key={k.line + k.target + k.sidecar} class="text-[13px] text-fg-2 [overflow-wrap:anywhere]">
              {k.sidecar} · {k.target} · <span class="font-mono">{k.sha256}</span>
            </p>
          ))}
        </div>
      )}
      {(request.summary.parts ?? []).length > 0 && (
        <div data-testid="release-sign-parts" class="flex flex-col gap-1">
          <span class="text-[13px] text-label">Other downloads this version needs</span>
          {(request.summary.parts ?? []).map((p) => (
            <p key={p.name + p.target} class="text-[13px] text-fg-2 [overflow-wrap:anywhere]">
              {p.name} {p.version} · {p.target} · {(p.size / 1048576).toFixed(1)} MB · <span class="font-mono">{p.sha256}</span>
            </p>
          ))}
        </div>
      )}
      <p class="break-all font-mono text-[11px] text-fg-2">{request.summary.statement}</p>
    </div>
    <Caution>
      Approve only if the app, version, channel and file hashes match what the release tool just printed. Every install
      on this channel will update to it.
    </Caution>
    {!read.value && (
      <p class="text-[13px] text-fg-2" data-testid="release-sign-scroll-first">
        The list above continues. Scroll to its end to sign.
      </p>
    )}
    <div q:slot="actions" class="contents">
      <Button data-testid="release-sign-deny" onClick$={() => onAnswer$(false)}>
        Deny
      </Button>
      <Button data-testid="release-sign-approve" kind="primary" disabled={!read.value} onClick$={() => onAnswer$(true)}>
        Sign and publish
      </Button>
    </div>
  </Dialog>
));
