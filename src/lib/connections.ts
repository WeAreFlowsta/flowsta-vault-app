/**
 * What the Connections page says: the people this person shares an
 * agreement or a team with, the apps connected to the Vault, and the
 * websites they sign in to. Each shows once, as a name and one line.
 */
import type { AgreementRow, KnownPerson } from "./agreements";
import { shortDid } from "./agreements";
import { VAULT_ROW, type DedupedLinkedApp, type RawLinkedApp } from "./linked-apps";
import { localDay, type Team } from "./teams";

/** Set by another page: "websites", or "app:" or "site:" and a name, for the row to open. */
export const OPEN_CONNECTION = "vault.connections.open";

export interface SharedWith {
  did: string;
  username: string | null;
  /** How the page names them: the name they show or signed with, their username, or their identity in short. */
  name: string;
  agreements: AgreementRow[];
  teams: { team: string; title: string }[];
}

/** The names this Vault knows people by (`people_names`): username, and the name they show. */
export type Names = Record<string, [string | null, string | null]>;

/** The one name someone is listed under, from what is known of them. */
export const nameFor = (did: string, username: string | null | undefined, shown: string | null | undefined): string => shown || (username ? `@${username}` : shortDid(did));

/**
 * Everyone this person shares an agreement (not a draft, not a request) or
 * a team they are both in with, by name. Someone blocked is left out: they
 * have a list of their own.
 */
export function peopleShared(rows: AgreementRow[], teams: Team[], known: KnownPerson[], blocked: string[], names: Names = {}): SharedWith[] {
  const all = new Map<string, SharedWith>();
  const signed = new Map<string, string>();
  const of = (did: string): SharedWith => {
    let one = all.get(did);
    if (!one) all.set(did, (one = { did, username: known.find((k) => k.did === did)?.username ?? names[did]?.[0] ?? null, name: "", agreements: [], teams: [] }));
    return one;
  };
  for (const row of rows) {
    if (row.state === "draft" || row.request) continue;
    for (const p of row.parties) {
      if (p.kind !== "person" || p.is_me || !p.who) continue;
      const one = of(p.who);
      if (!one.agreements.includes(row)) one.agreements.push(row);
      if (p.signed_as && !signed.has(p.who)) signed.set(p.who, p.signed_as);
      // A party's name is their username where they have signed with it.
      if (p.name && !p.name.startsWith("@") && !signed.has(p.who)) signed.set(p.who, p.name);
      if (p.name?.startsWith("@")) one.username ??= p.name.slice(1);
    }
  }
  for (const team of teams) {
    if (!team.in_team || team.ended) continue;
    for (const p of team.people) {
      if (p.ai || p.keeper || p.did === team.me) continue;
      of(p.did).teams.push({ team: team.team, title: team.title || "A team" });
    }
  }
  const named = [...all.values()].filter((one) => !blocked.includes(one.did));
  for (const one of named) one.name = nameFor(one.did, one.username, names[one.did]?.[1] || signed.get(one.did));
  // Those with a name first, in its order; the rest by their identity.
  const rank = (one: SharedWith) => (one.name === shortDid(one.did) ? 1 : 0);
  return named.sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name, "en", { sensitivity: "base" }) || a.did.localeCompare(b.did));
}

/** "2 agreements · Tool Co and Garden Club"; more than two teams are counted. */
export function sharedLine(one: Pick<SharedWith, "agreements" | "teams">): string {
  const n = one.agreements.length;
  const teams = one.teams.length > 2 ? `${one.teams.length} teams` : one.teams.map((t) => t.title).join(" and ");
  return [n ? `${n} agreement${n === 1 ? "" : "s"}` : "", teams].filter(Boolean).join(" · ");
}

/** How a list says things: "a, b and c". */
export const list = (words: string[]): string =>
  words.length < 2 ? (words[0] ?? "") : `${words.slice(0, -1).join(", ")} and ${words[words.length - 1]}`;

/** Every permission `knowsLine` has words for; the email address has its own line. */
export const NAMED = ["openid", "email", "profile", "display_name", "username", "profile_picture", "did", "public_key", "holochain", "sign", "verify"];

/** What of a person's profile these permissions give; "profile" is the name of the three together. */
export const profileOf = (scopes: string[]): string[] =>
  [["display_name", "name"], ["username", "username"], ["profile_picture", "picture"]].filter(([scope]) => scopes.includes(scope) || scopes.includes("profile")).map(([, word]) => word);

/**
 * What an app or a site has, from the permissions it was given. The email
 * address has a line of its own while it is shared, with a way to stop;
 * `email` false says that it can be asked for and is not shared.
 */
export function knowsLine(scopes: string[], email = true): string {
  const has = (scope: string) => scopes.includes(scope);
  const knows = [...profileOf(scopes), ...(has("did") || has("public_key") || has("holochain") ? ["permanent ID"] : [])];
  const said = [knows.length ? `It knows your ${list(knows)}.` : "It knows your permanent ID."];
  if (has("holochain")) said.push("It can sign in and back up as you.");
  if (has("sign")) said.push("It can ask you to sign something.");
  if (has("verify")) said.push("It can check signatures.");
  if (has("email") && !email) said.push("It can ask for your email address, which you have not shared with it.");
  // Never left out: one this Vault has no words for is named as it is.
  const other = scopes.filter((scope) => !NAMED.includes(scope));
  if (other.length) said.push(`It also has: ${other.join(", ")}.`);
  return said.join(" ");
}

export interface Site {
  origin: string;
  first_seen: number;
  last_request: number;
  request_count: number;
  last_action: string;
  has_authenticated: boolean;
  /** When it was last signed in to, in unix seconds; not known from before the Vault started. */
  last_sign_in?: number | null;
  trusted: boolean;
  /** The app this address belongs to, once it named one. */
  client_id?: string | null;
}

/** A sign-in to a website, as Flowsta has it on file. */
export interface WebSite {
  id: string;
  clientId?: string | null;
  appName?: string | null;
  logoUrl?: string | null;
  permissions?: string[];
  firstConnectedAt?: string | number | null;
  lastUsedAt?: string | number | null;
  /** "oauth", or "password" for one signed in to with a password this month: there is no sign-in to end. */
  connectionType?: string | null;
}

export interface EmailGrant {
  client_id: string;
  app_name: string;
  granted_at: number;
}

/** One row of Apps. */
export interface AppRow {
  key: string;
  name: string;
  client_id: string | null;
  connected_at: number;
  agent_keys: string[];
  scopes: string[];
  /** It has the email address, and sharing it can be stopped. */
  email: boolean;
  /** The addresses it signs in from. */
  sites: Site[];
}

/** One row of Websites. */
export interface SiteRow {
  key: string;
  name: string;
  /** Its address, when that is not its name. */
  address: string | null;
  kind: "flowsta" | "signed-in" | "password" | "address" | "email-only";
  logo: string | null;
  /** The sign-in Flowsta has on file, which Disconnect ends. */
  web_id: string | null;
  client_id: string | null;
  scopes: string[] | null;
  email: boolean;
  connected_at: number | null;
  last_used: number | null;
  sites: Site[];
}

export const hostOf = (origin: string): string => {
  try {
    return new URL(origin).hostname;
  } catch {
    return origin;
  }
};

/** An address on this device: a tool someone is building, never a website to list. */
export const isLocal = (origin: string): boolean => ["localhost", "127.0.0.1", "[::1]"].includes(hostOf(origin));
/** One of Flowsta's own sites: the name itself, or anything under it. */
export const isFlowsta = (origin: string): boolean => {
  const host = hostOf(origin);
  return host === "flowsta.com" || host.endsWith(".flowsta.com");
};

export function appRows(apps: DedupedLinkedApp[], scopes: Record<string, string[]>, sites: Site[], grants: EmailGrant[]): AppRow[] {
  return apps.map((app) => ({
    key: app.client_id ?? `name:${app.app_name}`,
    name: app.app_name,
    client_id: app.client_id,
    connected_at: app.linked_at * 1000,
    agent_keys: app.agent_keys,
    scopes: (app.client_id ? scopes[app.client_id] : null) ?? [],
    email: !!app.client_id && grants.some((g) => g.client_id === app.client_id),
    sites: app.client_id ? sites.filter((s) => s.client_id === app.client_id) : [],
  }));
}

/** A program that uses the person's Vault through the `flowsta` tool, such as an AI. */
export interface ProgramRow {
  /** The key it connected with. */
  key: string;
  name: string;
  /** Where it runs from, where the Vault could tell. */
  runs_from: string | null;
  used_at: number;
  paused: boolean;
  /** It may see the teams the person is in. */
  teams: boolean;
}

export const programRows = (apps: RawLinkedApp[]): ProgramRow[] =>
  apps
    .flatMap((a) => (a.program ? [{ key: a.app_agent_pub_key, name: a.program.name, runs_from: a.program.runs_from ?? null, used_at: a.program.used_at * 1000, paused: a.program.paused, teams: !!a.teams_listed }] : []))
    .sort((a, b) => a.name.localeCompare(b.name, "en", { sensitivity: "base" }) || b.used_at - a.used_at);

/** The line under "Flowsta Vault": who can use it for the person. */
export const programsLine = (programs: ProgramRow[]): string => `Used by ${programs.length > 2 ? `${programs.length} programs` : list(programs.map((p) => p.name))}`;

/** What a program may do, and what it asks for first. */
export const programMay = (program: ProgramRow): string =>
  program.teams ? "It sees your teams. It asks before anything is signed or changed." : "It asks before it sees your teams, and before anything is signed or changed.";

export const programUsed = (program: ProgramRow, now: number): string => (program.paused ? "Paused. It can't ask you for anything." : `Used ${whenWords(program.used_at, now)}`);

const time = (at: string | number | null | undefined): number | null => {
  if (at === null || at === undefined || at === "") return null;
  const ms = new Date(at).getTime();
  return Number.isNaN(ms) ? null : ms;
};

/**
 * The websites: flowsta.com first, then Flowsta's other sites, then the
 * sites signed in to, then the ones only this device has met, then those
 * that are not connected and still have the email address. A site that only
 * asked the Vault something and was never signed in to is not listed.
 */
export function siteRows(web: WebSite[], sites: Site[], apps: AppRow[], grants: EmailGrant[]): SiteRow[] {
  const theirs = new Set(apps.map((a) => a.client_id).filter(Boolean));
  const used = sites.filter((s) => (s.has_authenticated || s.trusted) && !isLocal(s.origin) && !(s.client_id && theirs.has(s.client_id)));
  // When it was signed in to; being asked something is not using it.
  const last = (of: Site[]) => Math.max(0, ...of.map((s) => s.last_sign_in ?? 0)) * 1000 || null;
  const own = used.filter((s) => isFlowsta(s.origin));
  const main = own.filter((s) => hostOf(s.origin) === "flowsta.com");
  const rows: SiteRow[] = [
    { key: "flowsta.com", name: "flowsta.com", address: null, kind: "flowsta", logo: null, web_id: null, client_id: null, scopes: null, email: false, connected_at: null, last_used: last(main), sites: main },
  ];
  for (const s of own.filter((s) => !main.includes(s)))
    rows.push({ key: s.origin, name: hostOf(s.origin), address: null, kind: "address", logo: null, web_id: null, client_id: null, scopes: null, email: false, connected_at: null, last_used: last([s]), sites: [s] });
  const listed = new Set<string>();
  for (const one of web) {
    const mine = used.filter((s) => !isFlowsta(s.origin) && !!one.clientId && s.client_id === one.clientId);
    if (one.clientId) listed.add(one.clientId);
    rows.push({
      key: `web:${one.id}`,
      name: one.appName || (mine[0] ? hostOf(mine[0].origin) : null) || one.clientId || "A website",
      address: mine[0] ? hostOf(mine[0].origin) : null,
      kind: one.connectionType === "password" ? "password" : "signed-in",
      logo: one.logoUrl ?? null,
      web_id: one.id,
      client_id: one.clientId ?? null,
      scopes: Array.isArray(one.permissions) ? one.permissions : [],
      email: !!one.clientId && grants.some((g) => g.client_id === one.clientId),
      connected_at: time(one.firstConnectedAt),
      last_used: Math.max(last(mine) ?? 0, time(one.lastUsedAt) ?? 0) || null,
      sites: mine,
    });
  }
  for (const s of used.filter((s) => !isFlowsta(s.origin) && !(s.client_id && listed.has(s.client_id)))) {
    if (s.client_id) listed.add(s.client_id);
    rows.push({ key: s.origin, name: hostOf(s.origin), address: null, kind: "address", logo: null, web_id: null, client_id: s.client_id ?? null, scopes: null, email: !!s.client_id && grants.some((g) => g.client_id === s.client_id), connected_at: null, last_used: last([s]), sites: [s] });
  }
  for (const g of grants.filter((g) => !listed.has(g.client_id) && !theirs.has(g.client_id)))
    rows.push({ key: `email:${g.client_id}`, name: g.app_name || "An app", address: null, kind: "email-only", logo: null, web_id: null, client_id: g.client_id, scopes: null, email: true, connected_at: null, last_used: null, sites: [] });
  return rows;
}

/**
 * The part and the row another page asked for ("websites", "app:Openboard",
 * "site:openboard.example"). A site may have become an app since, or the
 * other way round, so both are looked through; what is gone opens its part.
 */
export function asked(what: string, apps: AppRow[], sites: SiteRow[]): { part: number; row: string | null } {
  if (what === "websites") return { part: 2, row: null };
  if (what === `app:${VAULT_ROW}`) return { part: 1, row: VAULT_ROW };
  const [kind, name] = [what.slice(0, what.indexOf(":")), what.slice(what.indexOf(":") + 1).toLowerCase()];
  const site = sites.find((s) => [s.name, s.address, ...s.sites.map((one) => hostOf(one.origin))].some((word) => word?.toLowerCase() === name));
  const app = apps.find((a) => a.name.toLowerCase() === name || a.sites.some((one) => hostOf(one.origin).toLowerCase() === name));
  if (app && (kind === "app" || !site)) return { part: 1, row: app.key };
  if (site) return { part: 2, row: site.key };
  return { part: kind === "app" ? 1 : 2, row: null };
}

/** "today", "yesterday", or the day it was. */
export function whenWords(at: number, now: number): string {
  const start = (ms: number) => new Date(new Date(ms).setHours(0, 0, 0, 0)).getTime();
  const days = Math.round((start(now) - start(at)) / (24 * 60 * 60 * 1000));
  if (days <= 0) return "today";
  if (days === 1) return "yesterday";
  return `on ${localDay(at)}`;
}

/** The line under an app's name. */
export const appLine = (app: AppRow, now: number): string => `Connected ${whenWords(app.connected_at, now)}`;

/** The line under a website's name. `linked`: the flowsta.com account is linked, or needs no linking. */
export function siteLine(site: SiteRow, now: number, linked: boolean): string {
  if (site.kind === "flowsta") return linked ? "Your Flowsta account" : "Not linked yet";
  if (site.kind === "email-only") return "Not connected, but it still has your email";
  const parts = [
    site.address !== site.name ? site.address : null,
    site.last_used ? `last used ${whenWords(site.last_used, now)}` : site.connected_at ? `connected ${whenWords(site.connected_at, now)}` : null,
  ].filter(Boolean);
  // An address stays as it is written; a sentence starts with a capital.
  const line = parts.join(" · ") || (site.sites.some((s) => s.trusted) ? "Signs you in without asking" : "");
  return parts[0] === site.address ? line : line.charAt(0).toUpperCase() + line.slice(1);
}

/** What is asked before an app or a site is disconnected. */
export function disconnectWords(kind: "app" | "site", email: boolean): string {
  const again = kind === "app" ? "You can connect it again whenever you like." : "You can sign in there again whenever you like.";
  return `${again} What it already has stays with it.${email ? " It stops getting your email address." : ""}`;
}

/** Something that went wrong, already in the words to show. */
export class SaidError extends Error {}
