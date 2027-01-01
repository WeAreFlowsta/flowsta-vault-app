import {
  $,
  component$,
  useSignal,
  useTask$,
  type QRL,
} from "@builder.io/qwik";
import { StillWorking } from "~/components/ui/StillWorking";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, SectionLabel } from "~/components/ui/Card";
import { CopyButton } from "~/components/ui/CopyButton";
import { Field } from "~/components/ui/Field";
import { Picture } from "~/components/ui/Picture";
import { Row, RowNote, Rows } from "~/components/ui/Row";
import { AllSentences, FactRows } from "~/components/teams/RuleRows";
import { TeamWords } from "~/components/teams/TeamWords";
import { type Person } from "~/lib/agreements";
import { nameOfFound } from "~/lib/people";
import {
  firstRules,
  linkEndsLine,
  listed,
  roleSays,
  JOINING_TAKES,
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
    <span class="text-[16.5px] font-semibold text-fg [overflow-wrap:anywhere]" data-testid="team-join-asker">
      {name}
    </span>
  );
});

/** On a team's page, for someone who may let people in: who asks, and the link. */
export const TeamJoin = component$<{
  team: string;
  /** Changes whenever the team is read again. */
  seen: number;
  /** Who asks stands on People; the link stands on the page for inviting. */
  part: "asks" | "link";
  onChanged$: QRL<() => void>;
}>(({ team, seen, part, onChanged$ }) => {
  const joining = useSignal<TeamJoining | null>(null);
  const busy = useSignal<string | null>(null);
  const failed = useSignal<string | null>(null);

  const read = $(async () => {
    // A development build can show an example team: /style/team/
    if (import.meta.env.DEV && location.pathname.startsWith("/style/")) {
      joining.value = (await import("~/lib/team-sample")).SAMPLE_JOINING;
      return;
    }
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
  if (part === "asks")
    return state.asks.length > 0 ? (
      <Card class="!gap-2 !px-3.5 !pb-3 !pt-[22px]" data-testid="team-join-asks">
        <SectionLabel class="mx-3.5">Asking to join</SectionLabel>
        <StillWorking when={busy.value !== null} />
        {failed.value && (
          <Alert tone="warn" title="Not yet" data-testid="team-join-failed">
            {failed.value}
          </Alert>
        )}
        <Rows>
          {state.asks.map((ask) => {
            const by = ask.by;
            return (
              <Row key={by} wrap>
                <span q:slot="lead" class="flex h-11 w-11 shrink-0 items-center justify-center">
                  <Picture id={by} size={44} label="" />
                </span>
                <Asker did={by} />
                <RowNote>Used your link</RowNote>
                <div q:slot="end" class="flex gap-2.5">
                  <Button
                    disabled={busy.value !== null}
                    data-testid="team-join-decline"
                    onClick$={() =>
                      act(
                        `no:${by}`,
                        $(() => invoke("team_join_decline", { team, asker: by })),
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
                        $(() => invoke("team_join_let_in", { team, asker: by })),
                      )
                    }
                  >
                    {busy.value === `in:${by}` ? "One moment…" : "Let in"}
                  </Button>
                </div>
              </Row>
            );
          })}
        </Rows>
      </Card>
    ) : null;
  return (
    <section class="v-card flex flex-col gap-3 rounded-3xl px-7 pb-[26px] pt-6 max-sm:px-[18px] max-sm:py-5" data-testid="team-join-link">
      <h2 class="m-0 text-[17px] font-semibold text-fg">Or share a link</h2>
      <span class="text-fg-2" data-testid="team-join-link-says">
        {state.anyone
          ? "Anyone with it joins by themselves, without being let in. They are not counted in the team's decisions. Ending the link stops it."
          : "Anyone with it can ask to join. You choose who is let in."}
      </span>
      <StillWorking when={busy.value !== null} />
      {failed.value && (
        <Alert tone="warn" title="Not yet" data-testid="team-join-failed">
          {failed.value}
        </Alert>
      )}
      {!link && (
        <div>
          <Button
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
        </div>
      )}
      {!link && (state.open_links ?? 0) > 0 && (
        <div class="flex flex-wrap items-center gap-3" data-testid="team-link-others">
          <span class="min-w-0 flex-[1_1_240px] text-[15px] text-fg-2">
            {state.open_links === 1
              ? "Someone else in the team made a link that people join with now."
              : `Others in the team made ${state.open_links} links that people join with now.`}
          </span>
          <Button
            kind="danger"
            disabled={busy.value !== null}
            data-testid="team-link-end-others"
            onClick$={() =>
              act(
                "end",
                $(() => invoke("team_link_end", { team })),
              )
            }
          >
            {state.open_links === 1 ? "End that link" : "End those links"}
          </Button>
        </div>
      )}
      {link && (
        <div class="flex flex-col gap-3">
          <div class="flex flex-wrap items-center gap-3">
            <code class="min-w-0 flex-[1_1_240px] rounded-2xl bg-inset px-4 py-3 font-mono text-[17px] font-semibold tracking-wide text-fg" data-testid="team-link-code">
              {link.code}
            </code>
            <CopyButton big text={link.url} label="Copy the link" />
            <CopyButton big text={link.code} label="Copy the code" />
          </div>
          <span class="text-[15px] text-fg-2">{linkEndsLine(link.ends)}</span>
            <div class="flex flex-wrap gap-2.5">
              <Button
                kind="danger"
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
                kind="quiet"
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
        </div>
      )}
    </section>
  );
});

/**
 * A team's link, opened: its name, how it works, what the person would
 * be, and "Ask to join". Opened from a link, or from a code typed in.
 */
export const JoinTeam = component$<{
  /** The code from a link that opened the Vault, if one did. */
  code: string | null;
  onDone$: QRL<(asked: string | null, joining?: boolean) => void>;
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
      // Where anyone with the link joins, nobody is asked.
      const anyone = !!looked.value.anyone;
      await invoke(anyone ? "team_join_now" : "team_join_ask", { code: typed.value });
      void invoke("agreements_deliver_now").catch(() => {});
      busy.value = false;
      await onDone$(looked.value.title || "the team", anyone);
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
  // The team as an invite shows it: the first rules, the rest on asking, and what leaving means.
  const first = firstRules(team.sentences);
  const leaving = first.rest.filter((sentence) => sentence.id.startsWith("keeping."));
  const works = first.rest.filter((sentence) => !sentence.id.startsWith("keeping."));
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
        <div class="flex min-w-0 flex-col gap-5">
          <Card class="!gap-3.5" data-testid="team-join-says">
            <SectionLabel>How this team works</SectionLabel>
            {first.facts.length > 0 ? (
              <>
                <FactRows facts={first.facts} />
                {works.length > 0 && <AllSentences sentences={works} />}
              </>
            ) : (
              works.map((sentence) => (
                <span key={sentence.id} class="text-[15.5px] text-fg">
                  {sentence.says}
                </span>
              ))
            )}
            <TeamWords words={team.words} about={team.about} named={team.named} />
          </Card>
          {leaving.length > 0 && (
            <Card class="!gap-2.5" data-testid="team-join-leaving">
              <SectionLabel>If you leave</SectionLabel>
              {leaving.map((sentence) => (
                <span key={sentence.id} class="text-[15.5px] text-fg-2">
                  {sentence.says}
                </span>
              ))}
            </Card>
          )}
        </div>
        <div class="v-read-side flex min-w-0 flex-col gap-4">
          <Card class="!gap-3.5" data-testid="team-join-card">
            <SectionLabel>
              {team.state === "member"
                ? "You are in this team"
                : team.state === "entering"
                  ? "You are joining"
                  : team.state === "asked" || team.state === "joining"
                    ? "You asked to join"
                    : team.anyone
                      ? "Join this team?"
                      : "Ask to join?"}
            </SectionLabel>
            {canAsk && (
              <>
                <span class="text-[15.5px] text-fg-2" data-testid="team-join-as">
                  You would join as <b class="font-semibold text-fg">{listed(team.roles.map(roleSays))}</b>.
                </span>
                <span class="text-[15.5px] text-fg-2">
                  {team.anyone
                    ? "Nobody has to let you in. People in the team see your username, name and picture."
                    : "Those who let people in see your username, name and picture."}
                </span>
              </>
            )}
            {team.state !== "open" && (
              <span class="text-[15.5px] text-fg-2" data-testid="team-join-state">
                {team.state === "member"
                  ? "You are in this team already."
                  : team.state === "declined"
                    ? "This team did not let you in. You can ask again."
                    : team.state === "entering"
                      ? `${JOINING_TAKES} You can close this page.`
                      : "You are in once someone there lets you in. You can close this page."}
              </span>
            )}
            {canAsk ? (
              <Button kind="primary" size={50} wide disabled={busy.value} data-testid="team-join-ask" onClick$={ask}>
                {team.anyone ? (busy.value ? "Joining…" : "Join") : busy.value ? "Asking…" : "Ask to join"}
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
