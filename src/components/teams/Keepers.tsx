import { PersonField } from "~/components/ui/PersonField";
import { StillWorking } from "~/components/ui/StillWorking";
import { identityOf } from "~/lib/builder";
import {
  $,
  component$,
  useSignal,
  useVisibleTask$,
  type QRL,
} from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { type KnownPerson, type Person } from "~/lib/agreements";
import { keeperLine, keptLine, nameOf, type Kept } from "~/lib/teams";

/**
 * The computers that keep copies for a team: they store the team's work
 * and pass it on, and are never given the team's key. Whoever may add
 * members adds one; whoever added it can send it the team's home again.
 */
export const TeamKeepers = component$<{
  team: string;
  me: string;
  known: KnownPerson[];
  keepers: { did: string; added_by: string | null }[];
  canAdd: boolean;
  canRemove: boolean;
  onChanged$: QRL<(title: string, line: string) => void>;
  onRemove$: QRL<(did: string, who: string) => void>;
}>(({ team, me, known, keepers, canAdd, canRemove, onChanged$, onRemove$ }) => {
  const adding = useSignal(false);
  const typed = useSignal("");
  const busy = useSignal(false);
  const failed = useSignal<string | null>(null);

  const add = $(async () => {
    // An identity is taken with or without "did:flowsta:" in front.
    const who = identityOf(typed.value) ?? typed.value.trim();
    if (busy.value || !who) return;
    busy.value = true;
    failed.value = null;
    try {
      const pasted = who.startsWith("did:");
      const found = await invoke<Person | null>("find_person", { who }).catch(
        (e) => {
          if (pasted) return null;
          throw e;
        },
      );
      if (found?.is_me)
        throw "That is you. Your own devices already keep this team's work.";
      if (!found && !pasted)
        throw `Nobody has the username ${who.replace(/^@/, "")}.`;
      await invoke("team_add_keeper", { team, who: found?.did ?? who });
      void invoke("agreements_deliver_now").catch(() => {});
      adding.value = false;
      typed.value = "";
      await onChanged$(
        "Device added",
        "It keeps copies once its own Vault says yes.",
      );
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });

  const again = $(async (did: string) => {
    if (busy.value) return;
    busy.value = true;
    failed.value = null;
    try {
      await invoke("team_keeper_send_again", { team, who: did });
      void invoke("agreements_deliver_now").catch(() => {});
      await onChanged$("Sent again", "Its Vault asks its person once more.");
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });

  if (keepers.length === 0 && !canAdd) return null;
  return (
    <div class="flex flex-col gap-2.5" data-testid="team-keepers">
      <StillWorking when={busy.value} />
      {failed.value && (
        <Alert tone="warn" title="Not done" data-testid="team-keeper-failed">
          {failed.value}
        </Alert>
      )}
      {keepers.map((keeper) => {
        const who = nameOf(keeper.did, me, known);
        return (
          <Inset key={keeper.did} data-testid="team-keeper">
            <div class="flex flex-wrap items-center justify-between gap-4">
              <div class="flex min-w-0 flex-col gap-0.5">
                <span class="truncate text-[15px] font-bold text-fg">
                  {who}
                </span>
                <span class="text-[13px] text-fg-2">
                  {keeperLine(keeper.added_by, me, known)}
                </span>
              </div>
              <div class="flex flex-wrap items-center gap-2.5">
                {keeper.added_by === me && (
                  <Button
                    kind="quiet"
                    disabled={busy.value}
                    data-testid="team-keeper-again"
                    onClick$={() => again(keeper.did)}
                  >
                    Send again
                  </Button>
                )}
                {canRemove && (
                  <Button
                    kind="quiet"
                    disabled={busy.value}
                    data-testid="team-keeper-remove"
                    onClick$={() => onRemove$(keeper.did, who)}
                  >
                    Remove
                  </Button>
                )}
              </div>
            </div>
          </Inset>
        );
      })}
      {adding.value ? (
        <div class="flex flex-col gap-3.5" data-testid="team-keeper-add">
          <span class="text-[13px] text-fg-2">
            A device that is always on can keep this team's work, so members
            find it when the others are offline. It is never given the team's
            key, so it reads none of it.
          </span>
          <PersonField
            label="The Flowsta username or DID its Vault runs as"
            value={typed.value}
            placeholder="@username"
            mine="That is you. Your own devices already keep this team's work."
            onInput$={(v) => (typed.value = v)}
            data-testid="team-keeper-who"
          />
          <div class="flex flex-wrap justify-end gap-2.5">
            <Button
              kind="secondary"
              disabled={busy.value}
              data-testid="team-keeper-cancel"
              onClick$={() => ((adding.value = false), (failed.value = null))}
            >
              Cancel
            </Button>
            <Button
              kind="primary"
              disabled={busy.value}
              data-testid="team-keeper-send"
              onClick$={add}
            >
              {busy.value ? "Adding…" : "Add the device"}
            </Button>
          </div>
        </div>
      ) : (
        canAdd && (
          <div class="flex justify-end">
            <Button
              kind="quiet"
              data-testid="team-keeper-open"
              onClick$={() => (adding.value = true)}
            >
              Add a device that keeps copies
            </Button>
          </div>
        )
      )}
    </div>
  );
});

/**
 * What this computer keeps for teams its person is not in: each ask with
 * who asks, and what is kept after a yes. Nothing shows while there is
 * nothing.
 */
export const KeptHere = component$<{ me: string; known: KnownPerson[] }>(
  ({ me, known }) => {
    const kept = useSignal<Kept[]>([]);
    const busy = useSignal(false);
    const failed = useSignal<string | null>(null);

    const load = $(async () => {
      kept.value = await invoke<Kept[]>("team_kept").catch(() => []);
    });
    const answer = $(async (one: Kept, yes: boolean) => {
      if (busy.value) return;
      busy.value = true;
      failed.value = null;
      try {
        await invoke("team_keep_answer", { team: one.team, by: one.by, yes });
        void invoke("agreements_deliver_now").catch(() => {});
        await load();
      } catch (e) {
        failed.value = String(e);
      }
      busy.value = false;
    });

    // eslint-disable-next-line qwik/no-use-visible-task
    useVisibleTask$(async () => {
      await load();
    });

    return (
      <div data-testid="kept-here-wrap" window:onFocus$={load}>
        {kept.value.length > 0 && (
          <Card data-testid="kept-here">
            <SectionLabel>This device keeps copies</SectionLabel>
            {failed.value && (
              <Alert tone="warn" title="Not done">
                {failed.value}
              </Alert>
            )}
            <div class="flex flex-col gap-2.5">
              {kept.value.map((one) => (
                <Inset key={`${one.team}:${one.by}`} data-testid="kept-one">
                  <div class="flex flex-wrap items-center justify-between gap-4">
                    <span class="min-w-0 flex-1 text-sm text-fg">
                      {keptLine(one, me, known)}
                    </span>
                    <div class="flex flex-wrap items-center gap-2.5">
                      {one.agreed ? (
                        <Button
                          kind="quiet"
                          disabled={busy.value}
                          data-testid="kept-stop"
                          onClick$={() => answer(one, false)}
                        >
                          Stop
                        </Button>
                      ) : (
                        <>
                          <Button
                            kind="secondary"
                            disabled={busy.value}
                            data-testid="kept-no"
                            onClick$={() => answer(one, false)}
                          >
                            Not now
                          </Button>
                          <Button
                            kind="primary"
                            disabled={busy.value}
                            data-testid="kept-yes"
                            onClick$={() => answer(one, true)}
                          >
                            Keep copies
                          </Button>
                        </>
                      )}
                    </div>
                  </div>
                </Inset>
              ))}
            </div>
          </Card>
        )}
      </div>
    );
  },
);
