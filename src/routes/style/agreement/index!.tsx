/**
 * The page inside one agreement, with an example agreement in each state.
 * Development build only. ?state=sign (default) | send | wait | force |
 * ended | version | request, ?theme=light for the light look.
 */
import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { Reading } from "~/components/agreements/Reading";
import type { AgreementRow, Detail, PartyRow, Section } from "~/lib/agreements";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";
const DAY = 24 * 60 * 60 * 1000;
const NOW = Date.UTC(2026, 11, 27, 9);
const ME = "did:flowsta:uhCAkExfGdNq8BKJ07due4XwN7yKmQXKnkALCiB2kXdzOWvYHA2tC";
const ADA = "did:flowsta:uhCAk7Qm2xVd3x4Zt9LrW2e8sPq1nB6cYhJ5uKfT0aRgMwEoD4iS";

const clause = (number: number, heading: string, written: boolean, kind: string, lines: string[]): Section => ({
  number,
  kind,
  heading,
  written,
  lines: lines.map((text, i) => ({ level: 1, number: lines.length > 1 ? `${number}.${i + 1}` : "", reference: `${number}.${i + 1}`, text })),
});

const CLAUSES: Section[] = [
  clause(1, "Definitions", true, "definitions", ['"Fee" means $1,200, paid in two parts.', '"Logo" means the mark, its colors and the files listed in clause 2.']),
  clause(2, "What is delivered", true, "clause", ["Ada delivers the Logo as vector files and three sizes of picture.", "Two rounds of changes are included."]),
  clause(3, "Payment", false, "promise", ["Sam Rivera pays Ada Moreau $600 by January 10, 2027.", "Sam Rivera pays Ada Moreau $600 when the files are handed over."]),
  clause(4, "Who owns it", true, "clause", ["Once the Fee is paid in full, the Logo belongs to Sam."]),
  clause(5, "Ending it", false, "ending", ["Either side can end it with 14 days' notice."]),
];

const party = (who: string, name: string | null, is_me: boolean, state: PartyRow["state"], signed_as: string | null): PartyRow => ({
  role: is_me ? "client" : "designer",
  kind: "person",
  who,
  name,
  signed_as,
  state,
  is_me,
  delivery: is_me ? null : "delivered",
});

function example(state: string): Detail {
  const mine = state === "send" || state === "wait";
  const signedBoth = state === "force" || state === "ended";
  const row = {
    key: "k",
    hash: "h",
    title: "Logo design",
    state: { sign: "waiting", request: "waiting", version: "waiting", send: "draft", wait: "partly_signed", force: "in_force", ended: "ended" }[state] ?? "waiting",
    parties: [
      party(ME, "@samrivera", true, state === "wait" || signedBoth ? "signed" : "waiting", state === "wait" || signedBoth ? "Sam Rivera" : null),
      party(ADA, "@ada-moreau", false, mine ? "waiting" : "signed", mine ? null : "Ada Moreau"),
    ],
    comments: state === "sign" ? [{ by: ADA, by_name: "Ada Moreau", by_me: false, on: 2, text: "Two rounds is what we said on the phone.", at: NOW - DAY }] : [],
    can_comment: state === "sign" || state === "wait" || state === "version",
    news: [],
    waiting_for_me: state === "sign" || state === "request" || state === "version",
    request: state === "request",
    second_use_at: null,
    replaces: state === "version" ? "before" : null,
    newer: null,
    made_by_me: mine,
    written_by_program: false,
    drafted_by: null,
    problems: 0,
    open_until: signedBoth || state === "send" ? null : NOW + 5 * DAY,
    ends_at: state === "ended" ? NOW - 20 * DAY : state === "force" ? NOW + 150 * DAY : null,
    updated_at: NOW,
  } as unknown as AgreementRow;
  return {
    row,
    document: {},
    checked: {
      ok: true,
      problems: [],
      to_give_back: "",
      hash: "h",
      title: "Logo design",
      before_sending: [],
      summary: {
        which_wins: ["Where the words and a rule disagree, the rule wins.", "Rules are the clauses marked as enforced by the Vault."],
        enforced: ["It comes into force when both have signed."],
        ais: [],
        public: "Only that it exists, the day each person signed, and a fingerprint of the text. Nobody else can read what it says.",
        written: [],
        attachments: state === "sign" ? [{ name: "Sketches.pdf", sha256: "9f2c4a7be1d05c88a3f6b1e7d4c2a9058e6f3b7a1c4d9e2f5a8b0c3d6e9f1a2b" }] : [],
        notes: [],
        promised: ["Sam Rivera pays Ada Moreau $600 by January 10, 2027."],
        in_order: CLAUSES,
        references: [],
        terms: [],
      },
    },
    came: mine ? "here" : "delivered",
    seal: signedBoth ? { state: "sealed", at: NOW - 30 * DAY } : null,
    before: state === "version" ? {} : null,
    before_in_order: null,
    cost: state === "sign" || state === "send" || state === "version" ? { kind: "own", left: 3, limit: 5 } : null,
    maker_name: mine ? "@samrivera" : "@ada-moreau",
    my_name: "Sam Rivera",
    seen: [],
    brought_from: null,
    team: null,
    promises: [],
    review: null,
    happened:
      state === "send"
        ? []
        : [
            { kind: "made", who: mine ? ME : ADA, who_name: mine ? null : "Ada Moreau", mine, at: NOW - 32 * DAY },
            { kind: "sign", who: mine ? ME : ADA, who_name: mine ? null : "Ada Moreau", mine, at: NOW - 32 * DAY },
            ...(signedBoth ? [{ kind: "sign", who: mine ? ADA : ME, who_name: mine ? "Ada Moreau" : null, mine: !mine, at: NOW - 30 * DAY }] : []),
            ...(state === "ended" ? [{ kind: "end", who: ADA, who_name: "Ada Moreau", mine: false, at: NOW - 20 * DAY }] : []),
          ],
  } as unknown as Detail;
}

export default component$(() => {
  const state = useSignal("sign");
  const nothing = $(() => {});
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    const params = new URLSearchParams(location.search);
    document.documentElement.dataset.theme = params.get("theme") === "light" ? "light" : "dark";
    state.value = params.get("state") ?? "sign";
  });
  if (!SHOWN) {
    return <p class="p-8 text-fg">This page is part of the development build only.</p>;
  }
  return (
    <div class="v-page min-h-screen">
      <div class="mx-auto max-w-[1120px] p-[clamp(16px,3vw,44px)]">
        <Reading key={state.value} detail={example(state.value)} now={NOW} onBack$={nothing} onChanged$={nothing} onEdit$={nothing} onSuggested$={nothing} />
      </div>
    </div>
  );
});
