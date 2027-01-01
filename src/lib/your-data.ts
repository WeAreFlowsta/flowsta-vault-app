/**
 * What Your Data says: where the data is kept, when it was last exported,
 * what the apps saved here, and how an import ended. Rules only, no drawing.
 */
import type { BackupRecordSummary } from "./activity";
import { formatSummary } from "./activity";
import { whenWords } from "./connections";
import { sizeOf } from "./creations";

/** Set by another page: open what this app (its client id) saved. */
export const OPEN_SAVED = "vault.data.open";

export interface BackupAppSummary {
  client_id: string;
  app_name: string;
  backup_count: number;
  total_size: number;
  last_backup_at: number;
  /** The app saves object by object, with a list of them: one backup, not a pile. */
  has_manifest?: boolean;
  conversation_count?: number;
  latest_summary?: BackupRecordSummary | null;
  /** Set on a copy kept of what was saved on another of the person's devices (its install id). */
  from_device?: string;
}

export interface BackupMeta {
  client_id: string;
  app_name: string;
  label: string | null;
  created_at: number;
  data_size: number;
  content_type: string;
  summary?: BackupRecordSummary | null;
}

export interface ImportResult {
  sealed_restored: number;
  sealed_skipped: number;
  backups_restored: number;
  backups_skipped: number;
  backups_failed: number;
  backups_unsupported: number;
  first_failure: string | null;
  /** What happened to the account email the file carried. */
  email_status?: "absent" | "already_set" | "restored" | "mismatch" | "unreachable";
}

/** `your-data-progress`, as the Vault sends it while it exports or imports. */
export interface Progress {
  op: "export" | "import";
  stage: string;
  current: number | null;
  total: number | null;
  /** This stage can be cut short (the wait for signatures). */
  can_skip: boolean;
}

export interface Said {
  tone: "ok" | "info" | "warn" | "bad";
  title: string;
  more?: string;
}

const count = (n: number, one: string, many = `${one}s`) => `${n.toLocaleString()} ${n === 1 ? one : many}`;

/**
 * How many devices hold all of it, this one among them. One that is still
 * setting up does not yet, and one that was removed no longer does.
 */
export const holding = (devices: { state: string }[]): number =>
  Math.max(1, devices.filter((d) => !["removed", "setting_up", "this_device", "this_device_setting_up"].includes(d.state)).length + 1);

/** "all": every device has the newest. "behind": one or more may not. "arriving": this one is still being filled. */
export type AllHaveIt = "all" | "behind" | "arriving";

/** A person may erase a device going by this, so only what is known to be there counts as there. */
export function allHaveIt(devices: { state: string }[]): AllHaveIt {
  if (devices.some((d) => d.state === "this_device_setting_up")) return "arriving";
  return devices.every((d) => ["this_device", "up_to_date", "removed", "setting_up"].includes(d.state)) ? "all" : "behind";
}

/** The band: where the data is kept. `devices` counts this one; null while it is not known. */
export function keptWords(devices: number | null, all: AllHaveIt | null = "all"): { title: string; says: string } {
  if (all === "arriving" && devices !== 1) return { title: "Still arriving on this device", says: "It comes from your other devices. Keep one of them on, with its Vault open, until it is all here." };
  if (devices && devices > 1 && all !== "all") return { title: `Kept on your ${devices} devices`, says: "Not all of them have the newest yet. Locked with your keys: nobody else can open it, Flowsta included." };
  if (devices === null) return { title: "Kept on your devices", says: "Locked with your keys. Nobody else can open it, Flowsta included." };
  if (devices > 1) return { title: `Kept on your ${devices} devices`, says: "Each has the same data, locked with your keys. Nobody else can open it, Flowsta included." };
  return { title: "Kept only on this device", says: "If you lose it, your 24 words bring back your identity, but not all of this. Export it, or add a second device." };
}

/** Unix seconds; `now` in milliseconds. */
export function lastExported(at: number | null, now: number): string {
  if (!at) return "Never exported";
  return `Last exported ${whenWords(at * 1000, now)}`;
}

/** "Openboard", "Openboard and Recipe Box", "Openboard, Recipe Box and 3 more". */
export function namesInLine(names: string[]): string {
  if (names.length > 3) return `${names.slice(0, 2).join(", ")} and ${names.length - 2} more`;
  return names.length < 2 ? (names[0] ?? "") : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

export interface AppRow {
  key: string;
  client_id: string;
  name: string;
  line: string;
  /** The other device this is a copy from: opened to say so, deleted there. */
  from: string | null;
  /** The account as it arrived when it moved into this Vault. */
  moved: boolean;
}

/** The Vault's own copy of a moved account is kept beside the apps' saves, under this name. */
export const MOVED = "flowsta";

/** What each app saved here, a row an app; copies from other devices are rows of their own. */
export function savedRows(apps: BackupAppSummary[], devices: Record<string, string>, now: number): AppRow[] {
  return apps.map((app) => {
    const day = whenWords(app.last_backup_at * 1000, now);
    const from = app.from_device ? devices[app.from_device] || "another device" : null;
    const moved = app.client_id === MOVED;
    const what = app.has_manifest ? count(app.conversation_count ?? 0, "conversation") : formatSummary(app.latest_summary);
    return {
      key: `${app.client_id}:${app.from_device ?? "here"}`,
      client_id: app.client_id,
      name: moved ? "Your account, as it arrived" : app.app_name,
      line: from ? `Made on ${from} · saved ${day}` : moved ? `From flowsta.com, ${day}` : `${what ?? count(app.backup_count, "save")} · saved ${day}`,
      from,
      moved,
    };
  });
}

/** What one save is called: a kept object by what it is, anything else by its day. */
export function saveWords(save: BackupMeta, now: number): { title: string; line: string } {
  const at = new Date(save.created_at * 1000);
  const time = at.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
  const day = whenWords(at.getTime(), now).replace(/^on /, "");
  const when = `${day.charAt(0).toUpperCase()}${day.slice(1)}, ${time}`;
  const size = sizeOf(save.data_size);
  const part = save.label?.match(/^conv-[0-9a-f]+?(?:\.p(\d+))?$/);
  if (part) return { title: part[1] === undefined ? "Conversation" : `Conversation, part ${Number(part[1]) + 1}`, line: `${when} · ${size}` };
  if (save.label === "manifest") return { title: "Settings and memory", line: `${when} · ${size}` };
  // A save the app gave a name says it; one named by its time does not.
  const named = save.label && !/^(backup-\d+|latest)$/.test(save.label) ? `“${save.label.replace(/[-_]+/g, " ")}”` : null;
  return { title: when, line: [named, formatSummary(save.summary), size].filter(Boolean).join(" · ") };
}

/** What is not a conversation first, then the newest. */
export function savesInOrder(saves: BackupMeta[]): BackupMeta[] {
  const conversation = (save: BackupMeta) => (save.label?.startsWith("conv-") ? 1 : 0);
  return [...saves].sort((a, b) => conversation(a) - conversation(b) || b.created_at - a.created_at);
}

/** How far a long piece of work is, 0 to 100; null when it cannot be counted. */
export function howFar(progress: Progress | null): number | null {
  if (!progress?.total || progress.current === null) return null;
  return Math.min(100, Math.round((progress.current / progress.total) * 100));
}

export function exportSaid(bytes: number, signatures: boolean, records = true, savesLeftOut = 0): Said {
  if (!records) return { tone: "warn", title: "Exported without your private data", more: "Your agreements, teams and other private records could not be read just now. Export again in a few minutes to have them in the file." };
  if (savesLeftOut > 0) return { tone: "warn", title: `Exported without ${count(savesLeftOut, "save")} of your apps`, more: `${savesLeftOut === 1 ? "It" : "They"} could not be opened. Everything else is in the file. Keep it somewhere safe.` };
  const title = `Exported, ${sizeOf(bytes)}. Keep it somewhere safe.`;
  return signatures ? { tone: "ok", title } : { tone: "ok", title, more: "Your signatures are not in it. They stay safe on the network, and a later export can have them." };
}

function emailSaid(status: ImportResult["email_status"]): string {
  if (status === "restored") return "Your email address is back on this device.";
  if (status === "mismatch") return "The email address in that file is no longer the one on your account. Add the current one from Home.";
  if (status === "unreachable") return "Flowsta could not be reached to confirm your email address. Add it from Home when you are online.";
  return "";
}

/**
 * How an import ended. Nothing brought back and nothing already here means
 * the file held nothing for this Vault, which is not the same as all done.
 */
export function importSaid(r: ImportResult): Said {
  const back = r.sealed_restored + r.backups_restored;
  const here = r.sealed_skipped + r.backups_skipped;
  const older = r.backups_unsupported > 0 ? `${count(r.backups_unsupported, "save")} came from an older export that cannot be brought back. You can still read ${r.backups_unsupported === 1 ? "it" : "them"} in the file.` : "";
  const email = emailSaid(r.email_status);
  const more = (...parts: string[]) => parts.filter(Boolean).join(" ") || undefined;
  const already = here > 0 ? `${here.toLocaleString()} ${here === 1 ? "was" : "were"} already here.` : "";
  const came = `${count(back, "thing")} came back.`;
  if (r.backups_failed > 0)
    return { tone: "warn", title: `${count(r.backups_failed, "save")} could not be brought back`, more: more(back > 0 ? came : "Nothing else came back.", already, older, email, r.first_failure ? `What went wrong: ${r.first_failure}` : "") };
  if (back > 0) return { tone: "ok", title: already ? `${came} ${already}` : came, more: more(older, email) };
  if (here > 0) return { tone: "info", title: "Everything in that file is already here", more: more(older, "If an app is still missing something, import again and turn on “Replace what your apps saved here”.", email) };
  if (r.email_status === "restored") return { tone: "ok", title: email, more: more(older) };
  return { tone: "info", title: "That file has nothing to bring back", more: more(older, email) };
}

/** Why an import did not start, in the person's words. */
export function importFailed(why: string): Said {
  const title = "The import did not finish";
  if (/different identity/i.test(why)) return { tone: "bad", title: "That file is from a different identity", more: "Open the identity it was exported from, then import it there." };
  if (/not a valid Flowsta export/i.test(why)) return { tone: "bad", title: "That is not a file exported from a Vault", more: "Nothing here changed." };
  return { tone: "bad", title, more: `Try again in a moment. What went wrong: ${why}` };
}

/** Why an export did not end in a file: said with what to do, and the cause for whoever helps. */
export const exportFailed = (why: string, title = "The export did not finish"): Said => ({ tone: "bad", title, more: `Everything is still here. Try again in a moment. What went wrong: ${why}` });
