/**
 * The activity feed shown on Home (latest few) and the Activity page
 * (everything). Five sources merge into one list, newest first:
 *   - the Vault's own log (activity.json via `get_activity`): sign-ins,
 *     email grants, remembered sites, unlinks, email/password changes,
 *     identity setup;
 *   - files signed (the signing network, via the shared signatures store);
 *   - agreements (`agreements_activity`: their own signed records);
 *   - backups (per-app stats, latest per app);
 *   - linked apps (their link time).
 * All but the first keep their own records, so they are derived here
 * rather than logged twice.
 */

import { OPEN_AGREEMENT } from "./agreements";
import { isFlowsta, OPEN_CONNECTION } from "./connections";
import { OPEN_CREATION } from "./creations";
import { VAULT_ROW } from "./linked-apps";
import { OPEN_SAVED } from "./your-data";
import { dayOfYear, localDay, shortDay } from "./dates";

export interface ActivityLogEntry {
  at: number; // unix seconds
  kind: string;
  label: string;
  detail?: string | null;
  origin?: string | null;
  app_name?: string | null;
  /** The device it happened on, when it was another of yours. */
  device?: string | null;
}

/** True when this identity was restored from its phrase within `withinSecs`
 *  (default 30 min). A restored vault's own records come back from the
 *  network over the first gossip rounds, so "0 signatures" right after a
 *  restore means "still syncing", not "none". */
export function recentlyRestored(
  log: ActivityLogEntry[],
  withinSecs = 30 * 60,
  nowSecs = Math.floor(Date.now() / 1000),
): boolean {
  return log.some((e) => e.kind === "identity_restored" && nowSecs - e.at <= withinSecs);
}

export interface BackupRecordSummary {
  counts_by_entry_type: Record<string, number>;
  total_records: number;
}

export interface BackupStatsLike {
  apps: { client_id?: string; app_name: string; last_backup_at: number; latest_summary?: BackupRecordSummary | null; from_device?: string }[];
}

export interface LinkedAppLike {
  app_name: string;
  linked_at: number;
  client_id?: string | null;
  /** The row in Connections it is under, when that is not its own name. */
  row?: string;
}

/** One line of `agreements_activity`: who did what to which agreement. */
export interface AgreementActivity {
  key: string;
  title: string;
  /** "made", "sign", "decline", "withdraw", "end" or "review". */
  kind: string;
  who: string;
  who_name: string | null;
  mine: boolean;
  at: number; // unix milliseconds
  /** The signature that brought it into force. */
  in_force: boolean;
  /** Who the person signed for, as the agreement says it. */
  signed_for?: string | null;
}

/** The three kinds a person can ask for: signed, sign-ins and devices, apps. */
export type Kind = "signed" | "in" | "apps";
export type FeedIcon = "creation" | "agreement" | "signin" | "device" | "key" | "email" | "person" | "app" | "saved";

/** Where a press on the line goes. */
export type Goes =
  | { to: "agreement"; key: string }
  | { to: "creation"; hash: string }
  | { to: "app"; name: string }
  | { to: "site"; name: string }
  | { to: "saved"; client_id: string }
  | { to: "devices" }
  | { to: "data" };

export interface FeedItem {
  key: string;
  kind: Kind;
  icon: FeedIcon;
  /** Unix seconds. */
  timestamp: number;
  /** The line itself: what happened, in a sentence. */
  says: string;
  /** Under it, with the device it happened on when it was another one. */
  detail: string | null;
  goes: Goes | null;
}

/** "12 polls and 38 votes" or null if nothing to show. */
export function formatSummary(s: BackupRecordSummary | null | undefined): string | null {
  if (!s || s.total_records === 0) return null;
  const parts = Object.entries(s.counts_by_entry_type)
    .filter(([, n]) => n > 0)
    .map(([t, n]) => {
      const lower = t.toLowerCase();
      const plural = n === 1 ? lower : `${lower}s`;
      return `${n} ${plural}`;
    });
  return parts.length > 1 ? `${parts.slice(0, -1).join(", ")} and ${parts[parts.length - 1]}` : (parts[0] ?? null);
}

export function timeAgo(unixSecs: number): string {
  const now = Math.floor(Date.now() / 1000);
  const diff = now - unixSecs;
  if (diff < 60) return "just now";
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  if (diff < 604800) return `${Math.floor(diff / 86400)}d ago`;
  return shortDay(unixSecs * 1000);
}

export function timeOfDay(unixSecs: number): string {
  return new Date(unixSecs * 1000).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
}

/** An address as a person reads it. */
const host = (origin: string) => origin.replace(/^https?:\/\//, "");
const EMAIL_WENT = "It got your email address";

/**
 * The website a sign-in was for. Flowsta's own page signs in for many
 * others: then the address is Flowsta's, and the name is the website's.
 */
function siteOf(e: ActivityLogEntry): Goes | null {
  const named = e.label.startsWith("Signed in to ") ? e.label.slice(13) : e.app_name;
  if (e.origin && !(isFlowsta(e.origin) && named && !named.toLowerCase().includes("flowsta"))) return { to: "site", name: host(e.origin) };
  return named ? { to: "site", name: named } : null;
}

/**
 * How each kind the Vault's own log keeps is said here. A kind that is not
 * listed is shown in the words it was written with.
 */
const LOG: Record<string, (e: ActivityLogEntry) => Partial<FeedItem>> = {
  sign_in: (e) => ({
    icon: "signin",
    // "Signed in to Openboard": named as the page that asked named it.
    says: `You signed in to ${e.label.startsWith("Signed in to ") ? e.label.slice(13) : (e.app_name ?? "a website")}`,
    detail: e.detail?.startsWith("Remembered") ? "Without asking, as you chose" : e.detail ? EMAIL_WENT : null,
    goes: siteOf(e),
  }),
  relay_approved: (e) => ({
    icon: "device",
    says: "You approved a sign-in on another device",
    detail: [e.app_name, e.detail ? EMAIL_WENT.toLowerCase() : null].filter(Boolean).join(", ") || null,
    goes: e.app_name ? { to: "site", name: e.app_name } : null,
  }),
  site_remembered: (e) => ({ icon: "signin", says: `You chose to sign in to ${host(e.origin ?? "")} without being asked`, detail: null, goes: { to: "site", name: host(e.origin ?? "") } }),
  site_forgotten: (e) => ({ icon: "signin", says: `Signing in to ${host(e.origin ?? "")} asks you again`, detail: null }),
  email_shared: (e) => ({ kind: "apps", icon: "email", says: `You shared your email address with ${e.app_name ?? "an app"}`, detail: null, goes: e.app_name ? { to: "app", name: e.app_name } : null }),
  email_unshared: (e) => ({ kind: "apps", icon: "email", says: `You stopped sharing your email address with ${e.app_name ?? "an app"}`, detail: null }),
  app_unlinked: (e) => ({ kind: "apps", icon: "app", says: e.label.endsWith("disconnected itself") ? e.label : `You disconnected ${e.app_name ?? "an app"}`, detail: null }),
  program_removed: (e) => ({ kind: "apps", icon: "app", says: `You removed ${e.app_name ?? "a program"}`, detail: null }),
  program_paused: (e) => ({ kind: "apps", icon: "app", says: `You paused ${e.app_name ?? "a program"}`, detail: null, goes: { to: "app", name: VAULT_ROW } }),
  program_resumed: (e) => ({ kind: "apps", icon: "app", says: `You let ${e.app_name ?? "a program"} ask again`, detail: null, goes: { to: "app", name: VAULT_ROW } }),
  program_ended: (e) => ({ kind: "apps", icon: "app", says: `${e.app_name ?? "A program"} is no longer connected`, detail: "It was not used for 90 days" }),
  email_changed: () => ({ icon: "email", says: "You changed your email address" }),
  email_added: () => ({ icon: "email", says: "You added your email address on this device", detail: null }),
  password_changed: () => ({ icon: "key", says: "You changed your password" }),
  identity_created: () => ({ icon: "key", says: "You made your identity on this device" }),
  identity_restored: () => ({ icon: "key", says: "You brought your identity back on this device" }),
  identity_switched: (e) => ({ icon: "person", says: e.label.replace(/^Switched/, "You switched"), detail: null }),
  contact_enabled: () => ({ icon: "email", says: "You turned on messages from your public profile" }),
  agreement_days_on: () => ({ icon: "agreement", says: "Your public profile shows when you signed agreements" }),
  agreement_days_off: () => ({ icon: "agreement", says: "Your public profile no longer shows when you signed agreements" }),
  contact_disabled: () => ({ icon: "email", says: "You turned off messages from your public profile" }),
  device_joined: () => ({ icon: "device", says: "You added this device", goes: { to: "devices" } }),
  device_added: (e) => ({ icon: "device", says: "You added a device", detail: e.label.replace(/^Added /, "").replace(/ as one of your devices$/, ""), goes: { to: "devices" } }),
  device_added_elsewhere: (e) => ({ icon: "device", says: e.label, detail: e.detail ?? null, goes: { to: "devices" } }),
  device_removed: (e) => ({ icon: "device", says: "You removed a device", detail: e.label.replace(/^Removed /, "").replace(/ from your devices$/, ""), goes: { to: "devices" } }),
  device_own_key: () => ({ icon: "device", goes: { to: "devices" } }),
  exported: () => ({ icon: "saved", says: "You exported everything", goes: { to: "data" } }),
  exported_part: () => ({ icon: "saved", says: "You exported what could be read", goes: { to: "data" } }),
};

/** A device is named the way it would be said: "On Office desktop". */
const onDevice = (detail: string | null, device: string | null | undefined, says: string): [string, string | null] =>
  device
    ? [says.replace(/ on this device$/, ""), [detail, detail ? `on ${device}` : `On ${device}`].filter(Boolean).join(" · ")]
    : [says, detail];

/** Two devices write one thing down within this long of each other, in seconds. */
const ONE_EVENT = 600;

/**
 * One thing can be written down by each device that saw it. The device that
 * did it says it; that a device was added is also said by the ones that
 * found out, since that line asks "Not you?", and then theirs is shown.
 */
function toldTwice(e: ActivityLogEntry, log: ActivityLogEntry[]): boolean {
  if (e.kind === "app_unlinked_elsewhere" || e.kind === "device_removed_elsewhere") return true;
  if (!e.device) return false;
  // This device wrote down that it was added; the one that added it did too.
  if (e.kind === "device_added" && log.some((other) => !other.device && other.kind === "device_joined" && Math.abs(other.at - e.at) < ONE_EVENT)) return true;
  if (["device_added_elsewhere", "device_joined", "device_own_key"].includes(e.kind)) return true;
  return e.kind === "device_added" && log.some((other) => !other.device && other.kind === "device_added_elsewhere" && e.label.includes(other.label.replace(/ was added to your identity$/, "")));
}

const AGREED: Record<string, [string, string]> = {
  made: ["You sent", "sent you"],
  sign: ["You signed", "signed"],
  decline: ["You declined", "declined"],
  withdraw: ["You withdrew", "withdrew"],
  end: ["You ended", "ended"],
  review: ["You looked again at", "looked again at"],
};

/** Sending and signing are one press for the person who does both: said once. */
const SAME_PRESS = 60_000;

function agreementItems(lines: AgreementActivity[]): FeedItem[] {
  return lines
    .filter((one) => AGREED[one.kind] && !(one.kind === "made" && lines.some((other) => other.key === one.key && other.kind === "sign" && other.who === one.who && Math.abs(other.at - one.at) < SAME_PRESS)))
    .map((one) => {
      const title = `“${one.title}”`;
      const who = one.who_name ?? "Someone";
      const says = one.in_force && !one.mine ? `${title} is in force` : one.mine ? `${AGREED[one.kind][0]} ${title}` : `${who} ${AGREED[one.kind][1]} ${title}`;
      return {
        key: `g${one.key}-${one.kind}-${one.who}-${one.at}`,
        kind: "signed" as const,
        icon: "agreement" as const,
        timestamp: Math.floor(one.at / 1000),
        says,
        detail: one.in_force ? (one.mine ? "It is in force" : `${who} signed`) : one.mine && one.signed_for && !one.signed_for.includes(":") ? `For ${one.signed_for}` : null,
        goes: { to: "agreement" as const, key: one.key },
      };
    });
}

export function buildFeed(input: {
  log: ActivityLogEntry[];
  sigs: any[];
  sigsLoaded: boolean;
  stats: BackupStatsLike | null | undefined;
  linkedApps: LinkedAppLike[];
  agreements?: AgreementActivity[];
}): FeedItem[] {
  const items: FeedItem[] = [];
  input.log.forEach((e, i) => {
    if (!(e.at > 0)) return;
    const said = { kind: "in" as Kind, icon: "key" as FeedIcon, says: e.label, detail: e.detail ?? null, goes: null, ...LOG[e.kind]?.(e) };
    if (toldTwice(e, input.log)) return;
    // An email address shared with a sign-in has a line of its own.
    if (said.detail === EMAIL_WENT && input.log.some((other) => other.kind === "email_shared" && !!e.app_name && other.app_name === e.app_name && Math.abs(other.at - e.at) < 60)) said.detail = null;
    const [says, detail] = onDevice(said.detail, e.device, said.says);
    items.push({ ...said, key: `a${e.at}-${i}`, timestamp: e.at, says, detail });
  });
  // Only once the signatures have settled: before that the list would show
  // a part of them as if it were all.
  if (input.sigsLoaded) {
    input.sigs.forEach((sig: any, i: number) => {
      if (typeof sig.signed_at !== "number" || sig.signed_at <= 0) return;
      const name = sig.fileName || (typeof sig.file_hash === "string" && sig.file_hash.length >= 8 ? `${sig.file_hash.slice(0, 8)}…` : null);
      items.push({
        key: `s${sig.action_hash ?? i}`,
        kind: "signed",
        icon: "creation",
        // The signing records count in milliseconds, the rest in seconds.
        timestamp: Math.floor(sig.signed_at / 1000),
        says: name ? `You signed “${name}”` : "You signed a file",
        detail: null,
        goes: sig.action_hash ? { to: "creation", hash: sig.action_hash } : null,
      });
    });
  }
  items.push(...agreementItems(input.agreements ?? []));
  for (const app of input.stats?.apps ?? []) {
    // Copies kept of other devices' saves are not this device's doing, and
    // the copy of a moved account is no app's.
    if (app.last_backup_at > 0 && !app.from_device && app.client_id !== "flowsta") {
      items.push({
        key: `b${app.client_id ?? app.app_name}`,
        kind: "apps",
        icon: "saved",
        timestamp: app.last_backup_at,
        says: `${app.app_name} saved its data here`,
        detail: formatSummary(app.latest_summary),
        goes: app.client_id ? { to: "saved", client_id: app.client_id } : { to: "data" },
      });
    }
  }
  input.linkedApps.forEach((app, i) => {
    if (app.linked_at > 0) items.push({ key: `l${i}`, kind: "apps", icon: "app", timestamp: app.linked_at, says: `You connected ${app.app_name}`, detail: null, goes: { to: "app", name: app.row ?? app.app_name } });
  });
  items.sort((a, b) => b.timestamp - a.timestamp);
  return items;
}

/** Leaves word for the page a line leads to, and says which page that is. */
export function goTo(goes: Goes): string {
  const [key, value, path] =
    goes.to === "agreement"
      ? [OPEN_AGREEMENT, goes.key, "/agreements/"]
      : goes.to === "creation"
        ? [OPEN_CREATION, goes.hash, "/sign-it/"]
        : goes.to === "saved"
          ? [OPEN_SAVED, goes.client_id, "/your-data/"]
          : goes.to === "devices"
            ? ["settings-tab", "devices", "/settings/"]
            : goes.to === "data"
              ? ["", "", "/your-data/"]
              : [OPEN_CONNECTION, `${goes.to}:${goes.name}`, "/identities/"];
  try {
    if (key) sessionStorage.setItem(key, value);
  } catch { /* no storage: the page opens at its start */ }
  return path;
}

/** The lines asked for: of one kind, and with what was typed in them. */
export function pick(items: FeedItem[], kind: Kind | null, words: string): FeedItem[] {
  const wanted = words.trim().toLowerCase();
  return items.filter((item) => (!kind || item.kind === kind) && (!wanted || `${item.says} ${item.detail ?? ""} ${dayWords(item.timestamp)}`.toLowerCase().includes(wanted)));
}

export const dayWords = (unixSecs: number) => localDay(unixSecs * 1000);

/** Today, yesterday, the rest of this month, then a part for each month. */
export function groups(items: FeedItem[], now = Date.now()): { title: string; items: (FeedItem & { when: string })[] }[] {
  const today = new Date(now);
  const start = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const out: { title: string; items: (FeedItem & { when: string })[] }[] = [];
  for (const item of items) {
    const at = new Date(item.timestamp * 1000);
    const days = Math.round((start(today) - start(at)) / 86_400_000);
    const sameYear = at.getFullYear() === today.getFullYear();
    const month = at.toLocaleDateString("en-US", { month: "long" });
    const title = days <= 0 ? "Today" : days === 1 ? "Yesterday" : sameYear && at.getMonth() === today.getMonth() ? `Earlier in ${month}` : sameYear ? month : `${month} ${at.getFullYear()}`;
    const when = days <= 1 ? timeOfDay(item.timestamp) : dayOfYear(at.getTime());
    const last = out[out.length - 1];
    if (last?.title === title) last.items.push({ ...item, when });
    else out.push({ title, items: [{ ...item, when }] });
  }
  return out;
}
