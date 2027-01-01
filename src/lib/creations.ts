/**
 * Creations: the files a person signed, as the Creations pages show them.
 * Plain functions over the signatures the Vault already holds. The stored
 * values do not change; only the words on screen do.
 */
import { localDay, shortDay } from "./dates";

/** Set by another page: open this creation (its action hash). */
export const OPEN_CREATION = "vault.creations.open";

export interface Creation {
  action_hash?: string | null;
  file_hash?: string;
  signed_at?: number;
  /** Kept on the device that signed it. */
  fileName?: string;
  thumbnail?: string | null;
  perceptual_hash?: { hash_type?: string } | null;
  ai_generation?: string | null;
  content_rights?: {
    license?: string;
    commercial_licensing?: string;
    ai_training?: string;
    contact_preference?: string;
  } | null;
  comment?: string | null;
  intent?: string | null;
  revoked?: boolean;
  revoked_at?: number | null;
  revocation_reason?: string | null;
  supersedes?: string | null;
  superseded_by?: string | null;
  signing_app_id?: string;
  expires_at?: number | null;
  tags?: string[];
}

/** What a person says about a file, as the form holds it. An empty answer is "not said". */
export interface Say {
  aiGeneration: string;
  license: string;
  commercialLicensing: string;
  aiTraining: string;
  contactPreference: string;
  comment: string;
}

export const NOTHING_SAID: Say = { aiGeneration: "", license: "", commercialLicensing: "", aiTraining: "", contactPreference: "", comment: "" };

export interface Answer {
  value: string;
  label: string;
}

/** The four questions asked with every answer shown. The license is a list of its own. */
export const QUESTIONS: { field: keyof Say; ask: string; answers: Answer[]; help?: string }[] = [
  {
    field: "aiGeneration",
    ask: "Was AI used to make it?",
    answers: [
      { value: "none", label: "No" },
      { value: "assisted", label: "In part" },
      { value: "generated", label: "All of it" },
    ],
  },
  {
    field: "aiTraining",
    ask: "May AI be trained on it?",
    answers: [
      { value: "not_allowed", label: "Do not use it" },
      { value: "requires_license", label: "Ask me first" },
      { value: "allowed_with_attribution", label: "Yes, if they credit me" },
      { value: "allowed", label: "Yes, anyone can" },
    ],
  },
  {
    field: "commercialLicensing",
    ask: "Can people ask you for a license?",
    answers: [
      { value: "open_to_licensing", label: "Yes" },
      { value: "not_available", label: "No" },
    ],
  },
  {
    field: "contactPreference",
    ask: "Can people write to you about it?",
    answers: [
      { value: "allow_contact_requests", label: "Yes" },
      { value: "no_contact", label: "No" },
    ],
    help: "Your email is never shown. Flowsta passes messages on.",
  },
];

export const LICENSES: { value: string; name: string; line: string }[] = [
  { value: "all-rights-reserved", name: "Copyright protected", line: "All rights are yours" },
  { value: "cc-by", name: "Free to share with credit", line: "CC BY" },
  { value: "cc-by-sa", name: "Free to share with credit, same license", line: "CC BY-SA" },
  { value: "cc-by-nc", name: "Free for non-commercial use with credit", line: "CC BY-NC" },
  { value: "cc-by-nc-sa", name: "Non-commercial, credit, same license", line: "CC BY-NC-SA" },
  { value: "cc0", name: "Public domain", line: "CC0" },
  { value: "mit", name: "MIT License", line: "For code" },
  { value: "apache-2", name: "Apache 2.0 License", line: "For code" },
  { value: "gpl-3", name: "GPL 3.0 License", line: "For code" },
];

// A record read back from the network spells its values as the network keeps them.
const KEPT_AS: Record<string, string> = {
  None: "none",
  Assisted: "assisted",
  Generated: "generated",
  AllRightsReserved: "all-rights-reserved",
  CC0: "cc0",
  CCBY: "cc-by",
  CCBYSA: "cc-by-sa",
  CCBYNC: "cc-by-nc",
  CCBYNCSA: "cc-by-nc-sa",
  MIT: "mit",
  Apache2: "apache-2",
  GPL3: "gpl-3",
  NotAvailable: "not_available",
  OpenToLicensing: "open_to_licensing",
  Allowed: "allowed",
  AllowedWithAttribution: "allowed_with_attribution",
  RequiresLicense: "requires_license",
  NotAllowed: "not_allowed",
  NoContact: "no_contact",
  AllowContactRequests: "allow_contact_requests",
};
const formValue = (kept: string | null | undefined) => (kept ? (KEPT_AS[kept] ?? kept) : "");

/** What a signature says, as the form's answers. */
export function sayOf(sig: Creation): Say {
  const rights = sig.content_rights ?? {};
  return {
    aiGeneration: formValue(sig.ai_generation),
    license: formValue(rights.license),
    commercialLicensing: formValue(rights.commercial_licensing),
    aiTraining: formValue(rights.ai_training),
    contactPreference: formValue(rights.contact_preference),
    comment: sig.comment ?? "",
  };
}

/** What is said about a file, in few words, for a window that asks. An answer with no words here is given as it came. */
export function saidOf(sig: Creation): { label: string; value: string }[] {
  const say = sayOf(sig);
  const answer = (field: keyof Say) => QUESTIONS.find((q) => q.field === field)?.answers.find((a) => a.value === say[field])?.label ?? say[field];
  const as: Record<string, string> = { approval: "Someone who approves it", witness: "A witness", receipt: "Someone who received it", agreement: "Someone who agrees to it" };
  const intent = (sig.intent ?? "").toLowerCase();
  return [
    { label: "You sign as", value: intent && intent !== "authorship" ? (as[intent] ?? sig.intent!) : "" },
    { label: "Made with AI", value: answer("aiGeneration") },
    { label: "License", value: LICENSES.find((one) => one.value === say.license)?.name ?? say.license },
    { label: "AI training on it", value: answer("aiTraining") },
    { label: "Asking you for a license", value: answer("commercialLicensing") },
    { label: "Writing to you about it", value: answer("contactPreference") },
    { label: "Your note", value: say.comment.trim() ? `“${say.comment.trim()}”` : "" },
  ].filter((one) => one.value);
}

/** The rights as the Vault's signing call takes them; nothing when none is said. */
export function rightsOf(say: Say): Record<string, string> | null {
  const rights: Record<string, string> = {};
  if (say.license) rights.license = say.license;
  if (say.commercialLicensing) rights.commercial_licensing = say.commercialLicensing;
  if (say.aiTraining) rights.ai_training = say.aiTraining;
  if (say.contactPreference) rights.contact_preference = say.contactPreference;
  return Object.keys(rights).length > 0 ? rights : null;
}

/** An answer pressed: a picked one is taken back. Two answers mean people can ask, so they turn that on. */
export function answered(say: Say, field: keyof Say, value: string): void {
  say[field] = say[field] === value ? "" : value;
  const asks = (field === "commercialLicensing" && say[field] === "open_to_licensing") || (field === "aiTraining" && say[field] === "requires_license");
  if (asks) say.contactPreference = "allow_contact_requests";
}

const MADE: Record<string, string> = { none: "Made without AI", assisted: "Made in part with AI", generated: "Made with AI" };

/** What a creation's page lists under "What you say about it": only what was said. */
export function saidRows(sig: Creation): [string, string][] {
  const say = sayOf(sig);
  const training = QUESTIONS[1].answers.find((a) => a.value === say.aiTraining)?.label;
  const license = LICENSES.find((l) => l.value === say.license);
  const rows: [string, string | undefined][] = [
    ["AI", MADE[say.aiGeneration]],
    ["Use", license ? (license.line.startsWith("CC") ? `${license.name} (${license.line})` : license.name) : say.license || undefined],
    ["Training AI", training],
    ["A license", say.commercialLicensing === "open_to_licensing" ? "People can ask" : say.commercialLicensing === "not_available" ? "Not on offer" : undefined],
    ["Messages", say.contactPreference === "allow_contact_requests" ? "People can write to you" : say.contactPreference === "no_contact" ? "Please do not write" : undefined],
    ["Note", say.comment.trim() || undefined],
  ];
  return rows.filter((row): row is [string, string] => !!row[1]);
}

/** Its name: the file's name where this device knows it, else the start of its fingerprint. */
export const nameOf = (sig: Creation): string => sig.fileName || (sig.file_hash ? `${sig.file_hash.slice(0, 12)}...` : "A file");

/** Its picture: the one kept with it, else a drawing for its kind of file. */
export function pictureOf(sig: Creation): string {
  if (sig.thumbnail) return sig.thumbnail;
  const kind = sig.perceptual_hash?.hash_type;
  if (kind === "ImagePHash") return "/sign-it/thumbnails/image.svg";
  if (kind === "AudioChromaprint") return "/sign-it/thumbnails/audio.svg";
  if (kind === "VideoPHash") return "/sign-it/thumbnails/video.svg";
  const name = (sig.fileName || "").toLowerCase();
  if (/\.(png|jpe?g|gif|bmp|tiff?|webp|svg)$/.test(name)) return "/sign-it/thumbnails/image.svg";
  if (/\.(mp3|wav|flac|ogg|aac|m4a|wma)$/.test(name)) return "/sign-it/thumbnails/audio.svg";
  if (/\.(mp4|mkv|avi|webm|mov|wmv)$/.test(name)) return "/sign-it/thumbnails/video.svg";
  if (/\.(pdf|doc|docx|odt|rtf|txt|pages)$/.test(name)) return "/sign-it/thumbnails/document.svg";
  if (/\.(js|ts|py|rs|go|java|c|cpp|h|css|html|json|xml|yaml|yml|sh|rb|php)$/.test(name)) return "/sign-it/thumbnails/code.svg";
  if (/\.(zip|tar|gz|bz2|7z|rar|xz)$/.test(name)) return "/sign-it/thumbnails/archive.svg";
  return "/sign-it/thumbnails/file.svg";
}

/** A day as the pages write it: December 20, 2026. */
export const dayOf = (ms: number | null | undefined): string =>
  ms ? localDay(ms) : "";

/** A day in a narrow column: Dec 20, 2026. */
export const shortDayOf = (ms: number | null | undefined): string =>
  ms ? shortDay(ms) : "";

/** The creations to show: each once, as it stands now (a changed one by its newest), newest first. Withdrawn ones stay. */
export const shown = <T extends Creation>(sigs: T[]): T[] =>
  sigs.filter((sig) => !sig.superseded_by).sort((a, b) => (b.signed_at || 0) - (a.signed_at || 0));

/** How many stand: not replaced by a change, not withdrawn. */
export const standing = (sigs: Creation[]): number => sigs.filter((sig) => !sig.superseded_by && !sig.revoked).length;

/** Those a search finds: by name, or by the note kept with it. */
export function found<T extends Creation>(list: T[], query: string): T[] {
  const q = query.trim().toLowerCase();
  if (!q) return list;
  return list.filter((sig) => nameOf(sig).toLowerCase().includes(q) || (sig.comment ?? "").toLowerCase().includes(q));
}

/** Every version of one creation, oldest first, ending at the one given. */
export function versions<T extends Creation>(head: T, all: T[]): T[] {
  const by = new Map<string, T>();
  for (const sig of all) if (sig.action_hash) by.set(sig.action_hash, sig);
  const chain = [head];
  let at = head;
  for (let guard = 0; at.supersedes && guard < 50; guard++) {
    const before = by.get(at.supersedes);
    if (!before) break;
    chain.unshift(before);
    at = before;
  }
  return chain;
}

/** What has happened to a creation, newest first. */
export function happened(head: Creation, all: Creation[]): { at: number; line: string }[] {
  const chain = versions(head, all);
  const lines = chain.map((sig, i) => ({ at: sig.signed_at || 0, line: i === 0 ? "You signed it" : "You changed what you say" }));
  if (head.revoked) lines.push({ at: head.revoked_at || 0, line: "You withdrew it" });
  return lines.reverse();
}

/** Whether its picture can be changed: the format has had pictures since its third version. */
export const pictureCanChange = (sig: Creation): boolean => /^flowsta_signing_v1_(3|4|5)(@|$)/.test(String(sig.signing_app_id ?? ""));

export function sizeOf(bytes: number): string {
  if (bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  const i = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  return `${(bytes / Math.pow(1024, i)).toFixed(i > 0 ? 1 : 0).replace(/\.0$/, "")} ${units[i]}`;
}

export interface Issue {
  check_type: string;
  severity: string;
  description: string;
}

/** What the check of a file found, in one line, and whether it is something to know before signing. */
export function checkLine(report: { checks_performed: string[]; issues_found: Issue[] } | null, size: number, skippedAbove: number): { warn: boolean; line: string } {
  if (!report) return size > skippedAbove ? { warn: false, line: `${sizeOf(size)} · Too large to look inside, so it was not checked` } : { warn: false, line: sizeOf(size) };
  const concerns = report.issues_found.filter((i) => i.severity === "Warning" || i.severity === "Critical");
  if (concerns.length === 0) return { warn: false, line: `${sizeOf(size)} · Nothing hidden found in it` };
  return { warn: true, line: concerns.map((c) => c.description).join(" ") };
}

/** The line under the Sign button: what it uses of the month's signatures. */
export function usesLine(wanted: number, quota: { used: number; limit: number } | null): string {
  if (!quota || quota.limit <= 0) return "";
  const left = Math.max(0, quota.limit - quota.used);
  if (left <= wanted && left > 0 && wanted === 1) return "Uses your last signature this month.";
  return `Uses ${wanted} of your ${left} ${left === 1 ? "signature" : "signatures"} left this month.`;
}
