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
import { StillWorking } from "~/components/ui/StillWorking";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Choice } from "~/components/ui/Choice";
import { Field } from "~/components/ui/Field";
import { Steps } from "./Steps";
import { type Template } from "~/lib/agreements";

/**
 * What each way to start is called here, and what it sets up: who signs,
 * what it says and how it ends. A template this page has no words for
 * shows under the name and the line the Vault gives it.
 */
const STARTS: Record<string, { name: string; facts: [string, string][] }> = {
  loan: {
    name: "Loan",
    facts: [
      ["Who signs", "The lender and the borrower"],
      ["It says", "How much, and when it is paid back"],
      ["It ends", "When it is repaid"],
    ],
  },
  contractor: {
    name: "Work for a client",
    facts: [
      ["Who signs", "You and the client"],
      ["It says", "What is delivered, by when, for how much"],
      ["It ends", "When either side gives notice"],
    ],
  },
  confidentiality: {
    name: "Confidentiality",
    facts: [
      ["Who signs", "Both sides"],
      ["It says", "What is shared, and who may see it"],
      ["It ends", "On a date you pick"],
    ],
  },
  consent: {
    name: "Consent",
    facts: [
      ["Who signs", "Whoever asks and whoever agrees"],
      ["It says", "What is agreed to"],
      ["It ends", "Whenever it is taken back"],
    ],
  },
};

/** What "Your own document" is picked as. */
const DOCUMENT = "a-document";

export const NewAgreement = component$<{
  /** Who it is with, where that is known already: they are in it from the start. */
  other?: string | null;
  onCancel$: QRL<() => void>;
  /** A draft was made: it opens to be filled in. */
  onMade$: QRL<(key: string, template: string) => void>;
  /** A document was picked to start from. */
  onFile$: QRL<(event: Event, input: HTMLInputElement) => void>;
}>(({ other = null, onCancel$, onMade$, onFile$ }) => {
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
          other: other ?? "",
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
      facts: [] as [string, string][],
    },
    ...templates.value
      .filter((t) => t.id !== "blank")
      .map((t) => ({
        id: t.id,
        name: STARTS[t.id]?.name ?? t.name,
        about: t.about,
        facts: STARTS[t.id]?.facts ?? [],
      })),
    {
      id: DOCUMENT,
      name: "Your own document",
      about:
        "A Word file, Markdown, text or a PDF written elsewhere. Its words become the start, and you can change them.",
      facts: [],
    },
  ];
  const chosen = choices.find((c) => c.id === picked.value) ?? choices[0];

  return (
    <div class="flex max-w-3xl flex-col gap-5" data-testid="agreement-new">
      <div class="flex flex-col gap-3">
        <h1 class="text-[32px] font-extrabold leading-tight text-fg">
          New agreement
        </h1>
        <Steps at={1} />
      </div>
      <StillWorking when={busy.value} />
      {failed.value && (
        <Alert tone="warn" title="Not yet" data-testid="agreement-new-failed">
          {failed.value}
        </Alert>
      )}
      <section class="v-card flex flex-col gap-7 rounded-3xl px-[30px] py-7 max-[700px]:px-5 max-[700px]:py-[22px]">
        <Field
          label="What is it called?"
          value={title.value}
          placeholder="Loan to Kim"
          onInput$={(v) => (title.value = v)}
          data-testid="agreement-new-title"
        />
        <div class="flex flex-col gap-[9px]">
          <span
            class="text-base font-semibold text-fg"
            data-testid="agreement-new-step"
          >
            How do you want to start?
          </span>
          <Choice
            label="How do you want to start?"
            across
            value={picked.value}
            choices={choices.map((c) => ({
              value: c.id,
              label: c.name,
              testid:
                c.id === DOCUMENT
                  ? "agreement-new-bring-in"
                  : `agreement-template-${c.id}`,
            }))}
            onPick$={(value) => {
              picked.value = value;
            }}
            disabled={busy.value}
            data-testid="agreement-new-starts"
          />
          <p class="mt-1 text-fg-2" data-testid="agreement-new-about">
            {chosen.about}
          </p>
          {chosen.facts.length > 0 && (
            <dl
              class="mt-1.5 grid grid-cols-[auto_1fr] gap-x-[22px] gap-y-[9px]"
              data-testid="agreement-new-facts"
            >
              {chosen.facts.map(([what, says]) => (
                <>
                  <dt key={`${what}-t`} class="text-fg-2">
                    {what}
                  </dt>
                  <dd key={`${what}-d`} class="m-0 text-fg">
                    {says}
                  </dd>
                </>
              ))}
            </dl>
          )}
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
        <div class="flex flex-wrap justify-end gap-3 max-[700px]:[&>button]:flex-1">
          <Button
            size={50}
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
            size={50}
            disabled={busy.value}
            onClick$={next}
            data-testid="agreement-new-next"
          >
            {picked.value === DOCUMENT ? "Choose a file" : "Next"}
          </Button>
        </div>
      </section>
    </div>
  );
});
