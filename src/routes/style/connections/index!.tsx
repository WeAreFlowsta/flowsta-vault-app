/**
 * Connections with example people, apps and websites. Development build only.
 * ?state=empty|apps|loading|coming|offline|failed, ?many=1 for more rows than fit without a
 * field to find one, ?theme=light for the light look.
 */
import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { Connections } from "~/components/connections/Connections";
import type { AgreementRow, PartyRow } from "~/lib/agreements";
import { appRows, peopleShared, siteRows, type Site } from "~/lib/connections";
import type { Team } from "~/lib/teams";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";
const NOW = Date.UTC(2026, 11, 30, 3);
const DAY = 24 * 60 * 60 * 1000;

const did = (name: string) => `did:flowsta:${name}`;
const party = (name: string, over: Partial<PartyRow> = {}): PartyRow => ({ role: "party", kind: "person", who: did(name), name: `@${name}`, state: "signed", is_me: false, delivery: null, ...over });
const row = (key: string, title: string, state: string, who: string, over = {}) =>
  ({ key, title, state, parties: [party("samrivera", { is_me: true }), party(who)], waiting_for_me: false, request: false, open_until: null, ends_at: null, news: [], ...over }) as unknown as AgreementRow;
const ROWS = [row("logo", "Logo design", "waiting", "ada-moreau", { waiting_for_me: true }), row("loan", "Loan to Kim", "in_force", "kim-osei"), row("web", "Website work", "ended", "lee-novak")];
const team = (title: string, names: string[]) =>
  ({ team: did(title.toLowerCase().replace(/ /g, "-")), title, me: did("samrivera"), in_team: true, ended: false, people: ["samrivera", ...names].map((name) => ({ did: did(name), ai: false, keeper: false, added_by: null, roles: ["member"] })) }) as unknown as Team;
const TEAMS = [team("Tool Co", ["kim-osei", "noor-haddad"]), team("Garden Club", ["kim-osei", "leo-brandt"]), team("Riverside Housing", ["kim-osei"])];
const site = (host: string, over: Partial<Site> = {}): Site => ({ origin: `https://${host}`, first_seen: 1, last_request: (NOW - DAY) / 1000, last_sign_in: (NOW - DAY) / 1000, request_count: 3, last_action: "authenticate", has_authenticated: true, trusted: false, ...over });
const SITES = [site("flowsta.com"), site("dev.flowsta.com", { trusted: true }), site("openboard.example", { client_id: "board", last_sign_in: (NOW - 11 * DAY) / 1000 })];
const GRANTS = [{ client_id: "notes", app_name: "Field Notes", granted_at: 1 }, { client_id: "board", app_name: "Openboard", granted_at: 1 }, { client_id: "recipes", app_name: "Recipe Box", granted_at: 1 }];
const PROGRAMS = [
  { key: "p1", name: "Claude Code", runs_from: "~/.local/bin/claude", used_at: NOW, paused: false, teams: true },
  { key: "p2", name: "Release script", runs_from: "~/work/tool-co/release.sh", used_at: NOW - 9 * DAY, paused: true, teams: false },
];
const APPS = [
  { app_name: "ProofPoll", client_id: "polls", linked_at: (NOW - 39 * DAY) / 1000, agent_keys: ["a", "b"] },
  { app_name: "Your Own AI", client_id: "ai", linked_at: (NOW - 14 * DAY) / 1000, agent_keys: ["c"] },
  { app_name: "Field Notes", client_id: "notes", linked_at: (NOW - DAY) / 1000, agent_keys: ["d"] },
];

export default component$(() => {
  const state = useSignal("has");
  const many = useSignal(false);
  const ready = useSignal(false);
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    const params = new URLSearchParams(location.search);
    document.documentElement.dataset.theme = params.get("theme") === "light" ? "light" : "dark";
    [state.value, many.value, ready.value] = [params.get("state") ?? "has", params.get("many") === "1", true];
  });
  if (!SHOWN) return <p class="p-8 text-fg">This page is part of the development build only.</p>;
  if (!ready.value) return null;
  const nobody = state.value === "empty";
  const teams = many.value ? [...TEAMS, team("Choir", ["ana", "bo", "cy", "dee", "eli", "fay"])] : TEAMS;
  const names = teams.flatMap((t) => t.people).filter((p) => p.did !== did("leo-brandt")).map((p) => ({ did: p.did, username: p.did.slice(12) }));
  const apps = nobody ? [] : appRows(APPS, { polls: ["username", "display_name", "profile_picture"], ai: ["did", "username", "holochain"], notes: ["username", "email"] }, SITES, GRANTS);
  return (
    <div class="v-page min-h-screen">
      <div class="mx-auto max-w-[1120px] p-[clamp(16px,3vw,44px)]">
        <Connections
          people={nobody ? [] : peopleShared(ROWS, teams, names, [], { [did("kim-osei")]: ["kim-osei", "Kim Osei"] })}
          blocked={nobody ? [] : [{ did: did("jo-lindqvist"), name: "@jo-lindqvist" }]}
          apps={apps}
          programs={nobody || state.value === "apps" ? [] : PROGRAMS}
          sites={nobody ? siteRows([], [], [], []) : siteRows([{ id: "1", clientId: "board", appName: "Openboard", permissions: ["username", "display_name", "email"] }, { id: "2", clientId: "shop", appName: "Corner Shop", permissions: ["profile"], connectionType: "password", lastUsedAt: NOW - 2 * DAY }], SITES, apps, GRANTS)}
          now={NOW}
          loading={state.value === "loading"}
          linksLoading={state.value === "loading"}
          peopleFailed={state.value === "failed"}
          sitesMissing={state.value === "offline"}
          sitesComing={state.value === "coming"}
          link={state.value === "offline" ? "not-linked" : "none"}
          said={null}
          busy={null}
          onPart$={$(() => {})}
          onAgreement$={$(() => {})}
          onTeam$={$(() => {})}
          onNewAgreement$={$(() => {})}
          onProfile$={$(() => {})}
          onUnblock$={$(() => {})}
          onLink$={$(() => {})}
          onTrust$={$(() => {})}
          onStopEmail$={$(() => {})}
          onDisconnectApp$={$(() => {})}
          onPauseProgram$={$(() => {})}
          onRemoveProgram$={$(() => {})}
          onDisconnectSite$={$(() => {})}
        />
      </div>
    </div>
  );
});
