import {
  $,
  component$,
  useSignal,
  useTask$,
  type QRL,
} from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { CopyButton } from "~/components/ui/CopyButton";
import { Field } from "~/components/ui/Field";
import { Picture } from "~/components/ui/Picture";
import { type Person } from "~/lib/agreements";
import { nameOfFound } from "~/lib/people";
import {
  askedLine,
  linkEndsLine,
  listed,
  type AskedToJoin,
  type JoinLook,
  type TeamJoining,
} from "~/lib/teams";

/**
 * Joining a team by its link. Someone who may add people makes the link
 * and is shown who asks; whoever holds the link or its code reads how the
 * team works and asks to join. Nobody is in a team until someone there
 * lets them in.
 */

/** Who is asking, by username, name and picture when they can be looked up. */
const Asker = component$<{ did: string }>(({ did }) => {
  const found = useSignal<Person | null>(null);
  useTask$(async () => {
    found.value = await invoke<Person | null>("find_person", {
      who: did,
    }).catch(() => null);
  });
  const name = (found.value && nameOfFound(found.value)) || "Someone";
  return (
    <div class="flex min-w-0 items-center gap-3">
      {found.value?.profile_picture ? (
        <img
          src={found.value.profile_picture}
          alt=""
          width={36}
          height={36}
          class="h-9 w-9 shrink-0 rounded-full object-cover"
        />
      ) : (
        <span
          class="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-field text-sm font-bold text-fg-2"
          aria-hidden="true"
        >
          {name.replace(/^@/, "").slice(0, 1).toUpperCase()}
        </span>
      )}
      <span
        class="truncate text-[15px] font-bold text-fg"
        data-testid="team-join-asker"
      >
        {name}
      </span>
    </div>
  );
});

/** On a team's page, for someone who may let people in: who asks, and the link. */
export const TeamJoin = component$<{
  team: string;
  /** Changes whenever the team is read again. */
  seen: number;
  onChanged$: QRL<() => void>;
}>(({ team, seen, onChanged$ }) => {
  const joining = useSignal<TeamJoining | null>(null);
  const busy = useSignal<string | null>(null);
  const failed = useSignal<string | null>(null);
  const more = useSignal(false);

  const read = $(async () => {
    joining.value = await invoke<TeamJoining>("team_joining", { team }).catch(
      () => joining.value,
    );
  });
  useTask$(async ({ track }) => {
    track(() => seen);
    await read();
  });
  const act = $(async (what: string, run: QRL<() => Promise<unknown>>) => {
    if (busy.value) return;
    busy.value = what;
    failed.value = null;
    try {
      await run();
      void invoke("agreements_deliver_now").catch(() => {});
    } catch (e) {
      failed.value = String(e);
    }
    await read();
    busy.value = null;
    await onChanged$();
  });

  const state = joining.value;
  if (!state?.may) return null;
  const link = state.link;
  return (
    <>
      {state.asks.length > 0 && (
        <Card data-testid="team-join-asks">
          <SectionLabel>Asking to join</SectionLabel>
          <div class="flex flex-col gap-2.5">
            {state.asks.map((ask) => {
              const by = ask.by;
              return (
                <Inset key={by}>
                  <div class="flex flex-wrap items-center justify-between gap-4">
                    <Asker did={by} />
                    <div class="flex gap-2.5">
                      <Button
                        kind="secondary"
                        disabled={busy.value !== null}
                        data-testid="team-join-decline"
                        onClick$={() =>
                          act(
                            `no:${by}`,
                            $(() =>
                              invoke("team_join_decline", { team, asker: by }),
                            ),
                          )
                        }
                      >
                        Decline
                      </Button>
                      <Button
                        kind="primary"
                        disabled={busy.value !== null}
                        data-testid="team-join-let-in"
                        onClick$={() =>
                          act(
                            `in:${by}`,
                            $(() =>
                              invoke("team_join_let_in", { team, asker: by }),
                            ),
                          )
                        }
                      >
                        {busy.value === `in:${by}` ? "One moment…" : "Let in"}
                      </Button>
                    </div>
                  </div>
                </Inset>
              );
            })}
          </div>
        </Card>
      )}
      <Card data-testid="team-join-link">
        <div class="flex flex-wrap items-center justify-between gap-4">
          <SectionLabel>Link to join</SectionLabel>
          {!link && (
            <Button
              kind="secondary"
              disabled={busy.value !== null}
              data-testid="team-link-make"
              onClick$={() =>
                act(
                  "make",
                  $(() => invoke("team_link_make", { team })),
                )
              }
            >
              {busy.value === "make" ? "One moment…" : "Make a link"}
            </Button>
          )}
        </div>
        {failed.value && (
          <Alert tone="warn" title="Not done" data-testid="team-join-failed">
            {failed.value}
          </Alert>
        )}
        {!link && (
          <span class="text-sm text-fg-2">
            Anyone with the link can ask to join. You choose who is let in.
          </span>
        )}
        {link && (
          <div class="flex flex-col gap-3">
            <Inset>
              <div class="flex flex-wrap items-center justify-between gap-4">
                <div class="flex min-w-0 flex-col gap-0.5">
                  <span
                    class="font-mono text-[17px] font-bold tracking-wide text-fg"
                    data-testid="team-link-code"
                  >
                    {link.code}
                  </span>
                  <span class="text-[13px] text-fg-2">
                    {linkEndsLine(link.ends)}
                  </span>
                </div>
                <div class="flex gap-2">
                  <CopyButton text={link.url} label="Copy link" />
                  <CopyButton text={link.code} label="Copy code" />
                </div>
              </div>
            </Inset>
            <span class="text-sm text-fg-2">
              Anyone with the link or the code can ask to join. You choose who
              is let in.
            </span>
            <div>
              <button
                type="button"
                class="v-focus rounded text-[13px] font-bold text-fg-2 underline-offset-2 hover:underline"
                aria-expanded={more.value}
                data-testid="team-link-more"
                onClick$={() => (more.value = !more.value)}
              >
                More
              </button>
            </div>
            {more.value && (
              <div class="flex flex-wrap gap-2.5">
                <Button
                  disabled={busy.value !== null}
                  data-testid="team-link-end"
                  onClick$={() =>
                    act(
                      "end",
                      $(() => invoke("team_link_end", { team })),
                    )
                  }
                >
                  End this link
                </Button>
                <Button
                  disabled={busy.value !== null}
                  data-testid="team-link-new"
                  onClick$={() =>
                    act(
                      "make",
                      $(() => invoke("team_link_make", { team })),
                    )
                  }
                >
                  Make a new link
                </Button>
              </div>
            )}
          </div>
        )}
      </Card>
    </>
  );
});

/**
 * A team's link, opened: its name, how it works, what the person would
 * be, and "Ask to join". Opened from a link, or from a code typed in.
 */
export const JoinTeam = component$<{
  /** The code from a link that opened the Vault, if one did. */
  code: string | null;
  onDone$: QRL<(asked: string | null) => void>;
}>(({ code, onDone$ }) => {
  const typed = useSignal(code ?? "");
  const looked = useSignal<JoinLook | null>(null);
  const busy = useSignal(false);
  const failed = useSignal<string | null>(null);

  const look = $(async () => {
    if (busy.value || !typed.value.trim()) return;
    busy.value = true;
    failed.value = null;
    try {
      // A development build can show an example team: /style/teams/?state=look
      if (import.meta.env.DEV && location.pathname.startsWith("/style/")) {
        looked.value = (await import("~/lib/team-sample")).SAMPLE_LOOK;
        busy.value = false;
        return;
      }
      looked.value = await invoke<JoinLook>("team_join_look", {
        code: typed.value,
      });
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });
  useTask$(async () => {
    if (code) await look();
  });
  const ask = $(async () => {
    if (busy.value || !looked.value) return;
    busy.value = true;
    failed.value = null;
    try {
      await invoke("team_join_ask", { code: typed.value });
      void invoke("agreements_deliver_now").catch(() => {});
      busy.value = false;
      await onDone$(looked.value.title || "the team");
      return;
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });

  const team = looked.value;
  const back = (
    <button
      type="button"
      class="v-focus -ml-1 inline-flex min-h-9 items-center gap-1 self-start rounded-full pr-3 text-[15px] font-semibold text-fg-2 hover:text-fg"
      data-testid="team-join-back"
      disabled={busy.value}
      onClick$={() => onDone$(null)}
    >
      <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
        <path d="M15 5l-7 7 7 7" />
      </svg>
      Teams
    </button>
  );
  const problem = failed.value && (
    <Alert tone="warn" title="Not yet" data-testid="team-join-problem">
      {failed.value}
    </Alert>
  );
  if (!team)
    return (
      <div class="flex max-w-3xl flex-col gap-5" data-testid="team-join">
        <div class="flex flex-col gap-3">
          {back}
          <h1 class="m-0 text-[clamp(30px,4vw,40px)] font-bold leading-tight tracking-[-0.03em] text-fg">Join with a code</h1>
        </div>
        {problem}
        <form
          class="v-card flex flex-col gap-5 rounded-3xl px-[30px] py-7 max-[700px]:px-5 max-[700px]:py-[22px]"
          preventdefault:submit
          onSubmit$={look}
        >
          <div class="flex flex-col gap-2">
            <Field
              label="The team's code"
              value={typed.value}
              mono
              placeholder="ABCDE-FGHJK-LMNPQ-RSTUV"
              autocomplete="off"
              onInput$={(v) => (typed.value = v)}
              data-testid="team-join-code"
            />
            <span class="text-fg-2">Someone in the team sends it to you. If they sent a link, just open it.</span>
          </div>
          <div class="flex flex-wrap justify-end gap-3 max-[700px]:[&>button]:flex-1">
            <Button size={50} disabled={busy.value} data-testid="team-join-cancel" onClick$={() => onDone$(null)}>
              Cancel
            </Button>
            <Button type="submit" kind="primary" size={50} disabled={busy.value || !typed.value.trim()} data-testid="team-join-look">
              {busy.value ? "One moment…" : "Next"}
            </Button>
          </div>
        </form>
      </div>
    );
  const canAsk = team.state === "open" || team.state === "declined";
  return (
    <div class="flex flex-col gap-5" data-testid="team-join">
      <div class="flex flex-col gap-3">
        {back}
        <div class="flex min-w-0 items-center gap-4">
          <Picture id={team.team} size={64} label="" />
          <div class="flex min-w-0 flex-col gap-0.5">
            <h1
              class="m-0 text-[clamp(28px,3.6vw,38px)] font-bold leading-tight tracking-[-0.03em] text-fg [overflow-wrap:anywhere]"
              data-testid="team-join-title"
            >
              {team.title || "A team"}
            </h1>
            {team.is_a && <span class="text-[15.5px] text-fg-2">{team.is_a[0].toUpperCase() + team.is_a.slice(1)}</span>}
          </div>
        </div>
      </div>
      {problem}
      <div class="v-read">
        <Card class="!gap-3.5">
          <SectionLabel>How this team works</SectionLabel>
          <ul class="m-0 flex list-disc flex-col gap-2 pl-5 text-[15.5px] text-fg" data-testid="team-join-says">
            {team.sentences.map((sentence) => (
              <li key={sentence.id}>{sentence.says}</li>
            ))}
          </ul>
        </Card>
        <div class="v-read-side flex min-w-0 flex-col gap-4">
          <Card class="!gap-3.5" data-testid="team-join-card">
            <SectionLabel>
              {team.state === "member"
                ? "You are in this team"
                : team.state === "asked" || team.state === "joining"
                  ? "You asked to join"
                  : "Ask to join?"}
            </SectionLabel>
            {canAsk && (
              <>
                <span class="text-[15.5px] text-fg-2" data-testid="team-join-as">
                  You would join as <b class="font-semibold text-fg">{listed(team.roles)}</b>.
                </span>
                <span class="text-[15.5px] text-fg-2">Those who let people in see your username, name and picture.</span>
              </>
            )}
            {team.state !== "open" && (
              <span class="text-[15.5px] text-fg-2" data-testid="team-join-state">
                {team.state === "member"
                  ? "You are in this team already."
                  : team.state === "declined"
                    ? "This team did not let you in. You can ask again."
                    : "You are in once someone there lets you in."}
              </span>
            )}
            {canAsk ? (
              <Button kind="primary" size={50} wide disabled={busy.value} data-testid="team-join-ask" onClick$={ask}>
                {busy.value ? "Asking…" : "Ask to join"}
              </Button>
            ) : (
              <Button size={50} wide disabled={busy.value} data-testid="team-join-cancel" onClick$={() => onDone$(null)}>
                Close
              </Button>
            )}
          </Card>
        </div>
      </div>
    </div>
  );
});

/** On the Teams list: teams this person asked to join, and any that said no. */
export const AskedToJoinList = component$<{
  asked: AskedToJoin[];
  onChanged$: QRL<() => void>;
}>(({ asked, onChanged$ }) => {
  if (asked.length === 0) return null;
  return (
    <Card data-testid="teams-asked">
      <SectionLabel>Joining</SectionLabel>
      <div class="flex flex-col gap-2.5">
        {asked.map((one) => {
          const team = one.team;
          return (
            <Inset key={team}>
              <div class="flex flex-wrap items-center justify-between gap-4">
                <div class="flex min-w-0 flex-col gap-0.5">
                  {one.state !== "declined" && (
                    <span class="truncate text-[15px] font-bold text-fg">
                      {one.title || "A team"}
                    </span>
                  )}
                  <span
                    class={
                      one.state === "declined"
                        ? "text-[15px] text-fg"
                        : "text-[13px] text-fg-2"
                    }
                    data-testid="teams-asked-line"
                  >
                    {askedLine(one)}
                  </span>
                </div>
                {one.state === "declined" && (
                  <Button
                    data-testid="teams-asked-dismiss"
                    onClick$={async () => {
                      await invoke("team_join_asked_dismiss", { team }).catch(
                        () => {},
                      );
                      await onChanged$();
                    }}
                  >
                    OK
                  </Button>
                )}
              </div>
            </Inset>
          );
        })}
      </div>
    </Card>
  );
});
