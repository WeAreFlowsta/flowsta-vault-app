/**
 * The identities this device holds, as the unlock screen shows them: what
 * each is called, which come first, and finding one by a few letters.
 */

/** One identity (src-tauri/src/identities.rs). */
export interface IdentityEntry {
  key: string;
  root: string;
  /** The one an unlock opens. */
  active: boolean;
  label: {
    agent_pub_key: string;
    display_name: string | null;
    username: string | null;
    profile_picture: string | null;
    email: string | null;
  } | null;
  display_email: string | null;
}

/** How many of the others stand under the password; the rest are in the list. */
export const BESIDE = 3;

const username = (e: IdentityEntry): string | null => (e.label?.username ? `@${e.label.username}` : null);

export const identityTitle = (e: IdentityEntry): string => e.label?.display_name || username(e) || e.label?.email || e.display_email || "Your identity";

/** The line under its name in the list: what tells two of the same name apart. */
export function identityLine(e: IdentityEntry): string {
  const title = identityTitle(e);
  const parts = [username(e), e.label?.email || e.display_email].filter((part): part is string => !!part && part !== title);
  return parts[0] ?? (username(e) ? "" : "No username");
}

/** Whether another identity here is called the same: then the line under its name is shown too. */
export const sharesTitle = (e: IdentityEntry, all: IdentityEntry[]): boolean => all.some((other) => other.key !== e.key && identityTitle(other) === identityTitle(e));

/** What its picture is drawn from. An identity from before labels has only its folder's name. */
export const identityId = (e: IdentityEntry): string => (e.label?.agent_pub_key ? `did:flowsta:${e.label.agent_pub_key}` : e.key);

/** When each was last unlocked here (ms), kept for this install. */
export type Used = Record<string, number>;
const USED = "vault-identities-used";

export function readUsed(): Used {
  try {
    const kept: unknown = JSON.parse(localStorage.getItem(USED) ?? "{}");
    return kept && typeof kept === "object" ? (kept as Used) : {};
  } catch {
    return {};
  }
}

export function noteUsed(key: string, now: number): void {
  try {
    localStorage.setItem(USED, JSON.stringify({ ...readUsed(), [key]: now }));
  } catch { /* no storage: they stand by name */ }
}

/** Last used first, then by name. */
export const inOrder = (list: IdentityEntry[], used: Used): IdentityEntry[] =>
  [...list].sort((a, b) => (used[b.key] ?? 0) - (used[a.key] ?? 0) || identityTitle(a).localeCompare(identityTitle(b)));

/** Those a few typed letters fit: a name, a username or an address. */
export function identitiesFound(list: IdentityEntry[], typed: string): IdentityEntry[] {
  const find = typed.trim().toLowerCase().replace(/^@/, "");
  return find ? list.filter((e) => [e.label?.display_name, e.label?.username, e.label?.email, e.display_email].some((text) => text?.toLowerCase().includes(find))) : list;
}
