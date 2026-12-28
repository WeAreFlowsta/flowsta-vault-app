/**
 * A quiet line once something has been going for a few seconds, so
 * nobody is left wondering whether their press registered. Nothing is
 * shown for what finishes quickly.
 */
import { component$, useSignal, useTask$ } from "@builder.io/qwik";
import { isBrowser } from "@builder.io/qwik/build";

/** After this long with nothing to show, the person is told it is still going. */
export const STILL_WORKING_AFTER_MS = 4000;

export const StillWorking = component$<{ when: boolean; line?: string }>(({ when, line }) => {
  const slow = useSignal(false);
  useTask$(({ track, cleanup }) => {
    const going = track(() => when);
    slow.value = false;
    if (!isBrowser || !going) return;
    const timer = setTimeout(() => (slow.value = true), STILL_WORKING_AFTER_MS);
    cleanup(() => clearTimeout(timer));
  });
  if (!slow.value) return null;
  return (
    <span role="status" class="text-[15px] text-fg-2" data-testid="still-working">
      {line ?? "Still working. This can take up to a minute."}
    </span>
  );
});
