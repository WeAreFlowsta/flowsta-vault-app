/**
 * Invites the person opened from an email and that have not arrived yet.
 * The invite itself comes from the sender's Vault, so there is a wait
 * until theirs is next open. With nothing on its way it draws nothing.
 */
import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Card, SectionLabel } from "~/components/ui/Card";
import { Row, RowNote, Rows, RowTitle } from "~/components/ui/Row";
import { StateMark } from "~/components/ui/StateMark";

export interface InvitesWaiting {
  held: number;
  /** `closed`: it no longer stands, so nothing will arrive. */
  waiting: { kind: string; name: string; closed: boolean }[];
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
    <Card class="!gap-2 !px-3.5 !pb-3 !pt-[22px]" data-testid="invites-on-the-way">
      <SectionLabel class="mx-3.5">{waiting.length > 0 && waiting.every((w) => w.closed) ? "Invites" : "Invites on their way"}</SectionLabel>
      <Rows>
        {held > 0 && waiting.length === 0 && (
          <Row>
            <RowNote>Opening your invite...</RowNote>
            <span q:slot="end"><StateMark mark="wait" /></span>
          </Row>
        )}
        {waiting.map((w, i) => (
          <Row key={`${w.kind}-${w.name}-${i}`} data-testid="invite-on-the-way">
            <RowTitle>{w.name || (w.kind === "team" ? "A team" : "An agreement")}</RowTitle>
            <RowNote>
              {w.kind === "team" ? "Team invite. " : "Agreement to sign. "}
              {w.closed
                ? "It no longer works: it was taken back, declined or ran out. Ask the sender for a new one."
                : "It arrives when the sender next opens their Vault. Nothing for you to do."}
            </RowNote>
            {!w.closed && <span q:slot="end"><StateMark mark="wait" /></span>}
          </Row>
        ))}
      </Rows>
    </Card>
  );
});
