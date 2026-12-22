import { $, component$, useSignal, type QRL } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import {
  endsSoon,
  listed,
  lookLine,
  rolesEndingSoon,
  type Team,
} from "~/lib/teams";

/**
 * What a team's agreement says about its own life, where there is
 * something to do: a rule or a role whose day comes soon, for those who
 * can change the agreement, and asking that the agreement be looked at
 * again, for everyone it gives that to.
 */
export const TeamLife = component$<{
  team: Team;
  /** Each person who asks, by the name the page shows for them. */
  names: string[];
  onChanged$: QRL<(what: "asked" | "looked" | "kept", placed: boolean) => void>;
  /** Opens where the agreement's rules are changed. */
  onRules$: QRL<() => void>;
}>(({ team, names, onChanged$, onRules$ }) => {
  const busy = useSignal<string | null>(null);
  const failed = useSignal<string | null>(null);
  const id = team.team;

  const act = $(
    async (
      what: "asked" | "looked" | "kept",
      command: string,
      rule?: string,
      says?: string,
    ) => {
      if (busy.value) return;
      busy.value = rule ? `${what}:${rule}` : what;
      failed.value = null;
      try {
        const placed = await invoke<boolean>(
          command,
          rule ? { team: id, rule, says } : { team: id },
        );
        void invoke("agreements_deliver_now").catch(() => {});
        await onChanged$(what, placed);
      } catch (e) {
        failed.value = String(e);
      }
      busy.value = null;
    },
  );

  const now = Date.now();
  const ends = endsSoon(team, now);
  const roles = rolesEndingSoon(team, now);
  const look = team.look;
  // A "looked at it" that waits for others to sign is among the changes.
  const answering = team.changes.some(
    (change) => change.act === "looked" && !change.stale,
  );
  const showLook =
    !!look && (look.i_may_ask || look.asked.length > 0 || look.marked);
  if (ends.length === 0 && roles.length === 0 && !showLook) return null;
  return (
    <>
      {(ends.length > 0 || roles.length > 0) && (
        <Card data-testid="team-life-soon">
          <SectionLabel>Coming up</SectionLabel>
          <div class="flex flex-col gap-2.5">
            {ends.map((end) => {
              const rule = end.rule;
              return (
                <Inset key={rule} data-testid="team-life-end">
                  <div class="flex flex-wrap items-center justify-between gap-4">
                    <span class="min-w-0 flex-1 text-sm text-fg">
                      {end.says}
                    </span>
                    <Button
                      kind="secondary"
                      disabled={busy.value !== null}
                      data-testid="team-life-keep"
                      onClick$={() =>
                        act("kept", "team_rule_keep", rule, end.says)
                      }
                    >
                      {busy.value === `kept:${rule}` ? "One moment…" : "Keep it"}
                    </Button>
                  </div>
                </Inset>
              );
            })}
            {roles.map((role) => (
              <Inset key={role.role} data-testid="team-life-role">
                <div class="flex flex-wrap items-center justify-between gap-4">
                  <span class="min-w-0 flex-1 text-sm text-fg">
                    {role.line}
                  </span>
                  <Button
                    kind="secondary"
                    data-testid="team-life-role-open"
                    onClick$={onRules$}
                  >
                    Set a new day
                  </Button>
                </div>
              </Inset>
            ))}
          </div>
        </Card>
      )}
      {look && showLook && (
        <Card data-testid="team-look">
          <SectionLabel>Another look</SectionLabel>
          <div class="flex flex-wrap items-center justify-between gap-4">
            <div class="flex min-w-0 flex-1 flex-col gap-0.5">
              <span class="text-sm text-fg" data-testid="team-look-line">
                {lookLine(look)}
              </span>
              {names.length > 0 && (
                <span
                  class="text-[13px] text-fg-2"
                  data-testid="team-look-names"
                >
                  Asked by {listed(names)}
                </span>
              )}
            </div>
            {look.i_may_ask && (
              <Button
                kind="secondary"
                disabled={busy.value !== null}
                data-testid="team-look-ask"
                onClick$={() => act("asked", "team_look_ask")}
              >
                {busy.value === "asked" ? "One moment…" : "Ask for another look"}
              </Button>
            )}
            {look.marked && look.i_may_answer && !answering && (
              <Button
                kind="primary"
                disabled={busy.value !== null}
                data-testid="team-looked"
                onClick$={() => act("looked", "team_looked")}
              >
                {busy.value === "looked" ? "One moment…" : "We looked at it"}
              </Button>
            )}
          </div>
        </Card>
      )}
      {failed.value && (
        <Alert tone="warn" title="Not yet" data-testid="team-life-problem">
          {failed.value}
        </Alert>
      )}
    </>
  );
});
