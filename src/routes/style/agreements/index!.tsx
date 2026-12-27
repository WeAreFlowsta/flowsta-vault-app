/**
 * The Agreements list with example agreements. Development build only.
 * ?teams=0 for a person with no team's agreement (no row of names),
 * ?teams=6 for more than four teams (one drop-down), ?state=empty|loading,
 * ?theme=light for the light look.
 */
import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { AgreementList } from "~/components/agreements/List";
import { Button } from "~/components/ui/Button";
import type { AgreementRow, PartyRow } from "~/lib/agreements";
import type { Team } from "~/lib/teams";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";
const DAY = 24 * 60 * 60 * 1000;
const NOW = Date.UTC(2026, 11, 27);

const person = (id: string, name: string | null, over: Partial<PartyRow> = {}): PartyRow => ({
  role: id, kind: "person", who: `did:flowsta:${id}`, name, state: "signed", is_me: false, delivery: null, ...over,
});
const me = person("sam-rivera-01", "@samrivera", { is_me: true });
const team = (id: string): PartyRow => ({ role: id, kind: "team", who: `did:flowsta:${id}`, name: null, state: "signed", is_me: false, delivery: null });
const row = (key: string, title: string, state: string, parties: PartyRow[], over: Partial<AgreementRow> = {}): AgreementRow =>
  ({
    key, hash: null, title, state, parties, waiting_for_me: false, request: false, second_use_at: null, replaces: null,
    newer: null, made_by_me: true, written_by_program: false, drafted_by: null, problems: 0, open_until: null, ends_at: null,
    updated_at: NOW, ...over,
  }) as AgreementRow;

const TEAMS = ["Tool Co", "Garden Club", "Riverside Housing", "Seed Library", "Hill School", "Film Night"].map(
  (title) => ({ team: `did:flowsta:${title.toLowerCase().replace(/ /g, "-")}`, title }) as Team,
);

const ROWS: AgreementRow[] = [
  row("lease", "Workshop lease, 2027", "partly_signed", [team("tool-co"), person("lee-novak-07", "@lee-novak"), { ...me, state: "waiting" }], { waiting_for_me: true, open_until: NOW + 12 * DAY }),
  row("logo", "Logo design", "waiting", [person("ada-moreau-13", "@ada-moreau"), { ...me, state: "waiting" }], { waiting_for_me: true, made_by_me: false, open_until: NOW + 5 * DAY }),
  row("loan", "Loan to Kim", "in_force", [me, person("kim-osei-10", "@kim-osei")], { ends_at: Date.UTC(2027, 5, 1), news: [{ kind: "signed", who_name: "@kim-osei", at: NOW }] as never }),
  row("tools", "Shared tools", "in_force", [team("garden-club"), person("hill-school-03", null, { signed_as: "Hill School" })]),
  row("boiler", "Boiler repairs", "waiting", [team("riverside-housing"), person("noor-haddad-05", "@noor-haddad", { state: "waiting" }), person("omar-diaz-02", "@omar-diaz", { state: "waiting" })], { open_until: NOW + 9 * DAY }),
  row("web", "Website work", "draft", [me, person("lee-novak-07", "@lee-novak", { state: "waiting" })]),
  row("terms", "Supplier terms", "ended", [team("tool-co"), person("ada-moreau-13", "@ada-moreau")], { ends_at: Date.UTC(2026, 10, 30) }),
  row("seeds", "Seed swap rules", "in_force", [team("seed-library"), person("kim-osei-10", "@kim-osei")]),
  row("hall", "Hall hire", "in_force", [team("hill-school"), person("omar-diaz-02", "@omar-diaz")]),
  row("film", "Projector loan", "in_force", [team("film-night"), person("noor-haddad-05", "@noor-haddad")]),
  row("ask", "Photo license", "waiting", [person("jo-park-21", null), { ...me, state: "waiting" }], { request: true, waiting_for_me: true, made_by_me: false, open_until: NOW + 3 * DAY }),
];

export default component$(() => {
  const teams = useSignal(2);
  const state = useSignal("has");
  const nothing = $(() => {});
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    const params = new URLSearchParams(location.search);
    document.documentElement.dataset.theme = params.get("theme") === "light" ? "light" : "dark";
    teams.value = Number(params.get("teams") ?? 2);
    state.value = params.get("state") ?? "has";
  });
  if (!SHOWN) {
    return <p class="p-8 text-fg">This page is part of the development build only.</p>;
  }
  const mine = TEAMS.slice(0, teams.value);
  const rows = state.value === "empty" ? [] : ROWS.filter((r) => r.parties.every((p) => p.kind !== "team" || mine.some((t) => t.team === p.who)));
  return (
    <div class="v-page min-h-screen">
      <div class="mx-auto flex max-w-[1120px] flex-col gap-5 p-[clamp(16px,3vw,44px)]">
        <div class="flex flex-wrap items-center justify-between gap-3.5">
          <h1 class="m-0 text-[clamp(30px,4vw,40px)] font-bold leading-tight tracking-[-0.03em] text-fg">Agreements</h1>
          <Button kind="primary" size={50}>
            <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" class="-ml-1 mr-2">
              <path d="M12 5v14M5 12h14" />
            </svg>
            New agreement
          </Button>
        </div>
        <AgreementList rows={rows} teams={mine} known={[]} now={NOW} loading={state.value === "loading"} onOpen$={nothing} />
      </div>
    </div>
  );
});
