/**
 * Clauses with their numbers, as the screen shows them. The numbers come
 * from the library and are never typed: a clause's number is its place in
 * the agreement.
 */
import { component$ } from "@builder.io/qwik";
import type { ClauseLine, Section, TermShown } from "~/lib/agreements";

const INDENT = { 1: "", 2: "pl-6", 3: "pl-12" } as const;

/**
 * A line of the author's words: bold and italic, a reference as the number
 * it points at, and a defined term with what it means. On paper a reference
 * and a term are words like the rest.
 */
export const LineWords = component$<{
  line: ClauseLine;
  /** What each defined term means, by the term. */
  meanings?: Record<string, string>;
  paper?: boolean;
}>(({ line, meanings, paper }) => {
  if (!line.pieces?.length) return <>{line.text}</>;
  return (
    <>
      {line.pieces.map((piece, i) => {
        const shape = `${piece.bold ? "font-bold" : ""} ${piece.italic ? "italic" : ""}`;
        if (paper) {
          return (
            <span key={i} class={shape}>
              {piece.text}
            </span>
          );
        }
        if (piece.refers_to) {
          const clause = piece.refers_to.match(/^\d+/)?.[0] ?? "";
          return (
            <button
              key={i}
              type="button"
              class={`cursor-pointer text-link underline hover:text-link-hover ${shape}`}
              data-testid="agreement-clause-link"
              onClick$={() =>
                document
                  .getElementById(`agreement-clause-${clause}`)
                  ?.scrollIntoView({ behavior: "smooth", block: "start" })
              }
            >
              {piece.text}
            </button>
          );
        }
        if (piece.term) {
          return (
            <span
              key={i}
              class={`cursor-help underline decoration-fg-2 decoration-dotted underline-offset-4 ${shape}`}
              title={meanings?.[piece.term]}
              data-testid="agreement-term"
            >
              {piece.text}
            </span>
          );
        }
        return (
          <span key={i} class={shape}>
            {piece.text}
          </span>
        );
      })}
    </>
  );
});

/** What each defined term means, for showing where it is used. */
export function meaningsOf(
  terms: TermShown[] | undefined,
): Record<string, string> {
  return Object.fromEntries(
    (terms ?? []).map((t) => [t.term, `Clause ${t.defined_at}: ${t.text}`]),
  );
}

export const ClauseList = component$<{
  sections: Section[];
  terms?: TermShown[];
  /** Says under each clause whether it is a rule or the author's words. */
  tagged?: boolean;
}>(({ sections, terms, tagged }) => {
  const meanings = meaningsOf(terms);
  return (
    <div class="flex flex-col gap-4" data-testid="agreement-clauses">
      {sections.map((section) => (
        <div
          key={section.number}
          id={`agreement-clause-${section.number}`}
          class="flex scroll-mt-4 flex-col gap-1.5"
          data-testid="agreement-clause"
        >
          <span class="text-[15px] font-bold text-fg">
            <span class="tabular-nums">{section.number}.</span>{" "}
            {section.heading ?? ""}
          </span>
          {tagged && (
            <span
              class="text-[13px] text-fg-2"
              data-testid="agreement-clause-kind"
            >
              {section.written
                ? "In the author's words."
                : section.kind === "promise"
                  ? "A promise. The Vault keeps track of it."
                  : "A rule. The Vault enforces it."}
            </span>
          )}
          {section.lines.map((line) => (
            <div
              key={line.reference + line.level}
              class={`flex gap-2.5 text-[15px] text-fg ${INDENT[line.level]}`}
            >
              {line.number && (
                <span class="shrink-0 tabular-nums text-fg-2">
                  {line.number}
                </span>
              )}
              <p class="min-w-0 whitespace-pre-wrap break-words">
                <LineWords line={line} meanings={meanings} />
              </p>
            </div>
          ))}
          {section.table && (
            <div class="overflow-x-auto">
              <table
                class="w-full border-collapse text-left text-[15px] text-fg"
                data-testid="agreement-table"
              >
                <tbody>
                  {section.table.rows.map((row, r) => (
                    <tr key={r}>
                      {row.map((cell, c) =>
                        section.table!.header && r === 0 ? (
                          <th
                            key={c}
                            class="border border-line px-3 py-2 align-top font-bold break-words"
                          >
                            {cell}
                          </th>
                        ) : (
                          <td
                            key={c}
                            class="border border-line px-3 py-2 align-top break-words"
                          >
                            {cell}
                          </td>
                        ),
                      )}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
      ))}
    </div>
  );
});
