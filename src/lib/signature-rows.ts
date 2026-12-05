/**
 * The Signatures lists: one row per thing signed.
 *
 * A file that was amended twelve times is one row that opens to its earlier
 * signatures; an agreement or a team is one row however many signatures were
 * made on it. Today every record is a file's. A record of another kind names
 * it in `kind` and names what it was made on in `thing_id`, and takes its
 * place in the same list.
 */

export type SignatureKind = "file" | "agreement" | "team";

export const KIND_LABEL: Record<SignatureKind, string> = {
  file: "Files",
  agreement: "Agreements",
  team: "Teams",
};

const KIND_ORDER: SignatureKind[] = ["file", "agreement", "team"];

export interface SignedRecord {
  action_hash?: string | null;
  file_hash?: string | null;
  signed_at?: number | null;
  supersedes?: string | null;
  superseded_by?: string | null;
  revoked?: boolean;
  kind?: string | null;
  thing_id?: string | null;
  title?: string | null;
  fileName?: string | null;
  comment?: string | null;
  intent?: string | null;
  tags?: string[] | null;
}

export interface SignatureRow<T extends SignedRecord = SignedRecord> {
  /** Stable for the life of the thing: the list is keyed by it. */
  key: string;
  kind: SignatureKind;
  /** The signature that stands now. */
  current: T;
  /** Every earlier signature on the same thing, newest first. */
  earlier: T[];
  /** True when the signature that stands was revoked. */
  revoked: boolean;
  /** When the thing was last signed. The list is ordered by it. */
  lastSignedAt: number;
}

export function kindOf(record: SignedRecord): SignatureKind {
  return record.kind === "agreement" || record.kind === "team" ? record.kind : "file";
}

const when = (record: SignedRecord) => record.signed_at || 0;

/** One row per thing, the most recently signed first. */
export function rowsFrom<T extends SignedRecord>(records: T[]): SignatureRow<T>[] {
  const byHash = new Map<string, T>();
  for (const r of records) if (r.action_hash) byHash.set(r.action_hash, r);

  const rows = new Map<string, SignatureRow<T>>();
  for (const head of records) {
    if (head.superseded_by) continue;
    const kind = kindOf(head);

    // The signatures this one replaced, walked back through `supersedes`.
    const chain: T[] = [];
    const seen = new Set<string>();
    let cursor: T | undefined = head;
    while (cursor?.supersedes && !seen.has(cursor.supersedes)) {
      seen.add(cursor.supersedes);
      cursor = byHash.get(cursor.supersedes);
      if (cursor) chain.push(cursor);
    }

    // A file's row is its own chain of amendments. An agreement or a team
    // is one row for every signature made on it.
    const first = chain.length > 0 ? chain[chain.length - 1] : head;
    const key =
      kind !== "file" && head.thing_id
        ? `${kind}:${head.thing_id}`
        : `${kind}:${first.action_hash || head.action_hash || `${head.file_hash}:${when(head)}`}`;

    const row = rows.get(key);
    if (!row) {
      rows.set(key, { key, kind, current: head, earlier: chain, revoked: !!head.revoked, lastSignedAt: when(head) });
      continue;
    }
    const all = [row.current, ...row.earlier, head, ...chain].sort((a, b) => when(b) - when(a));
    row.current = all[0];
    row.earlier = all.slice(1);
    row.revoked = !!all[0].revoked;
    row.lastSignedAt = when(all[0]);
  }
  return [...rows.values()].sort((a, b) => b.lastSignedAt - a.lastSignedAt);
}

/** The kinds present, in the order the filter shows them. */
export function kindsIn(rows: SignatureRow[]): SignatureKind[] {
  return KIND_ORDER.filter((kind) => rows.some((row) => row.kind === kind));
}

function words(record: SignedRecord): string {
  return [record.title, record.fileName, record.comment, record.intent, record.file_hash, ...(record.tags || [])]
    .filter(Boolean)
    .join("\n")
    .toLowerCase();
}

/** True when every word typed is found somewhere on the row, in what
 *  stands now or in what it replaced. */
export function matches(row: SignatureRow, query: string): boolean {
  const asked = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (asked.length === 0) return true;
  const text = [row.current, ...row.earlier].map(words).join("\n");
  return asked.every((word) => text.includes(word.replace(/^#/, "")));
}

export function pick<T extends SignedRecord>(
  rows: SignatureRow<T>[],
  want: { kind?: SignatureKind | null; query?: string },
): SignatureRow<T>[] {
  return rows.filter((row) => (!want.kind || row.kind === want.kind) && matches(row, want.query || ""));
}
