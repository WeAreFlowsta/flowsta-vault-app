/**
 * Example teams for looking at the Teams pages without a Vault: read only
 * by a development build, at /style/team/ (the route asks for it by a
 * dynamic import under `import.meta.env.DEV`, so no release carries it).
 */
import type { KnownPerson } from "./agreements";
import type { Change, Past, Team } from "./teams";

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
    changes: [change],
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
      { did: KIM, ai: false, keeper: false, added_by: null, roles: ["member"] },
      { did: LEO, ai: false, keeper: false, added_by: null, roles: ["member"] },
      { did: AI, ai: true, keeper: false, added_by: null, roles: ["member"] },
    ],
    i_may: ["change_agreement", "add_member", "remove_member", "set_roles"],
    can_invite_as: ["member"],
    keeping: { added: "team_keeps_and_copy", received: "keep", when_ended: "keep", keep_days: null },
    roles: ["member"],
    held_until: [],
    ends: [],
    look: null,
    can_give: [],
    is_a: "a cooperative",
    history: [
      past(7, "add_member", KIM, 7, { about: did("lee-novak") }),
      past(6, "add_member", KIM, 25, { about: LEO, roles: ["member"] }),
      past(1, "create", SAMPLE_ME, 196),
    ],
    later: [],
    pause_asks: [],
    timing: [],
    replacing: [],
    can_replace: [],
    replace_after_days: 30,
    replace_takes: null,
  } as unknown as Team,
];
