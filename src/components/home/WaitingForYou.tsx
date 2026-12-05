/**
 * "Waiting for you" on the Overview: the requests the Vault is holding for
 * the person's answer, one row each. It only says what waits; the answer is
 * given in the request's own dialog. With nothing waiting it draws nothing.
 *
 * Read on mount and again whenever the Vault says the list changed.
 */
import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { StateMark } from "~/components/ui/StateMark";

export interface RequestView {
  id: string;
  kind: string;
  who: string;
  origin: string | null;
  summary: unknown;
  created_ms: number;
  state: string;
  kept: boolean;
  live: boolean;
}

/** What each kind of request asks, in plain words. */
const ASKS: Record<string, string> = {
  "sign-in": "wants to sign you in",
  link: "wants to connect",
  "document-sign": "asks you to sign a file",
  "profile-update": "wants to change your profile",
  "cell-op": "asks to change a signature",
  "raw-sign": "asks you to sign",
  manifest: "asks you to sign a release or a server manifest",
  "relay-sign-in": "a sign-in on another device",
};

export const WaitingForYou = component$(() => {
  const requests = useSignal<RequestView[]>([]);

  const load = $(async () => {
    try {
      requests.value = await invoke<RequestView[]>("get_requests");
    } catch {
      // The Vault is locked or not ready: nothing to show, and the next
      // change reads again.
      requests.value = [];
    }
  });

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    let gone = false;
    let stop: (() => void) | undefined;
    load();
    listen("requests-changed", () => load())
      .then((un) => {
        if (gone) un();
        else stop = un;
      })
      .catch(() => {});
    cleanup(() => {
      gone = true;
      stop?.();
    });
  });

  if (requests.value.length === 0) return null;

  return (
    <Card class="mb-6" data-testid="waiting-for-you">
      <SectionLabel>Waiting for you</SectionLabel>
      {requests.value.map((r) => (
        <Inset key={r.id} class="flex items-center justify-between gap-3" data-testid="waiting-row">
          <div class="min-w-0 flex-1">
            <p class="truncate text-base font-bold text-fg">{r.who}</p>
            {ASKS[r.kind] && <p class="text-sm text-fg-2">{ASKS[r.kind]}</p>}
          </div>
          <StateMark mark="wait" />
        </Inset>
      ))}
    </Card>
  );
});
