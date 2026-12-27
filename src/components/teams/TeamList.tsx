/**
 * The list of teams: what waits for this person on top (invites, a change
 * to sign), then the teams they are in (with the ones being joined or
 * started), then the past ones. A row is the team's picture, its name,
 * what it calls itself and how many people. The default slot stands
 * between what waits and the teams.
 */
import { $, component$, Slot, type QRL } from "@builder.io/qwik";
import { ToolRow } from "~/components/teams/ToolRow";
import { Button } from "~/components/ui/Button";
import { Card, SectionLabel } from "~/components/ui/Card";
import { Picture } from "~/components/ui/Picture";
import { Empty, Row, RowNote, Rows, RowTitle, Skeleton } from "~/components/ui/Row";
import { StateMark } from "~/components/ui/StateMark";
import type { KnownPerson } from "~/lib/agreements";
import {
  endingSentences,
  inviteLater,
  joiningLine,
  joinsWhen,
  leavingSentences,
  listed,
  nameOf,
  pastTeamLine,
  startingLine,
  teamLine,
  waitingForMe,
  whoText,
  type Starting,
  type Team,
  type TeamInvite,
} from "~/lib/teams";

export const TeamList = component$<{
  teams: Team[];
  waitingInvites: TeamInvite[];
  joining: TeamInvite[];
  starting: Starting[];
  known: KnownPerson[];
  me: string;
  /** What is being done right now, so the buttons wait. */
  busy: string | null;
  loading: boolean;
  /** Something else on the page already speaks: no "No teams yet". */
  quiet?: boolean;
  onOpen$: QRL<(team: string) => void>;
  onAnswer$: QRL<(proposal: string, accept: boolean) => void>;
  onNew$: QRL<() => void>;
}>(({ teams, waitingInvites, joining, starting, known, me, busy, loading, quiet = false, onOpen$, onAnswer$, onNew$ }) => {
  // The list: what waits on top, then the teams this person is in, then the past ones.
  const people = (n: number) => (n === 1 ? "1 person" : `${n} people`);
  const capital = (word: string) => (word ? word[0].toUpperCase() + word.slice(1) : "");
  const past = (t: Team) => t.ended || (!t.in_team && !t.waiting);
  const needsMe = teams.filter((t) => !past(t) && waitingForMe(t).length > 0);
  const mine = teams.filter((t) => !past(t) && waitingForMe(t).length === 0);
  const gone = teams.filter(past);
  const somethingWaits = waitingInvites.length + needsMe.length > 0;
  const lead = (id: string, dim = false) => (
    <span q:slot="lead" class={`flex h-11 w-11 shrink-0 items-center justify-center ${dim ? "opacity-50 grayscale" : ""}`}>
      <Picture id={id} size={44} label="" />
    </span>
  );
  const SECTION = "!gap-2 !px-3.5 !pb-3 !pt-[22px]";

  return (
    <>
      {somethingWaits && (
        <Card class={SECTION} data-testid="teams-waiting">
          <SectionLabel class="mx-3.5">Waiting for you</SectionLabel>
          <Rows data-testid={waitingInvites.length > 0 ? "teams-invites" : undefined}>
            {waitingInvites.map((invite) => {
              const proposal = invite.proposal;
              return (
                <div key={invite.proposal} class="v-row relative flex flex-col">
                  <Row class="max-[640px]:flex-wrap">
                    {lead(invite.team)}
                    <RowTitle>{invite.title || "A team"}</RowTitle>
                    <RowNote>
                      {nameOf(invite.by, "", known)} invited you as {listed(invite.roles)}
                      {" · "}
                      {invite.is_a ? `${capital(invite.is_a)} · ` : ""}
                      {people(invite.members.length)}
                    </RowNote>
                    <div q:slot="end" class="flex gap-2.5">
                      <Button
                        disabled={busy !== null}
                        data-testid="team-invite-decline"
                        onClick$={() => onAnswer$(proposal, false)}
                      >
                        Decline
                      </Button>
                      <Button
                        kind="primary"
                        disabled={busy !== null}
                        data-testid="team-invite-accept"
                        onClick$={() => onAnswer$(proposal, true)}
                      >
                        {busy === `invite:${invite.proposal}` ? "One moment…" : "Accept"}
                      </Button>
                    </div>
                  </Row>
                  {(joinsWhen(invite) || invite.keeping) && (
                    <div class="flex flex-col gap-2 px-3.5 pb-3.5 pl-[73px] max-[640px]:pl-3.5">
                      {joinsWhen(invite) && (
                        <span class="text-[14.5px] text-fg-2" data-testid="team-invite-shown">
                          {joinsWhen(invite)}
                        </span>
                      )}
                      {invite.keeping && (
                        <details data-testid="team-invite-terms">
                          <summary class="v-focus cursor-pointer list-none rounded-xl text-[14.5px] font-semibold text-accent">
                            What the team's agreement says
                          </summary>
                          <div class="mt-2 flex flex-col gap-2">
                            {[
                              ...leavingSentences(invite.keeping, "you"),
                              ...endingSentences(invite.keeping),
                              ...inviteLater(invite.later),
                            ].map((sentence) => (
                              <span key={sentence} class="text-[14.5px] text-fg-2">
                                {sentence}
                              </span>
                            ))}
                            {(invite.works?.tools ?? []).map((tool) => (
                              <ToolRow
                                key={tool.tool}
                                tool={tool}
                                line=""
                                who={tool.pause ? whoText(tool.pause, "", known) : ""}
                                busy={busy}
                                onPause$={$(() => {})}
                              />
                            ))}
                          </div>
                        </details>
                      )}
                    </div>
                  )}
                </div>
              );
            })}
            {needsMe.map((t) => {
              const id = t.team;
              const changes = waitingForMe(t);
              return (
                <Row
                  key={t.team}
                  data-testid="team-row"
                  onClick$={() => onOpen$(id)}
                >
                  {lead(t.team)}
                  <RowTitle>{t.title || "A team"}</RowTitle>
                  <RowNote>
                    {changes.length > 1
                      ? `${changes.length} changes wait for your answer`
                      : `${nameOf(changes[0].by, t.me, known)} suggests a change`}
                  </RowNote>
                  <span q:slot="end" class="v-btn inline-flex min-h-10 items-center rounded-full px-5 text-[15px] font-semibold">
                    Look
                  </span>
                </Row>
              );
            })}
          </Rows>
        </Card>
      )}

      <Slot />

      {loading ? (
        <Card class="!p-3">
          <Skeleton lines={3} />
        </Card>
      ) : mine.length + joining.length + starting.length > 0 ? (
        <Card class={somethingWaits ? SECTION : "!p-3"} data-testid="teams-all">
          {somethingWaits && <SectionLabel class="mx-3.5">Your teams</SectionLabel>}
          <Rows>
            {joining.map((invite) => (
              <Row key={invite.proposal} data-testid="teams-joining">
                {lead(invite.team)}
                <RowTitle>{invite.title || "A team"}</RowTitle>
                <RowNote>{joiningLine(invite)}</RowNote>
                <StateMark q:slot="end" mark="wait">
                  Joining
                </StateMark>
              </Row>
            ))}
            {starting.map((s) => (
              <Row key={s.key} data-testid="teams-starting">
                <span q:slot="lead" class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-inset text-fg-2">
                  <svg aria-hidden="true" width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <circle cx="9" cy="8" r="3.2" />
                    <path d="M3 19c0-3 2.700-5 6-5s6 2 6 5M16 5.500a3 3 0 010 5.500M18 14.500c1.800.700 3 2.300 3 4.500" />
                  </svg>
                </span>
                <RowTitle>{s.title || "A team"}</RowTitle>
                <RowNote>{startingLine(s, me, known)}</RowNote>
                <StateMark q:slot="end" mark="wait">
                  Being started
                </StateMark>
              </Row>
            ))}
            {mine.map((t) => {
              const id = t.team;
              const line = teamLine(t);
              const plain = /^\d+ members?$/.test(line);
              return (
                <Row
                  key={t.team}
                  data-testid="team-row"
                  onClick$={() => onOpen$(id)}
                >
                  {lead(t.team)}
                  <RowTitle>{t.title || "A team"}</RowTitle>
                  <RowNote>
                    {t.is_a ? `${capital(t.is_a)} · ` : ""}
                    {people(t.members.length)}
                  </RowNote>
                  {!plain && (
                    <StateMark q:slot="end" mark={t.waiting ? "wait" : "warn"}>
                      {line}
                    </StateMark>
                  )}
                </Row>
              );
            })}
          </Rows>
        </Card>
      ) : gone.length === 0 && !somethingWaits && !quiet ? (
        <Card data-testid="teams-empty">
          <Empty title="No teams yet">
            <span q:slot="note">
              A team is people who share things and decide together. Start one, or join one you were invited to.
            </span>
            <Button q:slot="actions" kind="primary" size={50} onClick$={onNew$}>
              New team
            </Button>
          </Empty>
        </Card>
      ) : null}

      {gone.length > 0 && (
        <Card class={SECTION} data-testid="teams-past">
          <SectionLabel class="mx-3.5">Past teams</SectionLabel>
          <Rows>
            {gone.map((t) => {
              const id = t.team;
              return (
                <Row
                  key={t.team}
                  data-testid="team-row"
                  onClick$={() => onOpen$(id)}
                >
                  {lead(t.team, true)}
                  <RowTitle>{t.title || "A team"}</RowTitle>
                  <RowNote>{pastTeamLine(t, known) || (t.ended ? "This team has ended." : "You are no longer in this team.")}</RowNote>
                </Row>
              );
            })}
          </Rows>
        </Card>
      )}
    </>
  );
});
