/**
 * The one drop-down of the Vault, in place of the system's own list, which
 * cannot be styled. For five choices or more: four or fewer are shown with
 * `Choice` or `Tabs`, not hidden.
 *
 * Closed it is a field in a form, or a pill in a row of names. Open it is one
 * panel: a tick on the picked one, a second line only where the name is not
 * enough, a search field when there are more than eight (the focus starts
 * there). It opens upward when there is no room below, and is a sheet at the
 * bottom of a window under 600 wide.
 *
 * Keys: down or up opens it, arrows move, a letter jumps, Enter picks, Escape
 * closes and gives the focus back, a press outside closes.
 *
 * For a test: the button carries the `data-testid` and `data-value`; each
 * choice is `<testid>-choice` with `data-value`.
 */
import {
  $,
  component$,
  sync$,
  useOnDocument,
  useSignal,
  type QRL,
} from "@builder.io/qwik";
import {
  SEARCH_ABOVE,
  found,
  opensUp,
  type DropChoice,
} from "~/lib/dropdown";

interface DropDownProps {
  /** What is being picked: said by the button, shown above a field. */
  label: string;
  value: string;
  choices: DropChoice[];
  onPick$: QRL<(value: string) => void>;
  /** A field in a form (with its label above), or a pill in a row of names. */
  shape?: "field" | "pill";
  /** A field whose label is already said by a title above it: the label is not drawn again. */
  bare?: boolean;
  /** Shown when nothing is picked. */
  placeholder?: string;
  /** A line under a field that says what the choice does. */
  help?: string;
  disabled?: boolean;
  class?: string;
  "data-testid"?: string;
}

export const Chevron = component$<{ open?: boolean }>(({ open = false }) => (
  <svg
    aria-hidden="true"
    width="18"
    height="18"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="2.2"
    stroke-linecap="round"
    stroke-linejoin="round"
    class={`flex-none text-fg-2 motion-safe:transition-transform ${open ? "rotate-180" : ""}`}
  >
    <path d="M6 9l6 6 6-6" />
  </svg>
));

/** The panel every list, menu of actions and calendar opens in. */
export const PANEL =
  "v-pop-shadow v-drop-panel absolute left-0 z-30 w-max min-w-full max-w-[min(360px,calc(100vw-32px))] rounded-[26px] bg-pop p-2 text-fg";

export const DropDown = component$<DropDownProps>((props) => {
  const id = props["data-testid"] ?? "drop";
  const shape = props.shape ?? "field";
  const root = useSignal<HTMLElement>();
  const button = useSignal<HTMLButtonElement>();
  const open = useSignal(false);
  const up = useSignal(false);
  const typed = useSignal("");
  const searches = props.choices.length > SEARCH_ABOVE;
  const picked = props.choices.find((choice) => choice.value === props.value);
  const shown = found(props.choices, typed.value);

  useOnDocument(
    "pointerdown",
    $((event) => {
      if (open.value && !root.value?.contains(event.target as Node))
        open.value = false;
    }),
  );

  const show = $(() => {
    if (props.disabled) return;
    const box = button.value?.getBoundingClientRect();
    up.value = box ? opensUp(box.top, box.bottom, window.innerHeight) : false;
    typed.value = "";
    open.value = true;
    // The panel is drawn after this: the focus goes in once it is there.
    requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        const search = root.value?.querySelector<HTMLElement>("input");
        const at = root.value?.querySelector<HTMLElement>(
          '[role="option"][aria-selected="true"]',
        );
        (search ?? at ?? root.value?.querySelector<HTMLElement>('[role="option"]'))?.focus();
      }),
    );
  });
  const close = $((giveBack: boolean) => {
    open.value = false;
    if (giveBack) button.value?.focus();
  });
  const pick = $(async (value: string) => {
    open.value = false;
    button.value?.focus();
    if (value !== props.value) await props.onPick$(value);
  });

  return (
    <div
      ref={root}
      class={`relative flex min-w-0 flex-col gap-[7px] ${shape === "pill" ? "max-w-[280px] flex-none" : ""} ${props.class ?? ""}`}
      onKeyDown$={[
        // Moving in the list happens here, at once and in order: two keys
        // pressed quickly each start from where the one before went, and
        // an arrow key never moves the page too. Nothing from outside this
        // function can be used in it.
        sync$((event: KeyboardEvent, root: HTMLElement) => {
          const el = event.target as HTMLElement;
          const typing = el.tagName === "INPUT";
          const key = event.key;
          const all = Array.from(
            root.querySelectorAll<HTMLElement>('[role="option"]'),
          );
          if (key === "ArrowDown" || key === "ArrowUp") event.preventDefault();
          if (all.length === 0) return;
          const at = all.indexOf(el);
          let to = -1;
          if (key === "ArrowDown") to = Math.min(all.length - 1, at + 1);
          else if (key === "ArrowUp") to = at < 0 ? all.length - 1 : Math.max(0, at - 1);
          else if (typing) return;
          else if (key === "Home") to = 0;
          else if (key === "End") to = all.length - 1;
          else if (key === " ") event.preventDefault();
          else if (key.length === 1 && !event.ctrlKey && !event.metaKey && !event.altKey) {
            const plain = (text: string) =>
              text.normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase().trim();
            for (let step = 1; step <= all.length && to < 0; step++) {
              const i = (at + step + all.length) % all.length;
              if (plain(all[i].dataset.label ?? "").startsWith(plain(key))) to = i;
            }
          }
          if (to >= 0) {
            event.preventDefault();
            all[to].focus();
          }
        }),
        $(async (event: KeyboardEvent) => {
          if (!open.value) {
            if (event.key === "ArrowDown" || event.key === "ArrowUp") await show();
            return;
          }
          if (event.key === "Escape") return close(true);
          if (event.key === "Tab") return close(false);
          const el = event.target as HTMLElement;
          if ((event.key === "Enter" || event.key === " ") && el.getAttribute("role") === "option")
            return pick(el.dataset.value ?? "");
          if (event.key === "Enter" && el.tagName === "INPUT") {
            const all = root.value?.querySelectorAll<HTMLElement>('[role="option"]');
            if (all?.length === 1) return pick(all[0].dataset.value ?? "");
          }
        }),
      ]}
    >
      {shape === "field" && !props.bare && (
        <span class="text-[15px] font-semibold text-fg">{props.label}</span>
      )}
      <button
        ref={button}
        type="button"
        disabled={props.disabled ?? false}
        aria-haspopup="listbox"
        aria-expanded={open.value}
        aria-label={`${props.label}: ${picked?.label ?? props.placeholder ?? "nothing picked"}`}
        data-testid={id}
        data-value={props.value}
        onClick$={() => (open.value ? close(false) : show())}
        class={[
          "v-focus flex w-full items-center gap-[11px] rounded-full pl-5 pr-4 text-left text-base disabled:opacity-45",
          shape === "field"
            ? `min-h-[50px] bg-field font-medium ${open.value ? "shadow-[inset_0_0_0_1.5px_var(--v-fg)]" : "shadow-[inset_0_0_0_1px_var(--v-control-line)] hover:shadow-[inset_0_0_0_1.5px_var(--v-fg)]"}`
            : `min-h-[46px] bg-surface ${picked ? "font-semibold shadow-[inset_0_0_0_2px_var(--v-fg)]" : "font-medium shadow-[inset_0_0_0_1px_var(--v-line)] hover:shadow-[inset_0_0_0_1px_var(--v-fg-2)]"}`,
        ].join(" ")}
      >
        <span class={`min-w-0 flex-1 truncate ${picked ? "text-fg" : "text-fg-2"}`}>
          {picked?.label ?? props.placeholder ?? "Pick one"}
        </span>
        {!!picked?.count && <Count n={picked.count} />}
        <Chevron open={open.value} />
      </button>
      {shape === "field" && props.help && (
        <small class="text-sm text-fg-2">{props.help}</small>
      )}
      {open.value && (
        <div
          class={`${PANEL} ${up.value ? "bottom-[calc(100%+8px)]" : "top-[calc(100%+8px)]"} ${shape === "pill" ? "min-w-[290px]" : ""}`}
          data-testid={`${id}-panel`}
        >
          {searches && (
            <label class="mb-2 flex min-h-[46px] items-center gap-2.5 rounded-full px-4 shadow-[inset_0_0_0_1px_var(--v-control-line)] focus-within:shadow-[inset_0_0_0_2px_var(--v-fg)]">
              <svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" class="flex-none text-fg-2">
                <circle cx="11" cy="11" r="7" />
                <path d="M20 20l-3.5-3.5" />
              </svg>
              <input
                type="text"
                aria-label={`Search: ${props.label}`}
                placeholder="Search"
                autocomplete="off"
                data-testid={`${id}-search`}
                onInput$={(_, el) => {
                  typed.value = el.value;
                }}
                class="min-h-11 w-0 flex-1 bg-transparent text-base text-fg outline-none placeholder:text-fg-2"
              />
            </label>
          )}
          <div
            role="listbox"
            aria-label={props.label}
            class="v-drop-list max-h-[300px] overflow-y-auto overscroll-contain rounded-[18px]"
          >
            {shown.map((choice) => (
              <div
                key={choice.value}
                role="option"
                tabIndex={-1}
                aria-selected={choice.value === props.value}
                data-testid={`${id}-choice`}
                data-value={choice.value}
                data-label={choice.label}
                onClick$={() => pick(choice.value)}
                class={`flex min-h-[46px] cursor-pointer items-center gap-3 rounded-[18px] py-1.5 pl-3 pr-3.5 text-base leading-[1.3] outline-none hover:bg-inset focus:bg-inset focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus ${choice.value === props.value ? "font-semibold" : "font-medium"}`}
              >
                <span class="min-w-0 flex-1 [overflow-wrap:anywhere]">
                  {choice.label}
                  {choice.note && (
                    <span class="block text-[14.5px] font-normal text-fg-2">{choice.note}</span>
                  )}
                </span>
                {!!choice.count && <Count n={choice.count} />}
                <svg
                  aria-hidden="true"
                  width="20"
                  height="20"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width="2.4"
                  stroke-linecap="round"
                  stroke-linejoin="round"
                  class={`flex-none ${choice.value === props.value ? "" : "invisible"}`}
                >
                  <path d="M5 12.5l4.5 4.5L19 7.5" />
                </svg>
              </div>
            ))}
          </div>
          {shown.length === 0 && (
            <p class="px-3.5 py-3 text-[15px] text-fg-2" data-testid={`${id}-none`}>
              Nothing by that name.
            </p>
          )}
        </div>
      )}
    </div>
  );
});

/** How many things wait there. */
export const Count = component$<{ n: number }>(({ n }) => (
  <span class="min-w-[21px] flex-none rounded-full bg-accent px-1.5 py-px text-center text-[13px] font-semibold text-on-accent">
    {n}
  </span>
));
