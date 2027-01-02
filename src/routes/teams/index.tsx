import {
  $,
  component$,
  useSignal,
  useStore,
  useTask$,
  useVisibleTask$,
  type QRL,
} from "@builder.io/qwik";
import { StillWorking } from "~/components/ui/StillWorking";
import type { DocumentHead } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { open as openLink } from "@tauri-apps/plugin-shell";
import { listen } from "@tauri-apps/api/event";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { StateMark } from "~/components/ui/StateMark";
import { Invited } from "~/components/teams/Invited";
import { TeamList } from "~/components/teams/TeamList";
import { Dialog } from "~/components/ui/Dialog";
import { DateField } from "~/components/ui/DateField";
import { utcToday } from "~/lib/calendar";
import { Field } from "~/components/ui/Field";
import { MenuItem, MenuRule, MoreMenu } from "~/components/ui/MoreMenu";
import { Row, RowNote, RowTitle } from "~/components/ui/Row";
import { Picture } from "~/components/ui/Picture";
import { Tabs } from "~/components/ui/Tabs";
import { NewTeam } from "~/components/teams/NewTeam";
import { AddApp } from "~/components/teams/AddApp";
import { Boxes, PastTeam } from "~/components/teams/PastTeam";
import { Pick } from "~/components/teams/Pick";
import { ChangeTeam, ChangedLines } from "~/components/teams/ChangeTeam";
import { TeamLife } from "~/components/teams/Life";
import { TeamPage, type Writing } from "~/components/teams/TeamPage";
import { TeamRules } from "~/components/teams/TeamRules";
import { Signals } from "~/components/teams/Signals";
import { InviteToTeam } from "~/components/teams/InviteToTeam";
import {
  JoinTeam,
  TeamJoin,
} from "~/components/teams/Joining";
import { TeamSecrets } from "~/components/teams/Secrets";
import { AskPause, ToolRow } from "~/components/teams/ToolRow";
import {
  failureToShow,
  READ_AGAIN_MS,
  type KnownPerson,
} from "~/lib/agreements";
import {
  canAskToPause,
  changeWord,
  NOT_A_MEMBER_ANY_MORE,
  inviteLater,
  laterLine,
  stepStands,
  replacingLines,
  TIME_WAIT,
  JOINING_TAKES,
  shortLine,
  pauseAskTitle,
  pastSentence,
  roleChoices,
  listed,
  roleSays,
  signedLine,
  rolesLine,
  memberUntilLine,
  tieLine,
  teamEndsLine,
  noticeLine,
  lastDay,
  nameOf,
  OPEN_TEAM,
  pauseLine,
  teamLine,
  toolName,
  waitingForMe,
  whoText,
  startingLine,
  pastTeamLine,
  keptSentences,
  untilText,
  asRemoved,
  leavingSentences,
  endingSentences,
  appNewsLine,
  shownLine,
  emailedLine,
  type Emailed,
  saidLine,
  inviteShown,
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
import { boxes, removesLine, stillHere } from "~/lib/past-team";
import { shortDay } from "~/lib/dates";

/**
 * The teams this identity is in, and one team at a time: who is in it,
 * what waits for a signature, and how the team works with tools and AIs
 * (each tool, what it does in the agreement's own words, who holds it and
 * how, and who can pause it). All of it is read from the team's signed
 * agreement and history.
 */
declare const __WEB_URL__: string;

/** Said of a change that is signed and not made yet: it may wait for signatures or for its days, and its card says which. */
const WAITS_LINE = "What it still waits for is shown under On its way.";
/** The same, said on a part of the page that does not show those cards. */
const WAITS_ELSEWHERE = "What it still waits for is shown on People, under On its way.";

export default component$(() => {
  const teams = useSignal<Team[]>([]);
  const invites = useSignal<TeamInvite[]>([]);
  const starting = useSignal<Starting[]>([]);
  // Teams asked to join by a link, and the link or code being opened now.
  const asked = useSignal<AskedToJoin[]>([]);
  const joinWith = useSignal<{ code: string | null } | null>(null);
  const reads = useSignal(0);
  const making = useSignal(false);
  /** The invite whose page is open. */
  const answering = useSignal<string | null>(null);
  const inviting = useSignal(false);
  // What is being confirmed: "leave", or "remove:<identity>".
  const confirming = useSignal<string | null>(null);
  // Who takes over, where the rest of the team name someone.
  const taker = useSignal("");
  const keepUntil = useSignal("");
  const reason = useSignal("");
  const me = useSignal("");
  const known = useSignal<KnownPerson[]>([]);
  const loading = useSignal(true);
  const failed = useSignal<string | null>(null);
  const failures = useSignal(0);
  const open = useSignal<string | null>(null);
  const busy = useSignal<string | null>(null);
  const changing = useSignal(false);
  /** Whether the agreement shown is a page of blocks: what changes later stands on it. Not known until it is read. */
  const paged = useSignal<{ team: string; is: boolean } | null>(null);
  /** The changes being written to a team's page of blocks, by team: kept while anything else is looked at. */
  const writing = useStore<Record<string, Writing>>({});
  // Which part of a team's page is open: team, agreement, apps or history.
  const tab = useSignal("team");
  const adding = useSignal(false);
  // What the open team's apps have come to offer since they were added.
  const appNews = useSignal<AppNews[]>([]);
  const said = useSignal<{
    tone: "ok" | "warn";
    title: string;
    line: string;
    /** Someone it says will be removed: once they are, it has nothing left to say. */
    until_gone?: string;
    /** It speaks of people still to join: once the team has this many, they have. */
    until_people?: number;
  } | null>(null);

  const load = $(async () => {
    // A development build can show an example team: /style/team/
    if (import.meta.env.DEV && location.pathname.startsWith("/style/")) {
      const sample = await import("~/lib/team-sample");
      [teams.value, known.value, me.value] = [sample.sampleTeams(new URLSearchParams(location.search).get("past")), sample.SAMPLE_KNOWN, sample.SAMPLE_ME];
      if (open.value === null) open.value = sample.SAMPLE_TEAMS[0].team;
      tab.value = new URLSearchParams(location.search).get("part") ?? tab.value;
      loading.value = false;
      return;
    }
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
      confirming.value ||
      (open.value && tab.value === "agreement" && writing[open.value])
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
    // Another page (Connections) asked for one team.
    const wanted = sessionStorage.getItem(OPEN_TEAM);
    if (wanted) {
      sessionStorage.removeItem(OPEN_TEAM);
      if (teams.value.some((one) => one.team === wanted)) open.value = wanted;
    }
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
    async (id: string, run: () => Promise<{ title: string; line: string; until_gone?: string }>) => {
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

  const keep = $((team: string, member: string, who: string, day: string) =>
    act(`keep:${member}`, async () => {
      const until = day ? lastDay(day, Date.now()) : null;
      if (day && until === null) throw "Choose a last day that has not passed yet.";
      confirming.value = null;
      const placed = await invoke<boolean>("team_member_keep", { team, member, until });
      void invoke("agreements_deliver_now").catch(() => {});
      if (!placed) return { title: "Signed", line: WAITS_LINE };
      return { title: until === null ? `${who} is in the team with no last day` : `${who} is in the team longer`, line: "" };
    }),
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
    (team: string, ai: string, name: string, until: number | null, days: number) =>
      act(`renew:${ai}`, async () => {
        const placed = await invoke<boolean>("team_ai_renew", {
          team,
          ai,
          until,
          days,
        });
        return placed
          ? { title: `${name} stays in the team for ${days} more ${days === 1 ? "day" : "days"}`, line: "" }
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
  const confirm = $((team: string, event: string, version: string, asks = false) =>
    act(`stage:${event}`, async () => {
      const placed = await invoke<boolean>("team_stage_happened", {
        team,
        event,
        version,
      });
      void invoke("agreements_deliver_now").catch(() => {});
      return placed
        ? asks
          ? { title: "Confirmed", line: "Those who change the agreement are asked to make the change now." }
          : { title: "Confirmed, and it is in force", line: "" }
        : {
            title: "Confirmed",
            line: "It waits for the others who confirm it.",
          };
    }),
  );
  const replace = $(
    (
      team: string,
      what: "start" | "cancel" | "finish" | "back",
      owner: string | null,
      start: string | null,
      who: string,
      takes: string | null = null,
    ) =>
      act(`replace:${what}:${owner ?? start ?? ""}`, async () => {
        confirming.value = null;
        const placed = await invoke<boolean>("team_replace", {
          team,
          what,
          owner,
          start,
          takes,
        });
        void invoke("agreements_deliver_now").catch(() => {});
        const waits = {
          title: "Signed",
          line: "It takes effect once the team's history has it.",
        };
        if (what === "back" && placed)
          return { title: "You are back", line: "You are counted in the team's decisions again." };
        if (!placed) {
          return what === "finish"
            ? { title: "Finishing", line: TIME_WAIT }
            : waits;
        }
        return what === "start"
          ? {
              title: `The wait for ${who} has begun`,
              line: "They are told, and can cancel it at any time.",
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
  const takeBack = $((team: string, proposal: string, invite: boolean) =>
    act(`back:${proposal}`, async () => {
      await invoke("team_change_take_back", { team, proposal });
      void invoke("agreements_deliver_now").catch(() => {});
      return { title: "Taken back", line: invite ? "The invite no longer works." : "Nothing in the team changes." };
    }),
  );
  const takeBackEmail = $((team: string, code: string) =>
    act(`back:${code}`, async () => {
      await invoke("team_email_take_back", { team, code });
      return { title: "Taken back", line: "The link in the email no longer works." };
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
      what: "leave" | "remove" | "give_role" | "take_role" | "suspend" | "unsuspend" | "notice" | "notice_back",
      member: string | null,
      who: string,
      role: string | null = null,
      note: string | null = null,
    ) =>
      act(`member:${what}:${member ?? ""}:${role ?? ""}`, async () => {
        confirming.value = null;
        const placed = await invoke<boolean>("team_member_change", {
          team,
          what,
          member,
          role,
          note,
        });
        if (what === "remove") reason.value = "";
        void invoke("agreements_deliver_now").catch(() => {});
        if (what === "give_role" || what === "take_role") {
          const given = what === "give_role";
          return placed
            ? {
                title: given
                  ? `${who} now ${who === "You" ? "hold" : "holds"} the role ${roleSays(role ?? "")}`
                  : `${who} no longer ${who === "You" ? "hold" : "holds"} the role ${roleSays(role ?? "")}`,
                line: "",
              }
            : {
                title: "Signed",
                line: WAITS_LINE,
              };
        }
        if (what === "notice" || what === "notice_back") {
          return what === "notice"
            ? { title: "You said you will leave", line: "The team can see it. You can take it back." }
            : { title: "Taken back", line: "You stay in the team." };
        }
        if (what === "leave") {
          if (placed) open.value = null;
          return placed
            ? { title: "You left the team", line: "" }
            : {
                title: "Signed",
                line: "You leave once the team's history has it, or once your notice is up.",
              };
        }
        if (what === "suspend" || what === "unsuspend") {
          if (!placed) return { title: "Signed", line: WAITS_LINE };
          return what === "suspend"
            ? { title: `${who} is suspended`, line: "They take no part in the team until the team lifts it." }
            : { title: `The suspension of ${who} is lifted`, line: "They are counted in the team's decisions again." };
        }
        return placed
          ? {
              title: `${who} is removed`,
              line: "Anything they write to the team from now on is ignored.",
            }
          : {
              title: "Signed",
              until_gone: member ?? undefined,
              // A reason is asked for only where the team is shown a removal first.
              line:
                what === "remove" && teams.value.find((one) => one.team === team)?.removal_notice_days != null
                  ? `The team is shown this first, with your reason. ${who} is removed when its days are up, or at once if everyone signs it.`
                  : `${who} is removed once the others who must sign have signed.`,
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
    (invite) => invite.state === "waiting" && inviteShown(invite),
  );
  // Accepted, and the team is not here yet: the person is told what it waits for.
  const joining = invites.value.filter(
    (invite) =>
      invite.state === "accepted" &&
      inviteShown(invite) &&
      !teams.value.some((t) => t.team === invite.team && t.in_team),
  );

  if (team) {
    const me = team.me;
    const teamId = team.team;
    const name = (did: string) => nameOf(did, me, known.value);
    const myNotice = (team.notices ?? []).find((notice) => notice.who === me) ?? null;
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
      (p) => p.did === me && !p.ai && !p.keeper && !p.by_link,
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
    // A change that exactly half signed, where the agreement names someone to settle that.
    const tiePart = (change: Change) =>
      change.tie && !change.stale ? (
        <span class="mt-1 text-[13px] text-fg-2" data-testid="team-change-tie">
          {tieLine(change.tie, name(change.tie.who), change.signed_by.includes(change.tie.who), Date.now())}
        </span>
      ) : null;
    // Whoever proposed a change can take it back until it is made.
    const emailedPart = (one: Emailed) => {
      const code = one.code;
      return (
        <Card key={code} class="!gap-3.5" data-testid="team-emailed">
          <SectionLabel>On its way</SectionLabel>
          <div class="flex flex-col gap-1.5">
            <span class="text-base font-semibold text-fg [overflow-wrap:anywhere]">{one.email}</span>
            <span class="text-[14.5px] text-fg-2" data-testid="team-emailed-line">{emailedLine(one)}</span>
          </div>
          <div>
            <Button disabled={busy.value !== null} data-testid="team-emailed-back" onClick$={() => takeBackEmail(teamId, code)}>
              Take it back
            </Button>
          </div>
        </Card>
      );
    };
    const backPart = (change: Change) => {
      const [proposal, invite] = [change.proposal, change.act === "add"];
      return change.by === me && !change.stale ? (
        <div>
          <Button disabled={busy.value !== null} data-testid="team-change-back" onClick$={() => takeBack(teamId, proposal, invite)}>
            Take it back
          </Button>
        </div>
      ) : null;
    };
    const shownPart = (change: Change) => {
      const shown = change.shown;
      if (!shown || change.stale) return null;
      const proposal = change.proposal;
      const person = team.people.some(
        (p) => p.did === me && !p.ai && !p.keeper && !p.by_link,
      );
      const iObject = shown.objections.includes(me);
      const open = shown.state === "shown" || shown.state === "stopped";
      return (
        <div class="mt-1 flex flex-col items-start gap-2">
          {change.act === "remove" && change.note && (
            <span class="text-[14.5px] text-fg" data-testid="team-change-reason">
              {`Reason: ${change.note}`}
            </span>
          )}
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
          {person && open && !iObject && change.by !== me && change.act !== "remove" && (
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
    // What leaving would leave this person with, by the agreement as it stands.
    // The last person in a team ends it by leaving, and then the answers for that count.
    const persons_in = team.people.filter((p) => !p.ai && !p.keeper && !p.by_link);
    const lastOne = persons_in.length === 1 && persons_in[0].did === team.me;
    const leaves = team.keeping && { how: lastOne ? ("ended" as const) : ("left" as const), copy: !lastOne && team.keeping.added === "team_keeps_and_copy", keeps: (lastOne ? team.keeping.when_ended : team.keeping.received) === "keep" };
    const takesOff = !!team.keeping && [team.keeping.received, asRemoved(team.keeping).received, team.keeping.when_ended].includes("no_rights");
    const cannot = (team.works?.tools ?? []).filter((tool) => team.apps_remove?.[tool.tool] === false).map((tool) => toolName(tool.tool));
    // The parts of the page. One with nothing on it is left out.
    const parts: [string, string][] = [["team", "People"]];
    if (team.in_team) parts.push(["agreement", "How it works"]);
    if (team.in_team && !team.ended) parts.push(["apps", "Apps and secrets"]);
    if (team.history.length > 0) parts.push(["history", "History"]);
    const at = parts.some(([key]) => key === tab.value) ? tab.value : "team";
    const persons = team.people.filter((p) => !p.ai && !p.keeper).length || team.members.length;
    const stateLine = teamLine(team);
    // A change that waits, for this person or for others, stands beside the page, on People and How it works.
    const emailed = team.in_team && !team.ended ? (team.emailed ?? []) : [];
    // What was said of a change goes once the team shows the change itself.
    const saidIsOver =
      (said.value?.until_gone !== undefined && !team.people.some((p) => p.did === said.value?.until_gone)) ||
      (said.value?.until_people !== undefined && team.people.length >= said.value.until_people);
    // A page being written has a card of its own there.
    const side = mine.length + others.length + emailed.length > 0 && (at === "team" || (at === "agreement" && !writing[teamId]));
    const headLine = [
      team.is_a ? team.is_a[0].toUpperCase() + team.is_a.slice(1) : "",
      team.left_unread ? "" : persons === 1 ? "1 person" : `${persons} people`,
      /^\d+ members?$/.test(stateLine) ? "" : stateLine,
    ]
      .filter(Boolean)
      .join(" · ");
    // Inviting is a page of its own.
    if (inviting.value)
      return (
        <InviteToTeam
          team={teamId}
          title={team.title}
          whoCanBe={team.who_can_be ?? null}
          roles={team.can_invite_as}
          known={known.value}
          inTeam={team.people.map((p) => p.did)}
          onDone$={async (sent, emailed) => {
            inviting.value = false;
            if (!sent || sent.length === 0) return;
            said.value = {
              tone: "ok",
              title: sent.length === 1 ? `Invite ${emailed ? "emailed" : "sent"} to ${sent[0]}` : `${sent.length} invites sent`,
              line: sent.length === 1 ? "They join once they accept in their own Vault." : `To ${listed(sent)}. Each joins once they accept in their own Vault.`,
              until_people: team.people.length + sent.length,
            };
            await load();
          }}
        >
          {team.in_team && !team.ended && team.i_may.includes("add_member") && (
            <TeamJoin team={teamId} seen={reads.value} part="link" onChanged$={load} />
          )}
        </InviteToTeam>
      );
    return (
      <div class="v-prints flex flex-col gap-5" data-testid="team-page">
        <div class="flex flex-col gap-3">
          <button
            type="button"
            class="v-focus -ml-1 inline-flex min-h-9 items-center gap-1 self-start rounded-full pr-3 text-[15px] font-semibold text-fg-2 hover:text-fg"
            data-testid="team-back"
            onClick$={() => ((open.value = null), (said.value = null), (confirming.value = null))}
          >
            <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
              <path d="M15 5l-7 7 7 7" />
            </svg>
            Teams
          </button>
          <div class="flex flex-wrap items-center justify-between gap-3.5">
            <div class="flex min-w-0 items-center gap-4">
              <Picture id={team.team} size={64} label="" />
              <div class="flex min-w-0 flex-col gap-0.5">
                <h1
                  class="m-0 text-[clamp(28px,3.6vw,38px)] font-bold leading-tight tracking-[-0.03em] text-fg [overflow-wrap:anywhere]"
                  data-testid="team-title"
                >
                  {team.title || "A team"}
                </h1>
                <span class="text-[15.5px] text-fg-2" data-testid="team-line">
                  {pastTeamLine(team, known.value) || headLine}
                </span>
              </div>
            </div>
            {side && mine.length > 0 && (
              <Button
                class="v-read-jump"
                data-testid="team-jump"
                onClick$={() => document.getElementById("team-do")?.scrollIntoView({ behavior: "smooth", block: "start" })}
              >
                Go to the change
              </Button>
            )}
            {team.in_team && !team.ended && (
              <MoreMenu data-testid="team-more">
                <MenuItem danger disabled={busy.value !== null} onClick$={() => (confirming.value = "leave")} data-testid="team-leave-open">
                  Leave this team
                </MenuItem>
              </MoreMenu>
            )}
          </div>
        </div>

        {confirming.value === "leave" && (
          <Dialog title={`Leave ${team.title || "this team"}?`} data-testid="team-leave-ask">
            <div class="flex flex-col gap-2">
              {leaves && (
                <>
                  <div class="mb-1.5">
                    <Boxes all={boxes(leaves, true)} stacked />
                  </div>
                  {stillHere(leaves) && <span class="text-[15px] text-fg">{stillHere(leaves)}</span>}
                  {!leaves.keeps && cannot.length > 0 && (
                    <StateMark mark="warn" class="!whitespace-normal !font-medium">{`${listed(cannot)} can’t take it off. Delete it there yourself.`}</StateMark>
                  )}
                  <span class="text-[15px] text-fg-2">Your own conversations, files and identity are never touched.</span>
                </>
              )}
              <span class="text-[15px] text-fg-2">{lastOne ? `You are the last person in it, so the team ends when you leave.${leaves && !leaves.keeps ? " Nothing of it will be left anywhere." : ""}` : "To come back, someone has to invite you again."}</span>
              {team.i_owe_notice != null && !myNotice && (
                <span class="text-[15px] text-fg" data-testid="team-leave-notice-asked">
                  {`This team's agreement asks for ${team.i_owe_notice} ${team.i_owe_notice === 1 ? "day" : "days"} of notice before you leave. Say you will leave now, and you can leave after that. You can take it back.`}
                </span>
              )}
              {myNotice && (
                <span class="text-[15px] text-fg" data-testid="team-leave-notice-given">
                  {noticeLine(myNotice, "You", Date.now())}
                </span>
              )}
            </div>
            <Button q:slot="actions" disabled={busy.value !== null} onClick$={() => (confirming.value = null)}>
              Stay
            </Button>
            {myNotice && (
              <Button q:slot="actions" disabled={busy.value !== null} data-testid="team-notice-back" onClick$={() => change(teamId, "notice_back", null, "")}>
                Take it back
              </Button>
            )}
            {team.i_owe_notice != null && !myNotice ? (
              <Button q:slot="actions" kind="danger" disabled={busy.value !== null} data-testid="team-notice" onClick$={() => change(teamId, "notice", null, "")}>
                Say I will leave
              </Button>
            ) : (
              <Button q:slot="actions" kind="danger" disabled={busy.value !== null} data-testid="team-leave" onClick$={() => change(teamId, "leave", null, "")}>
                Leave
              </Button>
            )}
          </Dialog>
        )}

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

        <StillWorking when={busy.value !== null} />
        {said.value && !saidIsOver && (
          <Alert
            tone={said.value.tone}
            title={said.value.title}
            data-testid="team-said"
          >
            {said.value.line}
          </Alert>
        )}
        {asked.value.some((one) => one.team === teamId && one.state === "differs") && (
          <Alert tone="warn" title="This team's agreement says something else than its link did" data-testid="team-link-differs">
            <span>Read how this team works. If it is not what you joined for, leave.</span>
            <div class="mt-3 flex flex-wrap justify-end gap-2.5">
              <Button
                disabled={busy.value !== null}
                data-testid="team-link-differs-ok"
                onClick$={async () => {
                  await invoke("team_join_asked_dismiss", { team: teamId }).catch(() => {});
                  asked.value = asked.value.filter((one) => one.team !== teamId);
                }}
              >
                Stay
              </Button>
              <Button kind="danger" disabled={busy.value !== null} data-testid="team-link-differs-leave" onClick$={() => (confirming.value = "leave")}>
                Leave
              </Button>
            </div>
          </Alert>
        )}
        {team.waiting && (
          <Alert
            tone="info"
            title={team.left_unread ? "You are no longer in this team" : "This team is still getting in step on this device"}
            data-testid="team-waiting"
          >
            {team.left_unread ? "Another of your devices keeps its history. This one can’t read that yet, so nothing comes off here. It tries again by itself. If this stays, update Flowsta Vault on this device." : team.waiting}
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
          const [first, ...rest] = replacingLines(
            wait,
            me,
            known.value,
            Date.now(),
            ending,
            team.people.filter((person) => !person.ai).length <= 2,
          );
          return (
            <Alert
              key={wait.start}
              tone={wait.i_may_cancel ? "warn" : "info"}
              title={first.replace(/\.$/, "")}
              data-testid="team-replacing"
            >
              {rest.join(" ")}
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
                        : "I am here, cancel it"}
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

        <div class={side ? "v-read" : "flex flex-col"}>
        <div class="flex min-w-0 flex-col gap-5">
        {at === "team" && team.left && <PastTeam team={teamId} title={team.title} left={team.left} me={me} known={known.value} onChanged$={load} />}
        {at === "team" &&
          team.in_team &&
          !team.ended &&
          team.i_may.includes("add_member") && (
            <TeamJoin team={teamId} seen={reads.value} part="asks" onChanged$={load} />
          )}

        <div class={at === "team" && !team.left_unread ? "contents" : "hidden"}>
          {team.in_team && !team.ended && (team.notices ?? []).length > 0 && (
            <Alert tone="info" title="Leaving" data-testid="team-notices">
              {(team.notices ?? []).map((notice) => noticeLine(notice, notice.who === me ? "You" : name(notice.who), Date.now())).join(" ")}
            </Alert>
          )}
          {team.in_team && !team.ended && team.team_ends && teamEndsLine(team.team_ends, Date.now()) && (
            <Alert tone="info" title="This team ends by itself" data-testid="team-ends-soon">
              {teamEndsLine(team.team_ends, Date.now())}
            </Alert>
          )}
          {team.in_team && !team.ended && (team.short ?? []).length > 0 && (
            <Alert tone="info" title="A role is short of people" data-testid="team-short">
              {(team.short ?? []).map(shortLine).join(" ")}
            </Alert>
          )}
          <Card class="!gap-2 !px-3.5 !pb-3 !pt-[18px]" data-testid="team-members">
            <div class="mx-3.5 flex flex-wrap items-center justify-between gap-4">
              <SectionLabel>{persons === 1 ? "1 person" : `${persons} people`}</SectionLabel>
              {team.can_invite_as.length > 0 && !inviting.value && persons > 1 && (
                <Button
                  kind="secondary"
                  data-testid="team-invite-open"
                  onClick$={() => (
                    (inviting.value = true),
                    (said.value = null)
                  )}
                >
                  Invite people
                </Button>
              )}
            </div>
            {persons === 1 && team.can_invite_as.length > 0 && (
              <div class="mx-3.5 mb-1 flex flex-wrap items-center justify-between gap-3 rounded-2xl bg-inset px-4 py-3.5" data-testid="team-just-you">
                <span class="text-[15.5px] text-fg">It is just you so far.</span>
                <Button kind="primary" data-testid="team-invite-open" onClick$={() => ((inviting.value = true), (said.value = null))}>
                  Invite people
                </Button>
              </div>
            )}
            <div class="v-rows flex flex-col">
              {team.people
                .filter((person) => !person.ai && !person.keeper)
                .map((person) => {
                  const [did, who] = [person.did, name(person.did)];
                  const asking = confirming.value === `remove:${did}`;
                  const choices = roleChoices(team, did);
                  const choosing = confirming.value === `roles:${did}`;
                  const replacing = confirming.value === `replace:${did}`;
                  const keeping = confirming.value === `keep:${did}`;
                  const suspending = confirming.value === `suspend:${did}`;
                  const takes = team.replace_takes;
                  const username = known.value.find((one) => one.did === did)?.username ?? null;
                  return (
                    <div key={person.did} class="v-row relative flex flex-col" data-testid="team-member">
                      <div class="flex flex-col">
                        <Row>
                          <span q:slot="lead" class="flex h-11 w-11 shrink-0 items-center justify-center">
                            <Picture id={did} size={44} label="" />
                          </span>
                          <RowTitle>{did === me ? "You" : who}</RowTitle>
                          <RowNote>
                            {person.suspended ? (
                              <span data-testid="team-suspended">{did === me ? "Suspended · You take no part until the team lifts it" : "Suspended · Takes no part until the team lifts it"}</span>
                            ) : person.away ? (
                              <span data-testid="team-away">{did === me ? "Away · Not counted in the team's decisions until you are back" : "Away · Not counted in the team's decisions until they are back"}</span>
                            ) : person.by_link ? (
                              <span data-testid="team-by-link">Joined with the link · Not counted in the team's decisions</span>
                            ) : (
                              [rolesLine(person.roles, team.held_until, Date.now()) || "In the team", memberUntilLine(person, Date.now())].filter(Boolean).join(" · ")
                            )}
                          </RowNote>
                          {!asking &&
                            !choosing &&
                            !keeping &&
                            !suspending &&
                            !replacing && (
                              <span q:slot="end">
                                <MoreMenu dots data-testid="team-member-more">
                                  {did !== me && username && (
                                    <MenuItem data-testid="team-member-profile" onClick$={() => openLink(`${__WEB_URL__}/${username}`)}>
                                      See public profile
                                    </MenuItem>
                                  )}
                                  <MenuItem
                                    data-testid="team-member-copy"
                                    onClick$={async () => {
                                      await navigator.clipboard.writeText(did).catch(() => {});
                                      said.value = { tone: "ok", title: "Copied", line: did === me ? "Your permanent ID is copied." : `The permanent ID of ${who} is copied.` };
                                    }}
                                  >
                                    {did === me ? "Copy your permanent ID" : "Copy their permanent ID"}
                                  </MenuItem>
                                  {choices.length > 0 && (
                                    <MenuItem disabled={busy.value !== null} data-testid="team-roles-open" onClick$={() => (confirming.value = `roles:${did}`)}>
                                      {did === me ? "Change what you can do" : "Change what they can do"}
                                    </MenuItem>
                                  )}
                                  {did !== me && person.until != null && team.i_may.includes("add_member") && (
                                    <MenuItem disabled={busy.value !== null} data-testid="team-keep-open" onClick$={() => { keepUntil.value = ""; confirming.value = `keep:${did}`; }}>
                                      Keep in the team longer
                                    </MenuItem>
                                  )}
                                  {team.can_replace.includes(did) && (
                                    <MenuItem disabled={busy.value !== null} data-testid="team-replace-open" onClick$={() => (confirming.value = `replace:${did}`)}>
                                      They can no longer take part
                                    </MenuItem>
                                  )}
                                  {did !== me && !person.by_link && team.i_may.includes("remove_member") && (
                                    <MenuItem disabled={busy.value !== null} data-testid={person.suspended ? "team-unsuspend-open" : "team-suspend-open"} onClick$={() => (confirming.value = `suspend:${did}`)}>
                                      {person.suspended ? "Lift the suspension" : "Suspend"}
                                    </MenuItem>
                                  )}
                                  {did !== me && team.i_may.includes("remove_member") && (
                                    <>
                                      <MenuRule />
                                      <MenuItem danger disabled={busy.value !== null} data-testid="team-remove-open" onClick$={() => ((reason.value = ""), (confirming.value = `remove:${did}`))}>
                                        Remove from the team
                                      </MenuItem>
                                    </>
                                  )}
                                  {did === me && team.in_team && !team.ended && (
                                    <>
                                      <MenuRule />
                                      <MenuItem danger disabled={busy.value !== null} data-testid="team-member-leave" onClick$={() => (confirming.value = "leave")}>
                                        Leave this team
                                      </MenuItem>
                                    </>
                                  )}
                                </MoreMenu>
                              </span>
                            )}
                        </Row>
                        <div class="flex flex-col gap-3 px-3.5 pl-[73px] empty:hidden max-[640px]:pl-3.5 [&>*:last-child]:mb-3.5">
                        {did === me && person.away && !person.suspended && (
                          <div>
                            <Button kind="primary" disabled={busy.value !== null} data-testid="team-back" onClick$={() => replace(teamId, "back", null, null, who)}>
                              I am back
                            </Button>
                          </div>
                        )}
                        {suspending && (
                          <Dialog title={person.suspended ? `Lift the suspension of ${who}?` : `Suspend ${who}?`} data-testid="team-suspend-confirm">
                            <span class="text-[15px] text-fg">
                              {person.suspended
                                ? "They are counted in the team's decisions again, and can do what their role allows."
                                : "They stay in the team and can still read it and leave. They take no part in its decisions, and neither they nor their AI use anything of the team's, until the team lifts it. This takes what removing them would take."}
                            </span>
                            <Button q:slot="actions" disabled={busy.value !== null} onClick$={() => (confirming.value = null)}>
                              Cancel
                            </Button>
                            <Button q:slot="actions" kind="primary" disabled={busy.value !== null} data-testid="team-suspend" onClick$={() => change(teamId, person.suspended ? "unsuspend" : "suspend", did, who)}>
                              {person.suspended ? "Lift it" : "Suspend"}
                            </Button>
                          </Dialog>
                        )}
                        {keeping && (
                          <Dialog title={`Keep ${who} in the team longer?`} data-testid="team-keep">
                            <span class="text-[15px] text-fg">{`${memberUntilLine({ until: person.until }, Date.now())}. Choose a later last day, or leave it empty for no last day. This takes what inviting them took.`}</span>
                            <DateField
                              label="Their last day in the team (UTC)"
                              value={keepUntil.value}
                              first={utcToday()}
                              data-testid="team-keep-day"
                              onPick$={(value) => {
                                keepUntil.value = value;
                              }}
                            />
                            <Button q:slot="actions" disabled={busy.value !== null} onClick$={() => (confirming.value = null)}>
                              Cancel
                            </Button>
                            <Button q:slot="actions" kind="primary" disabled={busy.value !== null} data-testid="team-keep-go" onClick$={() => keep(teamId, did, who, keepUntil.value)}>
                              {keepUntil.value ? "Keep until that day" : "Keep with no last day"}
                            </Button>
                          </Dialog>
                        )}
                        {replacing &&
                          (() => {
                            const names = (team.replace_names ?? []).includes(did);
                            const days = (names ? team.replace_names_after_days : team.replace_after_days) ?? 30;
                            const others = team.people.filter((one) => !one.ai && !one.keeper && !one.away && one.did !== did);
                            return (
                              <Dialog title={`${who} can no longer take part?`} data-testid="team-replace-confirm">
                                <span class="text-[15px] text-fg">
                                  {`This starts a wait of ${days} days. ${who} is told, and can cancel it at any time. If the wait ends without that, ${who} is away: still in the team, and not counted in its decisions until they say they are back.${takes ? ` ${takes === me ? "You take" : `${name(takes)} takes`} over their roles.` : ""}`}
                                </span>
                                {names && (
                                  <>
                                    <span class="text-[15px] text-fg">Nobody left in the team can replace them, so the team says who takes over.</span>
                                    <Pick label="Who takes over" value={taker.value} choices={others.map((one) => [one.did, one.did === me ? "You" : name(one.did)])} testid="team-replace-taker" onPick$={(value) => { taker.value = value; }} />
                                  </>
                                )}
                                <Button q:slot="actions" disabled={busy.value !== null} onClick$={() => (confirming.value = null)}>
                                  Cancel
                                </Button>
                                <Button q:slot="actions" kind="primary" disabled={busy.value !== null || (names && !taker.value)} data-testid="team-replace-start" onClick$={() => replace(teamId, "start", did, null, who, names ? taker.value : null)}>
                                  {`Start the ${days} days`}
                                </Button>
                              </Dialog>
                            );
                          })()}
                        {choosing && (
                          <Dialog title={did === me ? "What can you do?" : `What can ${who} do?`} data-testid="team-roles">
                            <div class="flex flex-col gap-2.5">
                              {choices.map((choice) => {
                                const [role, has] = [choice.role, choice.has];
                                return (
                                  <div key={role} class="flex flex-wrap items-center justify-between gap-3 rounded-2xl bg-inset px-4 py-3">
                                    <span class="flex min-w-0 flex-col">
                                      <b class="font-semibold text-fg [overflow-wrap:anywhere]">{roleSays(role)}</b>
                                      <span class="text-[14px] text-fg-2">{has ? "Has this role" : "Does not have it"}</span>
                                    </span>
                                    <Button
                                      kind={has ? "secondary" : "primary"}
                                      disabled={busy.value !== null}
                                      data-testid={has ? "team-role-take" : "team-role-give"}
                                      onClick$={() => change(teamId, has ? "take_role" : "give_role", did, who, role)}
                                    >
                                      {has ? `Take ${roleSays(role)} away` : `Give the role ${roleSays(role)}`}
                                    </Button>
                                  </div>
                                );
                              })}
                            </div>
                            <Button q:slot="actions" disabled={busy.value !== null} onClick$={() => (confirming.value = null)}>
                              Cancel
                            </Button>
                          </Dialog>
                        )}
                        {asking && (
                          <Dialog title={`Remove ${who}?`} data-testid="team-remove-confirm">
                            <div class="flex flex-col gap-2">
                              {team.keeping &&
                                leavingSentences(asRemoved(team.keeping), "they").map((sentence) => (
                                  <span key={sentence} class="text-[15px] text-fg">
                                    {sentence}
                                  </span>
                                ))}
                              <span class="text-[15px] text-fg-2">They are told they were removed, and by whom.</span>
                              {team.removal_notice_days != null && (
                                <>
                                  <span class="text-[15px] text-fg" data-testid="team-remove-notice">
                                    {`The team is shown this for ${team.removal_notice_days} ${team.removal_notice_days === 1 ? "day" : "days"} first, with your reason, and ${who} can answer. It is made after that, or at once if everyone in the team signs it, ${who} included.`}
                                  </span>
                                  <Field label="Why" value={reason.value} data-testid="team-remove-reason" onInput$={(value) => { reason.value = value; }} />
                                </>
                              )}
                              {team.who_can_be && (
                                <>
                                  {team.removal_notice_days == null && (
                                    <Field label="Why (you can leave this empty)" value={reason.value} data-testid="team-remove-reason" onInput$={(value) => { reason.value = value; }} />
                                  )}
                                  <div>
                                    <Button kind="quiet" data-testid="team-remove-not-a-member" onClick$={() => { reason.value = NOT_A_MEMBER_ANY_MORE; }}>
                                      They no longer meet who can be a member
                                    </Button>
                                  </div>
                                </>
                              )}
                            </div>
                            <Button q:slot="actions" disabled={busy.value !== null} onClick$={() => (confirming.value = null)}>
                              Cancel
                            </Button>
                            <Button q:slot="actions" kind="danger-filled" data-testid="team-remove" disabled={busy.value !== null || (team.removal_notice_days != null && !reason.value.trim())} onClick$={() => change(teamId, "remove", did, who, null, team.removal_notice_days != null || team.who_can_be ? reason.value.trim() || null : null)}>
                              Remove
                            </Button>
                          </Dialog>
                        )}
                        </div>
                      </div>
                    </div>
                  );
                })}
              {(team.works?.ais ?? []).map((ai) => {
                const [aiId, aiName, aiUntil, aiDays] = [
                  ai.did,
                  name(ai.did),
                  ai.until,
                  team.ai_days,
                ];
                return (
                  <div key={ai.did} class="v-row relative flex flex-col">
                    <AiRow
                      ai={ai}
                      days={aiDays}
                      name={aiName}
                      answers={
                        ai.answers_to
                          ? name(ai.answers_to)
                          : ai.answers_to_role
                            ? `whoever holds the role ${roleSays(ai.answers_to_role)}`
                            : ""
                      }
                      line={pauseLine(ai, me, known.value)}
                      busy={busy.value}
                      until={untilText(ai.until, Date.now())}
                      onPause$={(resume) => pause(teamId, aiId, aiName, resume)}
                      canAsk={canAskToPause(ai, me)}
                      onAsk$={(why) => ask(teamId, aiId, aiName, why)}
                      onRenew$={() => renew(teamId, aiId, aiName, aiUntil, aiDays)}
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
                        class="flex flex-wrap items-center justify-end gap-2.5 px-3.5 pb-3.5"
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

        {at === "apps" &&
          team.in_team &&
          !team.ended &&
          (mayChange || (team.works?.tools.length ?? 0) > 0) && (
            <Card class="!gap-2 !px-3.5 !pb-3 !pt-[18px]" data-testid="team-apps">
              {adding.value && (
                <Dialog title="Add an app" wide data-testid="team-app-dialog">
                <AddApp
                  team={teamId}
                  me={me}
                  known={known.value}
                  takesOff={takesOff}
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
                        : WAITS_ELSEWHERE,
                    };
                    await load();
                  }}
                />
                </Dialog>
              )}
                  <div class="mx-3.5 flex min-h-11 flex-wrap items-center justify-between gap-4">
                    <SectionLabel>Apps</SectionLabel>
                    {mayChange && (
                      <Button disabled={busy.value !== null} data-testid="team-app-open" onClick$={() => (adding.value = true)}>
                        Add an app
                      </Button>
                    )}
                  </div>
                  {!(team.works && team.works.tools.length > 0) && (
                    <span class="mx-3.5 mb-2 text-[15px] text-fg-2">No apps yet. An app added here can be used by the whole team.</span>
                  )}
                  {team.works && team.works.tools.length > 0 && (
                    <>
                      <div class="v-rows flex flex-col">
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
                              removes={removesLine(team.apps_remove?.[tool.tool])}
                              warn={takesOff && team.apps_remove?.[tool.tool] === false}
                            />
                          );
                        })}
                      </div>
                      {team.works.ais.length > 0 && (
                        <span
                          class="mx-3.5 mb-2 text-[14.5px] text-fg-2"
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
                        class="mx-3.5 mb-2 text-[14.5px] text-fg-2"
                        data-testid="team-app-news"
                      >
                        {appNewsLine(news)}
                      </span>
                    ))}
            </Card>
          )}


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
        {at === "agreement" && team.in_team && !team.ended && (
          <TeamPage
            key={teamId}
            team={teamId}
            number={team.number}
            me={me}
            people={team.people.filter((p) => !p.ai && !p.keeper && !p.by_link).map((p) => ({ did: p.did, name: nameOf(p.did, me, known.value), me: p.did === me, roles: p.roles, note: p.suspended ? "suspended" : p.away ? "away" : undefined }))}
            others={team.people.filter((p) => !p.keeper && (p.ai || p.by_link)).map((p) => ({ did: p.did, name: nameOf(p.did, me, known.value), me: p.did === me, roles: p.roles, note: p.ai ? "an AI" : "joined with the link" }))}
            known={known.value}
            can={mayChange}
            writing={writing}
            paged={paged}
            sending={busy.value !== null}
            steps={Object.fromEntries(
              team.later.map((later) => {
                const asked = team.changes.find((change) => change.act === "happened" && !change.stale && change.stage === later.says);
                const timed = team.timing.some((change) => change.event === later.id);
                return [`later.${later.id}`, { lines: stepStands(later, me, known.value, team.timing, asked), confirm: later.i_can_confirm && !asked && !timed, write: later.state === "to_come" && !!later.due }];
              }),
            )}
            onHappened$={(step, version, asks) => confirm(teamId, step, version, asks)}
            onDone$={async (inForce) => {
              // Another team can be open by now: this is said on the page of the one it is about.
              if (open.value === teamId) said.value = {
                tone: "ok",
                title: inForce ? "The team's agreement changed" : "You signed the change",
                line: inForce ? "The new version holds from now. It is in the team's history." : WAITS_LINE,
              };
              await load();
            }}
          >
            {/* An agreement with later steps, apps or tools in it: more than a page of blocks holds yet. */}
            <Card class={changing.value ? "" : "!gap-2 !px-3.5 !pb-3 !pt-[22px]"} data-testid="team-works">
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
                        : WAITS_LINE,
                    };
                    await load();
                  }}
                />
              ) : (
                <>
                  <SectionLabel class="mx-3.5">How this team works</SectionLabel>
                  <TeamRules
                    key={teamId}
                    team={teamId}
                    number={team.number}
                    people={team.people
                      .filter((p) => !p.ai && !p.keeper && !p.by_link && p.did !== me)
                      .map((p) => ({
                        did: p.did,
                        name: nameOf(p.did, me, known.value),
                      }))}
                    me={{ did: me, name: nameOf(me, me, known.value) }}
                    onDone$={async (inForce) => {
                      said.value = {
                        tone: "ok",
                        title: inForce
                          ? "The team's agreement changed"
                          : "You signed the change",
                        line: inForce
                          ? "The new version holds from now. It is in the team's history."
                          : WAITS_LINE,
                      };
                      await load();
                    }}
                  >
                    {mayChange && (
                      <div class="flex justify-end px-3.5 pb-1">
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
          </TeamPage>
        )}

        {at === "agreement" && team.in_team && !team.ended && !changing.value && (
          <TeamLife
            team={team}
            names={(team.look?.asked ?? []).map(name)}
            onRules$={() =>
              document
                .querySelector('[data-testid="team-works"]')
                ?.scrollIntoView({ behavior: "smooth", block: "start" })
            }
            onSecrets$={() => {
              tab.value = "apps";
            }}
            onChanged$={async (what, placed) => {
              said.value =
                what === "members"
                  ? null
                  : what === "asked"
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
                          : WAITS_LINE,
                      }
                    : {
                        tone: "ok",
                        title: placed
                          ? "The rule stays as it is"
                          : "You signed the change",
                        line: placed
                          ? "The new version holds from now. It is in the team's history."
                          : WAITS_LINE,
                      };
              await load();
            }}
          />
        )}

        {at === "agreement" && team.later.length > 0 && (!team.in_team || team.ended || (paged.value?.team === teamId && !paged.value.is)) && (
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
                      change.act === "happened" && !change.stale && change.stage === later.says,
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
                              onClick$={() => confirm(teamId, event, later.version ?? "", later.asks)}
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

        {at === "team" && !team.left && team.keeping && pastTeamLine(team, known.value) && (
          <Card data-testid="team-kept">
            <SectionLabel>What you keep</SectionLabel>
            <div class="flex flex-col gap-2">
              {keptSentences(team.history.find((past) => past.about === team.me || past.by === team.me)?.act === "remove" ? asRemoved(team.keeping) : team.keeping).map((sentence) => (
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
              </div>
            </details>
          </Card>
        )}

        {at === "history" && team.history.length > 0 && (
          <Card class="!gap-2 !px-3.5 !pb-3 !pt-[22px]" data-testid="team-history">
            <SectionLabel class="mx-3.5">What has happened</SectionLabel>
            <div class="v-rows flex flex-col">
              {team.history.map((past) => (
                <div key={past.number} class="v-row relative flex items-start gap-[15px] px-3.5 py-[13px] max-[560px]:flex-col max-[560px]:gap-1" data-testid="team-history-row">
                  <time class="w-24 shrink-0 pt-px text-[14.5px] text-fg-2">
                    {shortDay(past.at)}
                  </time>
                  <div class="flex min-w-0 flex-1 flex-col gap-0.5">
                    <span class="text-[16.5px] font-semibold text-fg [overflow-wrap:anywhere]">{pastSentence(past, me, known.value)[0]}</span>
                    <span class="text-[14.5px] text-fg-2 [overflow-wrap:anywhere] empty:hidden">{pastSentence(past, me, known.value)[1]}</span>
                    {past.note && <span class="text-[14.5px] text-fg-2">{past.note}</span>}
                    {past.changed && (
                      <details data-testid="team-history-changed">
                        <summary class="v-focus cursor-pointer list-none rounded-xl text-[14.5px] font-semibold text-link">What changed</summary>
                        <div class="mt-2">
                          <ChangedLines
                            changed={past.changed}
                            tense="did"
                            takesOver={past.changed.takes_over ? name(past.changed.takes_over) : null}
                            settlesTies={past.changed.settles_ties ? name(past.changed.settles_ties) : null}
                          />
                        </div>
                      </details>
                    )}
                  </div>
                </div>
              ))}
            </div>
          </Card>
        )}

        </div>
        {side && (
          <div class="v-read-side flex min-w-0 flex-col gap-4" id="team-do" data-testid="team-changes">
            <div class="contents" data-testid="team-changes-mine">
            {mine.map((change) => {
              const proposal = change.proposal;
              const dots = Math.min(change.needed, 12);
              return (
                <Card key={change.proposal} class="!gap-3.5" data-testid="team-change-card">
                  <SectionLabel>A change waits for you</SectionLabel>
                  <div class="flex flex-col gap-1.5">
                    <span class="text-base font-semibold text-fg">
                      {changeWord(change.act)}
                      {change.about ? `: ${name(change.about)}${change.role ? `, ${roleSays(change.role)}` : ""}` : ""}
                    </span>
                    {change.stage && <span class="text-[15px] text-fg">{change.stage}</span>}
                    {change.changed && (
                      <ChangedLines
                        changed={change.changed}
                        tense="would"
                        takesOver={change.changed.takes_over ? name(change.changed.takes_over) : null}
                        settlesTies={change.changed.settles_ties ? name(change.changed.settles_ties) : null}
                      />
                    )}
                  </div>
                  <div class="flex flex-col gap-2">
                    {(change.steps ?? []).length === 0 && (
                      <div class="flex gap-1.5" aria-hidden="true">
                        {Array.from({ length: dots }, (_, i) => (
                          <span key={i} class={`h-1.5 flex-1 rounded-full ${i < change.have ? "bg-ok" : "bg-inset"}`} />
                        ))}
                      </div>
                    )}
                    <span class="text-[14.5px] text-fg-2">
                      {name(change.by)} suggested it. {signedLine(change)}.
                    </span>
                    {tiePart(change)}
                    {shownPart(change)}
                  </div>
                  {!change.changed?.unreadable && (
                    <div class="flex flex-col gap-2">
                      <Button kind="primary" size={50} wide disabled={busy.value !== null} data-testid="team-change-sign" onClick$={() => sign(teamId, proposal)}>
                        {busy.value === `sign:${change.proposal}` ? "Signing…" : "Sign"}
                      </Button>
                      <span class="text-center text-[14px] text-fg-2">Uses none of your signatures</span>
                    </div>
                  )}
                  {saidPart(change)}
                  {backPart(change)}
                </Card>
              );
            })}
            </div>
            {others.length > 0 && (
              <div class="contents" data-testid="team-changes-others">
              {others.map((change) => {
                const proposal = change.proposal;
                return (
                  <Card key={change.proposal} class="!gap-3.5" data-testid="team-change-card">
                    <SectionLabel>On its way</SectionLabel>
                    <div class="flex flex-col gap-1.5">
                      <span class="text-base font-semibold text-fg">
                        {changeWord(change.act)}
                      </span>
                      {change.about && (
                        <span class="text-sm text-fg">
                          {name(change.about)}
                          {change.role ? ` · ${roleSays(change.role)}` : ""}
                        </span>
                      )}
                      {change.stage && (
                        <span class="text-sm text-fg">{change.stage}</span>
                      )}
                      {change.changed && (
                        <details open={!change.stale} data-testid="team-change-what">
                          <summary class="v-focus cursor-pointer list-none rounded-xl text-[14.5px] font-semibold text-link">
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
                              settlesTies={change.changed.settles_ties ? name(change.changed.settles_ties) : null}
                            />
                          </div>
                        </details>
                      )}
                      <span class="text-[14.5px] text-fg-2">
                        Proposed by {name(change.by)} · {signedLine(change)}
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
                      {tiePart(change)}
                      {shownPart(change)}
                      {saidPart(change)}
                      {backPart(change)}
                    </div>
                  </Card>
                );
              })}
              </div>
            )}
            {emailed.map(emailedPart)}
          </div>
        )}
        </div>
      </div>
    );
  }

  // An invite is a page of its own, where it is answered.
  const asked_to = invites.value.find((invite) => invite.proposal === answering.value && inviteShown(invite) && invite.state !== "declined");
  if (asked_to && !teams.value.some((t) => t.team === asked_to.team && t.in_team))
    return (
      <Invited
        invite={asked_to}
        known={known.value}
        busy={busy.value}
        onBack$={() => (answering.value = null)}
        onAnswer$={async (accept) => {
          const proposal = asked_to.proposal;
          await answer(proposal, accept);
          if (!accept) answering.value = null;
        }}
      />
    );

  // Joining with a code is a page of its own.
  if (joinWith.value)
    return (
      <JoinTeam
          key={joinWith.value.code ?? "typed"}
          code={joinWith.value.code}
          onDone$={async (askedTitle, joining) => {
            joinWith.value = null;
            if (!askedTitle) return;
            said.value = joining
              ? { tone: "ok", title: `You are joining ${askedTitle}`, line: `${JOINING_TAKES} You can close this page.` }
              : {
                  tone: "ok",
                  title: `You asked to join ${askedTitle}`,
                  line: "You are in once someone there lets you in.",
                };
            await load();
          }}
        />
    );

  // Starting a team is a page of its own.
  if (making.value)
    return (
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
    );

  return (
    <div class="flex flex-col gap-5" data-testid="teams-page">
      <div class="flex flex-wrap items-center justify-between gap-3.5">
        <h1 class="m-0 text-[clamp(30px,4vw,40px)] font-bold leading-tight tracking-[-0.03em] text-fg">Teams</h1>
        {!making.value && !joinWith.value && (
          <div class="flex flex-wrap gap-2.5">
            <Button
              size={50}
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
              size={50}
              data-testid="team-new-open"
              onClick$={() => ((making.value = true), (said.value = null))}
            >
              <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" class="-ml-1 mr-2">
                <path d="M12 5v14M5 12h14" />
              </svg>
              New team
            </Button>
          </div>
        )}
      </div>

      {failed.value && (
        <Alert tone="warn" title="The teams could not be read">
          {failed.value}
        </Alert>
      )}
      <StillWorking when={busy.value !== null} />
      {said.value && (
        <Alert
          tone={said.value.tone}
          title={said.value.title}
          data-testid="team-said"
        >
          {said.value.line}
        </Alert>
      )}

      <TeamList
        teams={teams.value}
        waitingInvites={waitingInvites}
        joining={joining}
        starting={starting.value}
        known={known.value}
        me={me.value}
        busy={busy.value}
        loading={loading.value}
        onOpen$={(id) => (
          (open.value = id),
          (tab.value = "team"),
          (said.value = null)
        )}
        onInvite$={(proposal) => ((answering.value = proposal), (said.value = null))}
        onNew$={() => ((making.value = true), (said.value = null))}
        takenBack={invites.value.filter((invite) => invite.taken_back)}
        onTakenBackOk$={async (proposal) => {
          await invoke("team_invite_clear", { proposal }).catch(() => {});
          await load();
        }}
        asked={asked.value.filter((one) => one.state !== "differs")}
        onAskedOk$={async (team) => {
          await invoke("team_join_asked_dismiss", { team }).catch(() => {});
          await load();
        }}
      />
    </div>
  );
});

const AiRow = component$<{
  ai: Ai;
  /** How many days one renewal keeps it in the team. */
  days: number;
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
    days,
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
    <div class="v-row relative flex flex-col" data-testid="team-ai">
      <Row wrap>
        <span q:slot="lead" class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-inset text-fg-2">
          <svg aria-hidden="true" width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <path d="M12 3v3M6 8h12a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2zM9 13v1M15 13v1" />
          </svg>
        </span>
        <RowTitle>{name}</RowTitle>
        <RowNote>
          An AI{answers ? `, answering to ${answers}` : ""} · {listed(ai.roles.map(roleSays))}
          {line ? ` · ${line}` : ""}
          {until && (
            <>
              {" · "}
              <span data-testid="team-ai-until">{until}</span>
            </>
          )}
        </RowNote>
        <div q:slot="end" class="flex items-center gap-2.5">
          {ai.paused_by && <StateMark mark="off">Paused</StateMark>}
          {(ai.i_can_pause || (ai.i_can_renew && ai.until !== null) || canRemove) && (
            <MoreMenu dots data-testid="team-ai-more">
              {ai.i_can_pause && (
                <MenuItem disabled={busy !== null} data-testid={ai.paused_by !== null ? "team-resume" : "team-pause"} onClick$={() => onPause$(ai.paused_by !== null)}>
                  {ai.paused_by !== null ? "Resume" : "Pause"}
                </MenuItem>
              )}
              {ai.i_can_renew && ai.until !== null && (
                <MenuItem disabled={busy !== null} data-testid="team-ai-renew" onClick$={() => onRenew$()}>
                  {`Renew for ${days} ${days === 1 ? "day" : "days"}`}
                </MenuItem>
              )}
              {canRemove && (
                <>
                  {ai.i_can_renew && ai.until !== null && <MenuRule />}
                  <MenuItem danger disabled={busy !== null} data-testid="team-ai-remove-open" onClick$={() => onRemoveOpen$()}>
                    Remove from the team
                  </MenuItem>
                </>
              )}
            </MoreMenu>
          )}
        </div>
      </Row>
      <div class="px-3.5 pl-[73px] empty:hidden max-[640px]:pl-3.5 [&>*:last-child]:mb-3.5">
        <AskPause id={ai.did} show={canAsk} busy={busy} onAsk$={onAsk$} />
      </div>
    </div>
  ),
);

export const head: DocumentHead = {
  title: "Teams - Flowsta Vault",
};
