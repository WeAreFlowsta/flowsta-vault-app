/**
 * The Agreements list: one list for the person's agreements and their
 * teams', "Waiting for you" on top, and a row of names that narrows it.
 *
 * A row is a team's when one of the person's teams is a party to it;
 * otherwise it is theirs. The row of names is there only when at least one
 * agreement is a team's, so a person with no such agreement sees no row.
 */
import type { Mark } from "~/components/ui/StateMark";
import { DAY, stateOf, type AgreementRow, type KnownPerson, type PartyRow } from "./agreements";
import { nameOf, type Team } from "./teams";

export const ALL = "all";
export const YOU = "you";

export interface ListRow {
  key: string;
  title: string;
  /** Under the title: who it is with and the date that matters next. */
  line: string;
  /** The team's ID when it is a team's, "you" when it is the person's. */
  owner: string;
  /** Whose picture leads the row: the team, or the other person; null draws the icon. */
  picture: string | null;
  section: "waiting" | "rest" | "requests";
}

export interface Owner {
  /** "all", "you" or a team's ID. */
  id: string;
  name: string;
  /** How many of its agreements wait for the person. */
  waiting: number;
}

const day = (ms: number) => new Date(ms).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });

/** Whose an agreement is: one of the person's teams that is a party, or the person. */
export function ownerOf(row: AgreementRow, teams: Team[]): string {
  for (const p of row.parties) {
    if (p.kind === "team" && teams.some((t) => t.team === p.who)) return p.who;
  }
  return YOU;
}

function partyName(p: PartyRow, teams: Team[], known: KnownPerson[]): string {
  if (p.kind === "open") return "someone not named yet";
  if (p.kind === "team") return teams.find((t) => t.team === p.who)?.title || "a team";
  return p.signed_as || p.name || nameOf(p.who, "", known);
}

/** "Ada", "Ada and Kim", "Ada and 2 others". */
export function namesOf(parties: PartyRow[], teams: Team[], known: KnownPerson[]): string {
  const names = parties.map((p) => partyName(p, teams, known));
  if (names.length === 0) return "";
  if (names.length === 1) return names[0];
  if (names.length === 2) return `${names[0]} and ${names[1]}`;
  return `${names[0]} and ${names.length - 1} others`;
}

/** The line under a title. `owner` is the team's ID when the row is a team's. */
export function lineOf(row: AgreementRow, now: number, teams: Team[], known: KnownPerson[], owner: string = YOU): string {
  const others = row.parties.filter((p) => !p.is_me && !(p.kind === "team" && p.who === owner));
  const names = namesOf(others, teams, known);
  const withWhom = row.parties.length === 0 ? "Nobody in it yet" : names ? `With ${names}` : "Only you";
  let line = withWhom;
  if (row.state === "draft") {
    if (row.problems > 0) line = `${withWhom} · not ready to send`;
    else line = names ? `Ready to send to ${names}` : `${withWhom} · ready to send`;
  } else if (row.state === "waiting" || row.state === "partly_signed") {
    const first = row.waiting_for_me && !row.made_by_me && others.length === 1 ? `${names} sent it` : withWhom;
    if (row.open_until) {
      const left = Math.ceil((row.open_until - now) / DAY);
      line = `${first} · open for ${left <= 1 ? "1 more day" : `${left} more days`}`;
    } else line = first;
  } else if ((row.state === "in_force" || row.state === "ending") && row.ends_at) {
    line = `${withWhom} · ends ${day(row.ends_at)}`;
  } else if (row.state === "ended" && row.ends_at) {
    line = `${withWhom} · ended ${day(row.ends_at)}`;
  }
  if (row.drafted_by) line += ` · drafted by ${row.drafted_by}`;
  else if (row.written_by_program) line += " · written by a program";
  if (row.second_use_at !== null) line += " · a second use of an invite you emailed";
  return line;
}

/**
 * The state beside a row, in a word or two so it fits a narrow window: the
 * day it ends or ended is in the line under the title.
 */
export function stateWord(row: AgreementRow, now: number): { mark: Mark; label: string } {
  if (row.state === "ending") return { mark: "wait", label: "Ending" };
  if (row.state === "ended") return { mark: "off", label: "Ended" };
  if (row.state === "replaced") return { mark: "off", label: "Replaced" };
  return stateOf(row, now);
}

/** Every row of the list, in the order the Vault gave them. */
export function listRows(rows: AgreementRow[], now: number, teams: Team[], known: KnownPerson[]): ListRow[] {
  return rows.map((row) => {
    const owner = ownerOf(row, teams);
    const other = row.parties.find((p) => !p.is_me && p.kind === "person");
    return {
      key: row.key,
      title: row.title || "No title yet",
      line: lineOf(row, now, teams, known, owner),
      owner,
      picture: owner !== YOU ? owner : (other?.who ?? null),
      section: row.request ? "requests" : row.waiting_for_me ? "waiting" : "rest",
    };
  });
}

/**
 * The row of names: All, You, then each team that has an agreement. Empty
 * when no agreement is a team's, so the row is not drawn.
 */
export function ownersOf(list: ListRow[], teams: Team[]): Owner[] {
  const waiting = (id: string) => list.filter((r) => r.section === "waiting" && (id === ALL || r.owner === id)).length;
  const withOne = teams.filter((t) => list.some((r) => r.owner === t.team));
  if (withOne.length === 0) return [];
  return [
    { id: ALL, name: "All", waiting: waiting(ALL) },
    { id: YOU, name: "You", waiting: waiting(YOU) },
    ...withOne.map((t) => ({ id: t.team, name: t.title || "A team", waiting: waiting(t.team) })),
  ];
}

/** The rows of one owner. One that is no longer in the row of names shows all. */
export function narrowed(list: ListRow[], owner: string, owners: Owner[]): ListRow[] {
  if (owner === ALL || !owners.some((o) => o.id === owner)) return list;
  return list.filter((r) => r.owner === owner);
}
