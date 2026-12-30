/**
 * The one dialog of Vault 2.0: a question the person answers before going on
 * (a sign-in, a file to sign, a manifest), or a short task in a box.
 *
 * One dialog at a time, never stacked: the request queue shows the oldest
 * request first and the next when it is answered.
 *
 * - `title` says what is asked, in the person's words;
 * - `from` is the line under it: who is asking;
 * - the "who" slot stands above the title: a request names who asks first (requests/Ask.tsx);
 * - the "mark" slot holds what stands for the asker (a seal, a tone icon);
 * - the default slot is the body;
 * - the "actions" slot holds at most two buttons, the main one last (on the right).
 *
 * It takes the keyboard while it is open and gives it back after: Tab goes
 * round inside it. It is the box that takes it, not a button, since a
 * dialog can open while the person is typing and must not be answered by
 * the next key.
 *
 * The page behind is covered and cannot be clicked. There is no close on a
 * click outside: a request is answered yes or no, on purpose.
 */
import { component$, Slot, sync$, useSignal, useVisibleTask$ } from "@builder.io/qwik";

interface DialogProps {
  title: string;
  from?: string;
  /** Wider for a dialog that shows a document or a list. */
  wide?: boolean;
  /** A test id on the title itself, for a title a test reads. */
  titleTestId?: string;
  /** What a screen reader hears first, where the title alone does not say it. */
  said?: string;
  "data-testid"?: string;
}

export const Dialog = component$<DialogProps>(({ title, from, wide = false, titleTestId, said, ...rest }) => {
  const box = useSignal<HTMLElement>();
  // It asks something else now, and what held the keyboard may be gone with
  // what it asked before: it stays in here, and the new question is read out.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track }) => {
    track(() => title);
    setTimeout(() => {
      if (box.value?.isConnected && !box.value.contains(document.activeElement)) box.value.focus();
    });
  });
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    const before = document.activeElement as HTMLElement | null;
    // A field in it that already took the keyboard keeps it.
    if (!box.value?.contains(before)) box.value?.focus();
    cleanup(() => {
      // Once it is gone from the page, unless something else took the keyboard.
      setTimeout(() => {
        if (before?.isConnected && (!document.activeElement || document.activeElement === document.body)) before.focus();
      });
    });
  });
  // At once, or the browser has moved on already: so nothing from outside it is used.
  const round = sync$((event: KeyboardEvent, inside: HTMLElement) => {
    if (event.key !== "Tab") return;
    const all = [...inside.querySelectorAll<HTMLElement>("button:not([disabled]), summary, a[href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [contenteditable=true]")].filter((one) => one.offsetParent !== null);
    const [first, last, at] = [all[0], all[all.length - 1], document.activeElement];
    if (first && !(event.shiftKey ? at === first || at === inside : at === last)) return;
    event.preventDefault();
    (event.shiftKey ? last : first)?.focus();
  });
  return (
    <div
      data-testid={rest["data-testid"]}
      class="fixed inset-0 z-50 flex items-center justify-center bg-scrim px-4 py-6 backdrop-blur-sm"
    >
      <div
        ref={box}
        tabIndex={-1}
        onKeyDown$={round}
        role="dialog"
        aria-modal="true"
        aria-label={said ?? title}
        class={`v-raised-shadow outline-none flex max-h-full w-full flex-col gap-4 overflow-y-auto rounded-[30px] bg-raised p-7 ${
          wide ? "max-w-[560px]" : "max-w-[440px]"
        }`}
      >
        <Slot name="who" />
        <div class="flex items-center gap-3.5">
          <Slot name="mark" />
          <div class="flex min-w-0 flex-col gap-0.5">
            <h2 data-testid={titleTestId} class="font-display text-[22px] font-bold leading-tight tracking-[-0.02em] text-fg [overflow-wrap:anywhere]">{title}</h2>
            {from && <span class="text-[15px] text-fg-2 [overflow-wrap:anywhere]">{from}</span>}
          </div>
        </div>
        <Slot />
        <div class="flex flex-wrap justify-end gap-3">
          <Slot name="actions" />
        </div>
      </div>
    </div>
  );
});
