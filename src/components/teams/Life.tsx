import { $, component$, useSignal, type QRL } from "@builder.io/qwik";
import { StillWorking } from "~/components/ui/StillWorking";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, SectionLabel } from "~/components/ui/Card";
import { Row, RowNote, RowTitle } from "~/components/ui/Row";
import {
  endsSoon,
  listed,
  lookLine,
  oldSecretLine,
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
  onChanged$: QRL<(what: "asked" | "looked" | "kept" | "members", placed: boolean) => void>;
  /** Opens where the agreement's rules are changed. */
  onRules$: QRL<() => void>;
  /** Opens where the team's secrets are. */
  onSecrets$: QRL<() => void>;
}>(({ team, names, onChanged$, onRules$, onSecrets$ }) => {
  const busy = useSignal<string | null>(null);
  const failed = useSignal<string | null>(null);
  const id = team.team;

  const act = $(
    async (
      what: "asked" | "looked" | "kept" | "members",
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
  const old = team.old_secrets ?? [];
  const look = team.look;
  // A "looked at it" that waits for others to sign is among the changes.
  const answering = team.changes.some(
    (change) => change.act === "looked" && !change.stale,
  );
  const showLook =
    !!look && (look.i_may_ask || look.asked.length > 0 || look.marked);
  const soon = ends.length > 0 || roles.length > 0 || old.length > 0 || team.look_at_members;
  if (!soon && !showLook) return null;
  return (
    <>
      {soon && (
        <Card class="!gap-2 !px-3.5 !pb-3 !pt-[18px]" data-testid="team-life-soon">
          <div class="mx-3.5 flex min-h-9 items-center">
            <SectionLabel>Coming up</SectionLabel>
          </div>
          <div class="v-rows flex flex-col">
            {ends.map((end) => {
              const rule = end.rule;
              return (
                <Row key={rule} wrap data-testid="team-life-end">
                  <span q:slot="lead" class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-inset text-fg-2">
                    <svg aria-hidden="true" width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                      <rect x="4" y="5" width="16" height="15" rx="2.5" /><path d="M4 10h16M8 3v4M16 3v4" />
                    </svg>
                  </span>
                  <span class="text-[15.5px] text-fg">{end.says}</span>
                  <div q:slot="end">
                    <Button
                      kind="secondary"
                      disabled={busy.value !== null}
                      data-testid="team-life-keep"
                      onClick$={() => act("kept", "team_rule_keep", rule, end.says)}
                    >
                      {busy.value === `kept:${rule}` ? "One moment…" : "Keep it"}
                    </Button>
                  </div>
                </Row>
              );
            })}
            {team.look_at_members && (
              <Row wrap data-testid="team-life-members">
                <span q:slot="lead" class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-inset text-fg-2">
                  <svg aria-hidden="true" width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <circle cx="9" cy="8" r="3.5" /><path d="M2.500 20c.5-4 3-6 6.500-6s6 2 6.500 6M15.500 11.500l2 2 4-4" />
                  </svg>
                </span>
                <span class="text-[15.5px] text-fg">{`Time to look again at who can be a member: \u201c${team.who_can_be}\u201d.`}</span>
                <div q:slot="end">
                  <Button kind="secondary" disabled={busy.value !== null} data-testid="team-life-members-done" onClick$={() => act("members", "team_members_looked")}>
                    {busy.value === "members" ? "One moment…" : "Done"}
                  </Button>
                </div>
              </Row>
            )}
            {old.map((secret) => (
              <Row key={`secret-${secret.name}`} wrap data-testid="team-life-secret">
                <span q:slot="lead" class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-inset text-fg-2">
                  <svg aria-hidden="true" width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <circle cx="8" cy="15" r="4" /><path d="M11 12l8-8M16 7l3 3M14 9l2 2" />
                  </svg>
                </span>
                <span class="text-[15.5px] text-fg">{oldSecretLine(secret)}</span>
                <div q:slot="end">
                  <Button kind="secondary" data-testid="team-life-secret-open" onClick$={onSecrets$}>
                    Secrets
                  </Button>
                </div>
              </Row>
            ))}
            {roles.map((role) => (
              <Row key={role.role} wrap data-testid="team-life-role">
                <span q:slot="lead" class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-inset text-fg-2">
                    <svg aria-hidden="true" width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                      <rect x="4" y="5" width="16" height="15" rx="2.5" /><path d="M4 10h16M8 3v4M16 3v4" />
                    </svg>
                  </span>
                <span class="text-[15.5px] text-fg">{role.line}</span>
                <div q:slot="end">
                  <Button kind="secondary" data-testid="team-life-role-open" onClick$={onRules$}>
                    Set a new day
                  </Button>
                </div>
              </Row>
            ))}
          </div>
        </Card>
      )}
      {look && showLook && (
        <Card class="!p-3" data-testid="team-look">
          <Row wrap>
            <span q:slot="lead" class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-inset text-fg-2">
                    <svg aria-hidden="true" width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                      <path d="M2.500 12s3.500-6.500 9.500-6.500S21.500 12 21.500 12s-3.500 6.500-9.500 6.500S2.500 12 2.500 12z" /><circle cx="12" cy="12" r="2.500" />
                    </svg>
                  </span>
            <RowTitle>Another look</RowTitle>
            <RowNote>
              <span data-testid="team-look-line">{lookLine(look)}</span>
            </RowNote>
            {names.length > 0 && (
              <RowNote>
                <span data-testid="team-look-names">Asked by {listed(names)}</span>
              </RowNote>
            )}
            <div q:slot="end" class="flex items-center gap-2.5">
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
          </Row>
        </Card>
      )}
      <StillWorking when={busy.value !== null} />
      {failed.value && (
        <Alert tone="warn" title="Not yet" data-testid="team-life-problem">
          {failed.value}
        </Alert>
      )}
    </>
  );
});
