// The signature list as this Vault last had it, so a returning person sees
// it at once while a background fetch refreshes it. The Vault keeps it in
// one of the identity's own encrypted files: it holds the names of signed
// files and what was said about them.
//
// It is asked for and kept by agent_pub_key. The Vault answers only for the
// identity that is open, so no list ever shows under another one.

import { invoke } from "@tauri-apps/api/core";

// Until 2.0 the list was in the window's own storage, readable by any
// program on the account.
const FROM_BEFORE = ["flowsta_vault_sigs_v2_", "flowsta_vault_recent_signatures_v1"];

// The open identity. Set when the vault unlocks (or the app starts already
// unlocked), cleared on reset.
let activeAgent: string | null = null;
// One write after the other, so the last one is the one that stays.
let writing: Promise<unknown> = Promise.resolve();

function forgetFromBefore(): void {
  try {
    const keys = Array.from({ length: localStorage.length }, (_, i) => localStorage.key(i));
    for (const k of keys) if (k && FROM_BEFORE.some((start) => k.startsWith(start))) localStorage.removeItem(k);
  } catch {
    // no storage: nothing to forget
  }
}

/** Keep and read the list for this identity until it changes or is cleared. */
export function setActiveSignatureAgent(agentKey: string): void {
  activeAgent = agentKey;
  forgetFromBefore();
}

/**
 * One row per signature across the two Holochain lines. A record carried
 * to the 0.7 line is a new record there (its own action hash) that names
 * the 0.6 original in `original_action_hash`; the Vault's merge returns
 * the carried copy in place of the original, but a list that was cached
 * before the move still holds the original under its 0.6 hash. Drop every
 * row another row names as its original, so the two never count twice.
 */
export function dropCarriedOriginals<T extends { action_hash?: string; original_action_hash?: string }>(sigs: T[]): T[] {
  const originals = new Set(
    sigs.map((s) => s.original_action_hash).filter((h): h is string => typeof h === "string" && h.length > 0),
  );
  if (originals.size === 0) return sigs;
  return sigs.filter((s) => !s.action_hash || !originals.has(s.action_hash));
}

/**
 * One row per original across everything the page holds. Every device of
 * an identity carries the same record itself (the DNA's idempotency is per
 * witness), so a three-device identity's own list and its linked-agent
 * list together held three copies of each web-era signature, and the
 * Overview counted them all (Team Flowsta, beta13, 2026-10-28). The Vault
 * collapses each list it returns; this collapses across the two, and
 * across a cache written before the fix. The first copy seen stays; a
 * `supersedes` naming a dropped copy is re-pointed at the kept one, and
 * `superseded_by` is recomputed over the result so an amendment and its
 * original never both read as current.
 */
interface Revocable { revoked?: boolean; revoked_at?: number | null; revocation_reason?: string | null }

export function oneCopyPerOriginal<T extends { action_hash?: string | null; original_action_hash?: string | null; supersedes?: string | null; superseded_by?: string | null }>(sigs: T[]): T[] {
  const keptFor = new Map<string, string>();
  const droppedToKept = new Map<string, string>();
  const out: T[] = [];
  for (const s of sigs) {
    const original = s.original_action_hash;
    const hash = s.action_hash;
    if (original && hash) {
      const kept = keptFor.get(original);
      if (kept) {
        droppedToKept.set(hash, kept);
        // Revoked on any copy is revoked: the copy that stays says so.
        const at = out.findIndex((have) => have.action_hash === kept);
        const [gone, stays] = [s as Revocable, out[at] as Revocable | undefined];
        if (gone.revoked === true && stays && stays.revoked !== true) out[at] = { ...out[at], revoked: true, revoked_at: gone.revoked_at ?? null, revocation_reason: gone.revocation_reason ?? null } as T;
        continue;
      }
      keptFor.set(original, hash);
    }
    out.push(s);
  }
  if (droppedToKept.size === 0) return sigs;
  const repointed = out.map((s) => (s.supersedes && droppedToKept.has(s.supersedes) ? { ...s, supersedes: droppedToKept.get(s.supersedes)! } : s));
  const supersededBy = new Map<string, string>();
  for (const s of repointed) if (s.supersedes && s.action_hash) supersededBy.set(s.supersedes, s.action_hash);
  return repointed.map((s) => {
    const by = s.action_hash ? supersededBy.get(s.action_hash) : undefined;
    if (by === s.superseded_by || (!by && !s.superseded_by)) return s;
    return { ...s, superseded_by: by ?? null };
  });
}

export function persistSignaturesCache(sigs: unknown[]): void {
  const agent = activeAgent;
  if (!agent) return; // no identity registered: nothing to keep it under
  const signatures = JSON.parse(JSON.stringify(sigs));
  writing = writing.then(() => invoke("keep_signature_list", { agent, signatures })).catch(() => {});
}

export async function hydrateSignaturesCache<T = unknown>(): Promise<T[]> {
  const agent = activeAgent;
  if (!agent) return [];
  const kept = await invoke<T[]>("kept_signature_list", { agent }).catch(() => []);
  return Array.isArray(kept) && agent === activeAgent ? kept : [];
}

/**
 * Forget the open identity, for a reset; its file goes with its folder.
 * Never on Lock Vault.
 */
export function clearSignaturesCache(): void {
  activeAgent = null;
  forgetFromBefore();
}
