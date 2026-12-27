/**
 * What a person signed, as pictures: each one opens its own page. A field
 * finds one by its name or its note. A withdrawn one is gray and says so.
 */
import { component$, useSignal, type QRL } from "@builder.io/qwik";
import { StateMark } from "~/components/ui/StateMark";
import { dayOf, found, nameOf, pictureOf, type Creation } from "~/lib/creations";

export const Gallery = component$<{ list: Creation[]; onOpen$: QRL<(actionHash: string) => void> }>(({ list, onOpen$ }) => {
  const query = useSignal("");
  const hits = found(list, query.value);
  return (
    <section class="flex flex-col gap-4" aria-label="What you signed">
      <div class="flex flex-wrap items-center justify-between gap-3">
        <h2 class="font-display text-[22px] font-bold tracking-[-0.02em] text-fg">What you signed</h2>
        {list.length > 3 && (
          <label class="flex min-h-11 w-56 max-w-full items-center gap-2 rounded-full bg-field px-4 text-fg-2 shadow-[inset_0_0_0_1px_var(--v-control-line)] focus-within:shadow-[inset_0_0_0_2px_var(--v-focus)]">
            <svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
              <path d="M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16 16l4.5 4.5" />
            </svg>
            <input
              type="search"
              aria-label="Find a creation"
              placeholder="Find"
              autocomplete="off"
              class="min-w-0 flex-1 bg-transparent text-[15.5px] text-fg outline-none placeholder:text-fg-2"
              value={query.value}
              onInput$={(_, el) => (query.value = el.value)}
              data-testid="signatures-search"
            />
          </label>
        )}
      </div>
      <div class="grid gap-x-4 gap-y-5 [grid-template-columns:repeat(auto-fill,minmax(170px,1fr))]" data-testid="creations-gallery">
        {hits.map((sig) => (
          <button
            key={sig.action_hash || sig.file_hash}
            type="button"
            class="v-focus group flex min-w-0 flex-col gap-2 rounded-[20px] text-left"
            data-testid="signature-row"
            data-file-hash={sig.file_hash}
            data-withdrawn={sig.revoked ? "1" : undefined}
            onClick$={() => sig.action_hash && onOpen$(sig.action_hash)}
          >
            <span class="block aspect-[4/3] w-full overflow-hidden rounded-[18px] bg-inset shadow-[inset_0_0_0_1px_var(--v-line)]">
              <img
                src={pictureOf(sig)}
                alt=""
                width={240}
                height={180}
                loading="lazy"
                class={["h-full w-full object-cover transition-transform group-hover:scale-[1.03]", sig.revoked && "opacity-50 grayscale"]}
              />
            </span>
            <span class="flex min-w-0 flex-col px-1">
              <span class={["truncate text-[15.5px] font-semibold", sig.revoked ? "text-fg-2" : "text-fg"]}>{nameOf(sig)}</span>
              {sig.revoked ? (
                <span class="flex items-center gap-1.5 text-[13.5px] text-fg-2">
                  <StateMark mark="off" />
                  Withdrawn
                </span>
              ) : (
                <span class="truncate text-[13.5px] text-fg-2">{dayOf(sig.signed_at)}</span>
              )}
            </span>
          </button>
        ))}
      </div>
      {hits.length === 0 && (
        <p role="status" class="text-[15px] text-fg-2" data-testid="signatures-none-found">
          Nothing by that name
        </p>
      )}
    </section>
  );
});
