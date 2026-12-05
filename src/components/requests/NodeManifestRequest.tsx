/**
 * A node manifest to sign: what every node on a channel will run. The dialog
 * names every item the manifest carries before the identity key signs it.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { ToneIcon } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Dialog } from "~/components/ui/Dialog";
import { Caution, Fact } from "./Row";

export interface NodeManifestRequestInfo {
  id: string;
  app_name: string;
  origin: string | null;
  summary: {
    channel: string;
    sequence: number;
    issued_at: string;
    generations: { id: string; state: string; holochain: string; image_digest: string; dnas: string[] }[];
    agent_digest: string;
    advisories: { id: string; severity: string; action: string; text: string }[];
    statement: string;
  };
}

export const NodeManifestRequest = component$<{
  request: NodeManifestRequestInfo;
  onAnswer$: QRL<(approved: boolean) => void>;
}>(({ request, onAnswer$ }) => (
  <Dialog
    wide
    data-testid="node-manifest-dialog"
    title="Publish a node manifest"
    from={`${request.app_name} asks you to sign what every node on the ${request.summary.channel} channel will run`}
  >
    <div q:slot="mark" class="contents">
      <ToneIcon tone="warn" size={32} />
    </div>
    <div class="flex max-h-[45vh] flex-col gap-3 overflow-y-auto rounded-[18px] border border-inset-line bg-inset px-4 py-3.5">
      <Fact label="Channel · sequence" value={`${request.summary.channel} #${request.summary.sequence}`} mono />
      {request.summary.generations.map((g) => (
        <div key={g.id} class="flex flex-col gap-1 rounded-[14px] border border-line px-3 py-2.5">
          <div class="flex items-baseline justify-between gap-4">
            <span class="text-sm font-bold text-fg">{g.id}</span>
            <span class={`text-sm ${g.state === "serving" ? "text-ok" : g.state === "retired" ? "text-bad" : "text-warn"}`}>
              {g.state}
            </span>
          </div>
          <p class="text-[13px] text-fg-2 [overflow-wrap:anywhere]">
            Holochain {g.holochain} · conductor image <span class="font-mono">{g.image_digest}</span>
          </p>
          <p class="text-[13px] text-fg-2 [overflow-wrap:anywhere]">DNAs: {g.dnas.length ? g.dnas.join(", ") : "none"}</p>
        </div>
      ))}
      <p class="text-[13px] text-fg-2 [overflow-wrap:anywhere]">
        Agent image <span class="font-mono">{request.summary.agent_digest}</span>
      </p>
      {request.summary.advisories.length > 0 && (
        <div class="flex flex-col gap-1">
          <span class="text-[13px] text-label">Advisories</span>
          {request.summary.advisories.map((a) => (
            <p key={a.id} class="text-[13px] text-fg-2">
              <span class={a.severity === "security" ? "text-bad" : "text-fg-2"}>
                [{a.severity} · {a.action}]
              </span>{" "}
              {a.text}
            </p>
          ))}
        </div>
      )}
      <p class="break-all font-mono text-[11px] text-fg-2">{request.summary.statement}</p>
    </div>
    <Caution>
      Approve only if the channel, sequence and digests match what the release tool just printed. Every node on this
      channel will act on it.
    </Caution>
    <div q:slot="actions" class="contents">
      <Button data-testid="node-manifest-deny" onClick$={() => onAnswer$(false)}>
        Deny
      </Button>
      <Button data-testid="node-manifest-approve" kind="primary" onClick$={() => onAnswer$(true)}>
        Sign and publish
      </Button>
    </div>
  </Dialog>
));
