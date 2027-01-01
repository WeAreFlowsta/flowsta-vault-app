/**
 * How a team works, as it is printed or saved as a PDF: the same blocks as
 * on its page, every sentence of them, set as a document. It is on the page
 * all the time and shown only to the printer.
 */
import { component$ } from "@builder.io/qwik";
import type { Person } from "~/components/teams/BlockFields";
import { fullDid, shortDid } from "~/lib/agreements";
import { localDay } from "~/lib/dates";
import { LEGEND } from "~/components/teams/BlockPage";
import { blockTitle, roleKey, shownSays, type BlockOut, type PageStore } from "~/lib/team-page";
import { roleTitle } from "~/lib/team-words";
import { listed } from "~/lib/teams";

export const PageSheet = component$<{
  page: PageStore;
  version: string;
  /** By the names they have on paper: nobody is "You" there. */
  people: Person[];
  /** When this version was made, as it says itself, and who signed it. */
  made: string | null;
  signed: string[];
}>(({ page, version, people, made, signed }) => {
  const day = made ? localDay(Date.parse(made)) : "";
  const named = (one: Person) => (one.note ? `${one.name} (${one.note})` : one.name);
  /** The people a rule names, which its sentence does not. */
  const names = (block: BlockOut) =>
    [block.answers?.cannot_act, block.answers?.tie_breaker].flatMap((answer) => {
      const who = answer && typeof answer === "object" ? ((answer as { named?: string; who?: string }).named ?? (answer as { who?: string }).who) : undefined;
      return who ? [people.find((one) => one.did === who)?.name ?? shortDid(who)] : [];
    });
  const part = (block: BlockOut, number: number) => {
    const words = block.part === "words";
    const role = roleKey(block.part);
    const held = role === null ? [] : people.filter((one) => one.roles?.includes(role));
    return (
      <div key={number} class="v-print-part">
        <div class="v-print-heading">
          {number}. {blockTitle(block, page.blocks, page.is_a)}
        </div>
        {words && <p class="v-print-soft v-print-small">Words only</p>}
        {words ? <p class="v-print-para whitespace-pre-wrap break-words">{block.text}</p> : null}
        {words && <p class="v-print-soft v-print-small">End of words only</p>}
        {role !== null && block.about?.trim() && <p class="v-print-para break-words">{`\u201c${block.about.trim()}\u201d`}</p>}
        {!words &&
          shownSays(block, page.blocks, true).map((line, n) => (
            <p key={n} class="v-print-para break-words">
              {line}
            </p>
          ))}
        {(block.step?.words ?? []).map((one, n) => (
          <div key={n}>
            {one.heading?.trim() && <p class="v-print-para break-words">{one.heading}</p>}
            <p class="v-print-soft v-print-small">Words only, added then</p>
            <p class="v-print-para whitespace-pre-wrap break-words">{one.text}</p>
            <p class="v-print-soft v-print-small">End of words only</p>
          </div>
        ))}
        {names(block).map((name) => (
          <p key={name} class="v-print-para break-words">{`Named for it: ${name}.`}</p>
        ))}
        {role !== null && <p class="v-print-para break-words">{held.length > 0 ? `Now: ${listed(held.map(named))}.` : "Now: nobody."}</p>}
      </div>
    );
  };
  return (
    <div class="v-print-sheet hidden print:block" data-testid="team-print-sheet">
      <div class="text-center">
        <div class="v-print-kicker">How it works</div>
        <h1 class="v-print-title">{page.title}</h1>
        <div class="v-print-rule mx-auto" />
        <p class="v-print-soft v-print-small">{[page.is_a ? page.is_a.replace(/^./, (letter) => letter.toUpperCase()) : "", day ? `This version was made on ${day}` : ""].filter(Boolean).join(" · ")}</p>
        <p class="v-print-soft v-print-small">{LEGEND}</p>
        {signed.length > 0 && <p class="v-print-soft v-print-small">{`Signed by ${listed(signed)}.`}</p>}
      </div>
      {page.blocks.map((block, n) => part(block, n + 1))}
      {page.rest.filter((block) => block.says.length > 0).map((block, n) => part(block, page.blocks.length + n + 1))}
      <div class="v-print-part">
        <div class="v-print-heading">The people in it</div>
        <table class="v-print-table">
          <tbody>
            <tr>
              <th>Name</th>
              <th>As</th>
              <th>Identity</th>
            </tr>
            {people.map((one) => (
              <tr key={one.did}>
                <td>{named(one)}</td>
                <td>{(one.roles ?? []).map(roleTitle).join(", ")}</td>
                <td class="v-print-tiny break-all">{fullDid(one.did)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div class="v-print-foot v-print-together">
        <p class="break-all">Fingerprint of this version: {version}</p>
        <p>Printed on {localDay(Date.now())}. A printed copy proves nothing by itself. The signatures are in the history of this team, in the Flowsta Vault of everyone in it.</p>
      </div>
    </div>
  );
});
