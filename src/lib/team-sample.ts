/**
 * Example teams for looking at the Teams pages without a Vault: read only
 * by a development build, at /style/team/ (the route asks for it by a
 * dynamic import under `import.meta.env.DEV`, so no release carries it).
 */
import type { KnownPerson } from "./agreements";
import type { Left } from "./past-team";
import type { Change, JoinLook, Past, SecretStanding, Team, TeamJoining, TeamSecret } from "./teams";

const did = (name: string) => `did:flowsta:${name}`;
export const SAMPLE_ME = did("sam-rivera-01");
const NOOR = did("noor");
const KIM = did("kim-osei-10");
const LEO = did("leo-brandt");
const AI = did("press-helper");
const DAY = 24 * 60 * 60 * 1000;
const NOW = Date.UTC(2026, 11, 27);

export const SAMPLE_KNOWN = [
  [NOOR, "Noor Haddad", "noorhaddad"],
  [KIM, "Kim Osei", "kim-osei"],
  [LEO, "Leo Brandt", "leo-brandt"],
].map(([id, name, username]) => ({ did: id, name, username, display_name: name })) as unknown as KnownPerson[];

const past = (number: number, act: string, by: string, daysAgo: number, over: Partial<Past> = {}): Past =>
  ({ number, act, by, at: NOW - daysAgo * DAY, about: null, roles: [], tool: null, signed_by: [by], note: null, brought: null, changed: null, ...over }) as Past;

const change: Change = {
  proposal: "c1",
  act: "change_agreement",
  by: NOOR,
  signed_by: [NOOR],
  have: 1,
  needed: 3,
  could_sign: [SAMPLE_ME, KIM, LEO],
  must_sign: [],
  stage: null,
  changed: { now: ["Inviting someone takes more than half of everyone."], before: ["Any one person can invite someone."], takes_over: null, unreadable: false },
  stale: false,
  shown: { state: "not_shown", days: 2, from: null, objections: [] },
  about: null,
  role: null,
  signals: [{ by: LEO, says: "support", words: "Two of us should know each new person.", at: NOW - DAY }],
} as Change;

const everyone = { every_person: true, roles: [], people: [] };

export const SAMPLE_TEAMS: Team[] = [
  {
    me: SAMPLE_ME,
    team: did("tool-co-2-0"),
    title: "Tool Co",
    members: [SAMPLE_ME, NOOR, KIM, LEO],
    waiting: null,
    in_team: true,
    ended: false,
    number: 7,
    changes: [change, { ...change, proposal: "c2", act: "give_role", by: SAMPLE_ME, signed_by: [SAMPLE_ME], could_sign: [NOOR, KIM, LEO], changed: null, shown: null, about: KIM, role: "member", signals: [] } as Change],
    works: {
      tools: [
        { tool: "proofpoll", app: "ProofPoll", paused_by: null, pause: everyone, can_pause: [SAMPLE_ME, NOOR, KIM, LEO], i_can_pause: true, parts: [{ power: "poll", says: "Everyone can start a poll", held: [] }] },
      ],
      ais: [{ did: AI, roles: ["member"], answers_to: NOOR, answers_to_role: null, until: Date.UTC(2027, 2, 2), paused_by: null, can_pause: [SAMPLE_ME, NOOR], i_can_pause: true, i_can_renew: false }],
      pause_ais: everyone,
    },
    people: [
      { did: SAMPLE_ME, ai: false, keeper: false, added_by: null, roles: ["member"] },
      { did: NOOR, ai: false, keeper: false, added_by: null, roles: ["member"] },
      { did: KIM, ai: false, keeper: false, added_by: null, roles: ["member"], away: true },
      { did: LEO, ai: false, keeper: false, added_by: null, roles: ["member"] },
      { did: AI, ai: true, keeper: false, added_by: null, roles: ["member"] },
    ],
    i_may: ["change_agreement", "add_member", "remove_member", "set_roles"],
    can_invite_as: ["member"],
    keeping: { added: "team_keeps_and_copy", received: "keep", when_ended: "keep", keep_days: null },
    roles: ["member"],
    held_until: [],
    ai_days: 90,
    remind_days: 14,
    who_can_be: "People who work in the shop",
    look_at_members: true,
    old_secrets: [{ name: "deploy_key", since: Date.UTC(2025, 10, 3) }],
    ends: [{ rule: "invite", at: NOW + 9 * DAY, says: "Until the end of January 5, 2027, UTC: any one person can invite someone." }],
    look: { asked: [NOOR], needed: 2, of: 4, marked: false, i_may_ask: true, i_may_answer: true },
    can_give: [],
    is_a: "a cooperative",
    history: [
            past(6, "add", KIM, 25, { about: LEO, roles: ["member"] }),
      past(4, "change_agreement", SAMPLE_ME, 79, { signed_by: [SAMPLE_ME, NOOR, KIM], changed: { now: ["Until January 31, one person can sign for the team."], before: [], takes_over: null, unreadable: false } }),
      past(1, "create", SAMPLE_ME, 196),
    ],
    later: [
      { id: "step_1", says: "When this has happened: \u201cwe open a second garden\u201d, confirmed by any one person with the role committee, these rules change.", when: "confirmed", from: null, people: null, by: null, needed: 1, share: null, state: "to_come", can_confirm: [], i_can_confirm: true, due: false, waits: [] },
      { id: "step_2", says: "Once the team has 50 people, these rules change.", when: "people", from: null, people: 50, by: null, needed: null, share: null, state: "to_come", can_confirm: [], i_can_confirm: false, due: false, waits: ["The change before it comes first."] },
    ],
    pause_asks: [],
    timing: [],
    replacing: [],
    can_replace: [LEO],
    replace_names: [LEO],
    replace_names_after_days: 30,
    replace_after_days: 30,
    replace_takes: null,
  } as unknown as Team,
];

const gone: Left = {
  change: "c9",
  how: "left",
  pressed: true,
  copy: true,
  keeps: false,
  wait: { state: "due" },
  unless_shared: null,
  caught_up: true,
  now: false,
  gone: NOW,
  elsewhere: false,
  shown: { withdrawn: null, doubt: null, newer: [], told: {} },
  apps_unread: false,
  unsure: false,
  answered: 0,
  apps: [
    { client_id: "a", name: "Your Own AI", connected: true, removed: NOW, count: 120, copies: ["1"], removes: true, copies_it: true },
    { client_id: "b", name: "Notes", connected: true, removed: null, count: null, copies: [], removes: true, copies_it: true },
    { client_id: "c", name: "Team Calendar", connected: true, removed: null, count: null, copies: [], removes: false, copies_it: false },
    { client_id: "d", name: "Polls", connected: false, removed: null, count: null, copies: [], removes: true, copies_it: true },
  ],
  begun_anew: null,
  saves_removed: 3,
  saves_waiting: 1,
};

/** The same team once this person is out of it: ?past=left|elsewhere|day|removed|ended|kept|stays|unread on /style/team/. */
export function sampleTeams(state: string | null): Team[] {
  const team = SAMPLE_TEAMS[0];
  const apps = gone.apps.map((app) => ({ ...app, removed: null, count: null, copies: [] }));
  const how: Record<string, Partial<Left>> = {
    left: {},
    elsewhere: { pressed: false, gone: null, wait: { state: "days", until: NOW + DAY }, apps, saves_removed: 0, saves_waiting: 0 },
    day: { how: "day", pressed: false, gone: null, wait: { state: "due" }, caught_up: false, apps, saves_removed: 0, saves_waiting: 0 },
    removed: { how: "removed", answered: NOW - 9 * DAY, pressed: false, copy: false, gone: null, wait: { state: "answer", since: NOW - DAY }, apps, saves_removed: 0, saves_waiting: 0 },
    ended: { how: "ended", pressed: false, copy: false, gone: null, wait: { state: "yes" }, apps, saves_removed: 0, saves_waiting: 0 },
    kept: { pressed: false, gone: null, wait: { state: "kept" }, apps, saves_removed: 0, saves_waiting: 0, elsewhere: true },
    stays: { copy: false, keeps: true, gone: null, wait: { state: "nothing" }, apps, saves_removed: 0, saves_waiting: 0 },
  };
  const tried = { apps_remove: { proofpoll: false }, keeping: { ...team.keeping!, received: "no_rights" as const } };
  if (state === "strict") return [{ ...team, ...tried }];
  if (state === "unread") return [{ ...team, title: "Tool Co", in_team: false, waiting: "x", left_unread: true, changes: [], people: [], members: [], works: null, history: [] }];
  const left = state === null ? undefined : how[state];
  if (!left) return SAMPLE_TEAMS;
  const ended = left.how === "ended";
  const line = left.how === "day" ? past(8, "end_member", NOOR, 0, { about: SAMPLE_ME }) : ended ? past(8, "end", NOOR, 0) : left.how === "removed" ? past(8, "remove", NOOR, 0, { about: SAMPLE_ME }) : past(8, "leave", SAMPLE_ME, 0);
  return [{ ...team, in_team: ended, ended, i_may: [], can_invite_as: [], can_replace: [], replace_names: [], changes: [], people: team.people.filter((one) => ended || one.did !== SAMPLE_ME), left: { ...gone, ...left }, history: [line, ...team.history] }];
}

const fact = (id: string, label: string, short: string) => ({ id, label, short });
const FACTS = [
  fact("run", "Who runs it", "Everyone in the team"),
  fact("who_can_be", "Who can be a member", "People who work in the shop (looked at again every year)"),
  fact("needed.add_member", "Inviting someone", "Any one person"),
  fact("needed.remove_member", "Removing someone", "Two thirds of everyone"),
  fact("needed.change_agreement", "Changing how it works", "Two thirds of everyone"),
  fact("objection", "Before a change", "Shown to the team for 2 days"),
];
/** What the rules part of the page reads, for the example team. */
export const SAMPLE_RULES = {
  sentences: [
    ...FACTS.map((one) => ({ id: one.id, says: `${one.label}: ${one.short}.` })),
    { id: "needed.give_role", says: "Giving or taking a role takes two thirds of everyone." },
    { id: "needed.end_team", says: "Ending the team takes two thirds of everyone." },
    { id: "lengths.join_link_days", says: "A link to join the team works for 90 days." },
    { id: "lengths.join_ask_days", says: "Someone's ask to join waits for an answer for 30 days." },
    { id: "lengths.ai_days", says: "An AI's time in the team is renewed for 90 days at a time." },
    { id: "lengths.remind_days", says: "When a rule or a role is held until a day, those who can change this agreement are reminded 14 days before it." },
    { id: "lengths.secret_yes_minutes", says: "A person can let an app run the same command again with one of the team's secrets, without being asked, for 1 hour." },
    { id: "lengths.secret_change_months", says: "When one of the team's secrets has been the same for a year, whoever can change it is reminded." },
    { id: "keeping.added", says: "What someone added stays with the team, and they keep a copy." },
    { id: "keeping.received", says: "They keep what they received from the others." },
    { id: "role.member", says: "Whoever holds the role member can read what the team shares, add to it, invite people, remove people and change this agreement." },
    { id: "role.officer", says: "Whoever holds the role officer can read what the team shares, add to it and sign for the team." },
    { id: "title", says: "The team is called Tool Co." },
    { id: "is", says: "It calls itself a cooperative." },
  ],
  facts: FACTS,
  i_may_change: true,
  version: "7",
  answers: { ...Object.fromEntries(FACTS.slice(1).map((one) => [one.id, "x"])), "lengths.join_link_days": 90, "lengths.join_ask_days": 30, "lengths.ai_days": 90, "lengths.remind_days": 14, "lengths.secret_yes_minutes": 60, "lengths.secret_change_months": 12, who_can_be: { says: "People who work in the shop", again_every_months: 12 }, "role.member": "no_end", "may.member": ["read", "contribute", "add_member", "remove_member", "change_agreement"], "role.officer": "no_end", "may.officer": ["read", "contribute", "sign"] },
  ask_who_takes_over: false,
  roles: ["member", "officer"],
  free_roles: ["officer"],
  step_starts: {},
};

/** What a team's code shows before asking to join. */
export const SAMPLE_LOOK: JoinLook = {
  team: did("seed-library"),
  title: "Seed Library",
  is_a: "a club",
  sentences: [
    { id: "run", says: "The committee runs the team, a year at a time." },
    { id: "needed.add_member", says: "Anyone on the committee can let someone in." },
    { id: "needed.change_agreement", says: "Changing how it works takes more than half of the committee." },
    { id: "objection", says: "The team sees a change for 2 days before it is made." },
    { id: "keeping.added", says: "What you added stays with the team, and you may keep a copy." },
  ],
  roles: ["member"],
  by: KIM,
  ends: Date.UTC(2027, 2, 27),
  state: "open",
};

/** Who asks to join the example team, and its link. */
export const SAMPLE_JOINING = {
  may: true,
  link: { code: "ABCDE-FGHJK-LMNPQ-RSTUV", url: "https://flowsta.com/join/ABCDE-FGHJK-LMNPQ-RSTUV", ends: Date.UTC(2027, 2, 27) },
  asks: [{ by: did("lee-novak"), at: NOW }],
} as unknown as TeamJoining;

export const SAMPLE_SECRETS: TeamSecret[] = [
  { name: "deploy_key", who: "run", roles: ["organizer"], set: true, set_by: NOOR, set_at: Date.UTC(2025, 10, 3), i_can_use: true, i_can_set: true, here: true, waiting: [], no_longer: [], paused: false },
  { name: "newsletter_token", who: "everyone", set: false, set_by: null, set_at: null, i_can_use: true, i_can_set: true, here: false, waiting: [], no_longer: [], paused: false },
];

export const SAMPLE_STANDING: SecretStanding[] = [
  { id: "s1", team: "tool-co", secret: "deploy_key", app_name: "Terminal", command: "./deploy.sh production", cwd: "/home/sam/site", until: Date.UTC(2026, 11, 27, 18, 30) },
];
