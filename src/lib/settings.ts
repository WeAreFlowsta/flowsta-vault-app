/**
 * What Settings says: the lines under its rows, and when a form can be sent.
 * Rules only, no drawing.
 */
import { passwordProblem as newPasswordProblem } from "./setup";
import { whenWords } from "./connections";
import { isValidEmail, normalizeEmail } from "./email";
import { checkVaultPassword } from "./password-strength";

export const AUTO_LOCK = [
  { value: "5", label: "After 5 minutes" },
  { value: "15", label: "After 15 minutes" },
  { value: "30", label: "After 30 minutes" },
  { value: "60", label: "After 1 hour" },
  { value: "0", label: "Never" },
];

export interface KnockingSite {
  origin: string;
  /** Unix seconds. */
  last_request: number;
  request_count: number;
  trusted: boolean;
  /** The person signed in to it: it learned who they are, with their yes. */
  has_authenticated: boolean;
}

/** Sites that asked and were never told who this person is. Flowsta's own pages and this device's own programs never count. */
export function knocked({ origin, trusted, has_authenticated }: Pick<KnockingSite, "origin" | "trusted" | "has_authenticated">): boolean {
  if (trusted || has_authenticated) return false;
  try {
    const host = new URL(origin).hostname;
    return !(host === "localhost" || host === "127.0.0.1" || host === "[::1]" || host === "flowsta.com" || host.endsWith(".flowsta.com"));
  } catch {
    return false;
  }
}

/** "Asked once · December 20", "Asked 3 times · last on December 24". */
export function knockLine(site: KnockingSite, now: number): string {
  const when = whenWords(site.last_request * 1000, now);
  if (site.request_count <= 1) return `Asked once · ${when.replace(/^on /, "")}`;
  return `Asked ${site.request_count.toLocaleString()} times · last ${when}`;
}

/** The line of the row the sites are in, closed. */
export const knocksLine = (count: number): string => (count === 0 ? "None so far" : `${count.toLocaleString()}, and none learned who you are`);

/** Why this address cannot be sent a link, or null. */
export function emailProblem(next: string, now: string): string | null {
  if (!isValidEmail(next)) return "Check the email address.";
  if (normalizeEmail(next) === normalizeEmail(now)) return "That is your email already.";
  return null;
}

/** Why the password cannot be changed to this, or null. */
export function passwordProblem(now: string, next: string): string | null {
  if (!now) return "Type the password you use now.";
  const check = checkVaultPassword(next);
  if (next.length < 10) return "The new one needs at least 10 characters.";
  if (!check.valid) return newPasswordProblem(next);
  if (next === now) return "The new one is the same as the old one.";
  return null;
}

/** What the Vault answered, in the person's words; its own words when they are not known here. */
export function settingsError(why: unknown): string {
  const text = String(why).replace(/^Error:\s*/, "");
  if (/password is incorrect|wrong password|invalid password/i.test(text)) return "That is not the password you use now.";
  if (/api_unreachable|failed to reach flowsta|error sending request|timed out/i.test(text)) return "Flowsta could not be reached. Check your connection and try again.";
  if (/email_taken|already (in use|registered)/i.test(text)) return "That address is used by another identity.";
  if (/too_many|too many|rate_limited/i.test(text)) return "That was tried too often. Wait a while and try again.";
  if (/^sign-in for the email change failed/i.test(text)) return "Flowsta did not let this Vault sign in for the change. Try again in a moment.";
  // A code, a status number or the system's own error is never shown.
  return /[a-z]_[a-z]|[[(]\d{3}[\])]|os error|^[a-z]+$/.test(text) ? "That did not work. Try again in a moment." : text;
}

/** What the Vault knows of its own updates (update_status). */
export interface Updates {
  auto: boolean;
  version: string;
  ready: { version: string } | null;
  notice: string | null;
  can_update: boolean;
}

/**
 * The line under the version. Nothing says "up to date": the Vault knows
 * what it has found, not that there is nothing newer.
 */
export function versionSaid(u: Updates | null): string | null {
  if (!u) return null;
  if (u.ready) return `${u.ready.version} is ready. Restart the Vault to have it`;
  if (u.notice) return u.notice;
  if (!u.can_update) return "This copy does not update itself";
  return u.auto ? "Updates by itself" : "Does not update by itself";
}

/** Set for the unlock screen when Settings could not take everything off this device: whose it was. */
export const REMOVE_FAILED = "vault-remove-failed";
export const notAllRemoved = (whose: string): string => `Some of ${whose} could not be removed from this device. Restart your device and look again.`;

/** Why the Vault did not open. */
export function unlockError(why: unknown): string {
  const text = String(why);
  if (/wrong password|incorrect/i.test(text)) return "That is not the password. Try again.";
  // The screen says it above the password by then.
  if (text.includes("device_removed")) return "";
  if (/file is damaged/i.test(text)) return "Your password is right, but the Vault’s file on this device is damaged. Choose Forgot your password? to set it up again.";
  return "Your Vault could not be opened. Close it, open it again and try once more.";
}
