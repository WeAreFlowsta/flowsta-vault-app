/**
 * What the Vault answers about the identity's devices, and the words the
 * Devices part of Settings says about them. The rules for what may be
 * claimed of another device are in ./device-rules.
 */
import { whenWords } from "./connections";
import { isOnline, isThisDevice, knownDevices, LONG_QUIET_DAYS, type SaidHolds } from "./device-rules";

export interface DeviceRow {
  install_id: string;
  name: string;
  platform: string;
  added_at: number;
  state:
    | "this_device"
    | "this_device_setting_up"
    | "up_to_date"
    | "setting_up"
    | "last_synced"
    | "not_seen_since"
    | "needs_update"
    | "removed";
  /** Removed, and the removal is not yet on the identity's public record. */
  removing?: boolean;
  /** The later of the device's own record time and when this Vault last heard it directly (ms). */
  at?: number;
  /** When the device last wrote its own record (ms). */
  record_at?: number;
  /** When this Vault last heard it directly this session (ms), if it has. */
  heard_at?: number;
  /** With `needs_update`: which side runs the older Vault ("this": this device). */
  needs_update_side?: "it" | "this";
  /** The two exchange records on the older network until the update. */
  syncing_on_older?: boolean;
  /** It was heard while locked and still syncing. */
  locked?: boolean;
}

/** What a device holds (devices_progress): its private records and the
 *  other devices' backups it should keep, with how much is still to come. */
export interface Holds {
  records: number;
  backups_wanted: number;
  backups_pending: number;
  setting_up: boolean;
}
/** Where this identity's records are (move_status): the line they are on,
 *  and what the move to the 0.7 line carried and when, once it has. */
export interface MoveStatus {
  moved: boolean;
  marker: {
    moved_at_ms: number;
    private_records: number;
    signatures: number;
    revocations: number;
    thumbnails: number;
    born?: boolean;
    restored?: boolean;
    web_era_carried?: boolean;
    web_era_signatures?: number;
  } | null;
  running: boolean;
  last_pass: {
    private_06: number;
    private_present: number;
    private_written: number;
    signatures_06: number;
    signatures_carried: number;
    error: string | null;
    skipped: string | null;
  } | null;
  line: "V06" | "V07";
}

/** One line while a move is running or stuck; nothing once it is done (the
 *  move is an event: the Activity page carries it, with the counts). */
export function moveNote(m: MoveStatus | null): string {
  if (!m) return "";
  // An identity created on 1.7.0 or later was never anywhere else, and one
  // restored or added on this version had nothing here to move: nothing to say.
  if (m.marker?.born || m.marker?.restored) return "";
  if (m.moved) return "";
  if (
    m.running ||
    (m.last_pass && !m.last_pass.error && !m.last_pass.skipped)
  ) {
    const p = m.last_pass;
    const done = p ? p.private_present + p.private_written : 0;
    return p && p.private_06 > 0
      ? `Syncing your Vault to the new network: ${Math.min(done, p.private_06).toLocaleString()} of ${p.private_06.toLocaleString()} records so far. Nothing to do.`
      : "Syncing your Vault to the new network. Nothing to do.";
  }
  if (m.last_pass?.error)
    return "Your Vault has not synced to the new network yet. It tries again every minute, nothing to do.";
  return "";
}

export interface DevicesProgress {
  setting_up: boolean;
  mine: Holds;
  siblings: { install_id: string; holds: Holds; at: number }[];
  /** Backups this device is still getting, by the device that holds them. */
  fetching?: { install_id: string; backups: number; bytes: number }[];
  /** Seconds since this Vault first asked for its other devices this session. */
  session_secs?: number | null;
}

export function sizeText(bytes: number): string {
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
  if (bytes >= 1e6) return `${Math.round(bytes / 1e6)} MB`;
  return `${Math.max(1, Math.round(bytes / 1e3))} KB`;
}

/** What this device is still getting from the others, in plain words:
 *  "Getting 1 backup from Erics-MacBook-Air (58 KB)". Empty when nothing is. */
export function gettingText(
  fetching: DevicesProgress["fetching"],
  names: Record<string, string>,
): string {
  const parts = (fetching ?? [])
    .filter((f) => f.backups > 0)
    .map(
      (f) =>
        `${f.backups.toLocaleString()} backup${f.backups === 1 ? "" : "s"} from ${names[f.install_id] || "another device"} (${sizeText(f.bytes)})`,
    );
  if (parts.length === 0) return "";
  const list =
    parts.length === 1
      ? parts[0]
      : `${parts.slice(0, -1).join(", ")} and ${parts[parts.length - 1]}`;
  return `Getting ${list}`;
}

export const PLATFORM_NAMES: Record<string, string> = { windows: "Windows", macos: "Mac", linux: "Linux" };

/** One device as Settings shows it: its mark, and what else there is to know. */
export interface DeviceSaid {
  mark: "ok" | "wait" | "warn" | "off";
  says: string;
  more: string | null;
}

/**
 * One mark for each device. "In sync" is said only of one that is on now and
 * told this device it holds the same; anything else about it is a line of
 * its own.
 */
export function deviceSaid(d: DeviceRow, said: SaidHolds[], mine: number, now: number): DeviceSaid {
  if (isThisDevice(d)) return d.state === "this_device_setting_up" ? { mark: "wait", says: "Setting up", more: "Getting your private data from your other devices" } : { mark: "ok", says: "Open now", more: "You are using it now" };
  const known = knownDevices([d], said)[0];
  if (known.removed) return { mark: "off", says: known.removed === "removing" ? "Removing" : "Removed", more: null };
  if (known.needsUpdate) return { mark: "warn", says: "Needs an update", more: `${known.needsUpdate === "it" ? "Update Flowsta Vault there" : "Update Flowsta Vault on this device"}, and the two sync again${known.syncingOnOlder ? ". Until then they sync the older way" : ""}` };
  const on = isOnline(known, now);
  const records = (n: number) => `${n.toLocaleString()} ${n === 1 ? "record" : "records"}`;
  if (known.settingUp) {
    const far = known.holds !== null && known.holds < mine ? `${known.holds.toLocaleString()} of ${records(mine)}` : null;
    return { mark: "wait", says: "Setting up", more: on ? far : "Open Flowsta Vault there to finish" };
  }
  const apart = known.holds === null ? 0 : mine - known.holds;
  if (on) {
    const locked = known.locked ? "Its Vault is locked" : null;
    if (known.holds === null) return { mark: "ok", says: "On now", more: locked };
    if (apart === 0) return { mark: "ok", says: "In sync", more: locked };
    return { mark: "wait", says: "Syncing", more: apart > 0 ? `Getting ${records(apart)} from this device` : `This device is getting ${records(-apart)} from it` };
  }
  const last = known.heardAt ?? known.recordAt;
  const quiet = last > 0 && now - last >= LONG_QUIET_DAYS * 86_400_000;
  const says = last > 0 ? `Last seen ${whenWords(last, now).replace(/^on /, "")}` : "Not seen yet";
  return { mark: "off", says, more: apart > 0 ? "It does not have the newest yet" : apart < 0 ? "It has something this device does not have yet" : quiet ? "No longer have it? Remove it" : null };
}

/** This device showed the code, and the other one was to type it. */
export function codeHereError(e: unknown): string {
  const msg = String(e);
  if (/holds a different identity/i.test(msg)) return "That device has another identity. Use one that has this one.";
  if (msg.includes("pair_timeout")) return "The code ran out before it was used. Get a new one.";
  if (msg.includes("api_unreachable")) return "Couldn't reach Flowsta. Check your connection, or use your 24 words.";
  return "That didn't work. Get a new code and try again.";
}

export function claimError(e: unknown): string {
  const msg = String(e);
  if (msg.includes("invalid_code"))
    return "That doesn't look like a code. It has three groups of four letters.";
  if (
    msg.includes("code_not_found") ||
    msg.includes("already_claimed") ||
    msg.includes("pair_timeout")
  )
    return "That code wasn't found. Get a new one on the new device.";
  if (msg.includes("code_mismatch") || msg.includes("pair_closed"))
    return "That code didn't match. Get a new one on the new device.";
  if (msg.includes("update_that_vault_first"))
    return "That device has an older Flowsta Vault. Update Flowsta Vault there first, then add it again.";
  if (msg.includes("needs_phrase_once"))
    return "Enter your 24 words once, then add the device.";
  if (msg.includes("api_unreachable"))
    return "Couldn't reach Flowsta. Check your connection, or use your 24 words on the new device.";
  return "That didn't work. Get a new code on the new device.";
}

/** How the account sees this device (device_standing). */
export interface Standing {
  device: "unknown" | "registered" | "needs_confirming";
  enrollment: "none" | "waiting" | "in_force" | null;
  /** False: a team counts nothing this device signs until the 24 words are typed on it, or another device approves it. */
  for_teams?: boolean;
}

/** What this device still has to be confirmed for, if anything. */
export function confirmFor(standing: Standing): "account" | "teams" | null {
  if (standing.device === "needs_confirming") return "account";
  // With no words entered for the account yet, the page asks for them already.
  return standing.device === "registered" && standing.enrollment !== "none" && standing.for_teams === false ? "teams" : null;
}

/** The device that typed a code, before it is added. */
export interface NewDevice {
  name: string;
  platform: string;
  install_id: string;
}

export const platformName = (platform: string): string => PLATFORM_NAMES[platform] || platform;

/** How far a device being set up is with what the apps saved, or null when nothing is known of it. */
export function savesSaid(holds: Holds | undefined): { says: string; part: number } | null {
  if (!holds || holds.backups_wanted <= 0) return null;
  const has = Math.max(0, holds.backups_wanted - holds.backups_pending);
  return { says: `${sizeText(has)} of ${sizeText(holds.backups_wanted)} of what your apps saved`, part: Math.min(1, has / holds.backups_wanted) };
}

/** The devices the heading counts: one that was removed is still listed, not counted. */
export function devicesCounted(list: DeviceRow[]): string {
  const count = list.filter((d) => d.state !== "removed").length;
  return `${count.toLocaleString()} ${count === 1 ? "device" : "devices"}`;
}

/** Why a device was not removed. */
export const removeError = (e: unknown): string => (String(e).includes("api_unreachable") ? "Flowsta could not be reached. Removing a device needs a connection." : "That device could not be removed. Try again.");

/** A code as it is shown: twelve letters. */
export const codeWhole = (code: string): boolean => code.replace(/[^a-zA-Z]/g, "").length === 12;

/** Why these words cannot be used, or null. */
export const wordsProblem = (words: string): string | null => (words.trim().split(/\s+/).filter(Boolean).length === 24 ? null : "It takes all 24 words.");

/** What the Vault answered to the words. */
export function wordsError(e: unknown): string {
  const text = String(e).replace(/^Error:\s*/, "");
  if (/different identity/i.test(text)) return "Those words belong to another identity.";
  if (/invalid recovery phrase/i.test(text)) return "One of the words is not right. Check them, and their order.";
  if (/reach flowsta|api_unreachable/i.test(text)) return "Flowsta could not be reached. Check your connection and try again.";
  return "That did not work. Try again in a moment.";
}
