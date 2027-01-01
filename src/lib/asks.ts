/**
 * What each window that asks says: who is asking and from where, the
 * question, the facts, one line on what it means where that is needed, and
 * two buttons that say what they do. The windows have one shape
 * (components/requests/Ask.tsx); only the words differ, and they are here.
 *
 * Who asks is what the Vault itself worked out. A website is named by its
 * address, which it cannot choose, unless the app it speaks for is known to
 * be at that address.
 */
import { isFlowsta as flowstaHost, list, NAMED, profileOf } from "./connections";
import { saidOf, type Creation } from "./creations";
import { localDay } from "./dates";
import { minutesWords, secretSetWords, teamAccessWords, type SecretSetRequestInfo, type TeamAccessRequestInfo } from "./teams";

export interface AskWords {
  /** A line drawing in place of the asker's letter. */
  line?: "code" | "phone" | "world";
  name: string;
  from: string;
  title: string;
  warn?: [string, string];
  facts: { label: string; value: string; code?: boolean }[];
  /** What it means, where it is needed. */
  says: string[];
  no: string;
  yes: string;
  /** The yes cannot be undone. */
  final?: boolean;
}

/**
 * The id of a request whose yes needs the Vault's password too, or null.
 * Ask.tsx watches it, so it is worked out where the window is drawn. Written
 * in the window's own markup it would be read again the moment the request is
 * answered and gone, and the window would stay on screen.
 */
export const toProve = (request: { id: string; prove?: boolean } | null | undefined): string | null => (request?.prove ? request.id : null);

const fact = (label: string, value: string, code?: boolean) => ({ label, value, ...(code ? { code } : {}) });

/** The address of a website, as a person reads it; null for anything else. */
export const siteOf = (origin: string | null | undefined): string | null =>
  origin && /^https?:\/\//i.test(origin) && !/^https?:\/\/tauri\.localhost(:\d+)?\/?$/i.test(origin) ? origin.replace(/^https?:\/\//i, "") : null;

/**
 * A page in a browser that has no address to go by (a frame that is shut
 * off, a file, an extension): never an app on this device, whatever it calls
 * itself. null for a website with an address, and for a program.
 */
export function pageOf(origin: string | null | undefined): string | null {
  if (!origin) return null;
  if (/-extension:\/\//i.test(origin)) return "a browser extension";
  return origin === "null" || origin === "browser://no-origin" || /^(file|data|blob|about):/i.test(origin) ? "a web page that hides its address" : null;
}

const isFlowsta = (origin: string) => /^https:/i.test(origin) && flowstaHost(origin);

/** "a web page ..." at the start of a line; an address or an app's name stays as it is written. */
const start = (words: string) => words.replace(/^a (web page that|browser ext)/, "A $1");

/** Where a request comes from, under the asker's name. */
export const fromWords = (origin: string | null | undefined): string => siteOf(origin) ?? start(pageOf(origin) ?? "On this device");

const gets = (scopes: string[]) => fact("It gets", `Your ${list([...profileOf(scopes), "permanent ID"])}`);

const EVERYWHERE = "You already use it on another of your devices.";

export interface SignInAsk {
  app_name: string;
  origin: string | null;
  reason: string | null;
  scopes?: string[];
  share_email?: string | null;
  /** The name of the app, where the Vault knows it to be the one asking. */
  known_name?: string | null;
  /** It speaks for the app it names: what it may read of that app's connection it can read. */
  bound?: boolean;
  /** A yes can be kept, so that it does not ask again. */
  can_remember?: boolean;
}

/** Flowsta's own page asks for one more thing: the email, for an app the person is signing in to. */
export const isShare = (r: SignInAsk): boolean => !!r.origin && isFlowsta(r.origin) && /^share your email with .+$/i.test(r.reason ?? "");

/** The app or site a sign-in is for, by a name that can be trusted. */
export function signInName(r: SignInAsk): string {
  const site = siteOf(r.origin);
  if (r.known_name) return r.known_name;
  if (site && isFlowsta(r.origin!)) return /^(?:sign in to|share your email with) (.+)$/i.exec(r.reason ?? "")?.[1] ?? "Flowsta";
  return site ?? pageOf(r.origin) ?? r.app_name;
}

const whoAsks = (r: { app_name: string; origin: string | null }, name: string) => {
  const site = siteOf(r.origin);
  const page = pageOf(r.origin);
  // An address the Vault knows nothing more of, or none: what it calls itself comes second.
  if (name === site || name === page) return { name: start(name), from: r.app_name && r.app_name !== name ? `Calls itself “${r.app_name}”` : site ? "A website" : "In a browser" };
  return { name, from: fromWords(r.origin) };
};

const keepsEmail = (listed: boolean) => `It can keep the address and write to you.${listed ? " You can stop sharing it in Connections." : ""}`;

export function signInAsk(r: SignInAsk, usedElsewhere = false): AskWords {
  if (isShare(r) && r.share_email)
    return { ...whoAsks(r, signInName(r)), title: `Share your email with ${signInName(r)}?`, facts: [fact("Your email", r.share_email)], says: [keepsEmail(!!r.bound)], no: "Not now", yes: "Share" };
  const said = r.reason && !/^sign in\b/i.test(r.reason) && !(r.origin && isFlowsta(r.origin)) ? [fact("It says", r.reason)] : [];
  return {
    ...whoAsks(r, signInName(r)),
    title: `Sign in to ${signInName(r)}?`,
    // What it can read beyond the permanent ID comes with being that app.
    facts: [gets(r.bound ? (r.scopes ?? []) : []), ...(r.share_email ? [fact("And your email", r.share_email)] : []), ...said],
    says: [
      ...(r.share_email ? [keepsEmail(!!r.bound)] : []),
      ...(usedElsewhere && r.known_name ? [EVERYWHERE] : []),
    ],
    no: "Not now",
    yes: "Sign in",
  };
}

/** What became of the address given in that window: a link was sent, or Flowsta knew it as this person's already. */
export type EmailGiven = { done: "sent" | "confirmed"; to: string };

/** The app asks for an email and there is none to share: none added yet, or one whose link was not opened. */
export function emailAsk(r: SignInAsk, held: string | null, given: EmailGiven | null): AskWords {
  const name = signInName(r);
  return {
    ...whoAsks(r, signInName(r)),
    title: given ? (given.done === "sent" ? "Check your email" : "Your email is added") : `${start(name)} asks for an email`,
    facts: [],
    says: [
      given
        ? `${given.done === "sent" ? `Open the link we sent to ${given.to}. Then sign` : "Sign"} in to ${name} again.`
        : held
          ? `Yours is not confirmed yet. Open the link we sent to ${held}, then sign in again.`
          : "You have not added one. Add it here and open the link we send you, then sign in again.",
    ],
    no: "Not now",
    yes: given ? "Done" : held ? "Send again" : "Send link",
  };
}

export interface RelayAsk {
  app_name: string;
  ua_family: string | null;
  ip_prefix: string | null;
  app_scopes?: string[];
  share_email: string | null;
  email_unverified?: boolean;
  email_missing?: boolean;
}

/** A sign-in somewhere else: its code was typed here, or a link with it was opened here. Anyone can send either. */
export function relayAsk(r: RelayAsk, here: boolean): AskWords {
  // Only the first half of an address is ever sent; anything else is no place to name.
  const near = /^\d{1,3}\.\d{1,3}$/.test(r.ip_prefix ?? "") ? [fact("Near", `${r.ip_prefix}.x.x`)] : [];
  const none = r.email_missing ? "You have not added one, so it gets none" : r.email_unverified ? "Yours is not confirmed, so it gets none" : "";
  return {
    line: here ? "world" : "phone",
    name: here ? "A sign-in link" : "Another device",
    from: r.ua_family && r.ua_family !== "browser" ? r.ua_family : "A browser",
    title: here ? `Sign in to ${r.app_name}?` : `Sign in to ${r.app_name} there?`,
    warn: ["Did you start this yourself?", here ? "If someone sent you a link, it is a scam." : "If someone gave you this code, it is a scam."],
    facts: [
      gets(r.app_scopes ?? []),
      ...(r.share_email ? [fact("And your email", r.share_email)] : none ? [fact("It asks for an email", none)] : []),
      ...near,
    ],
    says: r.share_email ? [keepsEmail(true)] : [],
    no: "It wasn't me",
    yes: "Sign in",
  };
}

export interface LinkAsk {
  app_name: string;
  origin: string | null;
  organization_name: string | null;
  scopes: string[];
  description: string | null;
  replacing_existing: boolean;
  /** true: its maker said it connects from here. null: its maker has not said from where. */
  origin_registered?: boolean | null;
  already_linked_from?: string | null;
  /** A program that connects by a name of its own, through the `flowsta` tool. */
  program?: {
    name: string;
    /** What the Vault found out by itself; null where it could not. */
    runs_from: string | null;
    /** It was connected before, with the same key. */
    again?: boolean;
    /** Where it ran from then, if that was somewhere else. */
    ran_from?: string | null;
    /** Another program is connected by this name. */
    namesake?: boolean;
  } | null;
}

/** A program is whatever it says it is: the Vault adds where it runs from. */
function programAsk(p: NonNullable<LinkAsk["program"]>): AskWords {
  const sure = "Say yes only if you started this.";
  const warn: [string, string] | undefined = p.ran_from ? [`It ran from ${p.ran_from} before`, sure] : p.namesake ? [`Another program called ${p.name} is connected already`, sure] : undefined;
  return {
    line: "code",
    name: p.name,
    from: "On this device",
    title: p.again ? `Connect ${p.name} again?` : "A new program wants to connect",
    ...(warn ? { warn } : {}),
    facts: [fact("Calls itself", p.name), p.runs_from ? fact("Runs from", p.runs_from, true) : fact("Runs from", "Your Vault could not tell"), fact("Until", "You remove it, in Connections, or it is not used for 90 days")],
    says: ["It can ask you for things. It can't approve anything.", "What it reads may be sent to the company that runs it."],
    no: "Not now",
    yes: "Connect",
  };
}

export function linkAsk(r: LinkAsk, email: string | null | undefined, usedElsewhere = false): AskWords {
  if (r.program) return programAsk(r.program);
  const site = siteOf(r.origin) ?? pageOf(r.origin);
  const has = (scope: string) => r.scopes.includes(scope);
  const checked = r.origin_registered === true;
  const vouched = !site || (checked && !pageOf(r.origin));
  const can = [has("holochain") && "sign in and back up as you", has("sign") && "ask you to sign things", has("verify") && "check signatures"].filter((x): x is string => !!x);
  const other = r.scopes.filter((scope) => !NAMED.includes(scope));
  const before = siteOf(r.already_linked_from) ?? pageOf(r.already_linked_from) ?? "an app on this device";
  return {
    name: vouched ? r.app_name : start(site),
    from: vouched ? [site ?? "On this device", ...(r.organization_name ? [`by ${r.organization_name}`] : [])].join(" · ") : `Wants to connect as ${r.app_name}`,
    title: vouched ? `Connect ${r.app_name}${r.already_linked_from ? " again" : ""}?` : `Let ${site} connect as ${r.app_name}?`,
    ...(r.already_linked_from ? { warn: [`It is connected from ${before} already`, "Say yes only if you started this."] as [string, string] } : {}),
    facts: [
      gets(r.scopes),
      ...(has("email") ? [fact("And your email", email ? `${email}, when you sign in to it` : "When you sign in to it, once you have added one")] : []),
      ...(can.length ? [fact("It can", list(can).replace(/^./, (c) => c.toUpperCase()))] : []),
      ...(other.length ? [fact("It also asks for", other.join(", "))] : []),
      ...(r.description ? [fact("About it", r.description)] : []),
      fact("Until", "You disconnect it, in Connections"),
    ],
    says: [
      ...(checked || !r.origin ? [] : [`The maker of ${r.app_name} has not said where it connects from, so ${siteOf(r.origin) ? "this address" : "this"} is not checked.`]),
      ...(r.replacing_existing ? ["What it asks for has changed. A yes changes your connection."] : []),
      ...(usedElsewhere && checked ? [EVERYWHERE] : []),
    ],
    no: "Not now",
    yes: r.replacing_existing ? "Update" : "Connect",
  };
}

export interface FileAsk {
  app_name: string;
  label: string | null;
  origin: string | null;
  /** The name of the app, where the Vault knows it to be the one asking. */
  known_name?: string | null;
  commit?: boolean;
  amends?: boolean;
  sponsored_by?: string | null;
  sponsor_exhausted?: boolean;
  quota_remaining?: number | null;
  /** What the app publishes with the signature, in the person's name. */
  intent?: string | null;
  ai_generation?: string | null;
  content_rights?: Creation["content_rights"];
  comment?: string | null;
  picture?: string | null;
  /** How the file looks or sounds, in short: a changed copy can be found by it. */
  look_alike?: boolean;
}

/** A picture that can be shown in a window that asks: one that came with the request, never one to be fetched. */
export const shownPicture = (picture: string | null | undefined): string | null => (picture && /^data:image\/(png|jpe?g|gif|webp|avif|svg\+xml)[;,]/i.test(picture) ? picture : null);

export function fileAsk(r: FileAsk): AskWords {
  const name = r.known_name || (siteOf(r.origin) && isFlowsta(r.origin!) ? r.app_name : (siteOf(r.origin) ?? pageOf(r.origin) ?? r.app_name));
  const left = typeof r.quota_remaining === "number" ? (r.quota_remaining <= 1 ? "Your last signature this month" : `1 of your ${r.quota_remaining} signatures left this month`) : r.sponsor_exhausted ? "1 of your own signatures" : "";
  const uses = r.sponsored_by ? `None of yours: ${r.sponsored_by} pays for it` : r.sponsor_exhausted ? `${left}. ${start(name)} has none left to give` : left;
  return {
    ...whoAsks(r, name),
    title: r.label ? `Sign “${r.label}”?` : "Sign this file?",
    facts: r.commit
      ? [
          fact("Public", `That you signed it, and when${r.picture ? `. With ${shownPicture(r.picture) ? "this" : "a"} small picture of it` : ""}`),
          ...saidOf(r).map((one) => fact(one.label, one.value)),
          ...(r.amends ? [fact("Replaces", "One you made before, which stays in its history")] : []), ...(uses ? [fact("Uses", uses)] : [])]
      : [fact("Goes to", `${start(name)}. The Vault does not make it public`)],
    says: [],
    no: "Don't sign",
    yes: "Sign",
  };
}

export function rawSignAsk(r: { app_name: string; origin: string | null; payload_bytes: number }): AskWords {
  return {
    name: r.app_name,
    from: fromWords(r.origin),
    title: `Sign something for ${r.app_name}?`,
    warn: ["Did you just do something in it that needs this?", "The Vault cannot read what it is. Your signature speaks as you."],
    facts: r.payload_bytes > 0 ? [fact("What", `${r.payload_bytes.toLocaleString("en-US")} bytes of its own data`)] : [],
    says: [],
    no: "Don't sign",
    yes: "Sign",
  };
}

export interface ChangeAsk {
  op: string;
  origin: string | null;
  detail: string | null;
  action_hash?: string | null;
  picture?: string | null;
}

/** `creation`: the one it is about, where this Vault has it. */
export function changeSignatureAsk(r: ChangeAsk, creation?: Creation | null): AskWords {
  const about = creation ? [fact("Creation", `${creation.fileName ? `“${creation.fileName}”` : "A file"}${creation.signed_at ? `, signed ${localDay(creation.signed_at)}` : ""}`)] : [];
  const who = { line: "world" as const, name: "A Flowsta page", from: siteOf(r.origin) ?? "flowsta.com" };
  return r.op === "revoke"
    ? {
        ...who,
        title: "Withdraw your signature?",
        warn: ["This cannot be undone", "Anyone who checks the file will see that you withdrew it."],
        facts: [...about, ...(r.detail ? [fact("Reason", r.detail)] : [])],
        says: [],
        no: "Keep it",
        yes: "Withdraw",
        final: true,
      }
    : { ...who, title: "Change the picture of a creation?", facts: about, says: [`Everyone who looks at your signature will see ${shownPicture(r.picture) ? "this one" : "the new one"}.`], no: "Not now", yes: "Change it" };
}

export function profileAsk(r: { origin: string | null; display_name: string | null; picture_changed: boolean; picture_reset?: boolean; picture?: string | null }): AskWords {
  return {
    line: "world",
    name: "A Flowsta page",
    from: siteOf(r.origin) ?? "flowsta.com",
    title: "Change your profile?",
    facts: [
      ...(r.display_name ? [fact("New name", r.display_name)] : []),
      ...(r.picture_changed ? [fact("Picture", r.picture_reset ? "Back to your own pattern" : shownPicture(r.picture) ? "This one" : /^https:/i.test(r.picture ?? "") ? `A new one, from ${siteOf(r.picture)?.split("/")[0]}` : "A new one")] : []),
    ],
    says: [],
    no: "Not now",
    yes: "Change it",
  };
}

export function sealAsk(r: { app_name: string; origin: string | null }): AskWords {
  return {
    name: r.app_name,
    from: fromWords(r.origin),
    title: `Let ${r.app_name} put a public date on things for you?`,
    facts: [
      fact("It can", "Prove that you held something at a certain time"),
      fact("Public", `That you sealed something, and when. Not what it was, or that it was for ${r.app_name}`),
      fact("Until", "You disconnect it, in Connections"),
    ],
    says: [],
    no: "Not now",
    yes: "Allow",
  };
}

export interface SecretUseAsk {
  app_name: string;
  origin: string | null;
  team: string;
  secret: string;
  command: string;
  cwd: string;
  /** How many minutes a yes for this exact command can stand, as the team's agreement says; 0 where it cannot. */
  stand_minutes?: number;
}

export function secretUseAsk(r: SecretUseAsk): AskWords {
  return {
    line: "code",
    name: r.app_name,
    from: "Wants to run a command",
    title: `Run this with ${r.team}'s “${r.secret}”?`,
    facts: [fact("Command", r.command, true), fact("In", r.cwd)],
    says: [`It sees what the command prints, with the secret blanked out. Say yes only to a command you know. ${r.team}'s history says you used it.`],
    no: "Not now",
    yes: "Run it",
  };
}

/** The switch in that window; "" where the team asks each time. */
export const standWords = (r: SecretUseAsk): string => (r.stand_minutes ? `Don't ask about this command for ${minutesWords(r.stand_minutes)}` : "");

/** An app asks to see the person's teams, or to change one of them. */
export function teamAsk(r: TeamAccessRequestInfo): AskWords {
  const { title, from, yes } = teamAccessWords(r);
  return { name: r.app_name, from: fromWords(r.origin), title, facts: r.change ? [] : [fact("Until", "You disconnect it, in Connections")], says: [from], no: "Not now", yes };
}

/** A program asks for a team's secret to be supplied; its value is typed or picked in the window. */
export function secretSetAsk(r: SecretSetRequestInfo): AskWords & { warning: string } {
  const { title, from, yes, warning } = secretSetWords(r);
  return { line: "code", name: r.app_name, from: "Asks for a secret", title, facts: r.from ? [fact(`${r.app_name} says`, r.from)] : [], says: [from], no: "Not now", yes, warning };
}

/** What every node on a channel will run. */
export function nodeManifestAsk(app: string, origin: string | null, channel: string): AskWords {
  return {
    line: "code",
    name: app,
    from: fromWords(origin),
    title: "Publish this node manifest?",
    warn: [`Every node on the ${channel} channel will act on it`, "Say yes only if the channel, number and fingerprints match what the release tool just printed."],
    facts: [],
    says: [],
    no: "Don't sign",
    yes: "Sign and publish",
  };
}

/** What every copy of an app on a channel updates to. */
export function releaseManifestAsk(app: string, origin: string | null, release: { app: string; version: string; channel: string }): AskWords {
  return {
    line: "code",
    name: app,
    from: fromWords(origin),
    title: `Publish ${release.app} ${release.version}?`,
    warn: [`Every copy of it on the ${release.channel} channel will update to this`, "Say yes only if the app, version, channel and file fingerprints match what the release tool just printed."],
    facts: [],
    says: [],
    no: "Don't sign",
    yes: "Sign and publish",
  };
}

/** What waits behind the lock, on the unlock screen. */
export function waitingBehindLock(w: { reason: string; origin: string | null; label?: string | null; app_name?: string | null }): { title: string; body: string } {
  const flowsta = !!w.origin && isFlowsta(w.origin);
  // Only Flowsta's own page may say what another site is called.
  const named = w.app_name || (flowsta && /^sign in to (.+)$/i.exec(w.label ?? "")?.[1]) || (flowsta ? "Flowsta" : (siteOf(w.origin) ?? pageOf(w.origin) ?? "An app"));
  const page = siteOf(w.origin) ?? "A Flowsta page";
  switch (w.reason) {
    case "sign-in":
      return { title: `${start(named)} is waiting`, body: "Unlock to answer its sign-in." };
    case "revoke":
      return { title: "A signature is waiting to be withdrawn", body: `${page} asks for it. Unlock to look at it.` };
    case "thumbnail":
      return { title: "A new picture for a creation is waiting", body: `${page} asks for it. Unlock to look at it.` };
    case "profile":
      return { title: "A change to your profile is waiting", body: `${page} asks for it. Unlock to look at it.` };
    default:
      return { title: "A file is waiting to be signed", body: `${start(named)} asks for it. Unlock to look at it.` };
  }
}
