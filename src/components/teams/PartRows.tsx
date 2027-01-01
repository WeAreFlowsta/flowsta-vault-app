/**
 * What a new version of a team's agreement changes, part by part: for
 * whoever writes it, for everyone else who signs it, and in the history.
 */
import { component$ } from "@builder.io/qwik";
import { WordsOnly } from "~/components/ui/Blocks";
import { lineMark, wordChanges, type ReviewPart } from "~/lib/team-page";

/** One text against the one before it: what is new is underlined, what is gone is struck out. */
const Against = component$<{ before: string | null; now: string | null }>(({ before, now }) => (
  <p class="m-0 whitespace-pre-wrap [overflow-wrap:anywhere]">
    {wordChanges(before ?? "", now ?? "").map((one, n) =>
      one.change === "added" ? (
        <ins key={n} class="rounded-[4px] bg-selected font-medium text-fg underline decoration-2 underline-offset-[3px]">
          <span class="sr-only">New: </span>
          {lineMark(one.text)}
          {one.text}
        </ins>
      ) : one.change === "removed" ? (
        <del key={n} class="text-fg-2 line-through decoration-2">
          <span class="sr-only">Before: </span>
          {lineMark(one.text)}
          {one.text}
        </del>
      ) : (
        <span key={n}>{one.text}</span>
      ),
    )}
  </p>
));

/** `small`: in a card beside a page, or in a list. */
export const PartRows = component$<{ parts: ReviewPart[]; small?: boolean }>(({ parts, small }) => (
  <>
    {parts.map((part, i) => (
      <div key={part.id} class="contents">
        {part.follows && !parts[i - 1]?.follows && (
          <div class={["pb-1 pt-4", i > 0 && "border-t border-inset-line"]} data-testid="team-page-follows">
            <b class="text-[17px] font-semibold text-fg">{i > 0 ? "This changes with it" : "This changes"}</b>
          </div>
        )}
        <div class={["flex flex-col", small ? "gap-1 py-2" : "gap-1.5 py-[9px]", i > 0 && part.follows === parts[i - 1].follows && "border-t border-inset-line"]} data-testid="team-page-review-part" data-part={part.id}>
          <div class="flex flex-wrap items-center justify-between gap-x-3">
            <h3 class={`m-0 flex flex-wrap items-center gap-[9px] font-bold leading-[1.3] text-fg [overflow-wrap:anywhere] ${small ? "text-[15.5px]" : "py-[7px] text-[18px]"}`}>
              {part.number && <span class="font-semibold tabular-nums text-fg-2">{part.number}</span>}
              {part.title}
              {part.words && <WordsOnly />}
            </h3>
            <span class={`font-medium text-fg-2 ${small ? "text-[13.5px]" : "text-[15px]"}`}>{part.what}</span>
          </div>
          <div class={`flex max-w-[66ch] flex-col gap-1.5 text-fg ${small ? "text-[14.5px] leading-[1.5]" : "pb-1.5 text-[16.5px] leading-[1.55]"}`}>
            {part.lines.map((line, n) => (
              <Against key={n} before={line.before} now={line.now} />
            ))}
            {part.note && <p class="m-0 text-fg-2">{part.note}</p>}
            {part.words && part.what !== "Taken out" && <small class="text-sm text-fg-2">Words everyone signs. Flowsta Vault does not check them.</small>}
          </div>
        </div>
      </div>
    ))}
  </>
));
