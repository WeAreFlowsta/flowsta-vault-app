/**
 * Starting an agreement: one question, what it is for. Picking an answer
 * makes a draft and opens it as the agreement itself, where the people and
 * everything agreed are set. A document written elsewhere can be brought
 * in as the start.
 */
import {
  $,
  component$,
  useSignal,
  useVisibleTask$,
  type QRL,
} from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { type Template } from "~/lib/agreements";

const CHOICE =
  "v-focus flex min-h-[92px] flex-col gap-1 rounded-[18px] border border-inset-line bg-inset px-4 py-3.5 text-left transition-colors hover:border-selected-line disabled:pointer-events-none disabled:opacity-50";

export const NewAgreement = component$<{
  onCancel$: QRL<() => void>;
  /** A draft was made: it opens to be filled in. */
  onMade$: QRL<(key: string) => void>;
  /** A document was picked to start from. */
  onFile$: QRL<(event: Event, input: HTMLInputElement) => void>;
}>(({ onCancel$, onMade$, onFile$ }) => {
  const templates = useSignal<Template[]>([]);
  const busy = useSignal(false);
  const failed = useSignal<string | null>(null);

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    templates.value = await invoke<Template[]>("agreement_templates").catch(
      () => [],
    );
  });

  const start = $(async (template: string) => {
    if (busy.value) return;
    busy.value = true;
    failed.value = null;
    try {
      await onMade$(
        await invoke<string>("agreement_new", {
          template,
          title: "",
          other: "",
          text: "",
        }),
      );
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });

  const blank = templates.value.find((t) => t.id === "blank");
  return (
    <div class="flex flex-col gap-5" data-testid="agreement-new">
      <div class="flex flex-col gap-1.5">
        <h1 class="text-[32px] font-extrabold leading-tight text-fg">
          What is this agreement for?
        </h1>
        <p class="text-[15px] text-fg-2">
          Pick the closest. You set who is in it and what is agreed on the next
          screen, and nothing is sent until you send it.
        </p>
      </div>
      {failed.value && (
        <Alert tone="warn" title="Not yet" data-testid="agreement-new-failed">
          {failed.value}
        </Alert>
      )}
      <div class="grid gap-3 sm:grid-cols-2">
        {templates.value
          .filter((t) => t.id !== "blank")
          .map((t) => (
            <button
              key={t.id}
              type="button"
              class={CHOICE}
              disabled={busy.value}
              onClick$={() => start(t.id)}
              data-testid={`agreement-template-${t.id}`}
            >
              <span class="text-base font-bold text-fg">{t.name}</span>
              <span class="text-[13px] text-fg-2">{t.about}</span>
            </button>
          ))}
        {blank && (
          <button
            type="button"
            class={CHOICE}
            disabled={busy.value}
            onClick$={() => start("blank")}
            data-testid="agreement-template-blank"
          >
            <span class="text-base font-bold text-fg">Something else</span>
            <span class="text-[13px] text-fg-2">{blank.about}</span>
          </button>
        )}
        <button
          type="button"
          class={CHOICE}
          disabled={busy.value}
          onClick$={() =>
            document.getElementById("agreement-new-file")?.click()
          }
          data-testid="agreement-new-bring-in"
        >
          <span class="text-base font-bold text-fg">Bring in a document</span>
          <span class="text-[13px] text-fg-2">
            A Word file, Markdown, text or a PDF written elsewhere. Its words
            become the start of a draft you can change.
          </span>
        </button>
        <input
          id="agreement-new-file"
          type="file"
          accept=".docx,.md,.markdown,.txt,.pdf,.flowsta-agreement,.json,application/json"
          class="sr-only"
          data-testid="agreement-file"
          onChange$={onFile$}
        />
      </div>
      <div class="flex justify-end">
        <Button
          disabled={busy.value}
          onClick$={onCancel$}
          data-testid="agreement-new-cancel"
        >
          Cancel
        </Button>
      </div>
    </div>
  );
});
