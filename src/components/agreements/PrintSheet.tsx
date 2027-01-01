/**
 * An agreement as it is printed or saved as a PDF: one document in ink on
 * paper, set as a contract is and not as the screen. It is on the page all
 * the time and shown only to the printer.
 */
import { component$ } from "@builder.io/qwik";
import {
  fullDid,
  outsideClauses,
  signsForWords,
  stateOf,
  type Detail,
  type PartyRow,
  type Section,
} from "~/lib/agreements";
import { LineWords } from "./ClauseList";
import { localDay } from "~/lib/dates";
import { aboutLine, namedLine, sectionIs } from "~/lib/team-words";

const SIGNED: Record<PartyRow["state"], string> = {
  waiting: "Not signed yet",
  signed: "Signed",
  declined: "Declined",
  held_open: "Not named yet",
};

const day = localDay;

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
    const sections = summary?.in_order ?? [];
    // What belongs to no clause, after them and without a number.
    const after: { title: string; lines: string[] }[] = [
      {
        // Who holds each part is said under "Between": the summary's
        // first lines, one a part, are left out here.
        title: "Signing",
        lines: summary
          ? outsideClauses(summary).slice(
              new Set(row.parties.flatMap((p) => p.role.split(", "))).size,
            )
          : [],
      },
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
      {
        title: "Definitions",
        lines: (summary?.terms ?? []).map(
          (t) =>
            `"${t.term}" is defined in clause ${t.defined_at}${t.heading ? ` (${t.heading})` : ""}.`,
        ),
      },
      {
        title: "What each role is there for",
        lines: (detail.team?.about ?? []).map(aboutLine),
      },
      {
        title: "Who it names",
        lines: (detail.team?.named ?? []).map((one) => namedLine(one.what, fullDid(one.who))),
      },
    ].filter((c) => c.lines.length > 0);
    // In a team's agreement, what its people wrote is marked at both ends.
    const marks = (section: Section) => {
      const is = detail.team ? sectionIs(section, detail.team) : null;
      return { start: is === "words" ? "Words only" : is === "rule" ? "A rule" : null, end: is === "words" ? "Words only" : null };
    };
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
              <strong>{nameOf(p)}</strong>
              {signsForWords(p) ? `, signing for ${signsForWords(p)}` : ""} (
              {part(p.role)})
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

        {sections.map((section) => (
          <div key={section.number} class="v-print-part">
            <div class="v-print-heading">
              {section.number}. {section.heading ?? ""}
            </div>
            {marks(section).start && <p class="v-print-soft v-print-small">{marks(section).start}</p>}
            {section.lines.map((line) => (
              <div
                key={line.reference + line.level}
                class={`v-print-clause v-print-level-${line.level}`}
              >
                <span class="v-print-number">{line.number}</span>
                <div class="whitespace-pre-wrap break-words">
                  <LineWords line={line} paper />
                </div>
              </div>
            ))}
            {section.table && (
              <table class="v-print-table">
                <tbody>
                  {section.table.rows.map((row, r) => (
                    <tr key={r}>
                      {row.map((cell, c) =>
                        section.table!.header && r === 0 ? (
                          <th key={c}>{cell}</th>
                        ) : (
                          <td key={c}>{cell}</td>
                        ),
                      )}
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
            {marks(section).end && <p class="v-print-soft v-print-small">{marks(section).end}</p>}
          </div>
        ))}

        {after.map((part) => (
          <div key={part.title} class="v-print-part">
            <div class="v-print-heading">{part.title}</div>
            {part.lines.map((line) => (
              <p key={line} class="v-print-para break-words">
                {line}
              </p>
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
                {signsForWords(p) && (
                  <div class="v-print-small">for {signsForWords(p)}</div>
                )}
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
