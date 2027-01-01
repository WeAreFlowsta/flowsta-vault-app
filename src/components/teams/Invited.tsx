/**
 * Being invited to a team, as a page: how the team works, what happens
 * to your things if you leave, and one card with who invited you and
 * Join or Decline. After Join it says what it waits for.
 */
import { $, component$, type QRL } from "@builder.io/qwik";
import { AllSentences, FactRows } from "~/components/teams/RuleRows";
import { TeamWords } from "~/components/teams/TeamWords";
import { ToolRow } from "~/components/teams/ToolRow";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, SectionLabel } from "~/components/ui/Card";
import { Picture } from "~/components/ui/Picture";
import { fullDid, type KnownPerson } from "~/lib/agreements";
import { dayWords, endingSentences, inviteLater, joiningLine, joinsWhen, leavingSentences, listed, nameOf, roleSays, whoText, type TeamInvite } from "~/lib/teams";

export const Invited = component$<{
  invite: TeamInvite;
  known: KnownPerson[];
  /** What is being done right now, so the buttons wait. */
  busy: string | null;
  onAnswer$: QRL<(accept: boolean) => void>;
  onBack$: QRL<() => void>;
}>(({ invite, known, busy, onAnswer$, onBack$ }) => {
  const people = invite.members.length;
  const accepted = invite.state === "accepted";
  const leaving = invite.keeping ? [...leavingSentences(invite.keeping, "you"), ...endingSentences(invite.keeping), ...inviteLater(invite.later)] : [];
  const tools = invite.works?.tools ?? [];
  return (
    <div class="flex flex-col gap-5" data-testid="team-invited">
      <div class="flex flex-col gap-3">
        <button
          type="button"
          class="v-focus -ml-1 inline-flex min-h-9 items-center gap-1 self-start rounded-full pr-3 text-[15px] font-semibold text-fg-2 hover:text-fg"
          data-testid="team-invited-back"
          onClick$={onBack$}
        >
          <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <path d="M15 5l-7 7 7 7" />
          </svg>
          Teams
        </button>
        <div class="flex min-w-0 items-center gap-4">
          <Picture id={invite.team} size={64} label="" />
          <div class="flex min-w-0 flex-col gap-0.5">
            <h1 class="m-0 text-[clamp(28px,3.6vw,38px)] font-bold leading-tight tracking-[-0.03em] text-fg [overflow-wrap:anywhere]" data-testid="team-invited-title">
              {invite.title || "A team"}
            </h1>
            <span class="text-[15.5px] text-fg-2">
              {invite.is_a ? `${invite.is_a[0].toUpperCase()}${invite.is_a.slice(1)} · ` : ""}
              {people === 1 ? "1 person" : `${people} people`}
            </span>
          </div>
        </div>
      </div>
      <div class="v-read">
        <div class="flex min-w-0 flex-col gap-5">
          {((invite.facts?.length ?? 0) > 0 || (invite.sentences?.length ?? 0) > 0) && !invite.problem && (
            <Card class="!gap-3.5" data-testid="team-invited-works">
              <SectionLabel>How this team works</SectionLabel>
              <FactRows facts={invite.facts ?? []} />
              {(invite.sentences?.length ?? 0) > 0 && <AllSentences sentences={invite.sentences ?? []} />}
              <TeamWords words={invite.words} about={invite.about} named={invite.named} known={known} />
            </Card>
          )}
          {(leaving.length > 0 || tools.length > 0) && !invite.problem && (
            <Card class="!gap-2.5" data-testid="team-invite-terms">
              <SectionLabel>If you leave</SectionLabel>
              {leaving.map((sentence) => (
                <span key={sentence} class="text-[15.5px] text-fg-2">
                  {sentence}
                </span>
              ))}
              {tools.length > 0 && (
                <div class="v-rows -mx-3.5 flex flex-col">
                  {tools.map((tool) => (
                    <ToolRow key={tool.tool} tool={tool} line="" who={tool.pause ? whoText(tool.pause, "", known) : ""} busy={busy} onPause$={$(() => {})} />
                  ))}
                </div>
              )}
            </Card>
          )}
        </div>
        <div class="v-read-side flex min-w-0 flex-col gap-4">
          <Card class="!gap-3.5" data-testid="team-invited-card">
            <SectionLabel>{accepted ? "You accepted" : `${nameOf(invite.by, "", known)} invited you`}</SectionLabel>
            {accepted ? (
              <span class="text-[15.5px] text-fg-2" data-testid="team-invited-joining">
                {invite.problem ?? joiningLine(invite).replace(/^You accepted\. /, "")}
              </span>
            ) : (
              <>
                <div class="flex items-center gap-3">
                  <Picture id={invite.by} size={44} label="" />
                  <span class="flex min-w-0 flex-col">
                    <b class="font-semibold text-fg [overflow-wrap:anywhere]">{nameOf(invite.by, "", known)}</b>
                    <span class="break-all text-[13px] text-fg-2">{fullDid(invite.by)}</span>
                  </span>
                </div>
                {invite.problem && (
                  <Alert tone="warn" title="You cannot join from here" data-testid="team-invite-problem">
                    {invite.problem}
                  </Alert>
                )}
                <span class="text-[15.5px] text-fg-2">
                  You would join as <b class="font-semibold text-fg">{listed(invite.roles.map(roleSays))}</b>.
                </span>
                {invite.until != null && (
                  <span class="text-[15.5px] text-fg-2" data-testid="team-invite-until">
                    {`You would be in the team until ${dayWords(invite.until)}. The team can keep you longer.`}
                  </span>
                )}
                {joinsWhen(invite) && (
                  <span class="text-[15.5px] text-fg-2" data-testid="team-invite-shown">
                    {joinsWhen(invite)}
                  </span>
                )}
                <span class="text-[15.5px] text-fg-2">The team sees your username, name and picture.</span>
                <div class="flex gap-2.5 [&>button]:flex-1">
                  <Button size={50} disabled={busy !== null} data-testid="team-invite-decline" onClick$={() => onAnswer$(false)}>
                    Decline
                  </Button>
                  {!invite.problem && (
                    <Button kind="primary" size={50} disabled={busy !== null} data-testid="team-invite-accept" onClick$={() => onAnswer$(true)}>
                      {busy === `invite:${invite.proposal}` ? "One moment…" : "Join"}
                    </Button>
                  )}
                </div>
              </>
            )}
          </Card>
        </div>
      </div>
    </div>
  );
});
