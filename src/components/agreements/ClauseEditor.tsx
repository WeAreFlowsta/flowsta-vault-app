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

const TOOL =
  "v-focus inline-flex min-h-11 min-w-11 items-center justify-center rounded-full border border-control-line bg-transparent px-3 text-[15px] text-fg transition-colors hover:border-accent";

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
  /** Makes the selected words a defined term; returns what is wrong, if anything. */
  onDefine$: QRL<(words: string, line?: number) => string | null>;
}>(({ text, number, refs, targets, onText$, onRefer$, onDefine$ }) => {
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
      <div
        class="flex flex-wrap items-center gap-1.5"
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
        <button
          type="button"
          class={TOOL}
          title="A list item: (a), (b), (c)"
          preventdefault:mousedown
          onClick$={() => {
            // The first line cannot be an item: said, not left looking broken.
            said.value =
              editor.value?.item() === false
                ? "A list goes under the line that introduces it. Press Enter to start a new line, then press (a) List."
                : null;
          }}
          data-testid="clause-item"
        >
          (a) List
        </button>
        <button
          type="button"
          class={TOOL}
          title="A new line in the same paragraph, with no new number (Shift+Enter)"
          preventdefault:mousedown
          onClick$={() => editor.value?.newLine()}
          data-testid="clause-new-line"
        >
          New line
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
          →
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
          ←
        </button>
        <button
          type="button"
          class={TOOL}
          title="Make the selected words a defined term: what this clause says is their meaning"
          preventdefault:mousedown
          onClick$={async () => {
            said.value = await onDefine$(
              editor.value?.selected() ?? "",
              editor.value?.selectedLine(),
            );
          }}
          data-testid="clause-define"
        >
          Define a term
        </button>
        {targets.length > 0 && (
          <select
            class="v-focus min-h-11 max-w-56 rounded-full border border-control-line bg-field px-3 text-[15px] text-fg"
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
        class="v-focus v-ce min-h-32 w-full rounded-[18px] border border-control-line bg-field px-[18px] py-3 text-base text-fg"
        data-testid="builder-words-text"
      />
      {said.value && (
        <span class="text-[13px] text-warn" data-testid="clause-said">
          {said.value}
        </span>
      )}
    </div>
  );
});
