/**
 * "Waiting for you" on Home: everything that needs the person, in one list.
 * Requests from programs and sites, agreements to sign, team invites, and
 * changes to a team's agreement. A press goes to the thing itself; the
 * answer is given there. The rules are in ~/lib/home.
 *
 * Read on mount, whenever the Vault says its requests changed, when the
 * window is looked at again, and every half minute (an agreement or an
 * invite arrives from the network with no event of its own).
 */
import { $, component$, useSignal, useVisibleTask$, type Signal } from "@builder.io/qwik";
import { useNavigate } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Card, SectionLabel } from "~/components/ui/Card";
import { Picture } from "~/components/ui/Picture";
import { Row, RowNote, Rows, RowTitle } from "~/components/ui/Row";
import { OPEN_AGREEMENT, type AgreementRow, type KnownPerson } from "~/lib/agreements";
import { waitingRows, type RequestRow, type WaitingRow } from "~/lib/home";
import type { Team, TeamInvite } from "~/lib/teams";

/** The rows, kept current. Empty until the first read and while the Vault is locked. */
export function useWaitingRows(): Signal<WaitingRow[]> {
  const rows = useSignal<WaitingRow[]>([]);

  const load = $(async () => {
    const none = <T,>(): T[] => [];
    const [requests, agreements, invites, teams, known] = await Promise.all([
      invoke<RequestRow[]>("get_requests").catch(none<RequestRow>),
      invoke<AgreementRow[]>("agreements_list").catch(none<AgreementRow>),
      invoke<TeamInvite[]>("team_invites_list").catch(none<TeamInvite>),
      invoke<Team[]>("teams_list").catch(none<Team>),
      invoke<KnownPerson[]>("people_known").catch(none<KnownPerson>),
    ]);
    const next = waitingRows({ requests, agreements, invites, teams, known });
    // The same rows again leave the list alone: nothing flickers every half minute.
    if (JSON.stringify(next) !== JSON.stringify(rows.value)) rows.value = next;
  });

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    let gone = false;
    let stop: (() => void) | undefined;
    load();
    const again = setInterval(load, 30_000);
    const looked = () => load();
    window.addEventListener("focus", looked);
    listen("requests-changed", () => load())
      .then((un) => {
        if (gone) un();
        else stop = un;
      })
      .catch(() => {});
    cleanup(() => {
      gone = true;
      clearInterval(again);
      window.removeEventListener("focus", looked);
      stop?.();
    });
  });

  return rows;
}

export const WaitingList = component$<{ rows: WaitingRow[]; class?: string }>(({ rows, class: extra = "" }) => {
  const nav = useNavigate();
  return (
    <Card class={`!gap-2 !px-3.5 !pb-3 !pt-[22px] ${extra}`} data-testid="waiting-for-you">
      <SectionLabel class="mx-3.5">Waiting for you</SectionLabel>
      <Rows>
        {rows.map((row) => (
          <Row
            key={row.key}
            data-testid="waiting-row"
            onClick$={async () => {
              if (row.to.kind === "request") {
                await invoke("show_requests_waiting").catch(() => {});
              } else if (row.to.kind === "agreement") {
                try { sessionStorage.setItem(OPEN_AGREEMENT, row.to.key); } catch { /* no storage: the list opens */ }
                await nav("/agreements/");
              } else {
                await nav("/teams/");
              }
            }}
          >
            <span q:slot="lead" class="flex h-11 w-11 shrink-0 items-center justify-center">
              {row.picture ? (
                <Picture id={row.picture} size={44} label="" />
              ) : (
                <span class="flex h-11 w-11 items-center justify-center rounded-full bg-inset text-fg-2">
                  <svg aria-hidden="true" width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                    <rect x="4" y="4" width="16" height="16" rx="4" />
                    <path d="M9 12h6M12 9v6" />
                  </svg>
                </span>
              )}
            </span>
            <RowTitle>{row.title}</RowTitle>
            <RowNote>{row.line}</RowNote>
            <span q:slot="end" class="v-btn flex h-9 shrink-0 items-center rounded-full px-4 text-[14.5px] font-semibold">
              {row.button}
            </span>
          </Row>
        ))}
      </Rows>
    </Card>
  );
});
