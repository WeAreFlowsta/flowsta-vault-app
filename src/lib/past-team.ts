/**
 * A team this person is no longer in, or that ended: what they have, what
 * comes off their devices, when, and what it waits for. Only the words and
 * what the page offers; the Vault decides what happens (team_past.rs).
 */
import { localDay } from "./dates";

/** One app that was given something of the team on this device. */
export interface AppHere {
  client_id: string;
  name: string | null;
  connected: boolean;
  /** When it said it removed the last of it. */
  removed: number | null;
  /** How many things it said were in it. */
  count: number | null;
  /** The copies it handed over, by their labels among the saves. */
  copies: string[];
  /** It says it can take a team's data off a device. */
  removes: boolean;
}

/** Where it stands, as the Vault says it. */
export type Wait =
  | { state: "nothing" | "kept" | "newer" | "yes" | "due" }
  | { state: "doubt" | "withdrawn"; by: string }
  | { state: "days"; until: number }
  | { state: "answer"; since: number | null };

export interface Left {
  /** The change they went with: handed back with a press. */
  change: string;
  how: "left" | "removed" | "ended";
  /** Leave was pressed on this device. */
  pressed: boolean;
  copy: boolean;
  keeps: boolean;
  wait: Wait;
  unless_shared: number | null;
  caught_up: boolean;
  /** "Remove now" was pressed here. */
  now: boolean;
  /** When this device did the Vault's own part. */
  gone: number | null;
  /** Another of this person's devices let go of the keys first. */
  elsewhere: boolean;
  /** What speaks against it, handed back with "Remove now". */
  shown: unknown;
  apps: AppHere[];
  begun_anew: number | null;
  saves_removed: number;
  saves_waiting: number;
}

/** A box of the three: what is in it, or the words for an empty one. */
export interface Box {
  title: string;
  items: string[];
  none: string;
}

/** What an agreement leaves someone who leaves, as the three boxes need it. */
type Answers = Pick<Left, "how" | "copy" | "keeps">;

/**
 * "You have", "Stayed with the team", "Comes off your devices". `before`:
 * they have not left yet. A network is removed whole or not at all, so
 * where what was received stays, what they added stays on the device too.
 */
export function boxes(left: Answers, before = false, kept = false): Box[] {
  const ended = left.how === "ended";
  const have = kept
    ? ["What you added", "What others shared with you"]
    : ended
    ? left.keeps ? ["Everything you hold of it"] : []
    : [left.copy ? "A copy of what you added" : "", left.keeps ? "What others already shared with you" : ""].filter(Boolean);
  const off = left.keeps || kept ? [] : ended ? ["What you added", "What others shared with you"] : ["What others shared with you"];
  if (!left.keeps && !kept && !ended && !left.copy) off.unshift("What you added");
  return [
    { title: before ? "You take" : "You have", items: have, none: "Nothing of the team’s." },
    ...(ended ? [] : [{ title: before ? "Stays with the team" : "Stayed with the team", items: ["What you added", "What everyone else added"], none: "" }]),
    { title: "Comes off your devices", items: off, none: kept ? "Nothing. You said to keep everything." : "Nothing." },
  ];
}

/** What the boxes don't say: an agreement that gives no right to something that still stays on the device. */
export function stillHere(left: Answers): string | null {
  return left.keeps && !left.copy && left.how !== "ended"
    ? "By the agreement you have no rights to what you added any more. It is still on your devices: an app can’t take out only that."
    : null;
}

const moment = (ms: number): string => `${localDay(ms)} at ${new Date(ms).toLocaleTimeString("en-US", { hour: "numeric", minute: "2-digit" })}`;

/** Where it stands now, in a line or two. Nothing where everything stays by the agreement. */
export function waitLines(left: Left, name: (did: string) => string): string[] {
  const { wait } = left;
  switch (wait.state) {
    case "nothing":
      return [];
    case "kept":
      return ["You said this wasn’t you. Nothing comes off any of your devices."];
    case "newer":
      return ["You may be in this team again. Nothing comes off until your Vault knows."];
    case "doubt":
      return [`${name(wait.by)} has a history of this team that says something else. Nothing comes off until that is settled.`];
    case "withdrawn":
      return [`By the history ${name(wait.by)} has, you are still in this team. Nothing comes off.`];
    case "days":
      return [
        `Nothing comes off before ${moment(wait.until)}.`,
        left.how === "left" ? "You left on another of your devices. If that wasn’t you, say so before then." : left.how === "ended" ? "Save what you want to keep of your own before then." : "",
      ].filter(Boolean);
    case "answer":
      // Done here long ago: the team is asked once more only for an app that still holds something.
      if (left.gone !== null) return left.apps.every((app) => app.removed !== null) ? [] : ["Before an app takes anything off now, your Vault asks the team once more."];
      return [wait.since === null ? "Your Vault asks the team first. Nothing comes off until someone there confirms it." : `Your Vault asked the team on ${localDay(wait.since)}. Nothing comes off until someone there confirms it.`];
    case "yes":
      return ["There is nobody your Vault can ask about this. Nothing comes off unless you say so."];
    case "due":
      if (left.gone !== null) return [];
      if (!left.caught_up) return ["Your Vault is catching up with the team first. That takes a few minutes."];
      if (left.unless_shared !== null) return [`It comes off on ${moment(left.unless_shared)}, so that what you added last reaches the team. An app that knows the team has it does its part sooner.`];
      return ["It comes off now. Your Vault does its part in a minute or so, and each app when it is open."];
  }
}

/** True while "Remove now" would change something. */
export function canRemoveNow(left: Left): boolean {
  if (left.wait.state === "nothing" || left.wait.state === "kept") return false;
  if (left.gone !== null && left.apps.every((app) => app.removed !== null)) return false;
  return left.wait.state !== "due" || (left.gone === null && left.unless_shared !== null);
}

/** What the person is told before they say "Remove now". */
export function removeWarnings(left: Left, name: (did: string) => string): string[] {
  const out: string[] = [];
  if (left.wait.state === "newer") out.push("You may be in this team again.");
  if (left.wait.state === "doubt" || left.wait.state === "withdrawn") out.push(`${name(left.wait.by)} has a history of this team that says something else.`);
  if (left.how === "ended") out.push("If nobody else kept it, nothing of this team will be left anywhere.");
  else out.push("Nobody has confirmed yet that the team has what you added last. If it hasn’t, that is lost.");
  out.push("This can’t be taken back.");
  return out;
}

/** "This wasn't me": only for a leaving, pressed somewhere else, with something left to keep. */
export function canKeepAll(left: Left): boolean {
  if (left.how !== "left" || left.pressed || left.wait.state === "nothing" || left.wait.state === "kept") return false;
  return left.gone === null || left.apps.some((app) => app.removed === null);
}

/** What stands beside one app. `mark`: how it is shown. */
export function appState(app: AppHere, left: Left): { words: string; mark: "ok" | "wait" | "warn" | "plain" } {
  if (app.removed !== null) return { words: "Done", mark: "ok" };
  if (left.wait.state === "nothing" || left.wait.state === "kept") return { words: "Stays", mark: "plain" };
  if (!app.connected) return { words: "Not connected", mark: "warn" };
  if (!app.removes) return { words: "Can’t take it off", mark: "warn" };
  return left.wait.state === "due" && left.caught_up ? { words: "Waits until you open it", mark: "wait" } : { words: "Waits", mark: "wait" };
}

/** The line under an app's name: what it said it did, or why it may still hold something. */
export function appLine(app: AppHere, left: Left): string {
  const copy = app.copies.length > 0 ? "It handed over your copy." : "";
  if (app.removed !== null) return [app.count === null ? "It says it removed the team’s data." : `It says it removed ${app.count} ${app.count === 1 ? "thing" : "things"}.`, copy].filter(Boolean).join(" ");
  if (left.wait.state === "nothing" || left.wait.state === "kept") return copy;
  if (!app.connected || !app.removes) return ["It may still hold the team’s data.", copy].filter(Boolean).join(" ");
  return copy;
}

/** The Vault's own part, once it is done: a row beside the apps. */
export function vaultLine(left: Left): string | null {
  if (left.gone === null) return null;
  const saves = left.saves_removed;
  return `It let go of this team’s keys on ${localDay(left.gone)}${saves > 0 ? ` and deleted ${saves === 1 ? "1 save" : `${saves} saves`} of this team` : ""}.`;
}

/** What else the person should know: saves, and how far the list of apps goes back. */
export function notes(left: Left): string[] {
  const saves = (count: number) => (count === 1 ? "1 save" : `${count} saves`);
  return [
    left.elsewhere && left.wait.state !== "nothing" ? "Another of your devices let go of this team’s keys already. What apps hold on this one is still here." : "",
    left.saves_waiting > 0 ? `${saves(left.saves_waiting)} of this team ${left.saves_waiting === 1 ? "stays" : "stay"} until the app has handed over your copy.` : "",
    left.begun_anew !== null ? `This device’s list of apps starts on ${localDay(left.begun_anew)}. An app you used with this team before that may still hold its data.` : "",
  ].filter(Boolean);
}

/** The line that ends the part on apps. */
export function limit(left: Left): string {
  return left.keeps || left.wait.state === "kept" ? "" : "A copy made outside these apps can’t be reached. You agreed not to use it.";
}

/** Every copy an app handed over, with the name its file gets. */
export function copyFiles(left: Left, title: string): { client_id: string; label: string; file: string }[] {
  const plain = (words: string) => words.trim().replace(/[^\p{L}\p{N}]+/gu, "-").replace(/^-+|-+$/g, "").slice(0, 60) || "copy";
  const all = left.apps.flatMap((app) => app.copies.map((label) => ({ client_id: app.client_id, label, name: `${plain(title)}-${plain(app.name ?? "app")}` })));
  return all.map(({ name, ...one }, at) => {
    const same = all.slice(0, at).filter((other) => other.name === name).length;
    return { ...one, file: `${name}${same > 0 ? `-${same + 1}` : ""}.json` };
  });
}

/** What the list of a team's apps says of one: nothing where this Vault doesn't know the app. */
export function removesLine(can: boolean | undefined): string | null {
  if (can === undefined) return null;
  return can ? "Takes the team’s data off devices when your rules say so" : "Can’t take data off devices";
}
