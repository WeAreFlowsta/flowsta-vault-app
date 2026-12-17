/**
 * The first step of making an agreement: how to start. Blank is already
 * picked; a template or a document written elsewhere can be picked in its
 * place. Next makes the draft and goes on to who is agreeing.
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
import { Field } from "~/components/ui/Field";
import { Steps } from "./Steps";
import { type Template } from "~/lib/agreements";

const CHOICE =
  "v-focus flex min-h-[92px] flex-col gap-1 rounded-[18px] border px-4 py-3.5 text-left transition-colors hover:border-selected-line";
const PICKED = "border-selected-line bg-selected";
const NOT_PICKED = "border-inset-line bg-inset";

/** What "Bring in a document" is picked as. */
const DOCUMENT = "a-document";

export const NewAgreement = component$<{
  onCancel$: QRL<() => void>;
  /** A draft was made: it opens to be filled in. */
  onMade$: QRL<(key: string, template: string) => void>;
  /** A document was picked to start from. */
  onFile$: QRL<(event: Event, input: HTMLInputElement) => void>;
}>(({ onCancel$, onMade$, onFile$ }) => {
  const templates = useSignal<Template[]>([]);
  const picked = useSignal("blank");
  const title = useSignal("");
  const busy = useSignal(false);
  const failed = useSignal<string | null>(null);
  /** The Vault is still starting: the draft is made by itself once it can be. */
  const starting = useSignal(false);
  /** Cancel was pressed while it waited: nothing is made after all. */
  const stopped = useSignal(false);

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    templates.value = await invoke<Template[]>("agreement_templates").catch(
      () => [],
    );
  });

  const next = $(async () => {
    if (busy.value) return;
    if (picked.value === DOCUMENT) {
      document.getElementById("agreement-new-file")?.click();
      return;
    }
    busy.value = true;
    failed.value = null;
    // Pressed before the Vault has finished starting: no error, it goes
    // on by itself once the Vault can keep the draft. Three minutes at
    // most, then it says so.
    for (let tries = 0; ; tries++) {
      if (stopped.value) break;
      try {
        const key = await invoke<string>("agreement_new", {
          template: picked.value,
          title: title.value.trim(),
          other: "",
          text: "",
        });
        starting.value = false;
        await onMade$(key, picked.value);
        break;
      } catch (e) {
        const ready = await invoke<boolean>("cells_ready").catch(() => true);
        const notYet = !ready || /conductor not running/i.test(String(e));
        if (notYet && tries < 90) {
          starting.value = true;
          await new Promise((done) => setTimeout(done, 2000));
          continue;
        }
        starting.value = false;
        failed.value = notYet
          ? "Your Vault is taking longer than usual to start. Try again in a minute."
          : String(e);
        break;
      }
    }
    busy.value = false;
  });

  const choices = [
    {
      id: "blank",
      name: "Blank",
      about: "Start with nothing in it and add what you need.",
    },
    ...templates.value
      .filter((t) => t.id !== "blank")
      .map((t) => ({ id: t.id, name: t.name, about: t.about })),
    {
      id: DOCUMENT,
      name: "Bring in a document",
      about:
        "A Word file, Markdown, text or a PDF written elsewhere. Its words become the start, and you can change them.",
    },
  ];

  return (
    <div class="flex max-w-3xl flex-col gap-5" data-testid="agreement-new">
      <div class="flex flex-col gap-3">
        <h1 class="text-[32px] font-extrabold leading-tight text-fg">
          New agreement
        </h1>
        <Steps at={1} />
      </div>
      {failed.value && (
        <Alert tone="warn" title="Not yet" data-testid="agreement-new-failed">
          {failed.value}
        </Alert>
      )}
      <Field
        label="What is this agreement called?"
        value={title.value}
        placeholder="An agreement"
        onInput$={(v) => (title.value = v)}
        data-testid="agreement-new-title"
      />
      <p
        class="text-[13px] font-bold text-fg-2"
        data-testid="agreement-new-step"
      >
        How do you want to start?
      </p>
      <div class="grid gap-3 sm:grid-cols-2" role="radiogroup">
        {choices.map((choice) => (
          <button
            key={choice.id}
            type="button"
            role="radio"
            aria-checked={picked.value === choice.id}
            class={[CHOICE, picked.value === choice.id ? PICKED : NOT_PICKED]}
            onClick$={() => (picked.value = choice.id)}
            data-testid={
              choice.id === DOCUMENT
                ? "agreement-new-bring-in"
                : `agreement-template-${choice.id}`
            }
          >
            <span class="text-base font-bold text-fg">{choice.name}</span>
            <span class="text-[13px] text-fg-2">{choice.about}</span>
          </button>
        ))}
        <input
          id="agreement-new-file"
          type="file"
          accept=".docx,.md,.markdown,.txt,.pdf,.flowsta-agreement,.json,application/json"
          class="sr-only"
          data-testid="agreement-file"
          onChange$={onFile$}
        />
      </div>
      {starting.value && (
        <p
          class="text-right text-[14px] text-fg-2"
          data-testid="agreement-new-starting"
        >
          Your Vault is still starting. This continues by itself in a moment.
        </p>
      )}
      <div class="flex flex-wrap justify-end gap-2.5">
        <Button
          disabled={busy.value && !starting.value}
          onClick$={async () => {
            stopped.value = true;
            await onCancel$();
          }}
          data-testid="agreement-new-cancel"
        >
          Cancel
        </Button>
        <Button
          kind="primary"
          disabled={busy.value}
          onClick$={next}
          data-testid="agreement-new-next"
        >
          Next
        </Button>
      </div>
    </div>
  );
});
