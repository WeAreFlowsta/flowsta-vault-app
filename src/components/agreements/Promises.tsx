/**
 * What is promised in an agreement, and where each promise stands. The one
 * who promised says "I have done this" and may name the file they made;
 * whoever it was for answers "Received" or says what is wrong. Nothing
 * here makes anyone do anything: it is the record of who said what, when.
 * The file never passes through the Vault, only its fingerprint.
 */
import { $, component$, useSignal } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { Field } from "~/components/ui/Field";
import { StateMark } from "~/components/ui/StateMark";
import {
  PROMISE_STATE,
  fileCheckLine,
  promiseLines,
  shortDid,
  type AgreementRow,
  type FileCheck,
  type Promise_,
} from "~/lib/agreements";

const pickFile = async (title: string): Promise<string | null> => {
  const { open } = await import("@tauri-apps/plugin-dialog");
  const path = await open({ multiple: false, title });
  return typeof path === "string" ? path : null;
};

export const Promises = component$<{
  agreement: string;
  promises: Promise_[];
  /** The checker's own sentence for each, in the same order. */
  sentences: string[];
  parties: AgreementRow["parties"];
}>(({ agreement, promises, sentences, parties }) => {
  const list = useSignal<Promise_[]>(promises);
  const busy = useSignal(false);
  const failed = useSignal<string | null>(null);
  /** The promise whose step is open, and which step. */
  const step = useSignal<{ id: string; what: "done" | "wrong" } | null>(null);
  const file = useSignal<string | null>(null);
  const wrong = useSignal("");
  const checkedFile = useSignal<{ id: string; found: FileCheck } | null>(null);

  const run = $(async (command: string, args: Record<string, unknown>) => {
    busy.value = true;
    failed.value = null;
    try {
      list.value = await invoke<Promise_[]>(command, {
        key: agreement,
        ...args,
      });
      step.value = null;
      file.value = null;
      wrong.value = "";
      checkedFile.value = null;
    } catch (e) {
      failed.value = String(e);
    } finally {
      busy.value = false;
    }
  });

  const chooseFile = $(async () => {
    file.value = await pickFile("The file you made");
  });

  const checkCopy = $(async (id: string) => {
    const path = await pickFile("Your copy of the file");
    if (!path) return;
    failed.value = null;
    try {
      const found = await invoke<FileCheck>("agreement_promise_check_file", {
        key: agreement,
        promise: id,
        path,
      });
      checkedFile.value = { id, found };
    } catch (e) {
      failed.value = String(e);
    }
  });

  const name = (did: string) => {
    const party = parties.find((p) => p.who === did);
    return party?.is_me ? "You" : (party?.name ?? shortDid(did));
  };

  return (
    <Card data-testid="agreement-promises">
      <SectionLabel>What is promised</SectionLabel>
      {failed.value && (
        <Alert
          tone="warn"
          title="That did not work"
          data-testid="promise-failed"
        >
          {failed.value}
        </Alert>
      )}
      <div class="flex flex-col gap-2.5">
        {list.value.map((p, i) => {
          const open = step.value?.id === p.id ? step.value.what : null;
          const canDo = p.mine && (p.state === "open" || p.state === "problem");
          const canAnswer =
            p.for_me && p.state !== "not_yet" && p.state !== "open";
          const fileName = file.value?.split(/[\\/]/).pop() ?? null;
          return (
            <Inset key={p.id} selected={canDo || (canAnswer && !p.answered)}>
              <div
                class="flex flex-col gap-2.5"
                data-testid={`promise-${p.id}`}
              >
                <div class="flex items-start justify-between gap-4">
                  <span class="min-w-0 flex-1 text-[15px] font-bold text-fg">
                    {sentences[i] ?? p.what}
                  </span>
                  <StateMark mark={PROMISE_STATE[p.state].mark}>
                    {PROMISE_STATE[p.state].says}
                  </StateMark>
                </div>
                {p.state !== "open" && (
                  <div
                    class="flex flex-col gap-1"
                    data-testid={`promise-${p.id}-lines`}
                  >
                    {promiseLines(p, name).map((line) => (
                      <p key={line.says} class="text-[13px] text-fg-2">
                        {line.says}
                        {line.theirs !== undefined && (
                          <q class="ml-1 break-words font-bold text-fg">
                            {line.theirs}
                          </q>
                        )}
                      </p>
                    ))}
                  </div>
                )}
                {checkedFile.value?.id === p.id && (
                  <p
                    class="text-[13px] font-bold text-fg"
                    data-testid={`promise-${p.id}-file-check`}
                  >
                    {fileCheckLine(checkedFile.value.found)}
                  </p>
                )}

                {open === "done" && (
                  <div class="flex flex-wrap items-center justify-between gap-2.5">
                    <div class="flex min-w-0 flex-1 flex-wrap items-center gap-2.5">
                      <Button
                        onClick$={chooseFile}
                        disabled={busy.value}
                        data-testid={`promise-${p.id}-file`}
                      >
                        {fileName
                          ? "Choose another file"
                          : "Add the file you made"}
                      </Button>
                      <span class="min-w-0 truncate text-[13px] text-fg-2">
                        {fileName ??
                          "Not needed. The file stays with you; only its fingerprint is signed."}
                      </span>
                    </div>
                    <Button
                      kind="primary"
                      disabled={busy.value}
                      onClick$={() =>
                        run("agreement_promise_done", {
                          promise: p.id,
                          file: file.value,
                        })
                      }
                      data-testid={`promise-${p.id}-done-sign`}
                    >
                      Sign that it is done
                    </Button>
                  </div>
                )}
                {open === "wrong" && (
                  <div class="flex flex-col gap-2.5">
                    <Field
                      label="What is wrong"
                      value={wrong.value}
                      onInput$={(value) => (wrong.value = value)}
                      data-testid={`promise-${p.id}-wrong-text`}
                    />
                    <div class="flex justify-end">
                      <Button
                        kind="primary"
                        disabled={busy.value || wrong.value.trim() === ""}
                        onClick$={() =>
                          run("agreement_promise_answer", {
                            promise: p.id,
                            problem: wrong.value,
                          })
                        }
                        data-testid={`promise-${p.id}-wrong-sign`}
                      >
                        Sign and send
                      </Button>
                    </div>
                  </div>
                )}

                {open === null && (canDo || canAnswer) && (
                  <div class="flex flex-wrap items-center justify-end gap-2.5">
                    {canAnswer && p.handed && (
                      <Button
                        kind="quiet"
                        onClick$={() => checkCopy(p.id)}
                        data-testid={`promise-${p.id}-check`}
                      >
                        Check my copy
                      </Button>
                    )}
                    {canAnswer && (
                      <Button
                        disabled={busy.value}
                        onClick$={() =>
                          (step.value = { id: p.id, what: "wrong" })
                        }
                        data-testid={`promise-${p.id}-wrong`}
                      >
                        Something is wrong
                      </Button>
                    )}
                    {canAnswer && p.state !== "received" && (
                      <Button
                        kind="primary"
                        disabled={busy.value}
                        onClick$={() =>
                          run("agreement_promise_answer", {
                            promise: p.id,
                            problem: null,
                          })
                        }
                        data-testid={`promise-${p.id}-received`}
                      >
                        Received
                      </Button>
                    )}
                    {canDo && (
                      <Button
                        kind="primary"
                        disabled={busy.value}
                        onClick$={() =>
                          (step.value = { id: p.id, what: "done" })
                        }
                        data-testid={`promise-${p.id}-done`}
                      >
                        {p.state === "problem"
                          ? "I have done it again"
                          : "I have done this"}
                      </Button>
                    )}
                  </div>
                )}
              </div>
            </Inset>
          );
        })}
      </div>
    </Card>
  );
});
