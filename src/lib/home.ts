/**
 * What Home says: the one list of what waits for the person, and the line
 * under the username field. Rules only, no drawing.
 */
import type { AgreementRow, KnownPerson } from "./agreements";
import { nameOf, waitingForMe, type Team, type TeamInvite } from "./teams";

/** A request a program or a site left for the person's answer. */
export interface RequestRow {
  id: string;
  kind: string;
  who: string;
}

/** What each kind of request asks, in plain words. */
export const ASKS: Record<string, string> = {
  "sign-in": "Wants to sign you in",
  link: "Wants to connect",
  "document-sign": "Asks you to sign a file",
  "profile-update": "Wants to change your profile",
  "cell-op": "Asks to change a signature",
  "raw-sign": "Asks you to sign",
  manifest: "Asks you to sign a release or a server manifest",
  "relay-sign-in": "A sign-in on another device",
};

/** One line of "Waiting for you". */
export interface WaitingRow {
  key: string;
  title: string;
  line: string;
  /** The word on the row's button. */
  button: "Sign" | "Answer" | "Look";
  /** Where a press goes. */
  to: { kind: "agreement"; key: string } | { kind: "teams" } | { kind: "request" };
  /** Whose picture stands at the start of the row: an identity, or nothing for a program. */
  picture: string | null;
}

/**
 * Everything that waits for the person, in one list: requests first (a
 * program is waiting right now), then agreements, team invites and changes
 * to a team's agreement.
 */
export function waitingRows(input: {
  requests: RequestRow[];
  agreements: AgreementRow[];
  invites: TeamInvite[];
  teams: Team[];
  known: KnownPerson[];
}): WaitingRow[] {
  const rows: WaitingRow[] = [];
  for (const r of input.requests)
    rows.push({ key: `request:${r.id}`, title: r.who, line: ASKS[r.kind] ?? "Asks for your answer", button: "Answer", to: { kind: "request" }, picture: null });
  for (const a of input.agreements) {
    if (!a.waiting_for_me) continue;
    const other = a.parties.find((p) => !p.is_me && p.kind !== "open");
    const from = other ? (other.name ?? nameOf(other.who, "", input.known)) : null;
    rows.push({
      key: `agreement:${a.key}`,
      title: a.title || "An agreement",
      line: a.made_by_me ? "Needs your signature" : from ? `${from} sent you an agreement` : "Sent to you to sign",
      button: "Sign",
      to: { kind: "agreement", key: a.key },
      picture: other?.who ?? null,
    });
  }
  for (const i of input.invites) {
    if (i.state !== "waiting") continue;
    rows.push({
      key: `invite:${i.proposal}`,
      title: i.title || "A team",
      line: `${nameOf(i.by, "", input.known)} invited you to this team`,
      button: "Answer",
      to: { kind: "teams" },
      picture: i.team,
    });
  }
  for (const t of input.teams) {
    if (t.ended) continue;
    const changes = waitingForMe(t);
    if (changes.length === 0) continue;
    const first = changes[0];
    rows.push({
      key: `team:${t.team}`,
      title: t.title || "A team",
      line: changes.length > 1 ? `${changes.length} changes wait for your answer` : `${nameOf(first.by, t.me, input.known)} suggests a change`,
      button: "Look",
      to: { kind: "teams" },
      picture: t.team,
    });
  }
  return rows;
}

/** The same rule the server holds a username to. */
const STARTS = /^[a-z]/;
const ALLOWED = /^[a-z0-9_-]*$/;
export const USERNAME_MAX = 30;
export const USERNAME_HINT = "8 or more letters and numbers";

/** What was typed, as the username it would be. */
export const asUsername = (typed: string): string => typed.trim().toLowerCase();

/**
 * What can be said about a username before asking anyone: a reason it
 * cannot be one, or nothing (the server is asked next).
 */
export function usernameProblem(typed: string): string | null {
  const q = asUsername(typed);
  if (!q) return USERNAME_HINT;
  if (!STARTS.test(q)) return "Start with a letter";
  if (!ALLOWED.test(q)) return "Letters, numbers, - and _ only";
  if (q.length > USERNAME_MAX) return `${USERNAME_MAX} characters at most`;
  return null;
}

/** The server's answer about one username. */
export interface UsernameCheck {
  available: boolean;
  reason?: string;
  requiredTier?: string;
  userCanUse?: boolean;
}

/** The line under the field. `ok` alone lets Save work. */
export interface UsernameSay {
  ok: boolean;
  tone: "plain" | "good" | "bad";
  words: string;
  /** A second, quieter part. */
  more?: string;
  /** True where "See plans" stands beside the words. */
  plans?: boolean;
}

export function usernameSay(typed: string, check: UsernameCheck | "checking" | "offline" | "failed" | null, site: string, mine: string | null = null): UsernameSay {
  const q = asUsername(typed);
  const problem = usernameProblem(typed);
  if (problem) return { ok: false, tone: q ? "bad" : "plain", words: problem };
  if (mine && q === mine) return { ok: false, tone: "plain", words: "This is your username now" };
  if (check === "offline") return { ok: false, tone: "plain", words: "You can pick one when you are online" };
  if (check === "failed") return { ok: false, tone: "plain", words: "Could not check this one. Try again in a moment." };
  if (check === null || check === "checking") return { ok: false, tone: "plain", words: "Checking" };
  if (!check.available)
    return { ok: false, tone: "bad", words: check.reason === "reserved" ? `@${q} is not available` : `@${q} is taken` };
  if (check.userCanUse === false) {
    // Five or fewer answers "premiumplus_<length>": five comes with Premium
    // Plus; shorter is an extra bought on flowsta.com, never a plan's rule.
    const tier = check.requiredTier ?? "";
    if (tier.startsWith("premiumplus") && q.length < 5)
      return { ok: false, tone: "plain", words: "Usernames this short are an extra, on flowsta.com", plans: true };
    const plan = tier.startsWith("premiumplus") || tier === "premium_plus" ? "Premium Plus" : "Premium";
    return { ok: false, tone: "plain", words: `${q.length} characters come with ${plan}`, plans: true };
  }
  return { ok: true, tone: "good", words: "Available", more: `Your public profile: ${site}/${q}` };
}

/** True when the month's signatures are nearly used: Home says so then, and only then. */
export function allowanceNearlyUsed(plan: { used: number; limit: number } | null): boolean {
  if (!plan || plan.limit <= 0) return false;
  return plan.used >= plan.limit || plan.limit - plan.used <= Math.floor(plan.limit / 10);
}
