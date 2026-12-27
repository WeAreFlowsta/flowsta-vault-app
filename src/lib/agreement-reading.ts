/**
 * The page inside one agreement: the words under its title, which card is
 * the thing to do now, and the dated list of what has happened.
 */
import type { AgreementRow, Detail, PartyRow, Promise_ } from "./agreements";

const day = (ms: number) => new Date(ms).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });

/** One record of an agreement, as the Vault gives it: who did what, when. */
export interface Happened {
  /** "made", "sign", "decline", "withdraw", "end" or "review". */
  kind: string;
  who: string;
  who_name: string | null;
  mine: boolean;
  at: number;
}

/** The date that matters next, beside the state under the title. */
export function subLine(row: AgreementRow): string {
  if ((row.state === "waiting" || row.state === "partly_signed") && row.open_until) return `Open until ${day(row.open_until)}.`;
  if ((row.state === "in_force" || row.state === "ending") && row.ends_at) return `Ends ${day(row.ends_at)}.`;
  if (row.state === "draft") return "Not sent yet.";
  return "";
}

/** Who wrote its title and its words: the Vault did not. */
export function writtenBy(detail: Detail): string {
  const { row } = detail;
  const first = row.made_by_me ? "Titled by you." : "Titled by its author, not by the Vault.";
  if (row.drafted_by) return `${first} Drafted by ${row.drafted_by}: read every clause.`;
  if (row.written_by_program) return `${first} Written by a program: read every clause.`;
  if (detail.brought_from) return `${first} Its words were brought in from ${detail.brought_from.name}.`;
  return first;
}

export type DoNow =
  /** A draft whose email invite is out: waiting for it to be opened. */
  | "invited"
  /** A draft with an email address in it: send the invite. */
  | "invite"
  /** A draft: sign and send. */
  | "send"
  /** Open, and this person has not answered: sign or decline. */
  | "sign"
  /** Nothing of the above: who it waits for, or that it stands or ended. */
  | "rest";

/** The one card beside the text. Promises and a review that is due have cards of their own under it. */
export function doNow(row: AgreementRow, places: { state: string }[]): DoNow {
  if (row.state === "draft") {
    if (places.some((p) => p.state === "sent")) return "invited";
    if (places.some((p) => p.state === "to_send")) return "invite";
    return "send";
  }
  const open = row.state === "waiting" || row.state === "partly_signed";
  if (open && row.parties.some((p) => p.is_me && p.state === "waiting")) return "sign";
  return "rest";
}

/** A party as the page names them. */
export function partyName(p: PartyRow, short: (did: string) => string): string {
  if (p.kind === "open") return p.who || "Not named yet";
  if (p.kind === "team") return "A team";
  return p.signed_as || p.name || short(p.who);
}

const and = (names: string[]) =>
  names.length <= 1 ? (names[0] ?? "") : names.length === 2 ? `${names[0]} and ${names[1]}` : `${names[0]} and ${names.length - 1} others`;

/** The card when there is nothing for this person to do: its title and one line. */
export function restCard(row: AgreementRow, short: (did: string) => string): { title: string; says: string } {
  const waiting = row.parties.filter((p) => !p.is_me && (p.state === "waiting" || p.state === "held_open"));
  switch (row.state) {
    case "waiting":
    case "partly_signed":
      return waiting.length > 0
        ? { title: `Waiting for ${and(waiting.map((p) => partyName(p, short)))}`, says: "It comes into force when everyone has signed." }
        : { title: "Waiting", says: "It comes into force when everyone has signed." };
    case "in_force":
      return { title: "Nothing to do now", says: row.ends_at ? `It is in force until ${day(row.ends_at)}.` : "It is in force." };
    case "ending":
      return { title: "It is ending", says: row.ends_at ? `Its last day is ${day(row.ends_at)}.` : "Notice has been given." };
    case "declined":
      return { title: "Declined", says: "Nobody can sign it now. Everything stays here to read." };
    case "withdrawn":
      return { title: "Withdrawn", says: "Nobody can sign it now. Everything stays here to read." };
    case "expired":
      return { title: "Ran out unsigned", says: "The time to sign it passed. Everything stays here to read." };
    case "ended":
      return { title: "Ended", says: row.ends_at ? `It ended ${day(row.ends_at)}. Everything stays here to read.` : "Everything stays here to read." };
    case "replaced":
      return { title: "Replaced", says: "A newer version took its place. Everything stays here to read." };
  }
  return { title: "Nothing to do now", says: "" };
}

export interface HappenedLine {
  at: number;
  /** "Today", or the day as "Dec 26". */
  when: string;
  says: string;
}

const DID: Record<string, [string, string]> = {
  made: ["You sent it", "sent it"],
  sign: ["You signed", "signed"],
  decline: ["You declined it", "declined it"],
  withdraw: ["You withdrew it", "withdrew it"],
  end: ["You ended it", "ended it"],
  review: ["You looked at it again", "looked at it again"],
};

export function whenWords(at: number, now: number): string {
  const then = new Date(at);
  const today = new Date(now);
  if (then.toDateString() === today.toDateString()) return "Today";
  return then.toLocaleDateString(undefined, then.getFullYear() === today.getFullYear() ? { month: "short", day: "numeric" } : { month: "short", day: "numeric", year: "numeric" });
}

/**
 * What has happened, newest first: the signed records of the agreement and
 * what was said about each promise.
 */
export function happenedLines(
  happened: Happened[],
  promises: Promise_[],
  parties: PartyRow[],
  now: number,
  short: (did: string) => string,
): HappenedLine[] {
  const nameOf = (who: string) => {
    const party = parties.find((p) => p.who === who);
    if (party?.is_me) return "You";
    return party ? partyName(party, short) : short(who);
  };
  const lines: HappenedLine[] = [];
  for (const one of happened) {
    const words = DID[one.kind];
    if (!words) continue;
    lines.push({ at: one.at, when: "", says: one.mine ? words[0] : `${one.who_name ?? nameOf(one.who)} ${words[1]}` });
  }
  for (const p of promises) {
    if (p.done_at && p.done_by) lines.push({ at: p.done_at, when: "", says: `${nameOf(p.done_by)} said this was done: ${p.what}` });
    for (const answer of p.answers) {
      lines.push({
        at: answer.at,
        when: "",
        says: answer.problem === null ? `${nameOf(answer.by)} said it was received: ${p.what}` : `${nameOf(answer.by)} said something is wrong: ${p.what}`,
      });
    }
  }
  // Newest first; of two at the same moment, the later record first.
  return lines
    .map((line, i) => ({ line, i }))
    .sort((a, b) => b.line.at - a.line.at || b.i - a.i)
    .map(({ line }) => ({ ...line, when: whenWords(line.at, now) }));
}

/** The question asked once more before something that cannot be undone. */
export type Asking = "decline" | "withdraw" | "end" | "block" | "delete";

/**
 * The words of that question: it names who is told, and the button that
 * goes back says what stays as it is.
 */
export function asksAgain(asking: Asking, others: string[]): { title: string; says: string; no: string; yes: string } {
  const named = others.filter(Boolean);
  const who =
    named.length === 0
      ? "Everyone in it"
      : named.length === 1
        ? named[0]
        : `${named.slice(0, -1).join(", ")} and ${named[named.length - 1]}`;
  const told = named.length > 1 ? `${who} are told` : `${who} is told`;
  switch (asking) {
    case "decline":
      return { title: "Decline this agreement?", says: `${told}, and nobody can sign this version any more. To ask for something else, suggest a change instead.`, no: "Go back", yes: "Decline" };
    case "withdraw":
      return { title: "Withdraw it?", says: `${told}, and can no longer sign it.`, no: "Keep it", yes: "Withdraw" };
    case "end":
      return { title: "End this agreement?", says: `${told} right away. What was agreed and signed stays here to read.`, no: "Keep it", yes: "End it" };
    case "block":
      return { title: named.length === 1 ? `Block ${who}?` : "Block this person?", says: "This agreement goes away, and nothing more from them reaches you. They are not told.", no: "Cancel", yes: "Block" };
    case "delete":
      return { title: "Delete this draft?", says: "Nobody has seen it. It cannot be brought back.", no: "Keep it", yes: "Delete" };
  }
}
