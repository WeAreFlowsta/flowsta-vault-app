import {
  $,
  component$,
  useSignal,
  useTask$,
  useVisibleTask$,
  type QRL,
} from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { StateMark } from "~/components/ui/StateMark";
import { Tabs } from "~/components/ui/Tabs";
import { NewTeam } from "~/components/teams/NewTeam";
import { AddApp } from "~/components/teams/AddApp";
import { ChangeTeam, ChangedLines } from "~/components/teams/ChangeTeam";
import { TeamLife } from "~/components/teams/Life";
import { TeamRules } from "~/components/teams/TeamRules";
import { Signals } from "~/components/teams/Signals";
import { InviteToTeam } from "~/components/teams/InviteToTeam";
import {
  AskedToJoinList,
  JoinTeam,
  TeamJoin,
} from "~/components/teams/Joining";
import { TeamSecrets } from "~/components/teams/Secrets";
import { AskPause, PauseButton, ToolRow } from "~/components/teams/ToolRow";
import {
  failureToShow,
  READ_AGAIN_MS,
  type KnownPerson,
} from "~/lib/agreements";
import {
  canAskToPause,
  changeWord,
  inviteLater,
  laterLine,
  replacingLines,
  TIME_WAIT,
  pauseAskTitle,
  pastLine,
  pastWord,
  roleChoices,
  listed,
  rolesLine,
  nameOf,
  pauseLine,
  teamLine,
  toolName,
  waitingForMe,
  whoText,
  startingLine,
  pastTeamLine,
  keptSentences,
  untilText,
  leavingSentences,
  endingSentences,
  appNewsLine,
  shownLine,
  saidLine,
  joinsWhen,
  joiningLine,
  type Ai,
  type Change,
  type AppNews,
  type AskedToJoin,
  type Starting,
  type Team,
  type TeamInvite,
} from "~/lib/teams";

/**
 * The teams this identity is in, and one team at a time: who is in it,
 * what waits for a signature, and how the team works with tools and AIs
 * (each tool, what it does in the agreement's own words, who holds it and
 * how, and who can pause it). All of it is read from the team's signed
 * agreement and history.
 */
export default component$(() => {
  const teams = useSignal<Team[]>([]);
  const invites = useSignal<TeamInvite[]>([]);
  const starting = useSignal<Starting[]>([]);
  // Teams asked to join by a link, and the link or code being opened now.
  const asked = useSignal<AskedToJoin[]>([]);
  const joinWith = useSignal<{ code: string | null } | null>(null);
  const reads = useSignal(0);
  const making = useSignal(false);
  const inviting = useSignal(false);
  // What is being confirmed: "leave", or "remove:<identity>".
  const confirming = useSignal<string | null>(null);
  const me = useSignal("");
  const known = useSignal<KnownPerson[]>([]);
  const loading = useSignal(true);
  const failed = useSignal<string | null>(null);
  const failures = useSignal(0);
  const open = useSignal<string | null>(null);
  const busy = useSignal<string | null>(null);
  const changing = useSignal(false);
  // Which part of a team's page is open: team, agreement, apps or history.
  const tab = useSignal("team");
  const adding = useSignal(false);
  // What the open team's apps have come to offer since they were added.
  const appNews = useSignal<AppNews[]>([]);
  const said = useSignal<{
    tone: "ok" | "warn";
    title: string;
    line: string;
  } | null>(null);

  const load = $(async () => {
    try {
      teams.value = await invoke<Team[]>("teams_list");
      invites.value = await invoke<TeamInvite[]>("team_invites_list").catch(
        () => [],
      );
      starting.value = await invoke<Starting[]>("teams_starting").catch(
        () => [],
      );
      known.value = await invoke<KnownPerson[]>("people_known").catch(() => []);
      asked.value = await invoke<AskedToJoin[]>("team_joins_asked").catch(
        () => [],
      );
      reads.value += 1;
      me.value = teams.value[0]?.me ?? starting.value[0]?.me ?? "";
      failures.value = 0;
      failed.value = null;
      loading.value = false;
    } catch (e) {
      failures.value += 1;
      failed.value = failureToShow(failures.value, String(e));
      if (failed.value) loading.value = false;
    }
  });

  // Read again whenever the open team or what is known of the teams changes.
  useTask$(async ({ track }) => {
    const team = track(() => open.value);
    track(() => teams.value);
    appNews.value = [];
    if (!team) return;
    const news = await invoke<AppNews[]>("team_apps_news", { team }).catch(
      () => [],
    );
    if (open.value === team) appNews.value = news;
  });

  // A link from an app: New team, or a team's "Add an app". A team this
  // identity does not run, or does not have, opens as the list.
  const followLink = $(async () => {
    const link = await invoke<{
      team: string | null;
      join: string | null;
    } | null>("team_link_take").catch(() => null);
    // Something half written stays: a link never clears a screen in use.
    if (
      !link ||
      making.value ||
      changing.value ||
      adding.value ||
      inviting.value ||
      confirming.value
    )
      return;
    said.value = null;
    // A team's link to join: its page, where the person reads and asks.
    if (link.join) {
      [open.value, joinWith.value] = [null, { code: link.join }];
      return;
    }
    if (!link.team) {
      [open.value, making.value] = [null, true];
      return;
    }
    const team = teams.value.find((one) => one.team === link.team);
    if (!team) return;
    [making.value, open.value, changing.value] = [false, team.team, false];
    adding.value =
      team.in_team &&
      !team.ended &&
      team.i_may.includes("change_agreement") &&
      !team.changes.some((change) => change.act === "change_agreement");
  });

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ cleanup }) => {
    await load();
    await followLink();
    cleanup(await listen("team-link-received", followLink));
    // The menu's Teams, pressed while in here: back to the list.
    const home = () => {
      [making.value, changing.value, adding.value] = [false, false, false];
      [inviting.value, confirming.value, open.value] = [false, null, null];
      joinWith.value = null;
    };
    window.addEventListener("vault-menu-home", home);
    cleanup(() => window.removeEventListener("vault-menu-home", home));
    const unlisten = await listen("agreements-changed", load);
    cleanup(unlisten);
    const again = setInterval(() => {
      if (failures.value > 0) void load();
    }, READ_AGAIN_MS);
    cleanup(() => clearInterval(again));
  });

  // One thing at a time: the button that was pressed waits, the rest stay as they are.
  const act = $(
    async (id: string, run: () => Promise<{ title: string; line: string }>) => {
      if (busy.value) return;
      busy.value = id;
      said.value = null;
      try {
        said.value = { tone: "ok", ...(await run()) };
      } catch (e) {
        said.value = {
          tone: "warn",
          title: "That did not go through",
          line: `${String(e)} Nothing was changed.`,
        };
      }
      busy.value = null;
      await load();
    },
  );

  const pause = $((team: string, what: string, name: string, resume: boolean) =>
    act(`pause:${what}`, async () => {
      const placed = await invoke<boolean>("team_pause", {
        team,
        what,
        resume,
      });
      return placed
        ? {
            title: resume ? `${name} is running again` : `${name} is paused`,
            line: resume
              ? ""
              : "It stays paused until someone who may resumes it.",
          }
        : {
            title: "Signed",
            line: "It takes effect once the team's history has it.",
          };
    }),
  );
  const renew = $(
    (team: string, ai: string, name: string, until: number | null) =>
      act(`renew:${ai}`, async () => {
        const placed = await invoke<boolean>("team_ai_renew", {
          team,
          ai,
          until,
        });
        return placed
          ? { title: `${name} stays in the team for 90 more days`, line: "" }
          : {
              title: "Signed",
              line: "It takes effect once the team's history has it.",
            };
      }),
  );
  const ask = $((team: string, what: string, name: string, why: string) =>
    act(`ask:${what}`, async () => {
      const asked = await invoke<number>("team_ask_pause", {
        team,
        what,
        why: why.trim() || null,
      });
      return {
        title: `Asked ${asked === 1 ? "one person" : `${asked} people`} to pause ${name}`,
        line: "They see it at the top of the team.",
      };
    }),
  );
  const dismissAsk = $((team: string, what: string, by: string) =>
    act(`dismiss:${what}:${by}`, async () => {
      await invoke("team_pause_ask_dismiss", { team, what, by });
      return { title: "Put away", line: "" };
    }),
  );
  const confirm = $((team: string, event: string) =>
    act(`stage:${event}`, async () => {
      const placed = await invoke<boolean>("team_stage_happened", {
        team,
        event,
      });
      void invoke("agreements_deliver_now").catch(() => {});
      return placed
        ? { title: "Confirmed, and it is in force", line: "" }
        : {
            title: "Confirmed",
            line: "It waits for the others who confirm it.",
          };
    }),
  );
  const replace = $(
    (
      team: string,
      what: "start" | "cancel" | "finish",
      owner: string | null,
      start: string | null,
      who: string,
    ) =>
      act(`replace:${what}:${owner ?? start ?? ""}`, async () => {
        confirming.value = null;
        const placed = await invoke<boolean>("team_replace", {
          team,
          what,
          owner,
          start,
        });
        void invoke("agreements_deliver_now").catch(() => {});
        const waits = {
          title: "Signed",
          line: "It takes effect once the team's history has it.",
        };
        if (!placed) {
          return what === "finish"
            ? { title: "Finishing", line: TIME_WAIT }
            : waits;
        }
        return what === "start"
          ? {
              title: `The wait to replace ${who} has begun`,
              line: "They are told, and can cancel it by acting.",
            }
          : what === "cancel"
            ? { title: "Canceled: nothing changes", line: "" }
            : { title: "Finished", line: "" };
      }),
  );
  const sign = $((team: string, proposal: string) =>
    act(`sign:${proposal}`, async () => {
      const placed = await invoke<boolean>("team_change_sign", {
        team,
        proposal,
      });
      return placed
        ? { title: "Signed, and the change is made", line: "" }
        : { title: "Signed", line: "It waits for the others who must sign." };
    }),
  );
  const object = $((team: string, proposal: string, yes: boolean) =>
    act(`object:${proposal}`, async () => {
      await invoke("team_change_object", { team, proposal, object: yes });
      return {
        title: yes ? "You objected" : "Objection withdrawn",
        line: "",
      };
    }),
  );
  const clear = $((team: string, proposal: string) =>
    act(`clear:${proposal}`, async () => {
      await invoke("team_change_clear", { team, proposal });
      return { title: "Taken off the list", line: "" };
    }),
  );
  const change = $(
    (
      team: string,
      what: "leave" | "remove" | "give_role" | "take_role",
      member: string | null,
      who: string,
      role: string | null = null,
    ) =>
      act(`member:${what}:${member ?? ""}:${role ?? ""}`, async () => {
        confirming.value = null;
        const placed = await invoke<boolean>("team_member_change", {
          team,
          what,
          member,
          role,
        });
        void invoke("agreements_deliver_now").catch(() => {});
        if (what === "give_role" || what === "take_role") {
          const given = what === "give_role";
          return placed
            ? {
                title: given
                  ? `${who} now ${who === "You" ? "hold" : "holds"} the role ${role}`
                  : `${who} no longer ${who === "You" ? "hold" : "holds"} the role ${role}`,
                line: "",
              }
            : {
                title: "Signed",
                line: "The role changes once the others who must sign have signed.",
              };
        }
        if (what === "leave") {
          if (placed) open.value = null;
          return placed
            ? { title: "You left the team", line: "" }
            : {
                title: "Signed",
                line: "You leave once the team's history has it.",
              };
        }
        return placed
          ? {
              title: `${who} is removed`,
              line: "Anything they write to the team from now on is ignored.",
            }
          : {
              title: "Signed",
              line: `${who} is removed once the others who must sign have signed.`,
            };
      }),
  );
  const answer = $((proposal: string, accept: boolean) =>
    act(`invite:${proposal}`, async () => {
      await invoke(accept ? "team_invite_accept" : "team_invite_decline", {
        proposal,
      });
      return accept
        ? { title: "You accepted", line: "" }
        : { title: "You declined", line: "" };
    }),
  );

  const team = teams.value.find((t) => t.team === open.value) ?? null;
  const waitingInvites = invites.value.filter(
    (invite) => invite.state === "waiting" && !invite.problem,
  );
  // Accepted, and the team is not here yet: the person is told what it waits for.
  const joining = invites.value.filter(
    (invite) =>
      invite.state === "accepted" &&
      !invite.problem &&
      !teams.value.some((t) => t.team === invite.team),
  );

  if (team) {
    const me = team.me;
    const teamId = team.team;
    const name = (did: string) => nameOf(did, me, known.value);
    const mine = waitingForMe(team);
    const others = team.changes.filter((change) => !mine.includes(change));
    // One new version at a time: while one waits for signatures, it is signed or left, not written over.
    const mayChange =
      team.in_team &&
      !team.ended &&
      team.i_may.includes("change_agreement") &&
      !team.changes.some((change) => change.act === "change_agreement");
    // A change the agreement says is shown to the team first: where that
    // stands, and the one thing this person can do about it.
    const iAmPerson = team.people.some(
      (p) => p.did === me && !p.ai && !p.keeper,
    );
    // What people said they think of a waiting change, and the way to say it.
    const saidPart = (change: Change) =>
      change.stale ? null : (
        <Signals
          key={`${change.proposal}:${change.signals.length}`}
          team={teamId}
          proposal={change.proposal}
          lines={change.signals.map((said) => saidLine(said, name(said.by)))}
          mine={change.signals.find((said) => said.by === me)?.says ?? null}
          maySay={iAmPerson && team.in_team && !team.ended}
          offerObjection={change.shown === null}
          onSaid$={load}
        />
      );
    const shownPart = (change: Change) => {
      const shown = change.shown;
      if (!shown || change.stale) return null;
      const proposal = change.proposal;
      const person = team.people.some(
        (p) => p.did === me && !p.ai && !p.keeper,
      );
      const iObject = shown.objections.includes(me);
      const open = shown.state === "shown" || shown.state === "stopped";
      return (
        <div class="mt-1 flex flex-col items-start gap-2">
          <span class="text-[13px] text-fg-2" data-testid="team-change-shown">
            {shownLine(shown, shown.objections.map(name))}
          </span>
          {person && iObject && (
            <Button
              disabled={busy.value !== null}
              data-testid="team-change-withdraw"
              onClick$={() => object(teamId, proposal, false)}
            >
              Withdraw your objection
            </Button>
          )}
          {person && open && !iObject && change.by !== me && (
            <Button
              disabled={busy.value !== null}
              data-testid="team-change-object"
              onClick$={() => object(teamId, proposal, true)}
            >
              Object
            </Button>
          )}
          {person &&
            open &&
            !mine.includes(change) &&
            !change.signed_by.includes(me) &&
            !change.changed?.unreadable && (
              <Button
                disabled={busy.value !== null}
                data-testid="team-change-sign-too"
                onClick$={() => sign(teamId, proposal)}
              >
                Sign
              </Button>
            )}
        </div>
      );
    };
    // The parts of the page. One with nothing on it is left out.
    const parts: [string, string][] = [["team", "Team"]];
    if (team.in_team) parts.push(["agreement", "Agreement"]);
    if (team.in_team && !team.ended) parts.push(["apps", "Apps and secrets"]);
    if (team.history.length > 0) parts.push(["history", "History"]);
    const at = parts.some(([key]) => key === tab.value) ? tab.value : "team";
    return (
      <div class="flex flex-col gap-5" data-testid="team-page">
        <div class="flex flex-wrap items-start justify-between gap-4">
          <div class="flex flex-col gap-1.5">
            <h1 class="text-2xl font-bold text-fg" data-testid="team-title">
              {team.title || "A team"}
            </h1>
            <span class="text-sm text-fg-2" data-testid="team-line">
              {pastTeamLine(team, known.value) ||
                [team.is_a, teamLine(team)].filter(Boolean).join(" · ")}
            </span>
          </div>
        </div>

        {parts.length > 1 && (
          <Tabs
            items={parts.map(([, label]) => label)}
            active={parts.findIndex(([key]) => key === at)}
            onPick$={(index) => {
              tab.value = parts[index]?.[0] ?? "team";
            }}
            data-testid="team-tabs"
          />
        )}

        {said.value && (
          <Alert
            tone={said.value.tone}
            title={said.value.title}
            data-testid="team-said"
          >
            {said.value.line}
          </Alert>
        )}
        {team.waiting && (
          <Alert
            tone="info"
            title="This team is still getting in step on this device"
            data-testid="team-waiting"
          >
            {team.waiting}
          </Alert>
        )}

        {team.pause_asks.map((asked) => {
          const [what, by, thing] = [
            asked.what,
            asked.by,
            asked.ai ? name(asked.what) : toolName(asked.what),
          ];
          return (
            <Alert
              key={`${asked.what}:${asked.by}`}
              tone="warn"
              title={pauseAskTitle(asked, me, known.value)}
              data-testid="team-pause-ask"
            >
              {asked.why && <span class="break-words">{`"${asked.why}"`}</span>}
              <div class="mt-3 flex flex-wrap justify-end gap-2.5">
                <Button
                  kind="secondary"
                  disabled={busy.value !== null}
                  data-testid="team-pause-ask-dismiss"
                  onClick$={() => dismissAsk(teamId, what, by)}
                >
                  Dismiss
                </Button>
                <Button
                  kind="primary"
                  disabled={busy.value !== null}
                  data-testid="team-pause-ask-pause"
                  onClick$={() => pause(teamId, what, thing, false)}
                >
                  {busy.value === `pause:${asked.what}`
                    ? "One moment…"
                    : "Pause"}
                </Button>
              </div>
            </Alert>
          );
        })}

        {team.replacing.map((wait) => {
          const [start, owner] = [wait.start, name(wait.owner)];
          const ending = team.timing.some(
            (change) => change.start === wait.start,
          );
          const over = wait.over_at !== null && Date.now() >= wait.over_at;
          return (
            <Alert
              key={wait.start}
              tone={wait.i_may_cancel ? "warn" : "info"}
              title={
                wait.i_may_cancel
                  ? "You are being replaced as an owner"
                  : `${owner} is being replaced as an owner`
              }
              data-testid="team-replacing"
            >
              {replacingLines(
                wait,
                me,
                known.value,
                Date.now(),
                ending,
                team.people.filter((person) => !person.ai).length <= 2,
              ).join(" ")}
              {(wait.i_may_cancel ||
                (wait.i_may_finish && over && !ending)) && (
                <div class="mt-3 flex flex-wrap justify-end gap-2.5">
                  {wait.i_may_cancel ? (
                    <Button
                      kind="primary"
                      disabled={busy.value !== null}
                      data-testid="team-replace-cancel"
                      onClick$={() =>
                        replace(teamId, "cancel", null, start, owner)
                      }
                    >
                      {busy.value === `replace:cancel:${wait.start}`
                        ? "One moment…"
                        : "I can act: cancel this"}
                    </Button>
                  ) : (
                    <Button
                      kind="primary"
                      disabled={busy.value !== null}
                      data-testid="team-replace-finish"
                      onClick$={() =>
                        replace(teamId, "finish", null, start, owner)
                      }
                    >
                      {busy.value === `replace:finish:${wait.start}`
                        ? "One moment…"
                        : "Finish"}
                    </Button>
                  )}
                </div>
              )}
            </Alert>
          );
        })}

        {at === "team" && mine.length > 0 && (
          <Card data-testid="team-changes-mine">
            <SectionLabel>Waiting for you</SectionLabel>
            <div class="flex flex-col gap-2.5">
              {mine.map((change) => {
                const proposal = change.proposal;
                return (
                  <Inset key={change.proposal}>
                    <div class="flex flex-wrap items-center justify-between gap-4">
                      <div class="flex min-w-0 flex-col gap-0.5">
                        <span class="text-[15px] font-bold text-fg">
                          {changeWord(change.act)}
                        </span>
                        {change.about && (
                          <span class="text-sm text-fg">
                            {name(change.about)}
                            {change.role ? ` · ${change.role}` : ""}
                          </span>
                        )}
                        {change.stage && (
                          <span class="text-sm text-fg">{change.stage}</span>
                        )}
                        {change.changed && (
                          <ChangedLines
                            changed={change.changed}
                            tense="would"
                            takesOver={
                              change.changed.takes_over
                                ? name(change.changed.takes_over)
                                : null
                            }
                          />
                        )}
                        <span class="text-[13px] text-fg-2">
                          Proposed by {name(change.by)} · {change.have} of{" "}
                          {change.needed} signed
                        </span>
                        {shownPart(change)}
                        {saidPart(change)}
                      </div>
                      {!change.changed?.unreadable && (
                        <Button
                          kind="primary"
                          disabled={busy.value !== null}
                          data-testid="team-change-sign"
                          onClick$={() => sign(teamId, proposal)}
                        >
                          {busy.value === `sign:${change.proposal}`
                            ? "Signing…"
                            : "Sign"}
                        </Button>
                      )}
                    </div>
                  </Inset>
                );
              })}
            </div>
          </Card>
        )}

        {at === "team" && team.in_team && !team.ended && (
          <TeamLife
            team={team}
            names={(team.look?.asked ?? []).map(name)}
            onRules$={() => (tab.value = "agreement")}
            onChanged$={async (what, placed) => {
              said.value =
                what === "asked"
                  ? {
                      tone: "ok",
                      title: "You asked for another look",
                      line: "Your name is with the others who ask.",
                    }
                  : what === "looked"
                    ? {
                        tone: "ok",
                        title: placed
                          ? "The agreement was looked at again"
                          : "You signed",
                        line: placed
                          ? "It stays as it is. That is in the team's history."
                          : "It is said once the others who must sign have signed.",
                      }
                    : {
                        tone: "ok",
                        title: placed
                          ? "The rule stays as it is"
                          : "You signed the change",
                        line: placed
                          ? "The new version holds from now. It is in the team's history."
                          : "It holds once the others who must sign have signed.",
                      };
              await load();
            }}
          />
        )}

        {at === "team" &&
          team.in_team &&
          !team.ended &&
          team.i_may.includes("add_member") && (
            <TeamJoin team={teamId} seen={reads.value} onChanged$={load} />
          )}

        <div class={at === "team" ? "contents" : "hidden"}>
          <Card data-testid="team-members">
            <div class="flex flex-wrap items-center justify-between gap-4">
              <SectionLabel>Members</SectionLabel>
              {team.can_invite_as.length > 0 && !inviting.value && (
                <Button
                  kind="secondary"
                  data-testid="team-invite-open"
                  onClick$={() => (
                    (inviting.value = true),
                    (said.value = null)
                  )}
                >
                  Invite someone
                </Button>
              )}
            </div>
            {inviting.value && (
              <InviteToTeam
                team={teamId}
                roles={team.can_invite_as}
                onDone$={async (sentTo, byEmail) => {
                  inviting.value = false;
                  if (sentTo) {
                    said.value = {
                      tone: "ok",
                      title: byEmail
                        ? `Invite emailed to ${sentTo}`
                        : `Invite sent to ${sentTo}`,
                      line: "They join once they accept in their own Vault.",
                    };
                    await load();
                  }
                }}
              />
            )}
            <div class="flex flex-col gap-2.5">
              {team.people
                .filter((person) => !person.ai && !person.keeper)
                .map((person) => {
                  const [did, who] = [person.did, name(person.did)];
                  const asking = confirming.value === `remove:${did}`;
                  const choices = roleChoices(team, did);
                  const choosing = confirming.value === `roles:${did}`;
                  const replacing = confirming.value === `replace:${did}`;
                  const takes = team.replace_takes;
                  return (
                    <Inset key={person.did} data-testid="team-member">
                      <div class="flex flex-col gap-3">
                        <div class="flex flex-wrap items-center justify-between gap-4">
                          <div class="flex min-w-0 flex-col gap-0.5">
                            <span class="truncate text-[15px] font-bold text-fg">
                              {who}
                            </span>
                            <span class="text-[13px] text-fg-2">
                              {rolesLine(
                                person.roles,
                                team.held_until,
                                Date.now(),
                              )}
                            </span>
                          </div>
                          <div class="flex flex-wrap items-center gap-2.5">
                            {choices.length > 0 &&
                              !asking &&
                              !choosing &&
                              !replacing && (
                                <Button
                                  kind="quiet"
                                  disabled={busy.value !== null}
                                  data-testid="team-roles-open"
                                  onClick$={() =>
                                    (confirming.value = `roles:${did}`)
                                  }
                                >
                                  Roles
                                </Button>
                              )}
                            {did !== me &&
                              team.i_may.includes("remove_member") &&
                              !asking &&
                              !choosing &&
                              !replacing && (
                                <Button
                                  kind="quiet"
                                  disabled={busy.value !== null}
                                  data-testid="team-remove-open"
                                  onClick$={() =>
                                    (confirming.value = `remove:${did}`)
                                  }
                                >
                                  Remove
                                </Button>
                              )}
                            {team.can_replace.includes(did) &&
                              !asking &&
                              !choosing &&
                              !replacing && (
                                <Button
                                  kind="quiet"
                                  disabled={busy.value !== null}
                                  data-testid="team-replace-open"
                                  onClick$={() =>
                                    (confirming.value = `replace:${did}`)
                                  }
                                >
                                  Cannot act
                                </Button>
                              )}
                          </div>
                        </div>
                        {replacing && (
                          <div
                            class="flex flex-col gap-2"
                            data-testid="team-replace-confirm"
                          >
                            <span class="text-[13px] text-fg-2">
                              {`If ${who} cannot act, this starts a wait of ${team.replace_after_days ?? 30} days. ${who} is told, and can cancel it at any time by acting. If the wait ends without that, ${takes ? `${takes === me ? "you take" : `${name(takes)} takes`} over their roles and ` : ""}they leave the team.`}
                            </span>
                            <div class="flex flex-wrap justify-end gap-2.5">
                              <Button
                                kind="secondary"
                                disabled={busy.value !== null}
                                onClick$={() => (confirming.value = null)}
                              >
                                Cancel
                              </Button>
                              <Button
                                kind="primary"
                                disabled={busy.value !== null}
                                data-testid="team-replace-start"
                                onClick$={() =>
                                  replace(teamId, "start", did, null, who)
                                }
                              >
                                Start the wait
                              </Button>
                            </div>
                          </div>
                        )}
                        {choosing && (
                          <div
                            class="flex flex-wrap justify-end gap-2.5"
                            data-testid="team-roles"
                          >
                            <Button
                              kind="secondary"
                              disabled={busy.value !== null}
                              onClick$={() => (confirming.value = null)}
                            >
                              Cancel
                            </Button>
                            {choices.map((choice) => {
                              const [role, has] = [choice.role, choice.has];
                              return (
                                <Button
                                  key={role}
                                  kind={has ? "secondary" : "primary"}
                                  disabled={busy.value !== null}
                                  data-testid={
                                    has ? "team-role-take" : "team-role-give"
                                  }
                                  onClick$={() =>
                                    change(
                                      teamId,
                                      has ? "take_role" : "give_role",
                                      did,
                                      who,
                                      role,
                                    )
                                  }
                                >
                                  {has
                                    ? `Take ${role} away`
                                    : `Give the role ${role}`}
                                </Button>
                              );
                            })}
                          </div>
                        )}
                        {asking && (
                          <div
                            class="flex flex-col gap-2"
                            data-testid="team-remove-confirm"
                          >
                            {team.keeping &&
                              leavingSentences(team.keeping, "they").map(
                                (sentence) => (
                                  <span
                                    key={sentence}
                                    class="text-[13px] text-fg-2"
                                  >
                                    {sentence}
                                  </span>
                                ),
                              )}
                            <span class="text-[13px] text-fg-2">
                              They are told they were removed, and by whom.
                            </span>
                            <div class="flex flex-wrap justify-end gap-2.5">
                              <Button
                                kind="secondary"
                                disabled={busy.value !== null}
                                onClick$={() => (confirming.value = null)}
                              >
                                Cancel
                              </Button>
                              <Button
                                kind="primary"
                                disabled={busy.value !== null}
                                data-testid="team-remove"
                                onClick$={() =>
                                  change(teamId, "remove", did, who)
                                }
                              >
                                Remove {who}
                              </Button>
                            </div>
                          </div>
                        )}
                      </div>
                    </Inset>
                  );
                })}
              {(team.works?.ais ?? []).map((ai) => {
                const [aiId, aiName, aiUntil] = [
                  ai.did,
                  name(ai.did),
                  ai.until,
                ];
                return (
                  <div key={ai.did} class="flex flex-col gap-2.5">
                    <AiRow
                      ai={ai}
                      name={aiName}
                      answers={
                        ai.answers_to
                          ? name(ai.answers_to)
                          : ai.answers_to_role
                            ? `whoever holds the role ${ai.answers_to_role}`
                            : ""
                      }
                      line={pauseLine(ai, me, known.value)}
                      busy={busy.value}
                      until={untilText(ai.until, Date.now())}
                      onPause$={(resume) => pause(teamId, aiId, aiName, resume)}
                      canAsk={canAskToPause(ai, me)}
                      onAsk$={(why) => ask(teamId, aiId, aiName, why)}
                      onRenew$={() => renew(teamId, aiId, aiName, aiUntil)}
                      canRemove={
                        team.i_may.includes("remove_member") &&
                        confirming.value !== `remove:${aiId}`
                      }
                      onRemoveOpen$={() =>
                        (confirming.value = `remove:${aiId}`)
                      }
                    />
                    {confirming.value === `remove:${aiId}` && (
                      <div
                        class="flex flex-wrap items-center justify-end gap-2.5"
                        data-testid="team-ai-remove-confirm"
                      >
                        <span class="text-[13px] text-fg-2">
                          Anything it writes to the team from then on is
                          ignored.
                        </span>
                        <Button
                          kind="secondary"
                          disabled={busy.value !== null}
                          onClick$={() => (confirming.value = null)}
                        >
                          Cancel
                        </Button>
                        <Button
                          kind="primary"
                          disabled={busy.value !== null}
                          data-testid="team-ai-remove"
                          onClick$={() =>
                            change(teamId, "remove", aiId, aiName)
                          }
                        >
                          Remove {aiName}
                        </Button>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          </Card>
        </div>

        {at === "apps" && team.in_team && !team.ended && (
          <TeamSecrets
            team={teamId}
            me={me}
            known={known.value}
            canName={mayChange}
            onChanged$={async (title, line) => {
              said.value = { tone: "ok", title, line };
              await load();
            }}
          />
        )}

        {at === "apps" &&
          team.in_team &&
          !team.ended &&
          (mayChange || (team.works?.tools.length ?? 0) > 0) && (
            <Card data-testid="team-apps">
              {adding.value ? (
                <AddApp
                  team={teamId}
                  me={me}
                  known={known.value}
                  onDone$={async (signed, inForce) => {
                    adding.value = false;
                    if (!signed) return;
                    said.value = {
                      tone: "ok",
                      title: inForce
                        ? "The team's agreement changed"
                        : "You signed the change",
                      line: inForce
                        ? "The new version holds from now. It is in the team's history."
                        : "It holds once the others who must sign have signed.",
                    };
                    await load();
                  }}
                />
              ) : (
                <>
                  <SectionLabel>Apps</SectionLabel>
                  {team.works && team.works.tools.length > 0 && (
                    <>
                      <span class="text-[13px] text-fg-2">
                        The tools the team's apps may use, as its agreement
                        says.
                      </span>
                      <div class="flex flex-col gap-2.5">
                        {team.works.tools.map((tool) => {
                          const [toolId, name] = [
                            tool.tool,
                            toolName(tool.tool),
                          ];
                          return (
                            <ToolRow
                              key={tool.tool}
                              tool={tool}
                              line={pauseLine(tool, me, known.value)}
                              who={
                                tool.pause
                                  ? whoText(tool.pause, me, known.value)
                                  : ""
                              }
                              busy={busy.value}
                              onPause$={(resume) =>
                                pause(teamId, toolId, name, resume)
                              }
                              canAsk={canAskToPause(tool, me)}
                              onAsk$={(why) => ask(teamId, toolId, name, why)}
                            />
                          );
                        })}
                      </div>
                      {team.works.ais.length > 0 && (
                        <span
                          class="text-[13px] text-fg-2"
                          data-testid="team-pause-ais"
                        >
                          {whoText(team.works.pause_ais, me, known.value)} can
                          pause an AI, and so can whoever answers for it.
                        </span>
                      )}
                    </>
                  )}
                  {mayChange &&
                    appNews.value.map((news) => (
                      <span
                        key={news.name}
                        class="text-[13px] text-fg-2"
                        data-testid="team-app-news"
                      >
                        {appNewsLine(news)}
                      </span>
                    ))}
                  {mayChange && (
                    <div class="flex flex-wrap justify-end gap-2.5">
                      <Button
                        kind="secondary"
                        disabled={busy.value !== null}
                        data-testid="team-app-open"
                        onClick$={() => (adding.value = true)}
                      >
                        Add an app
                      </Button>
                    </div>
                  )}
                </>
              )}
            </Card>
          )}

        {at === "agreement" && team.in_team && !team.ended && (
          <Card data-testid="team-works">
            {changing.value ? (
              <ChangeTeam
                team={teamId}
                me={me}
                known={known.value}
                onDone$={async (signed, inForce) => {
                  changing.value = false;
                  if (!signed) return;
                  said.value = {
                    tone: "ok",
                    title: inForce
                      ? "The team's agreement changed"
                      : "You signed the change",
                    line: inForce
                      ? "The new version holds from now. It is in the team's history."
                      : "It holds once the others who must sign have signed.",
                  };
                  await load();
                }}
              />
            ) : (
              <>
                <SectionLabel>How this team works</SectionLabel>
                <TeamRules
                  key={`${teamId}-${team.number}`}
                  team={teamId}
                  people={team.people
                    .filter((p) => !p.ai && !p.keeper && p.did !== me)
                    .map((p) => ({
                      did: p.did,
                      name: nameOf(p.did, me, known.value),
                    }))}
                  onDone$={async (inForce) => {
                    said.value = {
                      tone: "ok",
                      title: inForce
                        ? "The team's agreement changed"
                        : "You signed the change",
                      line: inForce
                        ? "The new version holds from now. It is in the team's history."
                        : "It holds once the others who must sign have signed.",
                    };
                    await load();
                  }}
                >
                  {mayChange && (
                    <div class="flex justify-end">
                      <Button
                        kind="secondary"
                        disabled={busy.value !== null}
                        data-testid="team-change-open"
                        onClick$={() => (changing.value = true)}
                      >
                        Change how this team works
                      </Button>
                    </div>
                  )}
                </TeamRules>
              </>
            )}
          </Card>
        )}

        {at === "agreement" && team.later.length > 0 && (
          <Card data-testid="team-later">
            <details
              open={team.later.some(
                (later) =>
                  later.i_can_confirm ||
                  team.timing.some((change) => change.event === later.id),
              )}
            >
              <summary class="v-focus cursor-pointer list-none rounded-xl">
                <SectionLabel>What changes later</SectionLabel>
              </summary>
              <div class="mt-3 flex flex-col gap-2.5">
                {team.later.map((later) => {
                  const [event, line] = [
                    later.id,
                    laterLine(later, me, known.value, team.timing),
                  ];
                  // One already on its way is signed where the changes wait.
                  const asked = team.changes.some(
                    (change) =>
                      change.act === "happened" && change.stage === later.says,
                  );
                  return (
                    <Inset key={later.id} data-testid="team-later-row">
                      <div class="flex flex-wrap items-center justify-between gap-4">
                        <div class="flex min-w-0 flex-1 flex-col gap-0.5">
                          <span class="text-sm text-fg">{later.says}</span>
                          {line && (
                            <span class="text-[13px] text-fg-2">{line}</span>
                          )}
                        </div>
                        {later.i_can_confirm &&
                          !asked &&
                          !team.timing.some(
                            (change) => change.event === later.id,
                          ) && (
                            <Button
                              kind="primary"
                              disabled={busy.value !== null}
                              data-testid="team-later-confirm"
                              onClick$={() => confirm(teamId, event)}
                            >
                              {busy.value === `stage:${later.id}`
                                ? "Confirming…"
                                : "Confirm it has happened"}
                            </Button>
                          )}
                      </div>
                    </Inset>
                  );
                })}
              </div>
            </details>
          </Card>
        )}

        {at === "team" && team.keeping && pastTeamLine(team, known.value) && (
          <Card data-testid="team-kept">
            <SectionLabel>What you keep</SectionLabel>
            <div class="flex flex-col gap-2">
              {keptSentences(team.keeping).map((sentence) => (
                <span key={sentence} class="text-sm text-fg">
                  {sentence}
                </span>
              ))}
            </div>
          </Card>
        )}

        {at === "agreement" && team.keeping && team.in_team && (
          <Card data-testid="team-leaving">
            <details open>
              <summary class="v-focus cursor-pointer list-none rounded-xl">
                <SectionLabel>If you leave or are removed</SectionLabel>
              </summary>
              <div class="mt-3 flex flex-col gap-2">
                {[
                  ...leavingSentences(team.keeping, "you"),
                  ...endingSentences(team.keeping),
                ].map((sentence) => (
                  <span key={sentence} class="text-sm text-fg">
                    {sentence}
                  </span>
                ))}
                <span class="text-[13px] text-fg-2">
                  It is the same whether you leave or are removed.
                </span>
                <div class="flex flex-wrap justify-end gap-2.5">
                  {confirming.value === "leave" ? (
                    <>
                      <Button
                        kind="secondary"
                        disabled={busy.value !== null}
                        onClick$={() => (confirming.value = null)}
                      >
                        Stay
                      </Button>
                      <Button
                        kind="primary"
                        disabled={busy.value !== null}
                        data-testid="team-leave"
                        onClick$={() => change(teamId, "leave", null, "")}
                      >
                        Leave {team.title || "the team"}
                      </Button>
                    </>
                  ) : (
                    <Button
                      kind="secondary"
                      disabled={busy.value !== null}
                      data-testid="team-leave-open"
                      onClick$={() => (confirming.value = "leave")}
                    >
                      Leave this team
                    </Button>
                  )}
                </div>
              </div>
            </details>
          </Card>
        )}

        {at === "history" && team.history.length > 0 && (
          <Card data-testid="team-history">
            <details open>
              <summary class="v-focus cursor-pointer list-none rounded-xl">
                <SectionLabel>History</SectionLabel>
              </summary>
              <div class="mt-3 flex flex-col gap-2.5">
                {team.history.map((past) => (
                  <Inset key={past.number} data-testid="team-history-row">
                    <div class="flex flex-wrap items-start justify-between gap-4">
                      <div class="flex min-w-0 flex-col gap-0.5">
                        <span class="text-[15px] font-bold text-fg">
                          {pastWord(past.act)}
                        </span>
                        <span class="text-[13px] text-fg-2">
                          {pastLine(past, me, known.value)}
                        </span>
                        {past.note && (
                          <span class="text-[13px] text-fg-2">{past.note}</span>
                        )}
                        {past.changed && (
                          <details data-testid="team-history-changed">
                            <summary class="v-focus cursor-pointer list-none rounded-xl text-[13px] font-bold text-fg-2">
                              What changed
                            </summary>
                            <div class="mt-2">
                              <ChangedLines
                                changed={past.changed}
                                tense="did"
                                takesOver={
                                  past.changed.takes_over
                                    ? name(past.changed.takes_over)
                                    : null
                                }
                              />
                            </div>
                          </details>
                        )}
                      </div>
                      <span class="text-[13px] text-fg-2">
                        {new Date(past.at).toLocaleDateString(undefined, {
                          day: "numeric",
                          month: "short",
                          year: "numeric",
                        })}
                      </span>
                    </div>
                  </Inset>
                ))}
              </div>
            </details>
          </Card>
        )}

        {at === "team" && others.length > 0 && (
          <Card data-testid="team-changes-others">
            <SectionLabel>Changes on their way</SectionLabel>
            <div class="flex flex-col gap-2.5">
              {others.map((change) => {
                const proposal = change.proposal;
                return (
                  <Inset key={change.proposal}>
                    <div class="flex flex-col gap-0.5">
                      <span class="text-[15px] font-bold text-fg">
                        {changeWord(change.act)}
                      </span>
                      {change.about && (
                        <span class="text-sm text-fg">
                          {name(change.about)}
                          {change.role ? ` · ${change.role}` : ""}
                        </span>
                      )}
                      {change.stage && (
                        <span class="text-sm text-fg">{change.stage}</span>
                      )}
                      {change.changed && (
                        <details data-testid="team-change-what">
                          <summary class="v-focus cursor-pointer list-none rounded-xl text-[13px] font-bold text-fg-2">
                            What it changes
                          </summary>
                          <div class="mt-2">
                            <ChangedLines
                              changed={change.changed}
                              tense="would"
                              takesOver={
                                change.changed.takes_over
                                  ? name(change.changed.takes_over)
                                  : null
                              }
                            />
                          </div>
                        </details>
                      )}
                      <span class="text-[13px] text-fg-2">
                        Proposed by {name(change.by)} · {change.have} of{" "}
                        {change.needed} signed
                        {change.signed_by.length > 0
                          ? ` (${listed(change.signed_by.map(name))})`
                          : ""}
                      </span>
                      {change.stale && (
                        <span
                          class="text-sm text-fg"
                          data-testid="team-change-stale"
                        >
                          The team's agreement changed since you proposed this,
                          so it can no longer be made. Propose it again.
                        </span>
                      )}
                      {change.stale && (
                        <div>
                          <Button
                            disabled={busy.value !== null}
                            data-testid="team-change-clear"
                            onClick$={() => clear(teamId, proposal)}
                          >
                            Take it off the list
                          </Button>
                        </div>
                      )}
                      {!change.stale && change.must_sign.length > 0 && (
                        <span
                          class="text-[13px] text-fg-2"
                          data-testid="team-change-waits"
                        >
                          Waiting for {listed(change.must_sign.map(name))} to
                          sign.
                        </span>
                      )}
                      {shownPart(change)}
                      {saidPart(change)}
                    </div>
                  </Inset>
                );
              })}
            </div>
          </Card>
        )}
      </div>
    );
  }

  return (
    <div class="flex flex-col gap-5" data-testid="teams-page">
      <div class="flex flex-wrap items-start justify-between gap-4">
        <div class="flex flex-col gap-1.5">
          <h1 class="text-2xl font-bold text-fg">Teams</h1>
          <span class="text-sm text-fg-2">
            The teams you are in, and what waits for you in each.
          </span>
        </div>
        {!making.value && !joinWith.value && (
          <div class="flex flex-wrap gap-2.5">
            <Button
              kind="secondary"
              data-testid="team-join-open"
              onClick$={() => (
                (joinWith.value = { code: null }),
                (said.value = null)
              )}
            >
              Join with a code
            </Button>
            <Button
              kind="primary"
              data-testid="team-new-open"
              onClick$={() => ((making.value = true), (said.value = null))}
            >
              New team
            </Button>
          </div>
        )}
      </div>

      {joinWith.value && (
        <JoinTeam
          key={joinWith.value.code ?? "typed"}
          code={joinWith.value.code}
          onDone$={async (askedTitle) => {
            joinWith.value = null;
            if (!askedTitle) return;
            said.value = {
              tone: "ok",
              title: `You asked to join ${askedTitle}`,
              line: "You are in once someone there lets you in.",
            };
            await load();
          }}
        />
      )}

      {making.value && (
        <NewTeam
          onDone$={async (made) => {
            making.value = false;
            if (!made) return;
            said.value = null;
            await load();
            // Straight to the new team's page, where people are invited.
            if (teams.value.some((one) => one.team === made)) open.value = made;
          }}
        />
      )}

      {starting.value.length > 0 && (
        <Card data-testid="teams-starting">
          <SectionLabel>Being started</SectionLabel>
          <div class="flex flex-col gap-2.5">
            {starting.value.map((s) => (
              <Inset key={s.key}>
                <div class="flex flex-col gap-0.5">
                  <span class="truncate text-[15px] font-bold text-fg">
                    {s.title || "A team"}
                  </span>
                  <span class="text-[13px] text-fg-2">
                    {startingLine(s, me.value, known.value)}
                  </span>
                </div>
              </Inset>
            ))}
          </div>
        </Card>
      )}

      {failed.value && (
        <Alert tone="warn" title="The teams could not be read">
          {failed.value}
        </Alert>
      )}
      {said.value && (
        <Alert
          tone={said.value.tone}
          title={said.value.title}
          data-testid="team-said"
        >
          {said.value.line}
        </Alert>
      )}

      <AskedToJoinList asked={asked.value} onChanged$={load} />

      {joining.length > 0 && (
        <Card data-testid="teams-joining">
          <SectionLabel>Joining</SectionLabel>
          <div class="flex flex-col gap-2.5">
            {joining.map((invite) => (
              <Inset key={invite.proposal}>
                <div class="flex flex-col gap-0.5">
                  <span class="truncate text-[15px] font-bold text-fg">
                    {invite.title || "A team"}
                  </span>
                  <span class="text-[13px] text-fg-2">
                    {joiningLine(invite)}
                  </span>
                </div>
              </Inset>
            ))}
          </div>
        </Card>
      )}

      {waitingInvites.length > 0 && (
        <Card data-testid="teams-invites">
          <SectionLabel>Invites</SectionLabel>
          <div class="flex flex-col gap-2.5">
            {waitingInvites.map((invite) => {
              const proposal = invite.proposal;
              return (
                <Inset key={invite.proposal}>
                  <div class="flex flex-col gap-3">
                    <div class="flex flex-wrap items-center justify-between gap-4">
                      <div class="flex min-w-0 flex-col gap-0.5">
                        <span class="truncate text-[15px] font-bold text-fg">
                          {invite.title || "A team"}
                        </span>
                        <span class="text-[13px] text-fg-2">
                          {invite.is_a ? `${invite.is_a} · ` : ""}
                          {nameOf(invite.by, "", known.value)} invited you as{" "}
                          {listed(invite.roles)} ·{" "}
                          {invite.members.length === 1
                            ? "1 member"
                            : `${invite.members.length} members`}
                        </span>
                      </div>
                      <div class="flex gap-2.5">
                        <Button
                          kind="secondary"
                          disabled={busy.value !== null}
                          data-testid="team-invite-decline"
                          onClick$={() => answer(proposal, false)}
                        >
                          Decline
                        </Button>
                        <Button
                          kind="primary"
                          disabled={busy.value !== null}
                          data-testid="team-invite-accept"
                          onClick$={() => answer(proposal, true)}
                        >
                          {busy.value === `invite:${invite.proposal}`
                            ? "One moment…"
                            : "Accept"}
                        </Button>
                      </div>
                    </div>
                    {joinsWhen(invite) && (
                      <span
                        class="text-[13px] text-fg-2"
                        data-testid="team-invite-shown"
                      >
                        {joinsWhen(invite)}
                      </span>
                    )}
                    {invite.keeping && (
                      <details data-testid="team-invite-terms">
                        <summary class="v-focus cursor-pointer list-none rounded-xl text-[13px] font-bold text-fg-2">
                          What the team's agreement says
                        </summary>
                        <div class="mt-2 flex flex-col gap-2">
                          {[
                            ...leavingSentences(invite.keeping, "you"),
                            ...endingSentences(invite.keeping),
                            ...inviteLater(invite.later),
                          ].map((sentence) => (
                            <span key={sentence} class="text-[13px] text-fg-2">
                              {sentence}
                            </span>
                          ))}
                          {(invite.works?.tools ?? []).map((tool) => (
                            <ToolRow
                              key={tool.tool}
                              tool={tool}
                              line=""
                              who={
                                tool.pause
                                  ? whoText(tool.pause, "", known.value)
                                  : ""
                              }
                              busy={busy.value}
                              onPause$={$(() => {})}
                            />
                          ))}
                        </div>
                      </details>
                    )}
                  </div>
                </Inset>
              );
            })}
          </div>
        </Card>
      )}

      {loading.value ? (
        <Card>
          <span class="text-sm text-fg-2">Loading…</span>
        </Card>
      ) : teams.value.length === 0 && starting.value.length > 0 ? null : teams
          .value.length === 0 ? (
        <Card data-testid="teams-empty">
          <span class="text-center text-sm text-fg-2">
            No teams yet. Start one, or one you are invited to shows up here.
          </span>
        </Card>
      ) : (
        <Card data-testid="teams-all">
          <div class="flex flex-col gap-2.5">
            {teams.value.map((t) => {
              const id = t.team;
              return (
                <button
                  key={t.team}
                  type="button"
                  class="v-focus rounded-[18px] text-left"
                  data-testid="team-row"
                  onClick$={() => (
                    (open.value = id),
                    (tab.value = "team"),
                    (said.value = null)
                  )}
                >
                  <Inset>
                    <div class="flex items-center justify-between gap-4">
                      <span class="truncate text-[15px] font-bold text-fg">
                        {t.title || "A team"}
                      </span>
                      <StateMark
                        mark={
                          t.waiting
                            ? "wait"
                            : t.ended
                              ? "off"
                              : waitingForMe(t).length > 0
                                ? "warn"
                                : "ok"
                        }
                      >
                        {teamLine(t)}
                      </StateMark>
                    </div>
                  </Inset>
                </button>
              );
            })}
          </div>
        </Card>
      )}
    </div>
  );
});

const AiRow = component$<{
  ai: Ai;
  name: string;
  answers: string;
  line: string;
  until: string;
  busy: string | null;
  onPause$: QRL<(resume: boolean) => void>;
  canAsk: boolean;
  onAsk$: QRL<(why: string) => void>;
  onRenew$: QRL<() => void>;
  canRemove: boolean;
  onRemoveOpen$: QRL<() => void>;
}>(
  ({
    ai,
    name,
    answers,
    line,
    until,
    busy,
    onPause$,
    canAsk,
    onAsk$,
    onRenew$,
    canRemove,
    onRemoveOpen$,
  }) => (
    <Inset data-testid="team-ai">
      <div class="flex flex-wrap items-center justify-between gap-4">
        <div class="flex min-w-0 flex-col gap-0.5">
          <span class="text-[15px] font-bold text-fg">{name}</span>
          <span class="text-[13px] text-fg-2">
            An AI{answers ? `, answering to ${answers}` : ""} ·{" "}
            {listed(ai.roles)}
            {line ? ` · ${line}` : ""}
          </span>
          {until && (
            <span class="text-[13px] text-fg-2" data-testid="team-ai-until">
              {until}
            </span>
          )}
        </div>
        <div class="flex items-center gap-3">
          {ai.paused_by && <StateMark mark="off">Paused</StateMark>}
          {ai.i_can_renew && ai.until !== null && (
            <Button
              kind="quiet"
              disabled={busy !== null}
              data-testid="team-ai-renew"
              onClick$={() => onRenew$()}
            >
              {busy === `renew:${ai.did}` ? "One moment…" : "Renew for 90 days"}
            </Button>
          )}
          {canRemove && (
            <Button
              kind="quiet"
              disabled={busy !== null}
              data-testid="team-ai-remove-open"
              onClick$={() => onRemoveOpen$()}
            >
              Remove
            </Button>
          )}
          <PauseButton
            id={ai.did}
            paused={ai.paused_by !== null}
            may={ai.i_can_pause}
            busy={busy}
            onPause$={onPause$}
          />
        </div>
        <AskPause id={ai.did} show={canAsk} busy={busy} onAsk$={onAsk$} />
      </div>
    </Inset>
  ),
);

export const head: DocumentHead = {
  title: "Teams - Flowsta Vault",
};
