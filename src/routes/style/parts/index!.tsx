/**
 * The shared parts the pages are built from, each with example values, for
 * the people building them: /style/parts/?theme=light. Development builds
 * only, like the style guide beside it. The contact card is not here: it
 * reads from the Vault as it draws.
 */
import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { GlassButton } from "~/components/common/GlassButton";
import { PasswordField } from "~/components/common/PasswordField";
import Callout from "~/components/dashboard/Callout";
import { IdentityCard } from "~/components/dashboard/IdentityCard";
import { StatCard } from "~/components/dashboard/StatCard";
import { MessageStack } from "~/components/shell/MessageStack";
import { LoadingSignatures } from "~/components/sign-it/LoadingSignatures";
import { Card, SectionLabel } from "~/components/ui/Card";
import { CopyButton } from "~/components/ui/CopyButton";
import { PillButton } from "~/components/ui/PillButton";
import { ActivityRow } from "~/components/vault/ActivityRow";
import { PasswordStrength } from "~/components/vault/PasswordStrength";
import { ScopeChips } from "~/components/vault/ScopeChips";
import type { FeedItem } from "~/lib/activity";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";

const ROWS: FeedItem[] = [
  { key: "a", icon: "signature", timestamp: 0, text: "You signed ", strong: "Lease 2027.pdf", detail: "Signatures" },
  { key: "b", icon: "signin", timestamp: 0, text: "Signed in to ", strong: "ProofPoll", detail: "proofpoll.app" },
  { key: "c", icon: "backup", timestamp: 0, text: "Backup saved", detail: "3 files" },
  { key: "d", icon: "link", timestamp: 0, text: "Linked ", strong: "Your Own AI", detail: "desktop app" },
  { key: "e", icon: "password", timestamp: 0, text: "Password changed", device: "Laptop" },
  { key: "f", icon: "device", timestamp: 0, text: "Added a device: ", strong: "Phone" },
];

export default component$(() => {
  const weak = useSignal("abc");
  const strong = useSignal("correct horse battery staple 42");
  const updatedFrom = useSignal<{ version: string; to: string; notes_url: string } | null>({ version: "1.8.0", to: "2.0.0", notes_url: "https://example.com" });
  const updateReady = useSignal<{ version: string; notes_url: string; changes_line: boolean; asks_password: boolean } | null>({ version: "2.0.1", notes_url: "", changes_line: false, asks_password: false });
  const updateStage = useSignal<"password" | "installing" | "restarting" | "failed" | null>("failed");
  const autoApproved = useSignal<string | null>("ProofPoll");
  const relayFlash = useSignal(true);
  const opActivity = useSignal<any | null>({ stage: "working", title: "Signing a file", label: "Lease 2027.pdf", origin: "https://proofpoll.app" });
  const opRecent = useSignal<any[]>([
    { stage: "ok", title: "Signed in", origin: "https://proofpoll.app" },
    { stage: "failed", title: "Backup", label: "notes.txt", origin: "yourownai.net" },
    { stage: "denied", title: "Share email", origin: "example.com" },
  ]);
  const opRecentOpen = useSignal(true);
  const setWeak = $((v: string) => {
    weak.value = v;
  });
  const setStrong = $((v: string) => {
    strong.value = v;
  });
  const nothing = $(() => {});
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    const params = new URLSearchParams(location.search);
    document.documentElement.dataset.theme = params.get("theme") === "light" ? "light" : "dark";
  });
  if (!SHOWN) {
    return <p class="p-8 text-fg">This page is part of the development build only.</p>;
  }
  return (
    <div class="v-page min-h-screen">
      <div class="flex max-w-[900px] flex-col gap-5 p-8">
        <h1 class="text-[32px] font-extrabold leading-tight text-fg">Shared parts</h1>

        <Card>
          <SectionLabel>GlassButton</SectionLabel>
          <div class="flex flex-wrap gap-3">
            <GlassButton variant="primary">Primary</GlassButton>
            <GlassButton variant="secondary">Secondary</GlassButton>
            <GlassButton variant="success">Success</GlassButton>
            <GlassButton variant="warning">Warning</GlassButton>
            <GlassButton variant="danger">Danger</GlassButton>
            <GlassButton variant="info">Info</GlassButton>
            <GlassButton variant="primary" disabled>
              Disabled
            </GlassButton>
          </div>
          <SectionLabel>PillButton and CopyButton</SectionLabel>
          <div class="flex flex-wrap items-center gap-3">
            <PillButton variant="primary">Primary</PillButton>
            <PillButton variant="secondary">Secondary</PillButton>
            <PillButton variant="secondary" accent="amber">Amber</PillButton>
            <PillButton variant="secondary" accent="sky">Sky</PillButton>
            <PillButton variant="secondary" accent="green">Green</PillButton>
            <PillButton variant="secondary" accent="red">Red</PillButton>
            <PillButton variant="danger">Danger</PillButton>
            <PillButton variant="secondary" disabled>Disabled</PillButton>
            <CopyButton text="example" />
            <CopyButton text="example" label="Copy link" />
          </div>
        </Card>

        <Callout intent="info" title="A new version is ready" actionLabel="Update" onAction$={nothing} dismissLabel="Later" onDismiss$={nothing}>
          Flowsta Vault 2.0.1 takes about a minute to install.
        </Callout>
        <Callout intent="success" title="Backup saved" dismissible onDismiss$={nothing}>
          Your recovery file is up to date.
        </Callout>
        <Callout intent="warning" title="Save your recovery phrase" actionLabel="Show it" onAction$={nothing}>
          Without it, a lost password cannot be reset.
        </Callout>
        <Callout intent="danger" title="Could not reach the network">
          The Vault will keep trying.
        </Callout>
        <Callout intent="premium" title="More identities" actionLabel="See plans" onAction$={nothing}>
          Your plan holds two identities.
        </Callout>

        <div class="grid grid-cols-2 gap-5">
          <StatCard label="Linked apps" value="4" subtitle="2 used this week" />
          <StatCard label="Signatures" value="27" />
        </div>
        <IdentityCard
          agentPubKey="uhCAkExfGdNq8BKJ07due4XwN7yKmQXKnkALCiB2kXdzOWvYHA2tC"
          did="did:flowsta:uhCAkExfGdNq8BKJ07due4XwN7yKmQXKnkALCiB2kXdzOWvYHA2tC"
        />

        <Card>
          <SectionLabel>Password field and strength</SectionLabel>
          <div class="flex max-w-[420px] flex-col gap-3">
            <PasswordField value={weak.value} onInput$={setWeak} placeholder="Password" variant="amber" />
            <PasswordStrength password={weak.value} />
            <PasswordField value={strong.value} onInput$={setStrong} placeholder="Password" variant="blue" />
            <PasswordStrength password={strong.value} />
            <PasswordField value="" onInput$={nothing} placeholder="Empty, with its hint text" />
          </div>
          <SectionLabel>What an app can see</SectionLabel>
          <ScopeChips scopes={["openid", "profile", "email"]} emailShared onStopSharing$={nothing} />
          <ScopeChips scopes={["openid", "profile"]} />
          <SectionLabel>Activity rows</SectionLabel>
          <div class="flex flex-col gap-3.5">
            {ROWS.map((item) => (
              <ActivityRow key={item.key} item={item} when="2:14 PM" />
            ))}
          </div>
          <SectionLabel>Loading signatures</SectionLabel>
          <LoadingSignatures />
        </Card>
      </div>
      <MessageStack
        updatedFrom={updatedFrom}
        updateReady={updateReady}
        updateStage={updateStage}
        autoApprovedNotice={autoApproved}
        relayApprovedFlash={relayFlash}
        opActivity={opActivity}
        opRecent={opRecent}
        opRecentOpen={opRecentOpen}
      />
    </div>
  );
});
