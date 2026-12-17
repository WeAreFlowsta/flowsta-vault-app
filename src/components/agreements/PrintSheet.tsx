/**
 * An agreement as it is printed or saved as a PDF: one document in ink on
 * paper, set as a contract is and not as the screen. It is on the page all
 * the time and shown only to the printer.
 */
import { component$ } from "@builder.io/qwik";
import { fullDid, stateOf, type Detail, type PartyRow } from "~/lib/agreements";

const SIGNED: Record<PartyRow["state"], string> = {
  waiting: "Not signed yet",
  signed: "Signed",
  declined: "Declined",
  held_open: "Not named yet",
};

const day = (ms: number) =>
  new Date(ms).toLocaleDateString(undefined, {
    year: "numeric",
    month: "long",
    day: "numeric",
  });

/** A part's name as it is read in a sentence: "the Client". */
const part = (role: string) => {
  const words = role.replace(/_/g, " ").trim();
  return `the ${words.charAt(0).toUpperCase()}${words.slice(1)}`;
};

export const PrintSheet = component$<{ detail: Detail; now: number }>(
  ({ detail, now }) => {
    const { row, checked } = detail;
    const summary = checked.summary;
    const doc = (detail.document ?? {}) as Record<string, unknown>;
    const madeAt =
      typeof doc.made_at === "string" ? Date.parse(doc.made_at) : NaN;
    const draft = row.state === "draft";
    const nameOf = (p: PartyRow) =>
      p.kind === "open"
        ? p.who || "A person not named yet"
        : p.kind === "team"
          ? `A team (${p.who.slice(0, 8)})`
          : (p.name ??
            (p.is_me && row.made_by_me ? detail.maker_name : null) ??
            fullDid(p.who));
    const clauses: { title: string; lines?: string[]; written?: boolean }[] = [
      { title: "What is promised", lines: summary?.promised ?? [] },
      { title: "Terms", lines: summary?.enforced ?? [] },
      { title: "AI named in this agreement", lines: summary?.ais ?? [] },
      { title: "In the parties' own words", written: true },
      {
        title: "If the words and the terms disagree",
        lines: summary?.which_wins ?? [],
      },
      {
        title: "Attached files",
        lines: (summary?.attachments ?? []).map(
          (a) => `${a.name} (SHA-256 ${a.sha256})`,
        ),
      },
    ].filter((c) =>
      c.written
        ? (summary?.written.length ?? 0) > 0
        : (c.lines?.length ?? 0) > 0,
    );
    return (
      <div
        class="v-print-sheet hidden print:block"
        data-testid="agreement-print-sheet"
      >
        <div class="text-center">
          <div class="v-print-kicker">
            {draft ? "Draft agreement" : "Agreement"}
          </div>
          <h1 class="v-print-title">{row.title}</h1>
          <div class="v-print-rule mx-auto" />
          <p class="v-print-soft v-print-small">
            {Number.isNaN(madeAt) ? "" : `${day(madeAt)} · `}
            {draft ? "Not sent, not signed" : stateOf(row, now).label}
          </p>
        </div>

        <div class="v-print-part">
          <div class="v-print-heading">Between</div>
          {row.parties.map((p, i) => (
            <p key={p.role + p.who} class="v-print-para">
              <strong>{nameOf(p)}</strong> ({part(p.role)})
              {i < row.parties.length - 2
                ? ","
                : i === row.parties.length - 2
                  ? ", and"
                  : "."}
              {p.kind === "person" && (
                <span class="v-print-faint v-print-tiny block break-all">
                  {fullDid(p.who)}
                </span>
              )}
            </p>
          ))}
        </div>

        {clauses.map((clause, i) => (
          <div key={clause.title} class="v-print-part">
            <div class="v-print-heading">
              {i + 1}. {clause.title}
            </div>
            {clause.written
              ? (summary?.written ?? []).map((w, n) => (
                  <div key={n} class="v-print-clause">
                    <span class="v-print-number">
                      {i + 1}.{n + 1}
                    </span>
                    <div>
                      {w.heading && <strong>{w.heading}. </strong>}
                      <span class="whitespace-pre-wrap">{w.text}</span>
                    </div>
                  </div>
                ))
              : (clause.lines ?? []).map((line, n) => (
                  <div key={line} class="v-print-clause">
                    <span class="v-print-number">
                      {i + 1}.{n + 1}
                    </span>
                    <div class="break-words">{line}</div>
                  </div>
                ))}
          </div>
        ))}

        <div class="v-print-part v-print-together">
          <div class="v-print-heading">Signatures</div>
          <div class="grid grid-cols-2 gap-x-12 gap-y-8">
            {row.parties.map((p) => (
              <div key={p.role + p.who} class="v-print-together">
                <div class="v-print-signature">
                  {p.state === "signed" ? nameOf(p) : ""}
                </div>
                <div>
                  <strong>{nameOf(p)}</strong>, {part(p.role)}
                </div>
                <div class="v-print-soft v-print-small">
                  {draft ? "Not signed: a draft" : SIGNED[p.state]}
                  {p.state === "signed" ? " electronically" : ""}
                </div>
                {p.kind === "person" && (
                  <div class="v-print-faint v-print-tiny break-all">
                    {p.who}
                  </div>
                )}
              </div>
            ))}
          </div>
        </div>

        <div
          class="v-print-foot v-print-together"
          data-testid="agreement-print-foot"
        >
          {row.hash ? (
            <p class="break-all">Fingerprint of this agreement: {row.hash}</p>
          ) : (
            <p>A draft has no fingerprint: nothing here is signed.</p>
          )}
          <p>
            Printed on {day(now)}. A printed copy proves nothing by itself. The
            agreement's proof file does: anyone can check it at
            flowsta.com/check.
          </p>
        </div>
      </div>
    );
  },
);
