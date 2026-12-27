/**
 * Making an agreement, with an example draft. Development build only.
 * ?step=people (default) | what, ?open=1 leaves a block open,
 * ?empty=1 starts with nothing written, ?theme=light for the light look.
 * The Vault's answers are stood in for here: the people you know, and a
 * username looked up.
 */
import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { Builder } from "~/components/agreements/Builder";
import type { AgreementRow, Detail, Section } from "~/lib/agreements";
import type { Draft } from "~/lib/builder";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";
const ME = "did:flowsta:uhCAkExfGdNq8BKJ07due4XwN7yKmQXKnkALCiB2kXdzOWvYHA2tC";
const ADA = "did:flowsta:uhCAk7Qm2xVd3x4Zt9LrW2e8sPq1nB6cYhJ5uKfT0aRgMwEoD4iS";
const KAI = "did:flowsta:uhCAkQ2m7xVd3x4Zt9LrW2e8sPq1nB6cYhJ5uKfT0aRgMwEoD4iT";
const NOOR = "did:flowsta:uhCAkR9m7xVd3x4Zt9LrW2e8sPq1nB6cYhJ5uKfT0aRgMwEoD4iU";

const STAND_IN = `window.__TAURI_INTERNALS__ = { invoke: async (cmd, args) => {
  if (cmd === "people_known") return [
    { did: "${KAI}", username: "kai", last: 0 },
    { did: "${NOOR}", username: "noor-studio", last: 0 },
  ];
  if (cmd === "find_person") return String(args.who).replace("@", "") === "kai" ? { did: "${KAI}", username: "kai", is_me: false } : null;
  throw new Error("not in the style pages");
} };`;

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
  clause(3, "Who owns it", true, "clause", ["Once the Fee is paid in full, the Logo belongs to Sam."]),
  clause(4, "Ending it", false, "ending", ["Either side can end it with 14 days' notice."]),
];

function draftOf(empty: boolean): Draft {
  return {
    title: "Logo design",
    public: "sealed",
    wins: "rules",
    coverEveryone: false,
    people: [
      { role: "client", kind: "person", who: ME },
      { role: "designer", kind: "person", who: ADA },
    ],
    sections: empty
      ? []
      : [
          {
            kind: "words",
            heading: "Definitions",
            text: "",
            rows: [
              { term: "Fee", means: "$1,200, paid in two parts." },
              { term: "Logo", means: "the mark, its colors and the files listed in clause 2." },
            ],
          },
          { kind: "words", heading: "What is delivered", text: "Ada delivers the Logo as vector files and three sizes of picture.\nTwo rounds of changes are included." },
          { kind: "words", heading: "Who owns it", text: "Once the Fee is paid in full, the Logo belongs to Sam." },
          { kind: "ending", who: ["client", "designer"], noticeDays: "14", needed: undefined },
          { kind: "words", heading: "", text: "" },
        ],
    attachments: [],
    terms: [],
  };
}

function example(empty: boolean): Detail {
  const row = {
    key: "k",
    hash: "h",
    title: "Logo design",
    state: "draft",
    parties: [{ role: "client", kind: "person", who: ME, name: "@samrivera", signed_as: null, state: "waiting", is_me: true, delivery: null }],
    comments: [],
    news: [],
    made_by_me: true,
    problems: 0,
    updated_at: 0,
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
      summary: { which_wins: [], enforced: [], ais: [], public: "", written: [], attachments: [], notes: [], promised: [], in_order: empty ? [] : CLAUSES, references: [], terms: [] },
    },
    came: "here",
    seal: null,
    before: null,
    cost: null,
    maker_name: "@samrivera",
    my_name: "Sam Rivera",
    seen: [],
    brought_from: null,
    team: null,
    promises: [],
    review: null,
  } as unknown as Detail;
}

export default component$(() => {
  const shown = useSignal<{ what: boolean; empty: boolean } | null>(null);
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    const asked = new URLSearchParams(location.search);
    if (asked.get("theme") === "light") document.documentElement.dataset.theme = "light";
    shown.value = { what: asked.get("step") === "what", empty: asked.get("empty") === "1" };
  });
  if (!SHOWN) return null;
  const set = shown.value;
  return (
    <div class="mx-auto flex w-full max-w-[1180px] flex-col gap-5 px-[clamp(14px,3vw,32px)] py-6" data-testid="agreement-builder">
      <script dangerouslySetInnerHTML={STAND_IN} />
      {set && (
        <Builder
          detail={example(set.empty)}
          atWhat={set.what}
          held={{ draft: draftOf(set.empty), typed: [ME, ADA], names: { [ADA]: "@ada-moreau" } }}
          onCancel$={$(() => {})}
          onSaved$={$(() => {})}
        />
      )}
    </div>
  );
});
