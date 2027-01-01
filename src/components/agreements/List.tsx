/**
 * The Agreements list: the person's agreements and their teams' together.
 * "Waiting for you" first with Sign on the row, then everything else, then
 * requests from people not dealt with before. A row of names narrows it
 * once a team has an agreement. The rules are in ~/lib/agreement-list.
 */
import { component$, useSignal, type QRL } from "@builder.io/qwik";
import { Card, SectionLabel } from "~/components/ui/Card";
import { OwnerRow } from "~/components/ui/OwnerRow";
import { Picture } from "~/components/ui/Picture";
import { Empty, Loading, Row, RowNote, Rows, RowTitle, UNDER } from "~/components/ui/Row";
import { StateMark } from "~/components/ui/StateMark";
import { newsLine, type AgreementRow, type KnownPerson } from "~/lib/agreements";
import { ALL, YOU, listRows, narrowed, ownersOf, stateWord, type ListRow } from "~/lib/agreement-list";
import type { Team } from "~/lib/teams";

interface ListProps {
  rows: AgreementRow[];
  teams: Team[];
  known: KnownPerson[];
  now: number;
  loading: boolean;
  onOpen$: QRL<(key: string) => void>;
}

const CARD = "!gap-2 !px-3.5 !pb-3 !pt-[22px]";

export const AgreementList = component$<ListProps>(({ rows, teams, known, now, loading, onOpen$ }) => {
  const owner = useSignal(ALL);
  const me = rows.flatMap((r) => r.parties).find((p) => p.is_me)?.who ?? null;
  const list = listRows(rows, now, teams, known);
  const owners = ownersOf(list, teams);
  const at = owners.find((o) => o.id === owner.value) ?? owners[0];
  const shown = narrowed(list, owner.value, owners);
  const byKey = new Map(rows.map((r) => [r.key, r]));
  const section = (which: ListRow["section"]) => shown.filter((r) => r.section === which);
  const waiting = section("waiting");
  const rest = section("rest");
  const requests = section("requests");
  const part = (rowsOf: ListRow[]) => (
    <Rows>
      {rowsOf.map((item) => (
        <ListLine
          key={item.key}
          item={item}
          row={byKey.get(item.key)!}
          // A team's name is said first while every owner is shown.
          team={at?.id === ALL && item.owner !== YOU ? (owners.find((o) => o.id === item.owner)?.name ?? null) : null}
          now={now}
          onOpen$={() => onOpen$(item.key)}
        />
      ))}
    </Rows>
  );

  if (loading)
    return (
      <Card class="!p-3" data-testid="agreements-loading">
        <Loading words="Getting your agreements" rows={4} />
      </Card>
    );
  if (rows.length === 0)
    return (
      <Card data-testid="agreements-empty">
        <Empty title="No agreements yet">
          <AgreementIcon size={64} />
          <span q:slot="note">One that someone sends you shows up here, and so does a file you open.</span>
        </Empty>
      </Card>
    );
  return (
    <>
      {owners.length > 0 && (
        <OwnerRow
          owners={owners}
          value={at.id}
          me={me}
          label="Whose agreements"
          onPick$={(id) => (owner.value = id)}
          data-testid="agreements-owners"
        />
      )}
      {waiting.length > 0 && (
        <Card class={CARD} data-testid="agreements-waiting">
          <SectionLabel class="mx-3.5">Waiting for you</SectionLabel>
          {part(waiting)}
        </Card>
      )}
      {rest.length > 0 && (
        <Card class={waiting.length > 0 || requests.length > 0 ? CARD : "!p-3"} data-testid="agreements-all">
          {(waiting.length > 0 || requests.length > 0) && <SectionLabel class="mx-3.5">Everything else</SectionLabel>}
          {part(rest)}
        </Card>
      )}
      {requests.length > 0 && (
        <Card class={CARD} data-testid="agreements-requests">
          <div class="mx-3.5 flex flex-col">
            <SectionLabel>Requests</SectionLabel>
            <span class="text-[14.5px] text-fg-2">From people you have not dealt with before.</span>
          </div>
          {part(requests)}
        </Card>
      )}
      {shown.length === 0 && at && (
        <Card data-testid="agreements-none-for">
          <Empty title={at.id === YOU ? "No agreements of your own yet" : `No agreements for ${at.name} yet`}>
            {at.id !== YOU && at.id !== ALL ? <Picture id={at.id} size={64} label="" /> : <AgreementIcon size={64} />}
          </Empty>
        </Card>
      )}
    </>
  );
});

const AgreementIcon = component$<{ size: number }>(({ size }) => (
  <span
    class="flex shrink-0 items-center justify-center rounded-full bg-inset text-fg-2"
    style={{ width: `${size}px`, height: `${size}px` }}
  >
    <svg aria-hidden="true" width={size / 2} height={size / 2} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
      <path d="M7 3h7l5 5v12a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM14 3v5h5M9 13h6M9 17h4" />
    </svg>
  </span>
));

/**
 * One agreement: the picture of the team, or of the other person when it
 * is the person's own; "Sign" on the row when it waits for them, its state
 * otherwise.
 */
const ListLine = component$<{
  item: ListRow;
  row: AgreementRow;
  team: string | null;
  now: number;
  onOpen$: QRL<() => void>;
}>(({ item, row, team, now, onOpen$ }) => {
  const state = stateWord(row, now);
  const news = newsLine(row.news);
  return (
    <Row onClick$={onOpen$} wrap={item.section !== "waiting"} data-testid="agreement-row">
      <span q:slot="lead" class="flex h-11 w-11 shrink-0 items-center justify-center">
        {item.picture ? <Picture id={item.picture} size={44} label="" /> : <AgreementIcon size={44} />}
      </span>
      <RowTitle>{item.title}</RowTitle>
      <RowNote>
        {team ? `${team} · ` : ""}
        {item.line}
      </RowNote>
      {news && (
        <span class="text-[14.5px] font-semibold text-fg [overflow-wrap:anywhere]" data-testid="agreement-row-news">
          {news}
        </span>
      )}
      {item.section === "waiting" ? (
        <span q:slot="end" class="v-btn flex h-9 shrink-0 items-center rounded-full px-4 text-[14.5px] font-semibold">
          Sign
        </span>
      ) : (
        <span q:slot="end" class={UNDER}>
          <StateMark mark={state.mark}>{state.label}</StateMark>
        </span>
      )}
    </Row>
  );
});
