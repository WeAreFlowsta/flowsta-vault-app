/**
 * The Teams list with example teams. Development build only.
 * ?state=empty|loading|calm (nothing waits), ?state=new for New team, ?state=join and ?state=look for joining with a code, ?state=invited and ?state=accepted for an invite, ?theme=light for the light look.
 */
import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { Invited } from "~/components/teams/Invited";
import { JoinTeam } from "~/components/teams/Joining";
import { NewTeam, type Template } from "~/components/teams/NewTeam";
import { AskedToJoinList } from "~/components/teams/Joining";
import { TeamList } from "~/components/teams/TeamList";
import { Button } from "~/components/ui/Button";
import type { KnownPerson } from "~/lib/agreements";
import type { Change, Past, Starting, Team, TeamInvite } from "~/lib/teams";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";
const ME = "did:flowsta:sam-rivera-01";
const did = (name: string) => `did:flowsta:${name}`;
const KNOWN = [
  ["kim-osei-10", "@kim-osei"],
  ["noor", "@noor-haddad"],
  ["leo-brandt", "@leo-brandt"],
  ["ada-moreau-13", "@ada-moreau"],
].map(([id, name]) => ({ did: did(id), name }) as unknown as KnownPerson);

const team = (id: string, title: string, is_a: string | null, people: number, over: Partial<Team> = {}): Team =>
  ({
    me: ME, team: did(id), title, members: Array.from({ length: people }, (_, i) => did(`${id}-${i}`)), waiting: null, in_team: true,
    ended: false, number: 3, changes: [], works: null, people: [], i_may: [], can_invite_as: [], keeping: null, roles: [],
    held_until: [], ends: [], look: null, can_give: [], is_a, history: [], later: [], ...over,
  }) as Team;
const change = { proposal: "c1", act: "new_version", by: did("noor"), signed_by: [did("noor")], have: 1, needed: 3, could_sign: [ME], must_sign: [], stage: null, changed: null, stale: false, shown: null, about: null, role: null } as unknown as Change;
const left = { number: 4, act: "leave", by: ME, at: Date.UTC(2026, 11, 27), about: null, roles: [], tool: null, signed_by: [], note: null, brought: null } as unknown as Past;

const TEAMS: Team[] = [
  team("tool-co-2-0", "Tool Co", "a cooperative", 4, { changes: [change] }),
  team("garden-club", "Garden Club", "a club", 6),
  team("riverside-housing", "Riverside Housing", "a cooperative", 5),
  team("film-night", "Film Night", null, 4, { waiting: "x" }),
  team("book-swap", "Book Swap", "a club", 3, { in_team: false, history: [left] }),
];
const INVITES: TeamInvite[] = [
  { proposal: "i1", team: did("seed-library"), title: "Seed Library", by: did("kim-osei-10"), roles: ["member"], members: [did("a"), did("b"), did("c"), did("d")], state: "waiting", problem: null, keeping: null, works: null, is_a: "a club", later: [], shown_days: 2 },
];
const JOINING: TeamInvite[] = [{ ...INVITES[0], proposal: "i2", team: did("hill-school"), title: "Hill School", state: "accepted" }];
const STARTING: Starting[] = [{ me: ME, key: "s1", title: "Street Party", made_by: ME, signed: [ME], waiting_for: [did("leo-brandt")], declined: [], state: "waiting" }];

const fact = (id: string, label: string, short: string) => ({ id, label, short }) as never;
const TEMPLATES: Template[] = [
  { id: "simple", name: "Start simple", line: "You decide for now. Invite people and change anything later.", sentences: [{ id: "run", says: "The organizers run the team." }], facts: [fact("run", "Who runs it", "Its organizers"), fact("invite", "Inviting someone", "Any organizer"), fact("remove", "Removing someone", "Any organizer"), fact("change", "Changing how it works", "Every organizer"), fact("objection", "Before a change", "Made as soon as enough have signed")] },
  { id: "club", name: "Club", line: "A committee looks after it, a year at a time. Anyone with the link can ask to join.", sentences: [], facts: [fact("run", "Who runs it", "The committee, a year at a time")] },
  { id: "cooperative", name: "Cooperative", line: "Everyone runs it together. Nobody is above anybody.", sentences: [], facts: [] },
  { id: "company", name: "Company", line: "Directors run it. Shareholders decide who the directors are and agree to the big changes.", sentences: [], facts: [] },
];

export default component$(() => {
  const state = useSignal("has");
  const nothing = $(() => {});
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    const params = new URLSearchParams(location.search);
    document.documentElement.dataset.theme = params.get("theme") === "light" ? "light" : "dark";
    state.value = params.get("state") ?? "has";
  });
  if (!SHOWN) {
    return <p class="p-8 text-fg">This page is part of the development build only.</p>;
  }
  const s = state.value;
  if (s === "join" || s === "look")
    return (
      <div class="v-page min-h-screen">
        <div class="mx-auto max-w-[1120px] p-[clamp(16px,3vw,44px)]">
          <JoinTeam key={s} code={s === "look" ? "ABCDE-FGHJK-LMNPQ-RSTUV" : null} onDone$={nothing} />
        </div>
      </div>
    );
  if (s === "invited" || s === "accepted")
    return (
      <div class="v-page min-h-screen">
        <div class="mx-auto max-w-[1120px] p-[clamp(16px,3vw,44px)]">
          <Invited
            invite={{
              ...INVITES[0],
              state: s === "accepted" ? "accepted" : "waiting",
              keeping: { added: "team_keeps_and_copy", received: "keep", when_ended: "keep", keep_days: null },
              facts: TEMPLATES[0].facts,
              sentences: [{ id: "run", says: "The committee runs the team, a year at a time." }],
            }}
            known={KNOWN}
            busy={null}
            onAnswer$={nothing}
            onBack$={nothing}
          />
        </div>
      </div>
    );
  if (s === "new")
    return (
      <div class="v-page min-h-screen">
        <div class="mx-auto max-w-[1120px] p-[clamp(16px,3vw,44px)]">
          <NewTeam sample={TEMPLATES} onDone$={nothing} />
        </div>
      </div>
    );
  const none = s === "empty" || s === "loading";
  const calm = s === "calm";
  return (
    <div class="v-page min-h-screen">
      <div class="mx-auto flex max-w-[1120px] flex-col gap-5 p-[clamp(16px,3vw,44px)]">
        <div class="flex flex-wrap items-center justify-between gap-3.5">
          <h1 class="m-0 text-[clamp(30px,4vw,40px)] font-bold leading-tight tracking-[-0.03em] text-fg">Teams</h1>
          <div class="flex flex-wrap gap-2.5">
            <Button size={50}>Join with a code</Button>
            <Button kind="primary" size={50}>
              <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" class="-ml-1 mr-2">
                <path d="M12 5v14M5 12h14" />
              </svg>
              New team
            </Button>
          </div>
        </div>
        <TeamList
          teams={none ? [] : calm ? TEAMS.slice(1, 4) : TEAMS}
          waitingInvites={none || calm ? [] : INVITES}
          joining={none || calm ? [] : JOINING}
          starting={none || calm ? [] : STARTING}
          known={KNOWN}
          me={ME}
          busy={null}
          loading={s === "loading"}
          onOpen$={nothing}
          onInvite$={nothing}
          onNew$={nothing}
        >
          {!none && !calm && (
            <AskedToJoinList
              asked={[
                { team: "did:flowsta:river-club", title: "River Club", state: "asked", at: 0 },
                { team: "did:flowsta:print-shop", title: "Print Shop", state: "declined", at: 0 },
              ]}
              onChanged$={nothing}
            />
          )}
        </TeamList>
      </div>
    </div>
  );
});
