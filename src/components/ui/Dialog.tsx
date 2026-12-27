/**
 * The one dialog of Vault 2.0: a question the person answers before going on
 * (a sign-in, a file to sign, a manifest), or a short task in a box.
 *
 * One dialog at a time, never stacked: the request queue shows the oldest
 * request first and the next when it is answered.
 *
 * - `title` says what is asked, in the person's words;
 * - `from` is the line under it: who is asking;
 * - the "mark" slot holds what stands for the asker (a seal, a tone icon);
 * - the default slot is the body;
 * - the "actions" slot holds at most two buttons, the main one last (on the right).
 *
 * The page behind is covered and cannot be clicked. There is no close on a
 * click outside: a request is answered yes or no, on purpose.
 */
import { component$, Slot } from "@builder.io/qwik";

interface DialogProps {
  title: string;
  from?: string;
  /** Wider for a dialog that shows a document or a list. */
  wide?: boolean;
  /** A test id on the title itself, for a title a test reads. */
  titleTestId?: string;
  "data-testid"?: string;
}

export const Dialog = component$<DialogProps>(({ title, from, wide = false, titleTestId, ...rest }) => (
  <div
    data-testid={rest["data-testid"]}
    class="fixed inset-0 z-50 flex items-center justify-center bg-scrim px-4 py-6 backdrop-blur-sm"
  >
    <div
      role="dialog"
      aria-modal="true"
      aria-label={title}
      class={`v-raised-shadow flex max-h-full w-full flex-col gap-4 overflow-y-auto rounded-[30px] bg-raised p-7 ${
        wide ? "max-w-[560px]" : "max-w-[440px]"
      }`}
    >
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
));
