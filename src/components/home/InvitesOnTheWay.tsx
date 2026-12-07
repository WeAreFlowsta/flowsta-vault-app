/**
 * Invites the person opened from an email and that have not arrived yet.
 * The invite itself comes from the sender's Vault, so there is a wait
 * until theirs is next open. With nothing on its way it draws nothing.
 */
import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { StateMark } from "~/components/ui/StateMark";

export interface InvitesWaiting {
  held: number;
  waiting: { kind: string; name: string }[];
}

export const InvitesOnTheWay = component$(() => {
  const invites = useSignal<InvitesWaiting>({ held: 0, waiting: [] });

  const load = $(async () => {
    try {
      invites.value = await invoke<InvitesWaiting>("invites_waiting");
    } catch {
      invites.value = { held: 0, waiting: [] };
    }
  });

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    let gone = false;
    let stop: (() => void) | undefined;
    load();
    const again = setInterval(load, 60_000);
    listen("invite-link-received", () => load())
      .then((un) => {
        if (gone) un();
        else stop = un;
      })
      .catch(() => {});
    cleanup(() => {
      gone = true;
      clearInterval(again);
      stop?.();
    });
  });

  const { held, waiting } = invites.value;
  if (held === 0 && waiting.length === 0) return null;

  return (
    <Card class="mb-6" data-testid="invites-on-the-way">
      <SectionLabel>Invites on their way</SectionLabel>
      {held > 0 && waiting.length === 0 && (
        <Inset class="flex items-center justify-between gap-3">
          <p class="text-sm text-fg-2">Opening your invite...</p>
          <StateMark mark="wait" />
        </Inset>
      )}
      {waiting.map((w, i) => (
        <Inset key={`${w.kind}-${w.name}-${i}`} class="flex items-center justify-between gap-3" data-testid="invite-on-the-way">
          <div class="min-w-0 flex-1">
            <p class="truncate text-base font-bold text-fg">{w.name || (w.kind === "team" ? "A team" : "An agreement")}</p>
            <p class="text-sm text-fg-2">
              {w.kind === "team" ? "Team invite. " : "Agreement to sign. "}
              It arrives when the sender next opens their Vault. Nothing for you to do.
            </p>
          </div>
          <StateMark mark="wait" />
        </Inset>
      ))}
    </Card>
  );
});
