/**
 * A menu of what is seldom needed on a page: a "More" button and one panel
 * of actions. Only the actions that fit are put in it; what cannot be
 * undone comes last, in red, under a line (`MenuRule`).
 *
 * It opens below the button, or above it where the window ends too soon.
 * A press outside or Escape closes it; a press on an action closes it and
 * does the action. For a test: the button carries the `data-testid`, each
 * action its own.
 */
import { $, component$, Slot, useOnDocument, useSignal, type QRL } from "@builder.io/qwik";
import { opensAbove } from "~/lib/menu";

export const MoreMenu = component$<{ label?: string; /** Three dots in place of the word, for a row. */ dots?: boolean; "data-testid"?: string }>(({ label = "More", dots = false, ...rest }) => {
  const open = useSignal(false);
  const root = useSignal<HTMLElement>();
  const button = useSignal<HTMLButtonElement>();
  const panel = useSignal<HTMLElement>();
  const above = useSignal(false);
  const toggle = $(() => {
    above.value = false;
    open.value = !open.value;
    if (!open.value) return;
    // Measured once it is drawn: what is in it decides how tall it is.
    requestAnimationFrame(() => {
      const [at, size] = [button.value?.getBoundingClientRect(), panel.value?.getBoundingClientRect()];
      if (at && size) above.value = opensAbove(at, size.height, window.innerHeight);
    });
  });
  useOnDocument(
    "pointerdown",
    $((event) => {
      if (open.value && !root.value?.contains(event.target as Node)) open.value = false;
    }),
  );
  return (
    <div
      ref={root}
      class="relative flex-none"
      onKeyDown$={(event) => {
        if (event.key === "Escape" && open.value) {
          open.value = false;
          button.value?.focus();
        }
      }}
    >
      <button
        ref={button}
        type="button"
        aria-haspopup="menu"
        aria-expanded={open.value}
        data-testid={rest["data-testid"]}
        aria-label={dots ? label : undefined}
        title={dots ? label : undefined}
        class={
          dots
            ? "v-focus inline-flex h-10 w-10 items-center justify-center rounded-full text-fg-2 hover:bg-hover hover:text-fg"
            : "v-focus inline-flex min-h-[50px] items-center rounded-full bg-inset px-6 text-base font-semibold text-fg hover:brightness-110"
        }
        onClick$={toggle}
      >
        {dots ? (
          <svg aria-hidden="true" width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round">
            <path d="M5 12h.01M12 12h.01M19 12h.01" />
          </svg>
        ) : (
          label
        )}
      </button>
      {open.value && (
        <div
          ref={panel}
          role="menu"
          class={`v-pop-shadow absolute right-0 z-30 flex ${above.value ? "bottom-full mb-2" : "top-full mt-2"} w-max min-w-[230px] max-w-[min(320px,calc(100vw-32px))] flex-col rounded-[22px] bg-pop p-2 text-fg`}
          onClick$={(event) => {
            if ((event.target as HTMLElement).closest('[role="menuitem"]')) open.value = false;
          }}
        >
          <Slot />
        </div>
      )}
    </div>
  );
});

export const MenuItem = component$<{
  onClick$: QRL<() => void>;
  /** What cannot be undone: in red. */
  danger?: boolean;
  disabled?: boolean;
  "data-testid"?: string;
}>(({ onClick$, danger = false, disabled = false, ...rest }) => (
  <button
    type="button"
    role="menuitem"
    disabled={disabled}
    data-testid={rest["data-testid"]}
    onClick$={onClick$}
    class={`v-focus flex min-h-11 w-full items-center rounded-2xl px-3.5 text-left text-[15.5px] hover:bg-hover disabled:opacity-50 ${danger ? "text-bad" : "text-fg"}`}
  >
    <Slot />
  </button>
));

export const MenuRule = component$(() => <hr class="mx-2 my-1.5 border-0 border-t border-line" />);
