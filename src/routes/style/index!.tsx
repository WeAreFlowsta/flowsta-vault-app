/**
 * The Vault 2.0 style guide: every shared part, in both themes, on one page.
 * A page for the people building the Vault, not for the people using it: it
 * shows only in `npm run dev`, or in a build made with VITE_STYLE_GUIDE=1.
 * The "!" in the file name keeps the app's layout (menu, lock screen) off it.
 */
import { component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { Dialog } from "~/components/ui/Dialog";
import { Field } from "~/components/ui/Field";
import { Seal } from "~/components/ui/Seal";
import { StateMark } from "~/components/ui/StateMark";
import { Tabs } from "~/components/ui/Tabs";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";

export default component$(() => {
  const theme = useSignal<"dark" | "light">("dark");
  const tab = useSignal(1);
  const dialogOpen = useSignal(false);

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track }) => {
    track(() => theme.value);
    const asked = new URLSearchParams(location.search).get("theme");
    if (asked === "light" && theme.value === "dark" && !document.documentElement.dataset.themeSet) {
      theme.value = "light";
    }
    document.documentElement.dataset.themeSet = "1";
    document.documentElement.dataset.theme = theme.value;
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
          <SectionLabel>The seal</SectionLabel>
          <div class="flex flex-wrap items-center gap-6">
            <Seal id="did:flowsta:uhCAkExfGdNq8BKJ07due4XwN7yKmQXKnkALCiB2kXdzOWvYHA2tC" size={132} devices={2} label="Sam Rivera, two devices in sync" />
            <Seal id="did:flowsta:uhCAkExfGdNq8BKJ07due4XwN7yKmQXKnkALCiB2kXdzOWvYHA2tC" size={132} locked label="Sam Rivera, locked" />
            {["a", "b", "c", "d", "e", "f", "g", "h"].map((k) => (
              <Seal key={k} id={`did:flowsta:example-${k}`} size={56} devices={1} label={`Example identity ${k}`} />
            ))}
            <Seal id="did:flowsta:example-a" size={30} label="Example identity a, small" />
          </div>
          <span class="text-[13px] text-fg-2">
            Drawn from the permanent ID by the rule in src/lib/seal.ts: the same ID gives the same seal everywhere. A padlock when locked; a green dot for each device in sync.
          </span>
        </Card>

        <Card>
          <SectionLabel>Buttons</SectionLabel>
          <div class="flex flex-wrap items-center gap-2">
            <Button kind="quiet">Learn more</Button>
            <Button>Cancel</Button>
            <Button kind="primary">Sign</Button>
            <Button kind="primary" size={48}>
              Unlock
            </Button>
            <Button disabled>Not now</Button>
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
          <Inset selected class="flex flex-wrap items-center gap-3.5">
            <span class="flex min-w-0 flex-1 flex-col gap-0.5">
              <span class="text-[17px] font-extrabold text-fg">Sam's desktop</span>
              <span class="text-[13px] text-fg-2">Linux · added Nov 21 · the chosen row of a group</span>
            </span>
            <StateMark>In sync</StateMark>
          </Inset>
          <Inset class="flex flex-wrap items-center gap-3.5">
            <span class="flex min-w-0 flex-1 flex-col gap-0.5">
              <span class="text-[17px] font-extrabold text-fg">Freelance web design</span>
              <span class="text-[13px] text-fg-2">Agreement from Dana Okafor · open until January 4</span>
            </span>
            <StateMark mark="wait">Waiting for you</StateMark>
            <Button kind="primary">Read</Button>
          </Inset>
          <div class="flex flex-wrap gap-5">
            <StateMark>In force</StateMark>
            <StateMark mark="wait">Sent</StateMark>
            <StateMark mark="warn">Ends in 30 days</StateMark>
            <StateMark mark="off">Ended</StateMark>
          </div>
        </Card>

        <Card>
          <SectionLabel>Dialog</SectionLabel>
          <div class="flex flex-wrap items-center gap-3">
            <Button onClick$={() => (dialogOpen.value = true)}>Show a request</Button>
            <span class="text-[13px] text-fg-2">One at a time, never stacked. Answered yes or no; a click outside does nothing.</span>
          </div>
        </Card>
        {dialogOpen.value && (
          <Dialog title="Sign in to ProofPoll?" from="ProofPoll · proofpoll.com">
            <div q:slot="mark" class="contents">
              <Seal id="did:flowsta:example-c" size={48} label="Your identity" />
            </div>
            <Inset class="flex flex-col gap-1">
              <span class="text-xs font-bold uppercase tracking-[0.12em] text-label">Shared</span>
              <span class="text-[15px] text-fg">Your permanent ID and public key</span>
            </Inset>
            <span class="text-[13px] text-fg-2">Your private key never leaves your Vault.</span>
            <div q:slot="actions" class="contents">
              <Button onClick$={() => (dialogOpen.value = false)}>Deny</Button>
              <Button kind="primary" onClick$={() => (dialogOpen.value = false)}>
                Allow
              </Button>
            </div>
          </Dialog>
        )}

        <Card>
          <SectionLabel>Fields</SectionLabel>
          <div class="grid gap-3.5 sm:grid-cols-2">
            <Field label="Name" value="Sam Rivera" autocomplete="name" />
            <Field label="Password" type="password" autocomplete="current-password" />
            <Field label="Word 11" value="lantern" mono />
            <Field label="Email" type="email" placeholder="you@example.com" disabled />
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
