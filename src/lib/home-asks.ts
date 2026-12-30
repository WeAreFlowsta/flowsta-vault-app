/** What Home's band asks for, where the username will stand; and what Home asks after an identity came back. */
import { asksForEmail, type Card } from "~/lib/device-rules";

export interface HomeAskFacts {
  deviceHosted: boolean;
  username: string | null;
  /** The person is changing their username. */
  editing: boolean;
  email: string | null;
  /** An address a link went to, and that link is not opened yet. */
  pendingEmail: string | null;
  /** Flowsta said the address is not confirmed (or refused a username for it). */
  unconfirmed: boolean;
  joined: boolean;
  settingUp: boolean;
  known: boolean;
}

/**
 * - `email`: "add" while none is held, "waiting" once a link is on its way.
 *   Under a username it is asked for as well: apps can be given it.
 * - `then`: what stands there besides. The email comes first: a username
 *   needs one that is confirmed.
 */
export function homeAsks(f: HomeAskFacts): { email: "add" | "waiting" | null; then: "nothing" | "confirm" | "name" } {
  if (f.editing) return { email: null, then: "name" };
  const email = f.deviceHosted && asksForEmail({ webEmail: f.email, joined: f.joined, settingUp: f.settingUp, known: f.known }) ? (f.pendingEmail ? "waiting" : "add") : null;
  if (f.username || email) return { email, then: "nothing" };
  return { email, then: f.deviceHosted && f.unconfirmed && f.email ? "confirm" : "name" };
}

/**
 * Whether an export is asked about now, after the identity came back on
 * this device. The question about the other device comes first; with one,
 * the data comes from there and nothing is asked.
 */
export const asksForExport = (f: { pending: boolean; known: boolean; card: Card }): boolean => f.pending && f.known && f.card?.kind !== "ask";
