/**
 * The Vault 2.0 style guide: every shared part, in both themes, on one page.
 * A page for the people building the Vault, not for the people using it: it
 * shows only in `npm run dev`, or in a build made with VITE_STYLE_GUIDE=1.
 * The "!" in the file name keeps the app's layout (menu, lock screen) off it.
 */
import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { Choice } from "~/components/ui/Choice";
import { DateField } from "~/components/ui/DateField";
import { DropDown } from "~/components/ui/DropDown";
import { Empty, Row, RowNote, RowTitle, Rows, Skeleton } from "~/components/ui/Row";
import { Switch } from "~/components/ui/Switch";
import { CellOpRequest } from "~/components/requests/CellOpRequest";
import { DocumentSignRequest } from "~/components/requests/DocumentSignRequest";
import { LinkRequest } from "~/components/requests/LinkRequest";
import { NodeManifestRequest } from "~/components/requests/NodeManifestRequest";
import { ProfileUpdateRequest } from "~/components/requests/ProfileUpdateRequest";
import { RawSignRequest } from "~/components/requests/RawSignRequest";
import { ReleaseManifestRequest } from "~/components/requests/ReleaseManifestRequest";
import { SignInRequest } from "~/components/requests/SignInRequest";
import { Field } from "~/components/ui/Field";
import { Picture } from "~/components/ui/Picture";
import { StateMark } from "~/components/ui/StateMark";
import { Tabs } from "~/components/ui/Tabs";

const LICENSES = [
  { value: "all", label: "All rights reserved" },
  { value: "by", label: "Use it, with my name" },
  { value: "by-nc", label: "Use it, with my name, not for money" },
  { value: "by-sa", label: "Use it, and share what you make the same way" },
  { value: "by-nd", label: "Use it, unchanged" },
  { value: "cc0", label: "No rights reserved" },
];
const TEAMS = [
  ["garden", "Garden Club", 2],
  ["film", "Film Night", 1],
  ["tool", "Tool Co", 0],
  ["river", "River Street Tenants", 0],
  ["choir", "Tuesday Choir", 0],
  ["makers", "Makers Cooperative", 0],
  ["books", "Book Circle", 0],
  ["elan", "Élan Studio", 0],
  ["north", "North Field Allotments", 0],
  ["kite", "Kite Flyers", 0],
].map(([value, label, count]) => ({ value: String(value), label: String(label), count: Number(count) }));
const ROLES = [
  { value: "member", label: "Member", note: "Reads and writes what the team shares" },
  { value: "signer", label: "Can sign for the team", note: "Their signature counts as the team's" },
  { value: "treasurer", label: "Treasurer", note: "Sees what the team pays for" },
  { value: "secretary", label: "Secretary" },
  { value: "guest", label: "Guest", note: "Reads only" },
];

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";

export default component$(() => {
  const theme = useSignal<"dark" | "light">("dark");
  const tab = useSignal(1);
  const dialog = useSignal<string | null>(null);
  const releaseRead = useSignal(false);
  const remember = useSignal(false);
  const license = useSignal("all");
  const role = useSignal("");
  const team = useSignal("garden");
  const inRow = useSignal("");
  const start = useSignal("blank");
  const seals = useSignal(false);
  const captures = useSignal(true);
  const ends = useSignal("2027-06-01");
  const opened = useSignal(1);

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track }) => {
    track(() => theme.value);
    const params = new URLSearchParams(location.search);
    const asked = params.get("theme");
    // ?dialog=<name> opens an example request, so it can be seen in a screenshot.
    const which = params.get("dialog");
    if (which && !document.documentElement.dataset.themeSet) dialog.value = which === "1" ? "signin" : which;
    if (asked === "light" && theme.value === "dark" && !document.documentElement.dataset.themeSet) {
      theme.value = "light";
    }
    document.documentElement.dataset.themeSet = "1";
    document.documentElement.dataset.theme = theme.value;
  });

  const close = $(() => {
    dialog.value = null;
  });

  if (!SHOWN) {
    return <p class="p-8 text-fg">This page is part of the development build only.</p>;
  }

  return (
    <div class="v-page min-h-screen px-9 py-8">
      <div class="mx-auto flex max-w-[1000px] flex-col gap-5">
        <div class="flex flex-wrap items-end justify-between gap-4">
          <div class="flex flex-col gap-1.5">
            <h1 class="text-4xl font-extrabold leading-tight text-fg">Style guide</h1>
            <span class="text-[15px] text-fg-2">The shared parts of Vault 2.0. Every color is a token from src/theme.css.</span>
          </div>
          <Tabs
            items={["Dark", "Light"]}
            active={theme.value === "dark" ? 0 : 1}
            onPick$={(i) => {
              theme.value = i === 0 ? "dark" : "light";
            }}
          />
        </div>

        <Card>
          <SectionLabel>A person's picture</SectionLabel>
          <div class="flex flex-wrap items-center gap-6">
            <Picture id="did:flowsta:uhCAkExfGdNq8BKJ07due4XwN7yKmQXKnkALCiB2kXdzOWvYHA2tC" size={132} devices={2} turning label="Sam Rivera, two devices in sync" />
            <Picture id="did:flowsta:uhCAkExfGdNq8BKJ07due4XwN7yKmQXKnkALCiB2kXdzOWvYHA2tC" size={132} locked label="Sam Rivera, locked" />
            {["a", "b", "c", "d", "e", "f", "g", "h"].map((k) => (
              <Picture key={k} id={`did:flowsta:example-${k}`} size={56} devices={1} label={`Example identity ${k}`} />
            ))}
            <Picture id="did:flowsta:example-a" size={30} label="Example identity a, small" />
          </div>
          <span class="text-[13px] text-fg-2">
            Drawn from the permanent ID by the frozen rule in src/lib/picture.ts: the same ID gives the same picture everywhere. The large one of a page turns slowly. A padlock when locked; a green dot for each device in sync.
          </span>
        </Card>

        <Card>
          <SectionLabel>Buttons</SectionLabel>
          <div class="flex flex-wrap items-center gap-3">
            <Button kind="quiet">Learn more</Button>
            <Button>Cancel</Button>
            <Button kind="primary">Sign</Button>
            <Button kind="primary" size={48}>
              Unlock
            </Button>
            <Button disabled>Not now</Button>
            <Button kind="primary" busy>
              Signing
            </Button>
          </div>
          <div class="flex flex-wrap items-center gap-3">
            <Button kind="danger">Remove this device</Button>
            <Button kind="danger-filled">End the agreement</Button>
            <span class="text-[13px] text-fg-2">Outlined on a page, filled in the dialog that asks.</span>
          </div>
          <span class="text-[13px] text-fg-2">One primary per card, row or dialog, and it goes on the right.</span>
        </Card>

        <Card>
          <SectionLabel>Alerts</SectionLabel>
          <Alert tone="info" title="Verify your email to pick a username">
            We sent a link to sam@example.com. Open it, then come back here.
            <div q:slot="actions" class="contents">
              <Button>Change address</Button>
              <Button kind="primary">Resend email</Button>
            </div>
          </Alert>
          <Alert tone="ok" title="This device is added">
            Sam's phone has your data and is in sync.
          </Alert>
          <Alert tone="warn" title="This device and another one are not syncing">
            Each keeps its own copy of your private data. Set this one up to sync and the two share everything from then on. Your data is kept.
            <div q:slot="actions" class="contents">
              <Button kind="primary">Set this device up to sync</Button>
            </div>
          </Alert>
          <Alert tone="bad" title="Flowsta Vault 2.0.1 was not installed">
            Nothing changed. Restart to update to try again.
            <div q:slot="actions" class="contents">
              <Button>Dismiss</Button>
              <Button kind="primary">Restart to update</Button>
            </div>
          </Alert>
          <Alert tone="ok" title="A title alone is enough when there is nothing to add" />
        </Card>

        <Card>
          <SectionLabel>Rows, states and tabs</SectionLabel>
          <Tabs items={["General", "Devices", "About"]} active={tab.value} onPick$={(i) => (tab.value = i)} />
          <Rows>
            {[
              ["Sam's desktop", "Linux · added Nov 21"],
              ["Freelance web design", "Agreement from Dana Okafor · open until January 4"],
              ["Garden Club rules", "Signed by 9 of 12"],
            ].map(([title, note], i) => (
              <Row key={title} open={opened.value === i} onClick$={() => (opened.value = i)}>
                <Picture q:slot="lead" id={`did:flowsta:example-row-${i}`} size={44} label="" />
                <RowTitle>{title}</RowTitle>
                <RowNote>{note}</RowNote>
                <StateMark q:slot="end" mark={i === 1 ? "wait" : "ok"}>
                  {i === 1 ? "Waiting for you" : i === 0 ? "In sync" : "In force"}
                </StateMark>
              </Row>
            ))}
          </Rows>
          <span class="text-[13px] text-fg-2">A thin divider between rows, no box around each. The open one has its own ground.</span>
          <Inset selected class="flex flex-wrap items-center gap-3.5">
            <span class="flex min-w-0 flex-1 flex-col">
              <span class="font-semibold text-fg">An inset, picked</span>
              <span class="text-[14.5px] text-fg-2">Stays for the picked one of a group</span>
            </span>
          </Inset>
          <div class="flex flex-wrap gap-5">
            <StateMark>In force</StateMark>
            <StateMark mark="wait">Sent</StateMark>
            <StateMark mark="warn">Ends in 30 days</StateMark>
            <StateMark mark="off">Ended</StateMark>
          </div>
        </Card>

        <Card>
          <SectionLabel>Choosing</SectionLabel>
          <div class="grid gap-x-8 gap-y-4 sm:grid-cols-2">
            <div class="flex flex-col">
              <Switch label="Show my agreement seals on my profile" note="Off to begin with" on={seals.value} onFlip$={(on) => (seals.value = on)} data-testid="style-switch" />
              <Switch label="Hide the Vault from screen captures" on={captures.value} onFlip$={(on) => (captures.value = on)} />
            </div>
            <Choice
              label="How do you want to start?"
              shown
              value={start.value}
              onPick$={(value) => (start.value = value)}
              data-testid="style-choice"
              choices={[
                { value: "blank", label: "Blank", note: "Write it yourself" },
                { value: "lease", label: "Lease", note: "Rent, dates, deposit" },
                { value: "own", label: "Your own document", note: "A PDF or text file" },
              ]}
            />
          </div>
          <span class="text-[13px] text-fg-2">A switch acts at once. Four choices or fewer are shown, never hidden in a drop-down.</span>
        </Card>

        <Card>
          <SectionLabel>Drop-downs</SectionLabel>
          <div class="grid gap-x-8 gap-y-4 sm:grid-cols-2">
            <DropDown label="License" value={license.value} choices={LICENSES} onPick$={(value) => (license.value = value)} data-testid="style-drop" />
            <DropDown label="What can they do?" value={role.value} choices={ROLES} placeholder="Pick a role" onPick$={(value) => (role.value = value)} data-testid="style-drop-roles" />
            <DropDown label="Whose is it?" value={team.value} choices={TEAMS} help="More than eight gets a search field." onPick$={(value) => (team.value = value)} data-testid="style-drop-search" />
            <DateField label="Ends" value={ends.value} onPick$={(value) => (ends.value = value)} data-testid="style-date" />
          </div>
          <div class="flex flex-wrap items-center gap-3">
            <DropDown shape="pill" label="Team" value={inRow.value} choices={TEAMS} placeholder="Teams" onPick$={(value) => (inRow.value = value)} data-testid="style-drop-pill" />
            <span class="text-[13px] text-fg-2">In a row of names it is a pill; picked, it takes the ring.</span>
          </div>
        </Card>

        <Card>
          <SectionLabel>Nothing yet, and on its way</SectionLabel>
          <div class="grid gap-x-8 gap-y-4 sm:grid-cols-2">
            <Empty title="No agreements yet">
              <Picture id="did:flowsta:example-empty" size={64} label="" />
              <span q:slot="note">Write one, or start from a lease or your own document.</span>
              <Button q:slot="actions" kind="primary">
                Start an agreement
              </Button>
            </Empty>
            <Skeleton lines={5} class="self-center" />
          </div>
        </Card>

        <Card>
          <SectionLabel>Dialog</SectionLabel>
          <div class="flex flex-wrap items-center gap-3">
            <Button onClick$={() => (dialog.value = "signin")}>Show a request</Button>
            <span class="text-[13px] text-fg-2">One at a time, never stacked. Answered yes or no; a click outside does nothing.</span>
          </div>
        </Card>
        {dialog.value === "signin" && (
          <SignInRequest
            request={{
              id: "req-example",
              app_name: "ProofPoll",
              origin: "https://proofpoll.com",
              reason: "Sign in to vote",
              share_email: null,
              known_name: "ProofPoll",
              can_remember: true,
            }}
            usedElsewhere
            stays={remember}
            remember={remember}
            email={null}
            onEmail$={$(async (to: string) => ({ done: "sent" as const, to }))}
            onAnswer$={close}
          />
        )}
        {dialog.value === "link" && (
          <LinkRequest
            request={{
              id: "req-example",
              app_name: "ProofPoll",
              origin: "https://proofpoll.com",
              organization_name: "Flowsta",
              scopes: ["openid", "did", "public_key", "email", "holochain"],
              description: "Polls where every vote is signed by the person who cast it.",
              logo_url: null,
              replacing_existing: false,
              origin_registered: null,
              already_linked_from: "proofpoll://app",
            }}
            usedElsewhere
            email="sam@example.com"
            onAnswer$={close}
          />
        )}
        {dialog.value === "cell-op" && (
          <CellOpRequest
            request={{ id: "req-example", op: "revoke", origin: "https://flowsta.com", detail: "Signed the wrong draft" }}
            onAnswer$={close}
          />
        )}
        {dialog.value === "profile" && (
          <ProfileUpdateRequest
            request={{ id: "req-example", origin: "https://flowsta.com", display_name: "Sam Rivera", picture_changed: true }}
            onAnswer$={close}
          />
        )}
        {dialog.value === "document-sign" && (
          <DocumentSignRequest
            request={{
              id: "req-example",
              app_name: "Flowsta",
              file_hash: "9f2c4a7be01d55aa3c0e7718b6d2f4a19f2c4a7be01d55aa3c0e7718b6d2f4a1",
              label: "Freelance web design agreement.pdf",
              origin: "https://flowsta.com",
              commit: true,
              quota_remaining: 2,
            }}
            onAnswer$={close}
          />
        )}
        {dialog.value === "raw-sign" && (
          <RawSignRequest
            request={{ id: "req-example", app_name: "Your Own AI", origin: "yoai://app", sign_type: "raw", payload_bytes: 512 }}
            onAnswer$={close}
          />
        )}
        {dialog.value === "node-manifest" && (
          <NodeManifestRequest
            request={{
              id: "req-example",
              app_name: "Node release tool",
              origin: null,
              summary: {
                channel: "stable",
                sequence: 12,
                issued_at: "2026-12-05T03:00:00Z",
                generations: [
                  { id: "hc-0.7", state: "serving", holochain: "0.7.1", image_digest: "sha256:" + "a1b2c3d4".repeat(8), dnas: ["identity v1.7", "sign-it v1.6"] },
                  { id: "hc-0.6", state: "draining", holochain: "0.6.1", image_digest: "sha256:" + "e5f60718".repeat(8), dnas: ["identity v1.5"] },
                ],
                agent_digest: "sha256:" + "0f1e2d3c".repeat(8),
                advisories: [{ id: "a1", severity: "security", action: "update", text: "Update the node agent before December 20." }],
                statement: "flowsta-node-manifest:v1:stable:12:" + "9c".repeat(32),
              },
            }}
            onAnswer$={close}
          />
        )}
        {dialog.value === "release-manifest" && (
          <ReleaseManifestRequest
            request={{
              id: "req-example",
              app_name: "Release tool",
              origin: null,
              summary: {
                kind: "release",
                app: "com.flowsta.vault",
                channel: "beta",
                sequence: 3,
                issued_at: "2026-12-05T03:00:00Z",
                version: "2.0.0-beta.1",
                from_version: "1.8.0",
                notes_url: "https://flowsta.com/vault/releases",
                lines: ["0.6", "0.7"],
                changes_line: true,
                rollout_percent: 100,
                files: [
                  { platform: "darwin-aarch64", kind: "app-tarball", name: "Flowsta.Vault_aarch64.app.tar.gz", size: 123400000, sha256: "a".repeat(64) },
                  { platform: "windows-x86_64", kind: "nsis", name: "Flowsta.Vault_2.0.0-beta.1_x64-setup.exe", size: 65400000, sha256: "b".repeat(64) },
                  { platform: "linux-x86_64", kind: "appimage", name: "Flowsta.Vault_2.0.0-beta.1_amd64.AppImage", size: 98700000, sha256: "c".repeat(64) },
                ],
                kit: [{ line: "0.7", target: "x86_64-pc-windows-msvc", sidecar: "vault-holochain-07", sha256: "d".repeat(64) }],
                parts: [{ name: "projects-helper", target: "linux-x86_64", version: "0.4.3", size: 73000000, sha256: "e".repeat(64) }],
                statement: "flowsta-release-manifest:v1:com.flowsta.vault:beta:3:" + "7b".repeat(32),
              },
            }}
            read={releaseRead}
            onAnswer$={close}
          />
        )}

        <Card>
          <SectionLabel>Fields</SectionLabel>
          <div class="grid gap-3.5 sm:grid-cols-2">
            <Field label="Name" value="Sam Rivera" autocomplete="name" />
            <Field label="Password" type="password" autocomplete="current-password" />
            <Field label="Word 11" value="lantern" mono />
            <Field label="Email" type="email" placeholder="you@example.com" disabled />
            <Field label="Username" value="sam" help="Letters and numbers, 3 to 20." />
            <Field label="Username" value="sam rivera" error="A username has no spaces." />
          </div>
          <div class="h-2.5 overflow-hidden rounded-full bg-track" role="img" aria-label="1 of 2 signatures used this month">
            <div class="v-bar h-2.5 w-1/2 rounded-full" />
          </div>
          <span class="text-[13px] text-fg-2">
            1 of 2 signatures used this month · <a class="font-bold text-link underline hover:text-link-hover" href="#upgrade">Upgrade</a>
          </span>
        </Card>
      </div>
    </div>
  );
});
