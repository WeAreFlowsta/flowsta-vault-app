/**
 * Agreements as the Vault's Rust side hands them over (`agreements.rs`),
 * and the few words each state is shown in.
 */
import type { Mark } from "~/components/ui/StateMark";
import type { Keeping, Later, Tool, Who } from "./teams";
import type { NamedPerson, RoleAbout } from "./team-words";
import { dayOfYear, localDay } from "./dates";

export interface PartyRow {
  role: string;
  kind: "person" | "team" | "open";
  who: string;
  /** "@username" for a person, when this Vault found one or their record gives one. */
  name: string | null;
  /** The name they stated when they made or signed it; null until then. */
  signed_as?: string | null;
  /** The names they are being asked to sign with, while they have not signed. */
  asked?: NameAsked[];
  /** Who the agreement says they sign for, by role. Nothing checks it. */
  signs_for?: SignsFor[];
  state: "waiting" | "signed" | "declined" | "held_open";
  is_me: boolean;
  /** For another person, once there is something of mine to deliver to them. */
  delivery: Delivery | null;
}

/** Who a person signs for in one role, as the agreement says it. */
export interface SignsFor {
  role: string;
  for: string;
  as: string | null;
}

/** "Acme Pty Ltd, as Director": who a party signs for, as the agreement says it. */
export function signsForWords(p: PartyRow): string | null {
  const stated = p.signs_for ?? [];
  if (stated.length === 0) return null;
  const several = new Set(stated.map((s) => `${s.for}\n${s.as ?? ""}`)).size > 1;
  return stated
    .filter((s, n) => several || n === 0)
    .map((s) => `${s.for}${s.as ? `, as ${s.as}` : ""}${several ? ` (${s.role.replace(/_/g, " ")})` : ""}`)
    .join("; ");
}

/** One party's ask that another sign with a certain name. It binds nobody. */
export interface NameAsked {
  by: string;
  /** The asker as this Vault names them; null when it knows no name. */
  by_name: string | null;
  by_me: boolean;
  name: string;
}

/** The sentence under a person who was asked, or over my own name field. */
export function askedLine(ask: NameAsked, toMe: boolean): string {
  const who = ask.by_me ? "You" : (ask.by_name ?? "Another party");
  return toMe
    ? `${who} asked you to sign as "${ask.name}".`
    : `${who} asked them to sign as "${ask.name}".`;
}

export type Delivery = "not_sent" | "sent" | "delivered" | "not_collected" | "no_vault";

/** What a party said about an open agreement. Their words, no part of it. */
export interface Comment {
  by: string;
  /** Its writer as this Vault names them; null when it knows no name. */
  by_name: string | null;
  by_me: boolean;
  /** The clause it is about; 0 for the agreement as a whole. */
  on: number;
  text: string;
  at: number;
}

/** One thing that happened to an agreement since it was last opened. */
export interface News {
  kind: "arrived" | "request" | "signed" | "declined" | "withdrawn" | "ended" | "in_force" | "asked_name" | "commented";
  who: string;
  /** The person as this Vault names them; null when it knows no name. */
  who_name: string | null;
  at: number;
}

const NEWS_SAYS: Record<News["kind"], (who: string) => string> = {
  arrived: (who) => `from ${who}`,
  request: () => "a request from someone you have not agreed with before",
  signed: (who) => `${who} signed`,
  declined: (who) => `${who} declined`,
  withdrawn: (who) => `${who} withdrew it`,
  ended: (who) => `${who} ended it`,
  in_force: () => "signed by everyone",
  asked_name: (who) => `${who} asked you to sign with a different name`,
  commented: (who) => `${who} commented`,
};

/** "New: Ana commented": what happened to an agreement, in one line; null when nothing did. */
export function newsLine(news: News[] | undefined): string | null {
  if (!news?.length) return null;
  const said: string[] = [];
  for (const item of [...news].sort((a, b) => a.at - b.at)) {
    const line = NEWS_SAYS[item.kind]?.(item.who_name ?? "Someone");
    if (line && !said.includes(line)) said.push(line);
  }
  if (said.length === 0) return null;
  const shown = said.slice(-2);
  // One person did both: their name is said once.
  const first = news.find((item) => item.who_name)?.who_name;
  if (first && shown.length === 2 && shown.every((line) => line.startsWith(`${first} `))) shown[1] = shown[1].slice(first.length + 1);
  return `New: ${shown.join(", ")}${said.length > 2 ? ", and more" : ""}`;
}

/** True for a comment that arrived since the agreement was last opened. */
export function isNewComment(said: Comment, news: News[] | undefined): boolean {
  return (news ?? []).some((item) => item.kind === "commented" && item.who === said.by && item.at === said.at);
}

/** The most characters a comment holds. */
export const MAX_COMMENT = 500;

/** "You" or the name over a comment. */
export function commentBy(said: Comment): string {
  return said.by_me ? "You" : (said.by_name ?? fullDid(said.by));
}

/** Where my copy for another person is, in a few words. */
export const DELIVERY: Record<Delivery, string> = {
  not_sent: "Not sent yet",
  sent: "Sent, not collected yet",
  delivered: "Delivered",
  not_collected: "Not collected in 30 days",
  no_vault: "No Vault answers for this identity: give them the file",
};

export type AgreementState = "draft" | "waiting" | "partly_signed" | "in_force" | "declined" | "withdrawn" | "expired" | "ending" | "ended" | "replaced";

export interface AgreementRow {
  key: string;
  hash: string | null;
  title: string;
  state: AgreementState;
  parties: PartyRow[];
  /** What the parties said about it while it was open, oldest first. */
  comments?: Comment[];
  /** True while this identity can add a comment. */
  can_comment?: boolean;
  /** What happened to it since it was last opened. */
  news?: News[];
  waiting_for_me: boolean;
  /** From an identity this person has never dealt with. */
  request: boolean;
  /** Set when an emailed invite that already made an agreement made this one too: when. */
  second_use_at: number | null;
  /** The hash of the version this one replaces. */
  replaces: string | null;
  /** The key of a newer version this identity holds. */
  newer: string | null;
  made_by_me: boolean;
  written_by_program: boolean;
  /** The name of the app that drafted it through the Vault, if one did. */
  drafted_by: string | null;
  problems: number;
  open_until: number | null;
  ends_at: number | null;
  updated_at: number;
}

export interface Problem {
  at: string;
  says: string;
}

export interface CheckedText {
  ok: boolean;
  problems: Problem[];
  to_give_back: string;
  hash: string | null;
  title: string | null;
  summary: Summary | null;
  before_sending: Problem[];
}

/** The Vault's own summary of an agreement, and the author's words kept apart. */
export interface Summary {
  which_wins: string[];
  enforced: string[];
  ais: string[];
  public: string;
  written: { heading: string | null; text: string }[];
  attachments: { name: string; sha256: string }[];
  notes: string[];
  /** What each party is to do for another, one sentence a promise. */
  promised?: string[];
  /** The whole agreement as numbered clauses, in its author's order. */
  in_order?: Section[];
  /** Each reference one clause makes to another, as it resolves. */
  references?: Referred[];
  /** Each defined term: where it is defined and how that begins. */
  terms?: TermShown[];
}

/** A defined term as a reader is shown it. */
export interface TermShown {
  term: string;
  defined_at: string;
  heading: string | null;
  text: string;
  uses: number;
}

/** A run of an author's line: its words and how they are shown. */
export interface Piece {
  text: string;
  bold: boolean;
  italic: boolean;
  /** The clause number this run points at, when it is a reference. */
  refers_to: string | null;
  /** The defined term this run is a use of. */
  term: string | null;
}

/** A reference in the written words: where it is and what it points at. */
export interface Referred {
  from: string;
  to: string;
  heading: string | null;
  text: string;
}

/** A reference for a last look: "Clause 6 refers to clause 5.2 (Payment): ...". */
export function referredLine(r: Referred): string {
  const words = r.text.length > 120 ? `${r.text.slice(0, 117)}...` : r.text;
  return `Clause ${r.from} refers to clause ${r.to}${r.heading ? ` (${r.heading})` : ""}: ${words}`;
}

/** One block as a numbered clause; the number is its place, never typed. */
/** How a piece of a newer version differs from the version before it. */
export type Change = "added" | "removed";

/** A run of words in a line that changed: as it was, new, or taken out. */
export interface Part {
  text: string;
  change: Change | null;
  bold?: boolean;
  italic?: boolean;
}

/** A table's row beside the version before: new, taken out, or with what its changed cells said. */
export interface TableRow {
  cells: string[];
  change?: Change;
  /** What each cell said before; null where it says the same. */
  was?: (string | null)[];
  /** The row that names the columns. */
  head: boolean;
}

export interface Section {
  /** Set when it is shown beside the version before: a clause that is new, or one taken out. */
  change?: Change;
  /** It stands in another place among the clauses than it did. */
  moved?: boolean;
  /** The heading in parts, when it changed. */
  headingParts?: Part[];
  number: number;
  kind: string;
  heading: string | null;
  /** The author's own words, or the Vault's sentence for a rule. */
  written: boolean;
  lines: ClauseLine[];
  /** A table of the author's own: rows of plain cells. */
  table?: {
    header: boolean;
    rows: string[][];
    /** Beside the version before: every row, with those taken out, in place of `rows`. */
    shown?: TableRow[];
    /** Whether the first row names the columns changed. */
    headerChanged?: boolean;
  } | null;
}

export interface ClauseLine {
  /** 1 a paragraph ("3.2"), 2 an item ("(a)"), 3 an item under it ("(i)"). */
  level: 1 | 2 | 3;
  number: string;
  reference: string;
  text: string;
  /** The line in runs; joined, they are `text`. */
  pieces?: Piece[];
  /** Beside the version before: a line that is new, or one taken out. */
  change?: Change;
  /** The line in parts, when some of its words changed. */
  parts?: Part[];
}

/**
 * The lines of the summary that belong to no clause: who is agreeing is
 * said elsewhere, so what is left is how it comes into force and who pays.
 */
export function outsideClauses(summary: Summary): string[] {
  const inside = new Set(
    (summary.in_order ?? []).flatMap((s) => s.lines.map((l) => l.text)),
  );
  return summary.enforced.filter((line) => !inside.has(line));
}

/** Where one promise of an agreement stands. */
export interface Promise_ {
  id: string;
  who: string;
  to: string | null;
  what: string;
  by: number | null;
  state: "not_yet" | "open" | "done" | "received" | "problem";
  /** I am the one to do it. */
  mine: boolean;
  /** It was made to me. */
  for_me: boolean;
  done_by: string | null;
  done_at: number | null;
  handed: { name: string; sha256: string; look: boolean } | null;
  /** The date the public record gives the "done" record. */
  sealed_at: number | null;
  /** `received_before`: on a problem, when the same person had said it was received. */
  answers: { by: string; at: number; problem: string | null; received_before?: number | null }[];
  /** My own answer is among them. */
  answered: boolean;
}

/** How a file I was given compares with what was handed over. */
export interface FileCheck {
  same: boolean;
  alike: number | null;
}

/** How my copy compares with a file the agreement names. */
export interface CopyCheck {
  same: boolean;
  alike: number | null;
  /** The very file, and the agreement says it looks like another picture. */
  described_wrongly: boolean;
}

/**
 * What a copy that did not pass is. A look-alike is never called the same
 * picture: it can be a resized copy, and it can be a different one.
 */
export function copyLine(check: CopyCheck): string {
  if (check.same)
    return check.described_wrongly
      ? "This is the file the agreement names, but the agreement describes it as a different picture. Do not sign. Ask whoever made the agreement."
      : "Your copy matches.";
  if (check.alike !== null && check.alike >= 90)
    return "This is not the file the agreement names. It looks similar: it may be a resized or re-saved copy, or a different picture. Get the original, and read that one.";
  return "That is a different file from the one this agreement names.";
}

/** Any JSON value: a document as it was written. */
export type Json =
  | string
  | number
  | boolean
  | null
  | Json[]
  | { [member: string]: Json };

export interface Detail {
  row: AgreementRow;
  document: Json;
  checked: CheckedText;
  came: "here" | "program" | "file" | "delivered";
  /** Where my seal of it stands, once it is in force. */
  seal: { state: "waiting" | "sealed"; at: number } | null;
  /** The version this one replaces, when it is held here. */
  before: Json | null;
  /** That version clause by clause, to show what changed where it changed. */
  before_in_order?: Section[] | null;
  /** The version it names as replaced was already replaced by another in force. */
  before_passed_over?: boolean;
  /** What signing it costs me, while I can still sign it. */
  cost: Cost | null;
  /** The maker: the username they gave, or their short identity. */
  maker_name: string | null;
  /** The name this identity shows: what "your name as you state it" starts as. */
  my_name?: string | null;
  /** The attached files I have checked a copy of, by SHA-256. */
  seen: string[];
  /** The document a draft's words were pulled in from. */
  brought_from: { name: string; sha256: string; left_out: string[] } | null;
  /** When it is a team's agreement: its tools and what it says is kept. */
  team: { tools: Tool[]; keeping: Keeping; pause_ais: Who; later: Later[]; about?: RoleAbout[]; named?: NamedPerson[]; not_signed?: string | null } | null;
  /** Its signed records, oldest first: who did what, when. */
  happened?: { kind: string; who: string; who_name: string | null; mine: boolean; at: number }[];
  /** Where its review stands, when it asks for one and is in force. */
  /** Where each thing promised in it stands. */
  promises?: Promise_[];
  review: {
    asked_at: number | null;
    next_at: number;
    waits_for_me: boolean;
    looked: [string, number][];
  } | null;
}

/** Where a draft's words came from, and what did not come across. */
export function broughtLine(from: Detail["brought_from"]): string | null {
  if (!from) return null;
  const left =
    from.left_out.length > 0
      ? ` Not brought across: ${from.left_out.join(", ")}.`
      : "";
  return `The words were brought in from ${from.name}. Read them through and correct them, then add who is agreeing.${left}`;
}

/** True for a file that is an agreement already, and not a document to bring in. */
export const isAgreementFile = (name: string): boolean =>
  /\.(flowsta-agreement|flowsta-proof|json)$/i.test(name);

/** The review of an agreement, in a sentence. */
export function reviewLine(review: Detail["review"]): string | null {
  if (!review) return null;
  if (review.asked_at === null)
    return `Everyone is asked to look at it again on ${day(review.next_at)}.`;
  const n = review.looked.length;
  return `Everyone was asked to look at it again on ${day(review.asked_at)}. ${n === 0 ? "Nobody has yet" : n === 1 ? "1 person has" : `${n} people have`}. Next on ${day(review.next_at)}.`;
}

/** What a signature on an agreement costs the person signing. */
export type Cost =
  | { kind: "own"; left: number | null; limit: number }
  | { kind: "covered"; by: string; marked: boolean }
  | {
      kind: "out";
      maker: string;
      i_am_the_maker: boolean;
      limit: number;
      period_end: string | null;
      /** Not used: set aside for agreements this person signed that still wait on an answer. */
      held?: number;
      /** The agreements they are set aside for. */
      holding?: { key: string; title: string; held: number }[];
    };

/** One signed record this person made on an agreement, as the Signatures
 * lists take it: every record on one agreement is one row there. */
export interface AgreementSignature {
  kind: "agreement";
  thing_id: string;
  action_hash: string;
  title: string;
  signed_at: number;
  act: "made" | "sign" | "decline" | "withdraw" | "end" | "review";
  /** For a signature: which allowance it draws on. Empty for any other act. */
  counts: "" | "own" | "covered" | "held" | "none";
  state: string;
}

/** Where another page leaves the key of an agreement for the Agreements
 * page to open when it loads. */
export const OPEN_AGREEMENT = "vault.agreements.open";
/** Where Home leaves word that the person wants to start a new agreement. */
export const NEW_AGREEMENT = "vault.agreements.new";

const SIGNATURE_COUNTS: Record<AgreementSignature["counts"], string> = {
  "": "",
  own: "Used one of your signatures.",
  covered: "Covered by whoever made it.",
  held: "Holds one of your signatures until everyone has answered.",
  none: "No signature was used.",
};

const SIGNATURE_ACT: Record<AgreementSignature["act"], string> = {
  made: "You made it.",
  sign: "You signed.",
  decline: "You declined.",
  withdraw: "You withdrew it.",
  end: "You ended it.",
  review: "You looked at it again.",
};

/** What one record on an agreement was, and what it drew on. */
export function signatureLine(record: Pick<AgreementSignature, "act" | "counts">): string {
  const counts = record.act === "sign" ? SIGNATURE_COUNTS[record.counts] ?? "" : "";
  return [SIGNATURE_ACT[record.act] ?? "You signed a record.", counts].filter(Boolean).join(" ");
}

const STATE_WORD: Record<string, string> = {
  waiting: "Waiting",
  partly_signed: "Waiting",
  in_force: "In force",
  ending: "Ending",
  declined: "Declined",
  withdrawn: "Withdrawn",
  expired: "Ran out unsigned",
  ended: "Ended",
  replaced: "Replaced",
};

/** An agreement's state in a word, where only the word is known. */
export const stateWord = (state: string): string => STATE_WORD[state] ?? "";

/** The line under the Sign button: which allowance the signature draws on. */
export function costLine(cost: Cost | null, maker: string | null): string | null {
  if (!cost) return null;
  if (cost.kind === "covered") return `Covered by ${maker ?? "its maker"}.`;
  if (cost.kind === "own")
    return cost.left === null
      ? "Counts as 1 signature, when everyone has signed."
      : `Uses 1 of your ${cost.left} signature${cost.left === 1 ? "" : "s"} left this month, when everyone has signed.`;
  return null;
}

/** What someone who is out of signatures is told, and from when they can sign. */
export function outLine(
  cost: Cost | null,
  maker: string | null,
): { title: string; says: string } | null {
  if (cost?.kind !== "out") return null;
  const from = cost.period_end
    ? ` or sign from ${dayOfYear(new Date(cost.period_end).getTime())}`
    : "";
  if ((cost.held ?? 0) > 0) {
    return {
      title: cost.held === 1 ? "Your last signature this month is held" : "Your signatures this month are held",
      says: `${cost.held === 1 ? "It is" : "They are"} set aside for agreements you signed that still wait on an answer. Sign when one of them is answered, or upgrade to sign now,${from || " or sign next month"}.`,
    };
  }
  return {
    title: "You have used this month's signatures",
    says: cost.i_am_the_maker
      ? `Upgrade to sign now,${from || " or sign next month"}.`
      : `${maker ?? "The maker"} has none set aside for you. Upgrade to sign now,${from || " or sign next month"}.`,
  };
}

/** My seal of an agreement, in a sentence. */
export function sealOf(seal: Detail["seal"]): string | null {
  if (!seal) return null;
  return seal.state === "sealed"
    ? `Your seal is on the public record since ${day(seal.at)}.`
    : "Your seal goes on the public record by itself, with the day's batch. You can close this page.";
}

export interface Template {
  id: string;
  name: string;
  about: string;
  roles: [string, string];
  notice_days: number | null;
}

/** A person's public card, and what this Vault knows of them. */
export interface Person {
  did: string;
  username: string | null;
  display_name: string | null;
  profile_picture: string | null;
  has_vault: boolean;
  known: boolean;
  is_me: boolean;
}

/** An identity in its short form. */
export const shortDid = (who: string) => {
  const key = who.replace("did:flowsta:", "");
  return key.length <= 16 ? key : `${key.slice(0, 9)}...${key.slice(-6)}`;
};

/** An identity written whole, "did:flowsta:" in front: never cut short on a screen. */
export const fullDid = (who: string) =>
  who.startsWith("uhCAk") ? `did:flowsta:${who}` : who;

export interface Brought {
  key: string | null;
  draft: boolean;
  checked: CheckedText;
  /** The file was a proof: what it proves. Nothing of it is kept. */
  proof: {
    title: string;
    proves: boolean;
    refused: number;
    looked_up: boolean;
    sealed: boolean;
    /** A seal could not be settled yet; the same file checked again may
     * find it. */
    look_again: boolean;
    says: string[];
  } | null;
}

/** How often a proof whose seal is not settled is checked again, and for
 * how long before the page stops and says so. */
export const PROOF_LOOK_AGAIN_MS = 15_000;
export const PROOF_LOOK_FOR_MS = 5 * 60_000;

/** What a checked proof comes to, in a few words. `looking` is true while
 * the page is still checking it again by itself. */
export function proofTitle(
  proof: NonNullable<Brought["proof"]>,
  looking = false,
): string {
  if (!proof.proves) return "This proof does not hold as it stands";
  if (proof.look_again && looking)
    return "The signatures hold. Looking for the seal on the public record";
  if (proof.sealed && !proof.looked_up)
    return "The signatures hold. The public record could not be read just now";
  if (proof.look_again)
    return "The signatures hold. The seal is not on the public record here yet";
  return "This proof holds";
}

export const DAY = 24 * 60 * 60 * 1000;

const day = localDay;

/** The state of an agreement in a few words, and the mark beside it. */
export function stateOf(row: AgreementRow, now: number): { mark: Mark; label: string } {
  const signed = row.parties.filter((p) => p.state === "signed").length;
  switch (row.state) {
    case "draft":
      return { mark: "off", label: "Draft" };
    case "waiting":
    case "partly_signed":
      if (row.waiting_for_me) return { mark: "warn", label: "Waiting for you" };
      return { mark: "wait", label: `${signed} of ${row.parties.length} signed` };
    case "in_force":
      return { mark: "ok", label: "In force" };
    case "ending":
      return { mark: "wait", label: row.ends_at ? `Ends ${day(row.ends_at)}` : "Ending" };
    case "declined":
      return { mark: "off", label: "Declined" };
    case "withdrawn":
      return { mark: "off", label: "Withdrawn" };
    case "expired":
      return { mark: "off", label: "Ran out unsigned" };
    case "ended":
      return { mark: "off", label: row.ends_at ? `Ended ${day(row.ends_at)}` : "Ended" };
    case "replaced":
      return { mark: "off", label: "Replaced by a newer version" };
  }
  return { mark: "off", label: "" };
}

/** The line under the title: who it is with, and the date that matters next. */
export function detailOf(row: AgreementRow, now: number): string {
  const others = row.parties.filter((p) => !p.is_me).length;
  const withWhom = row.parties.length === 0 ? "No parties yet" : others === 0 ? "Only you" : others === 1 ? "With 1 other" : `With ${others} others`;
  if (row.state === "draft") return row.problems > 0 ? `${withWhom} · not ready to send` : `${withWhom} · ready to send`;
  if ((row.state === "waiting" || row.state === "partly_signed") && row.open_until) {
    const left = Math.ceil((row.open_until - now) / DAY);
    return `${withWhom} · open for ${left <= 1 ? "1 more day" : `${left} more days`}`;
  }
  if (row.state === "in_force" && row.ends_at) return `${withWhom} · ends ${day(row.ends_at)}`;
  return withWhom;
}

/**
 * A list that could not be read is read again every few seconds. The
 * Vault restarts its own Holochain now and then (to give memory back, or
 * after an install) and is away for well under half a minute; a failure
 * is told to the person only when it has outlasted that.
 */
export const READ_AGAIN_MS = 5000;
export const FAILURES_BEFORE_TOLD = 6;

export function failureToShow(failures: number, message: string): string | null {
  return failures >= FAILURES_BEFORE_TOLD ? message : null;
}

/** A person this identity already has an agreement with. */
export type KnownPerson = { did: string; username: string | null };

/**
 * Who to offer while the other person is being typed: people already
 * dealt with whose username starts with what was typed (an @ is ignored),
 * or whose identity contains it. Nothing until something is typed, nothing
 * once it names one of them exactly, five at most.
 */
export function suggestPeople(typed: string, known: KnownPerson[]): KnownPerson[] {
  const asked = typed.trim().replace(/^@/, "").toLowerCase();
  if (!asked) return [];
  const exact = known.some(
    (p) => p.username?.toLowerCase() === asked || p.did.toLowerCase() === asked,
  );
  if (exact) return [];
  return known
    .filter((p) =>
      asked.startsWith("did:")
        ? p.did.toLowerCase().includes(asked)
        : (p.username?.toLowerCase().startsWith(asked) ?? false),
    )
    .slice(0, 5);
}


/** One line about a promise: the Vault's words, and what a person wrote, kept apart. */
export interface PromiseLine {
  says: string;
  /** A file's name or a person's note: theirs, shown as a quotation. */
  theirs?: string;
}

/**
 * Where a promise stands, in lines: what happened, in the order it did.
 * `name` gives a person as the page names them ("You", "@dana"). Every
 * date is the clock of whoever signed.
 */
export function promiseLines(p: Promise_, name: (did: string) => string): PromiseLine[] {
  if (p.state === "not_yet") return [{ says: "Starts once everyone has signed." }];
  if (p.state === "open" || !p.done_by || p.done_at === null) return [{ says: "Not done yet." }];
  const said = name(p.done_by);
  const lines: PromiseLine[] = [
    p.handed
      ? { says: `${said} said this was done on ${day(p.done_at)}, and handed over a file:`, theirs: p.handed.name }
      : { says: `${said} said this was done on ${day(p.done_at)}.` },
  ];
  if (p.sealed_at !== null)
    lines.push({ says: `Your seal of that is on the public record since ${day(p.sealed_at)}.` });
  for (const answer of p.answers) {
    const who = name(answer.by);
    const they = who === "You" ? "you" : "they";
    if (answer.problem !== null && answer.received_before != null)
      lines.push({ says: `${who} said ${they} received it on ${day(answer.received_before)}.` });
    lines.push(
      answer.problem === null
        ? { says: `${who} said ${they} received it on ${day(answer.at)}.` }
        : {
            says: `${who} ${answer.received_before != null ? "then " : ""}said something is wrong on ${day(answer.at)}:`,
            theirs: answer.problem,
          },
    );
  }
  return lines;
}

/**
 * The notes about an agreement that the screen shows. That nothing makes
 * anyone keep a promise is true of every agreement and is not said.
 */
export function shownNotes(notes: string[]): string[] {
  return notes.filter((note) => !note.includes("Nothing makes anyone do it"));
}

/** What checking my copy of a handed-over file found, in a sentence. */
export function fileCheckLine(check: FileCheck): string {
  if (check.same) return "This is the file that was handed over, byte for byte.";
  if (check.alike !== null && check.alike >= 90)
    return "Not the same file, but it looks like the same picture: it may have been resized or saved again.";
  return "This is not the file that was handed over.";
}

/** The mark and word for a promise's state. */
export const PROMISE_STATE = {
  not_yet: { mark: "wait", says: "Not started" },
  open: { mark: "wait", says: "Not done yet" },
  done: { mark: "wait", says: "Said done" },
  received: { mark: "ok", says: "Received" },
  problem: { mark: "warn", says: "Something is wrong" },
} as const;
