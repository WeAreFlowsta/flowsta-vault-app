/**
 * What a page written in blocks is made of: an agreement and a team's page
 * share the drag, the keys, the card that adds a block and the marks.
 *
 * Put `data-drop-end` on the column, `data-drop-at={index}` on each block
 * in it, `data-move-block={index}` and `data-block-name` on what moves a
 * block, and `data-add-block={what}` and `data-block-name` on what adds one.
 */
import { $, component$, Slot, useSignal, useVisibleTask$, type QRL, type Signal } from "@builder.io/qwik";

export const PENCIL = "M4 20h4l10-10-4-4L4 16zM13 7l4 4";
export const TRASH = "M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13M10 11v5M14 11v5";
export const CROSS = "M6 6l12 12M18 6L6 18";
export const GRIP = "M9 6h.01M15 6h.01M9 12h.01M15 12h.01M9 18h.01M15 18h.01";
export const WORDS = "M4 6h16M4 11h16M4 16h10";
export const ROUND = "flex h-11 w-11 flex-none items-center justify-center rounded-full text-fg-2 hover:bg-inset hover:text-fg";

/** The card beside the page. */
export const SIDE = "!gap-3.5 !px-5 !py-5";

export const Line = component$<{ d: string; size?: number }>(({ d, size = 20 }) => (
  <svg aria-hidden="true" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="shrink-0">
    <path d={d} />
  </svg>
));

/** Said beside a heading people wrote: what is under it is a promise, and no rule. */
export const WordsOnly = component$(() => <span class="rounded-full bg-inset px-2.5 py-[5px] text-[12.5px] font-semibold leading-none text-fg-2">Words only</span>);

export const Warn = component$(() => (
  <svg aria-hidden="true" width="12" height="12" viewBox="0 0 12 12" fill="var(--v-warn)" class="shrink-0">
    <path d="M6 1l5 9.5H1z" />
  </svg>
));

/** Where a block that is dragged would land. */
export const DropLine = component$<{ testid: string }>(({ testid }) => <div class="my-1 h-1 rounded-full bg-accent" data-testid={testid} />);

/** One block the card offers, pressed or dragged in. */
export const AddRow = component$<{ what: string; name: string; about: string; line: string; testid: string; onPress$: QRL<(what: string) => void> }>(({ what, name, about, line, testid, onPress$ }) => (
  <button
    type="button"
    data-testid={testid}
    class="v-focus flex min-h-[50px] w-full touch-none select-none items-center gap-[13px] rounded-2xl px-2.5 py-1 text-left hover:bg-inset"
    onClick$={(event) => {
      // A press with the pointer is read from the pointer; this is the keyboard's.
      if (event.detail === 0) return onPress$(what);
    }}
    data-add-block={what}
    data-block-name={name}
  >
    <span class="flex h-9 w-9 flex-none items-center justify-center rounded-full bg-inset text-fg">
      <Line d={line} size={18} />
    </span>
    <span class="flex min-w-0 flex-col">
      <span class="text-[15.5px] font-semibold leading-tight text-fg">{name}</span>
      <span class="text-[13.5px] leading-snug text-fg-2">{about}</span>
    </span>
  </button>
));

/** A line that says what is still to be filled in, and opens the block it is in. */
export const ToFill = component$<{ onOpen$?: QRL<() => void>; testid?: string }>(({ onOpen$, testid }) =>
  onOpen$ ? (
    <span class="flex" data-testid={testid}>
      <button
        type="button"
        class="v-focus flex min-h-11 items-center gap-2.5 rounded-lg text-left text-[15.5px] font-medium text-fg underline-offset-4 hover:underline"
        onClick$={onOpen$}
      >
        <Warn />
        <span class="min-w-0 [overflow-wrap:anywhere]">
          <Slot />
        </span>
      </button>
    </span>
  ) : (
    <span class="flex min-h-11 items-center gap-2.5 text-[15.5px] font-medium text-fg" data-testid={testid}>
      <Warn />
      <span class="min-w-0 [overflow-wrap:anywhere]">
        <Slot />
      </span>
    </span>
  ),
);

/** The name of what is dragged, beside the pointer. */
export const DragName = component$<{ drag: BlockDrag | null }>(({ drag }) =>
  drag?.moved ? (
    <div
      class="pointer-events-none fixed z-50 max-w-[280px] truncate rounded-full border border-selected-line bg-selected px-4 py-2 text-sm font-bold text-fg"
      style={{ left: `${drag.x + 12}px`, top: `${drag.y + 12}px` }}
    >
      {drag.name}
    </div>
  ) : null,
);

/**
 * The place a block would land for a pointer at (x, y): anywhere in the
 * column counts, by the height of the pointer. Before the first block
 * whose middle is below it, at the end (null) under the last, and nowhere
 * (undefined) outside the column.
 */
export function dropPlace(x: number, y: number): number | null | undefined {
  const column = document.querySelector<HTMLElement>("[data-drop-end]");
  if (!column) return undefined;
  const box = column.getBoundingClientRect();
  if (x < box.left || x > box.right || y < box.top || y > box.bottom) return undefined;
  for (const row of column.querySelectorAll<HTMLElement>("[data-drop-at]")) {
    const at = row.getBoundingClientRect();
    if (y < at.top + at.height / 2) return Number(row.dataset.dropAt);
  }
  return null;
}

/** When a block was last let go after being dragged: the click that follows opens nothing. */
export const dragged = { at: 0 };

/**
 * Follows the pointer from a press until it is let go, on the window: the
 * thing pressed never holds the pointer. `onMove` once it has moved away,
 * `onEnd` with where it was let go (and whether it ever moved), or with
 * nothing when the press was called off.
 */
function followPointer(
  start: PointerEvent,
  onMove: (x: number, y: number, over: number | null | undefined) => void,
  onEnd: (let_go: { moved: boolean; over: number | null | undefined } | null) => void,
) {
  const from = { x: start.clientX, y: start.clientY };
  let far = false;
  const move = (e: PointerEvent) => {
    far = far || Math.abs(e.clientX - from.x) + Math.abs(e.clientY - from.y) > 8;
    if (far) onMove(e.clientX, e.clientY, dropPlace(e.clientX, e.clientY));
  };
  const stop = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    window.removeEventListener("pointercancel", cancel);
    window.removeEventListener("blur", cancel);
  };
  const cancel = () => {
    stop();
    onEnd(null);
  };
  const up = (e: PointerEvent) => {
    stop();
    onEnd({ moved: far, over: far ? dropPlace(e.clientX, e.clientY) : undefined });
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
  window.addEventListener("pointercancel", cancel);
  window.addEventListener("blur", cancel);
}

/** A block being dragged: which, where the pointer is, and the place it would land (-1: nowhere). */
export interface BlockDrag {
  /** What it is called, shown beside the pointer. */
  name: string;
  x: number;
  y: number;
  over: number | null;
  moved: boolean;
  /** A block already on the page: where it was. None for a new one. */
  from?: number;
  /** A new block: which. */
  adds?: string;
}

/**
 * Blocks added and moved with the pointer and the keys. A press is heard by
 * one listener that is there from the moment the page is: it never has to
 * wait for its handler to load, which could miss the letting go.
 */
export function useBlockDrag(on: {
  /** Pressed in the card (`at` undefined), or dragged to a place (null: the end). */
  onAdd$: QRL<(what: string, at?: number | null) => void>;
  /** Moved to stand before the block at `to`; null: the end. */
  onMove$: QRL<(from: number, to: number | null) => void>;
  /** A block on the page was pressed. */
  onOpen$: QRL<(at: number) => void>;
}): Signal<BlockDrag | null> {
  const dragging = useSignal<BlockDrag | null>(null);
  const { onAdd$, onMove$, onOpen$ } = on;
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(
    ({ cleanup }) => {
      const down = (event: PointerEvent) => {
        if (event.button !== 0) return;
        const pressed = event.target as HTMLElement | null;
        const adds = pressed?.closest?.("[data-add-block]") as HTMLElement | null;
        const moves = pressed?.closest?.("[data-move-block]") as HTMLElement | null;
        const held = adds ?? moves;
        if (!held || held.getAttribute("aria-disabled") === "true") return;
        const name = held.dataset.blockName ?? "";
        const from = adds ? undefined : Number(moves!.dataset.moveBlock);
        followPointer(
          event,
          (x, y, over) => {
            dragging.value = { name, x, y, over: over === undefined ? -1 : over, moved: true, from, adds: adds?.dataset.addBlock };
          },
          (end) => {
            dragging.value = null;
            if (!end) return;
            if (end.moved) dragged.at = Date.now();
            if (adds) {
              if (!end.moved) void onAdd$(adds.dataset.addBlock!);
              else if (end.over !== undefined) void onAdd$(adds.dataset.addBlock!, end.over);
            } else if (!end.moved) void onOpen$(from!);
            else if (end.over !== undefined) void onMove$(from!, end.over);
          },
        );
      };
      // With the keyboard: the arrows, on what moves a block, move it.
      const key = (event: KeyboardEvent) => {
        // The space bar presses what is not a button of its own, and scrolls nothing.
        if (event.key === " " && (event.target as HTMLElement | null)?.matches?.("[data-move-block]:not(button)")) event.preventDefault();
        if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
        const handle = (event.target as HTMLElement | null)?.closest?.("[data-move-block]");
        if (!handle) return;
        event.preventDefault();
        const from = Number(handle.getAttribute("data-move-block"));
        const to = from + (event.key === "ArrowUp" ? -1 : 1);
        if (to < 0 || to >= document.querySelectorAll("[data-drop-at]").length) return;
        void onMove$(from, to < from ? to : to + 1);
        setTimeout(() => {
          document.querySelector<HTMLElement>(`[data-move-block="${to}"]`)?.focus();
        }, 60);
      };
      document.addEventListener("pointerdown", down);
      document.addEventListener("keydown", key);
      cleanup(() => {
        document.removeEventListener("pointerdown", down);
        document.removeEventListener("keydown", key);
      });
    },
    { strategy: "document-ready" },
  );
  return dragging;
}

/**
 * Puts the focus in the block that opened: in its first field where that
 * is one to type in, and else on the block, so that what it is called is
 * said first. Its fields stand in `data-open-fields`.
 */
export const focusOpen = $((testid: string) => {
  setTimeout(() => {
    const open = document.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
    if (!open) return;
    const first = open.querySelector<HTMLElement>('[data-open-fields] :is(input, textarea, button, [tabindex="0"])');
    (first?.matches("input, textarea") ? first : open).focus({ preventScroll: true });
    open.scrollIntoView({ block: "nearest" });
  }, 80);
});

/** Puts the focus on something that was just drawn, without moving the page. */
export const focusOn = $((testid: string) => {
  setTimeout(() => document.querySelector<HTMLElement>(`[data-testid="${testid}"]`)?.focus({ preventScroll: true }), 80);
});

/** The page from its top again: what scrolls is the part beside the menu. */
export const toTop = $(() => document.querySelector("main")?.scrollTo({ top: 0 }));

/** Puts the focus on the block at a place, or on the last one. */
export const focusBlock = $((at: number) => {
  setTimeout(() => {
    const all = document.querySelectorAll<HTMLElement>('[role="button"][data-move-block], [data-block-at]');
    (all[Math.min(at, all.length - 1)] as HTMLElement | undefined)?.focus();
  }, 80);
});
