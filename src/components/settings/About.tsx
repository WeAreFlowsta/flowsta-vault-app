/** Settings, About: the version, what keeps the person safe in three points, and the facts a developer asks for. */
import { component$, type QRL } from "@builder.io/qwik";
import { Button } from "~/components/ui/Button";
import { Card } from "~/components/ui/Card";
import { CopyButton } from "~/components/ui/CopyButton";
import { LineIcon } from "~/components/ui/LineIcon";
import { Logo } from "~/components/ui/Logo";
import { OpenRow } from "~/components/ui/OpenRow";
import { Rows } from "~/components/ui/Row";

const POINTS = [
  { of: "key", title: "Your 24 words make your keys", says: "They are never saved here. If you lose them, nobody can get them back for you, Flowsta included." },
  { of: "lock", title: "Your keys stay on your devices", says: "Locked with your password, so having your device is not enough to open them." },
  { of: "world", title: "Anyone can check", says: "The code is public, so what we say here can be looked at." },
] as const;

export interface AboutProps {
  version: string;
  /** What the Vault knows about its updates. */
  versionSaid: string | null;
  holochain: string;
  did: string;
  /** The day this identity was set up on this device, in words. */
  since: string;
  open: boolean;
  onFlip$: QRL<() => void>;
  onLink$: QRL<(to: "code" | "news" | "document") => void>;
}

export const About = component$<AboutProps>((props) => (
  <>
    <Card class="!gap-6" data-testid="settings-about">
      <div class="flex items-center gap-4">
        <Logo size={52} class="flex-none text-brand" />
        <div class="flex min-w-0 flex-col">
          <span class="font-display text-[22px] font-bold tracking-[-0.02em] text-fg">Vault {props.version}</span>
          {props.versionSaid && <span class="text-[15px] text-fg-2">{props.versionSaid}</span>}
        </div>
      </div>
      <ul class="m-0 grid list-none gap-5 p-0 min-[860px]:grid-cols-3">
        {POINTS.map((point) => (
          <li key={point.title} class="flex flex-col gap-1.5">
            <LineIcon of={point.of} />
            <span class="mt-1.5 text-[16.5px] font-semibold text-fg">{point.title}</span>
            <span class="text-[15px] text-fg-2">{point.says}</span>
          </li>
        ))}
      </ul>
      <div class="flex flex-wrap gap-2.5">
        <Button data-testid="about-code" onClick$={() => props.onLink$("code")}>
          See the code
        </Button>
        <Button data-testid="about-news" onClick$={() => props.onLink$("news")}>
          What is new
        </Button>
      </div>
    </Card>
    <Card class="!p-3">
      <Rows>
        <OpenRow name="For developers" line="Your permanent ID, versions and encryption" open={props.open} onFlip$={props.onFlip$} data-testid="about-developers">
          <LineIcon q:slot="lead" of="code" />
          <div class="flex flex-col gap-2">
            <span class="font-semibold">Your permanent ID</span>
            <div class="flex flex-wrap items-center gap-3 rounded-[22px] bg-field py-2 pl-5 pr-2">
              <code class="min-w-0 flex-1 basis-[220px] font-mono text-[14px] text-fg [overflow-wrap:anywhere]">{props.did}</code>
              <CopyButton text={props.did} big class="shadow-[inset_0_0_0_1px_var(--v-control-line)]" />
            </div>
            <div class="flex">
              <Button data-testid="about-document" onClick$={() => props.onLink$("document")}>
                Open DID document
              </Button>
            </div>
          </div>
          <dl class="m-0 grid grid-cols-[auto_1fr] gap-x-6 gap-y-2">
            {[
              ["Vault", props.version],
              ["Holochain", props.holochain],
              ["Framework", "Tauri 2"],
              ["Encryption", "AES-256-GCM, Argon2id"],
              ["Set up on this device", props.since],
            ].map(([what, value]) => (
              <>
                <dt class="text-fg-2">{what}</dt>
                <dd class="m-0 [overflow-wrap:anywhere]">{value}</dd>
              </>
            ))}
          </dl>
        </OpenRow>
      </Rows>
    </Card>
  </>
));
