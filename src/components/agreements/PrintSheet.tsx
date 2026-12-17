/**
 * An agreement as it is printed or saved as a PDF: one sheet in black on
 * white, laid out as a document and not as the screen. It is on the page
 * all the time and shown only to the printer.
 */
import { component$ } from "@builder.io/qwik";
import { Logo } from "~/components/ui/Logo";
import {
  shortDid,
  stateOf,
  type Detail,
  type PartyRow,
} from "~/lib/agreements";

const PARTY_STATE: Record<PartyRow["state"], string> = {
  waiting: "Not signed yet",
  signed: "Signed",
  declined: "Declined",
  held_open: "Not named yet",
};

const SERIF = "font-family: Georgia, 'Times New Roman', serif";
const RULE = "border-color: #0e7490";

const day = (ms: number) =>
  new Date(ms).toLocaleDateString(undefined, {
    year: "numeric",
    month: "long",
    day: "numeric",
  });

export const PrintSheet = component$<{ detail: Detail; now: number }>(
  ({ detail, now }) => {
    const { row, checked } = detail;
    const summary = checked.summary;
    const doc = (detail.document ?? {}) as Record<string, unknown>;
    const madeAt =
      typeof doc.made_at === "string" ? Date.parse(doc.made_at) : NaN;
    const nameOf = (p: PartyRow) =>
      p.kind === "open"
        ? p.who || "Not named yet"
        : p.kind === "team"
          ? `A team (${p.who.slice(0, 8)})`
          : (p.name ??
            (p.is_me && row.made_by_me ? detail.maker_name : null) ??
            shortDid(p.who));
    const sections: { title: string; lines?: string[]; written?: boolean }[] = [
      { title: "What is promised", lines: summary?.promised ?? [] },
      { title: "What the Vault enforces", lines: summary?.enforced ?? [] },
      { title: "AIs named in it", lines: summary?.ais ?? [] },
      { title: "In the author's words", written: true },
      {
        title: "If the words and the rules disagree",
        lines: summary?.which_wins ?? [],
      },
      { title: "Notes", lines: summary?.notes ?? [] },
    ].filter((s) =>
      s.written
        ? (summary?.written.length ?? 0) > 0
        : (s.lines?.length ?? 0) > 0,
    );
    return (
      <div
        class="hidden bg-white text-black print:block"
        style="font-size: 11pt; line-height: 1.5"
        data-testid="agreement-print-sheet"
      >
        <div
          class="flex items-center justify-between border-b-2 pb-3"
          style={RULE}
        >
          <div class="flex items-center gap-2.5">
            <Logo size={24} whole />
            <span
              class="font-bold uppercase"
              style="letter-spacing: 0.28em; font-size: 9pt"
            >
              Agreement
            </span>
          </div>
          <span
            class="font-bold uppercase"
            style="letter-spacing: 0.18em; font-size: 9pt"
          >
            {row.state === "draft"
              ? "Draft, not sent"
              : stateOf(row, now).label}
          </span>
        </div>

        <h1
          class="mt-8 break-words font-bold"
          style={`${SERIF}; font-size: 28pt; line-height: 1.15`}
        >
          {row.title}
        </h1>
        {(detail.maker_name || !Number.isNaN(madeAt)) && (
          <p class="mt-2" style="color: #444; font-size: 10pt">
            {detail.maker_name ? `Made by ${detail.maker_name}` : "Made"}
            {Number.isNaN(madeAt) ? "" : ` on ${day(madeAt)}`}
          </p>
        )}

        <div class="mt-8">
          <div
            class="font-bold uppercase"
            style="letter-spacing: 0.18em; font-size: 8.5pt; color: #0e7490"
          >
            Between
          </div>
          <table class="mt-2 w-full border-collapse">
            <tbody>
              {row.parties.map((p) => (
                <tr
                  key={p.role + p.who}
                  class="border-b"
                  style="border-color: #d4d4d4"
                >
                  <td
                    class="w-1/4 py-2 pr-4 align-top capitalize"
                    style="color: #444"
                  >
                    {p.role.replace(/_/g, " ")}
                  </td>
                  <td class="py-2 pr-4 align-top">
                    <div class="font-bold" style={SERIF}>
                      {nameOf(p)}
                    </div>
                    {p.kind === "person" && (
                      <div
                        class="break-all font-mono"
                        style="font-size: 7.5pt; color: #666"
                      >
                        {p.who}
                      </div>
                    )}
                  </td>
                  <td class="w-1/5 py-2 text-right align-top font-bold">
                    {row.state === "draft" ? "" : PARTY_STATE[p.state]}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>

        {sections.map((section, i) => (
          <div key={section.title} class="mt-7" style="break-inside: avoid">
            <div class="flex items-baseline gap-3">
              <span
                class="font-bold"
                style={`${SERIF}; font-size: 16pt; color: #0e7490`}
              >
                {i + 1}
              </span>
              <span class="font-bold" style={`${SERIF}; font-size: 14pt`}>
                {section.title}
              </span>
            </div>
            {section.written ? (
              <div class="mt-2 flex flex-col gap-3 pl-7" style={SERIF}>
                {(summary?.written ?? []).map((part, n) => (
                  <div key={n}>
                    {part.heading && (
                      <div class="font-bold">{part.heading}</div>
                    )}
                    <div class="whitespace-pre-wrap">{part.text}</div>
                  </div>
                ))}
              </div>
            ) : (
              <ul
                class="mt-2 flex list-disc flex-col gap-1 pl-12"
                style={SERIF}
              >
                {(section.lines ?? []).map((line) => (
                  <li key={line}>{line}</li>
                ))}
              </ul>
            )}
          </div>
        ))}

        {(summary?.attachments.length ?? 0) > 0 && (
          <div class="mt-7" style="break-inside: avoid">
            <div class="font-bold" style={`${SERIF}; font-size: 14pt`}>
              Attached files
            </div>
            {(summary?.attachments ?? []).map((a) => (
              <div key={a.sha256} class="mt-1.5">
                <span style={SERIF}>{a.name}</span>
                <div
                  class="break-all font-mono"
                  style="font-size: 7.5pt; color: #666"
                >
                  SHA-256 {a.sha256}
                </div>
              </div>
            ))}
          </div>
        )}

        <div class="mt-10 grid grid-cols-2 gap-x-10 gap-y-8">
          {row.parties.map((p) => (
            <div key={p.role + p.who} style="break-inside: avoid">
              <div
                class="flex h-12 items-end border-b pb-1 font-bold"
                style={`border-color: #000; ${SERIF}`}
              >
                {p.state === "signed" ? `Signed in Flowsta Vault` : ""}
              </div>
              <div class="mt-1 font-bold">{nameOf(p)}</div>
              <div class="capitalize" style="color: #444; font-size: 9.5pt">
                {p.role.replace(/_/g, " ")}
              </div>
            </div>
          ))}
        </div>

        <div
          class="mt-10 border-t-2 pt-3"
          style={`${RULE}; font-size: 8pt; color: #444; break-inside: avoid`}
          data-testid="agreement-print-foot"
        >
          {row.hash ? (
            <>
              <div
                class="font-bold uppercase"
                style="letter-spacing: 0.18em; color: #0e7490"
              >
                Fingerprint of this agreement
              </div>
              <div class="break-all font-mono">{row.hash}</div>
            </>
          ) : (
            <div class="font-bold">
              A draft has no fingerprint: nothing here is signed.
            </div>
          )}
          <p class="mt-2">
            Printed from Flowsta Vault on {day(now)}. A printed copy proves
            nothing by itself. The proof file does: anyone can check it at
            flowsta.com/check.
          </p>
        </div>
      </div>
    );
  },
);
