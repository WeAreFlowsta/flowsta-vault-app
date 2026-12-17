/**
 * Where a clause's words are written. It holds only what an agreement can:
 * paragraphs, items and items under them (numbered as they will be read),
 * bold, italic, and references to other clauses. Enter makes a new line,
 * Tab moves a line in, and what is pasted from another program is cut down
 * to the same.
 */
import {
  component$,
  noSerialize,
  useSignal,
  useVisibleTask$,
  type NoSerialize,
  type QRL,
} from "@builder.io/qwik";
import { mount, type Editor } from "~/lib/clause-dom";

/** One tool of the bar: a square with a picture, no outline of its own. */
const TOOL =
  "v-focus inline-flex h-9 min-w-9 items-center justify-center rounded-[10px] px-2 text-[15px] text-fg-2 transition-colors hover:bg-selected hover:text-fg";
/** A thin line between groups of tools. */
const GAP = "mx-1 h-5 w-px shrink-0 bg-line";

/** A tool's picture, drawn in lines. */
const Picture = component$<{ d: string[] }>(({ d }) => (
  <svg
    aria-hidden="true"
    width="18"
    height="18"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="2"
    stroke-linecap="round"
    stroke-linejoin="round"
  >
    {d.map((path) => (
      <path key={path} d={path} />
    ))}
  </svg>
));

const PICTURES = {
  // Three lines, each with its mark in front.
  list: ["M9 6h11", "M9 12h11", "M9 18h11", "M4 6h1", "M4 12h1", "M4 18h1"],
  // Down and back to the left: a new line.
  line: ["M20 5v7a3 3 0 0 1-3 3H5", "M9 11l-4 4 4 4"],
  // Lines pushed in, and pulled out.
  inward: ["M4 6h16", "M11 12h9", "M11 18h9", "M4 10l4 4-4 4"],
  outward: ["M4 6h16", "M11 12h9", "M11 18h9", "M8 10l-4 4 4 4"],
};

export const ClauseEditor = component$<{
  text: string;
  /** The clause's own number. */
  number: number;
  /** The number of the clause each name refers to. */
  refs: Record<string, number>;
  /** The other blocks this one can refer to. */
  targets: { at: number; label: string }[];
  onText$: QRL<(text: string) => void>;
  /** The name block `to` is referred to by; it is given one when it has none. */
  onRefer$: QRL<(to: number) => string | null>;
}>(({ text, number, refs, targets, onText$, onRefer$ }) => {
  const area = useSignal<HTMLDivElement>();
  const editor = useSignal<NoSerialize<Editor>>();
  const said = useSignal<string | null>(null);

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    if (!area.value) return;
    const made = mount(area.value, {
      text,
      number,
      refs,
      onText: (now) => void onText$(now),
    });
    editor.value = noSerialize(made);
    cleanup(() => made.destroy());
  });
  // Words changed from outside, a block moved, a clause named: shown at once.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track }) => {
    const now = track(() => text);
    const n = track(() => number);
    const names = track(() => JSON.stringify(refs));
    editor.value?.setNumbers(n, JSON.parse(names) as Record<string, number>);
    if (document.activeElement !== area.value) editor.value?.setText(now);
  });

  return (
    <div class="flex flex-col gap-2">
      {/* The tools and the words are one box: the bar is its top edge. */}
      <div class="overflow-hidden rounded-[18px] border border-control-line bg-field focus-within:border-accent">
        <div
          role="toolbar"
          aria-label="Shape the words"
          class="flex flex-wrap items-center gap-0.5 border-b border-line bg-inset px-2 py-1.5"
          data-ce-tools
          data-testid="clause-tools"
        >
          <button
            type="button"
            class={`${TOOL} font-bold`}
            title="Bold"
            aria-label="Bold"
            preventdefault:mousedown
            onClick$={() => editor.value?.bold()}
            data-testid="clause-bold"
          >
            B
          </button>
          <button
            type="button"
            class={`${TOOL} italic`}
            title="Italic"
            aria-label="Italic"
            preventdefault:mousedown
            onClick$={() => editor.value?.italic()}
            data-testid="clause-italic"
          >
            I
          </button>
          <span class={GAP} />
          <button
            type="button"
            class={TOOL}
            title="A list item: (a), (b), (c)"
            aria-label="A list item"
            preventdefault:mousedown
            onClick$={() => {
              // The first line cannot be an item: said, not left looking broken.
              said.value =
                editor.value?.item() === false
                  ? "A list goes under the line that introduces it. Press Enter to start a new line, then press the list button."
                  : null;
            }}
            data-testid="clause-item"
          >
            <Picture d={PICTURES.list} />
          </button>
          <button
            type="button"
            class={TOOL}
            title="A new line in the same paragraph, with no new number (Shift+Enter)"
            aria-label="A new line in the same paragraph"
            preventdefault:mousedown
            onClick$={() => editor.value?.newLine()}
            data-testid="clause-new-line"
          >
            <Picture d={PICTURES.line} />
          </button>
          <button
            type="button"
            class={TOOL}
            title="Move the line in (Tab)"
            aria-label="Move the line in"
            preventdefault:mousedown
            onClick$={() => editor.value?.indent(1)}
            data-testid="clause-in"
          >
            <Picture d={PICTURES.inward} />
          </button>
          <button
            type="button"
            class={TOOL}
            title="Move the line out (Shift+Tab)"
            aria-label="Move the line out"
            preventdefault:mousedown
            onClick$={() => editor.value?.indent(-1)}
            data-testid="clause-out"
          >
            <Picture d={PICTURES.outward} />
          </button>
          {targets.length > 0 && <span class={GAP} />}
          {targets.length > 0 && (
            <select
              class="v-focus h-9 max-w-56 cursor-pointer appearance-none rounded-[10px] border-0 bg-transparent px-2 text-[14px] text-fg-2 hover:bg-selected hover:text-fg"
              aria-label="Refer to another clause"
              onChange$={async (_, el) => {
                const to = el.value;
                el.value = "";
                if (to === "") return;
                const name = await onRefer$(Number(to));
                if (name) editor.value?.refer(name);
              }}
              data-testid="clause-refer"
            >
              <option value="" selected>
                Refer to a clause
              </option>
              {targets.map((target) => (
                <option key={target.at} value={String(target.at)}>
                  {target.label}
                </option>
              ))}
            </select>
          )}
        </div>
        <div
          ref={area}
          contentEditable="true"
          role="textbox"
          aria-multiline="true"
          aria-label="The words of this clause"
          spellcheck
          class="v-ce min-h-32 w-full px-[18px] py-3 text-base text-fg outline-none"
          data-testid="builder-words-text"
        />
      </div>
      {said.value && (
        <span class="text-[13px] text-warn" data-testid="clause-said">
          {said.value}
        </span>
      )}
    </div>
  );
});
