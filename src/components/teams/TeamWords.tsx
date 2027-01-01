/**
 * The words a team's people wrote beside its rules, and what each role is
 * there for. They are shown as typed and never as rules: each written part
 * says "Words only" where it starts and where it ends.
 */
import { component$ } from "@builder.io/qwik";
import { fullDid, type KnownPerson } from "~/lib/agreements";
import { namedLine, partLabel, roleTitle, type NamedPerson, type RoleAbout, type TeamWordsPart, type WordsChange } from "~/lib/team-words";
import { nameOf, type Changed } from "~/lib/teams";

const Only = component$(() => <span class="text-[13px] font-semibold text-fg-2">Words only</span>);

/** One written part, whole. */
export const WordsPart = component$<{ part: TeamWordsPart; gone?: boolean }>(({ part, gone }) => (
  <div class="flex flex-col gap-1 rounded-2xl bg-inset px-4 py-3" data-testid="team-words-part">
    <Only />
    {part.heading && <span class="text-[15.5px] font-semibold text-fg [overflow-wrap:anywhere]">{part.heading}</span>}
    <p class={`m-0 whitespace-pre-wrap text-[15px] [overflow-wrap:anywhere] ${gone ? "text-fg-2" : "text-fg"}`}>{part.text}</p>
    <Only />
  </div>
));

/** Everything a team's agreement says beside its rules, and who it names. Nothing where there is nothing. */
export const TeamWords = component$<{ words?: TeamWordsPart[]; about?: RoleAbout[]; named?: NamedPerson[]; me?: string; known?: KnownPerson[] }>(({ words = [], about = [], named = [], me = "", known = [] }) =>
  words.length + about.length + named.length === 0 ? null : (
    <div class="flex flex-col gap-3" data-testid="team-words">
      {named.map((one) => (
        <span key={one.what} class="flex flex-col text-[15px] text-fg [overflow-wrap:anywhere]" data-testid="team-words-named">
          {namedLine(one.what, one.name || nameOf(one.who, me, known))}
          <span class="break-all text-[13px] text-fg-2">{fullDid(one.who)}</span>
        </span>
      ))}
      {about.map((one) => (
        <span key={one.role} class="text-[15px] text-fg [overflow-wrap:anywhere]" data-testid="team-words-about">
          <b class="font-semibold">{roleTitle(one.role)}</b> is there for: {`\u201c${one.says}\u201d`}
        </span>
      ))}
      {words.length > 0 && <span class="text-[14.5px] text-fg-2">The team's own words. If they and the rules disagree, the rules win.</span>}
      {words.map((part, index) => (
        <WordsPart key={index} part={part} />
      ))}
    </div>
  ),
);

const place = (change: WordsChange) => (change.after ? `After ${partLabel(change.after)}` : "First on the page");

/** What a new version changes beside its rules. */
export const WordsChanges = component$<{ changed: Changed; tense: "would" | "did" }>(({ changed, tense }) => {
  const would = tense === "would";
  const words = changed.words ?? [];
  const added = words.filter((one) => one.now && !one.before);
  const edited = words.filter((one) => one.now && one.before);
  const gone = words.filter((one) => !one.now);
  return (
    <>
      {changed.held_more && !changed.unreadable && (
        <span class="text-sm text-fg" data-testid="team-changed-held-more">
          The version before held more than can be shown here. Everything the new one says is listed as new.
        </span>
      )}
      {(changed.about ?? []).map((one) => (
        <span key={one.role} class="text-sm text-fg [overflow-wrap:anywhere]" data-testid="team-changed-about">
          {one.now ? `What ${roleTitle(one.role)} is there for${would ? " would be" : " is"} \u201c${one.now}\u201d.` : `It ${would ? "would no longer say" : "no longer says"} what ${roleTitle(one.role)} is there for.`}
          {one.before && ` Before: \u201c${one.before}\u201d.`}
        </span>
      ))}
      {added.length > 0 && (
        <div class="flex flex-col gap-1.5" data-testid="team-changed-words-new">
          <span class="text-[13px] font-bold text-fg-2">New words</span>
          {added.map((one, index) => (
            <div key={index} class="flex flex-col gap-1">
              <WordsPart part={one.now!} />
              <span class="text-[13px] text-fg-2">{place(one)}</span>
            </div>
          ))}
        </div>
      )}
      {edited.length > 0 && (
        <div class="flex flex-col gap-1.5" data-testid="team-changed-words-edited">
          <span class="text-[13px] font-bold text-fg-2">Changed words</span>
          {edited.map((one, index) => (
            <div key={index} class="flex flex-col gap-1">
              <WordsPart part={one.now!} />
              <span class="text-[13px] text-fg-2">{place(one)}. Before:</span>
              <WordsPart part={one.before!} gone />
            </div>
          ))}
        </div>
      )}
      {gone.length > 0 && (
        <div class="flex flex-col gap-1.5" data-testid="team-changed-words-gone">
          <span class="text-[13px] font-bold text-fg-2">{would ? "Words it would no longer have" : "Words it no longer has"}</span>
          {gone.map((one, index) => (
            <WordsPart key={index} part={one.before!} gone />
          ))}
        </div>
      )}
      {(changed.moved ?? []).map((one, index) => (
        <span key={index} class="text-sm text-fg [overflow-wrap:anywhere]" data-testid="team-changed-moved">
          {`Moved: ${partLabel(one.what)}, now ${one.after ? `after ${partLabel(one.after)}` : "first"}.`}
        </span>
      ))}
    </>
  );
});
