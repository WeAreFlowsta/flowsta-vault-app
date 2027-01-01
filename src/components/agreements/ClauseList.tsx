/**
 * Clauses with their numbers, as the screen shows them. The numbers come
 * from the library and are never typed: a clause's number is its place in
 * the agreement.
 */
import { component$, type QRL, type Signal } from "@builder.io/qwik";
import { Button } from "~/components/ui/Button";
import type {
  ClauseLine,
  Comment,
  Detail,
  News,
  Section,
  TableRow,
  TermShown,
} from "~/lib/agreements";
import { MAX_COMMENT, commentBy, isNewComment } from "~/lib/agreements";
import { sectionIs } from "~/lib/team-words";
import { unseen } from "~/lib/versions";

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

/**
 * What the parties said about one clause, or about the agreement as a
 * whole. Set apart from the clauses: these are a person's words, and no
 * part of what anyone signs.
 */
export const Comments = component$<{
  said: Comment[];
  /** What arrived since this was last opened: those comments say "New". */
  news?: News[];
}>(({ said, news }) =>
  said.length === 0 ? null : (
    <div
      class="flex flex-col gap-1.5 border-l-2 border-line pl-3"
      data-testid="agreement-comments"
    >
      {said.map((one, i) => (
        <p
          key={i}
          dir="auto"
          class="min-w-0 break-words text-[14px] text-fg-2"
          data-testid="agreement-comment-line"
        >
          {isNewComment(one, news) && (
            <span class="font-bold text-fg" data-testid="agreement-comment-new">
              New.{" "}
            </span>
          )}
          <span class="font-bold">Comment from {commentBy(one)}:</span>{" "}
          {one.text}
        </p>
      ))}
    </div>
  ),
);

/** A comment being written: the clause it is on (0 the whole agreement, null none), its words, and sending it. */
export interface Say {
  on: Signal<number | null>;
  text: Signal<string>;
  busy: boolean;
  onSend$: QRL<() => void>;
}

/** The field a comment is written in, under what it is about. */
export const SayForm = component$<{ label: string; say: Say }>(({ label, say }) => (
  <div class="flex flex-col gap-2.5" data-testid="agreement-comment-open">
    <textarea
      rows={3}
      maxLength={MAX_COMMENT}
      aria-label={label}
      value={say.text.value}
      class="v-focus w-full rounded-[18px] border border-control-line bg-field px-[18px] py-3 text-base text-fg"
      data-testid="agreement-comment-field"
      onInput$={(_, el) => (say.text.value = el.value)}
    />
    <p class="text-[13.5px] text-fg-2">Everyone in this agreement sees it. It is not part of what anyone signs.</p>
    <div class="flex flex-wrap justify-end gap-2.5">
      <Button kind="quiet" disabled={say.busy} onClick$={() => (say.on.value = null)}>
        Cancel
      </Button>
      <Button disabled={say.busy || say.text.value.trim() === ""} onClick$={say.onSend$} data-testid="agreement-comment-send">
        Comment
      </Button>
    </div>
  </div>
));

/** What each defined term means, for showing where it is used. */
export function meaningsOf(
  terms: TermShown[] | undefined,
): Record<string, string> {
  return Object.fromEntries(
    (terms ?? []).map((t) => [t.term, `Clause ${t.defined_at}: ${t.text}`]),
  );
}

/** A table's cell; beside the version before, what it said then stands struck before what it says now. */
const Cell = component$<{ cell: string; was?: string | null }>(
  ({ cell, was }) =>
    was === null || was === undefined ? (
      <>{cell}</>
    ) : (
      <>
        {was && <span class="v-removed">{was}</span>}
        {was && cell ? " " : ""}
        <span class="v-added">{cell}</span>
      </>
    ),
);

/** What each section is, under its heading. */
const SAYS = {
  words: "Words only",
  author: "In the author's words.",
  promise: "A promise. The Vault keeps track of it.",
  rule: "A rule. The Vault enforces it.",
};

/** How words read beside the version before. */
const MARK = { same: "", added: "v-added", removed: "v-removed" };

export const ClauseList = component$<{
  sections: Section[];
  terms?: TermShown[];
  /** Says under each clause whether it is a rule or the author's words. */
  tagged?: boolean;
  /** When it is a team's agreement: what its people wrote is then marked where it starts and where it ends. */
  team?: Detail["team"];
  /** What the parties said, shown under the clause each is about. */
  comments?: Comment[];
  news?: News[];
  /** While the agreement is open to comments: every clause has a comment button. */
  say?: Say;
}>(({ sections, terms, tagged, team, comments, news, say }) => {
  const meanings = meaningsOf(terms);
  return (
    <div class="flex flex-col" data-testid="agreement-clauses">
      {sections.map((section, at) => (
        <div
          key={`${at}:${section.number}`}
          id={
            section.change === "removed"
              ? undefined
              : `agreement-clause-${section.number}`
          }
          class={`grid scroll-mt-4 grid-cols-[30px_minmax(0,1fr)] gap-x-2 py-4 max-sm:grid-cols-[22px_minmax(0,1fr)] max-sm:gap-x-1.5 ${at > 0 ? "border-t border-inset-line" : ""}`}
          data-testid="agreement-clause"
          data-change={section.change}
        >
          <span class="font-semibold tabular-nums leading-[44px] text-fg-2">
            {section.change !== "removed" ? section.number : ""}
          </span>
          <div class="flex min-w-0 max-w-[66ch] flex-col gap-1.5">
          <div class="flex items-start justify-between gap-3">
          <h2
            class={`m-0 py-[9.5px] text-[19px] font-bold leading-[1.3] text-fg [overflow-wrap:anywhere] ${section.change === "removed" ? "v-removed" : ""}`}
          >
            {section.headingParts
              ? section.headingParts.map((part, i) => (
                  <span key={i} class={MARK[part.change ?? "same"]}>
                    {part.text}
                  </span>
                ))
              : (section.heading ?? "")}
          </h2>
          {say && section.change !== "removed" && (
            <button
              type="button"
              class="v-focus -mr-2.5 flex h-11 w-11 flex-none items-center justify-center rounded-full text-fg-2 hover:bg-hover hover:text-fg"
              aria-label={`Comment on ${section.heading || `clause ${section.number}`}`}
              title="Comment"
              aria-expanded={say.on.value === section.number}
              data-testid="agreement-clause-comment"
              onClick$={() => {
                say.text.value = "";
                say.on.value = say.on.value === section.number ? null : section.number;
              }}
            >
              <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                <path d="M5 5h14a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1h-7l-4 4v-4H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z" />
              </svg>
            </button>
          )}
          </div>
          {section.change && (
            <span
              class="text-[13px] font-bold text-fg"
              data-testid="agreement-clause-change"
            >
              {section.change === "added"
                ? "New in this version."
                : "Taken out in this version."}
            </span>
          )}
          {section.moved && (
            <span
              class="text-[13px] font-bold text-fg"
              data-testid="agreement-clause-moved"
            >
              Moved in this version.
            </span>
          )}
          {tagged && (
            <span
              class="text-[13px] text-fg-2"
              data-testid="agreement-clause-kind"
            >
              {SAYS[sectionIs(section, team)]}
            </span>
          )}
          {section.lines.map((line, n) => (
            <div
              key={`${n}:${line.reference}:${line.level}`}
              class={`flex gap-2.5 text-[17px] leading-[1.65] text-fg ${INDENT[line.level]}`}
              data-change={
                line.change ??
                (line.parts?.some((part) => part.change)
                  ? "changed"
                  : undefined)
              }
            >
              {line.number && (
                <span class="shrink-0 tabular-nums text-fg-2">
                  {line.number}
                </span>
              )}
              <p
                class={`min-w-0 whitespace-pre-wrap break-words ${MARK[line.change ?? "same"]}`}
              >
                {line.parts ? (
                  line.parts.map((part, i) => (
                    <span
                      key={i}
                      class={`${MARK[part.change ?? "same"]} ${part.bold ? "font-bold" : ""} ${part.italic ? "italic" : ""}`}
                      title={
                        unseen(part)
                          ? "Spacing or a character that cannot be seen"
                          : undefined
                      }
                    >
                      {unseen(part) ? "\u2423" : ""}
                      {part.text}
                    </span>
                  ))
                ) : (
                  <LineWords line={line} meanings={meanings} />
                )}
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
                  {(
                    section.table.shown ??
                    section.table.rows.map(
                      (cells, r): TableRow => ({
                        cells,
                        head: section.table!.header && r === 0,
                      }),
                    )
                  ).map((row, r) => (
                    <tr key={r} data-change={row.change}>
                      {row.cells.map((cell, c) => (
                        <td
                          key={c}
                          class={`border border-line px-3 py-2 align-top break-words ${row.head ? "font-bold" : ""}`}
                        >
                          {row.change ? (
                            <span class={MARK[row.change]}>{cell}</span>
                          ) : (
                            <Cell cell={cell} was={row.was?.[c]} />
                          )}
                        </td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
              {section.table.headerChanged && (
                <p
                  class="mt-1.5 text-[13px] font-bold text-fg"
                  data-testid="agreement-table-header-changed"
                >
                  {section.table.header
                    ? "The first row now names the columns."
                    : "The first row no longer names the columns."}
                </p>
              )}
            </div>
          )}
          {tagged && sectionIs(section, team) === "words" && (
            <span class="text-[13px] font-semibold text-fg-2" data-testid="agreement-clause-words-end">
              Words only
            </span>
          )}
          {comments && section.change !== "removed" && (
            <Comments
              said={comments.filter((one) => one.on === section.number)}
              news={news}
            />
          )}
          {say && say.on.value === section.number && (
            <SayForm label={`Your comment on ${section.heading || `clause ${section.number}`}`} say={say} />
          )}
          </div>
        </div>
      ))}
    </div>
  );
});
