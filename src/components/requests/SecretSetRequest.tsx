/**
 * A program on this computer asks the person to supply one of a team's
 * secrets. The value is typed here, in the Vault's own field, or is the
 * contents of a file the person picks here, and goes into the team's home; the program learns only that it was set.
 */
import { $, component$, useSignal, type QRL } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert, ToneIcon } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Inset } from "~/components/ui/Card";
import { Dialog } from "~/components/ui/Dialog";
import { Field } from "~/components/ui/Field";
import { secretSetWords, type SecretSetRequestInfo } from "~/lib/teams";
import { Fact } from "./Row";

export const SecretSetRequest = component$<{
  request: SecretSetRequestInfo;
  /**
   * Gives the value, or `null` for "not now", for the request this dialog
   * was drawn for. Resolves to why it was not kept, if it was not.
   */
  onAnswer$: QRL<
    (id: string, value: string | null, file?: string) => Promise<string | null>
  >;
}>(({ request, onAnswer$ }) => {
  const typed = useSignal("");
  const busy = useSignal(false);
  const error = useSignal<string | null>(null);
  const words = secretSetWords(request);
  // The request this field was opened for: what is typed here is never
  // answered to another one.
  const id = request.id;
  // A file picked to be the value: its path. Picking sets nothing; the
  // person still says yes.
  const picked = useSignal<string | null>(null);
  const shown = useSignal("");
  const pick = $(async () => {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const path = await open({ multiple: false });
    if (!path || typeof path !== "string") return;
    try {
      // The Vault looks at it first, and gives its name back as it can be shown.
      shown.value = await invoke<string>("team_secret_file", { path });
    } catch (e) {
      error.value = typeof e === "string" ? e : "That file cannot be read.";
      return;
    }
    typed.value = "";
    error.value = null;
    picked.value = path;
  });
  return (
    <Dialog
      data-testid="secret-set-dialog"
      title={words.title}
      from={words.from}
    >
      <div q:slot="mark" class="contents">
        <ToneIcon tone="warn" size={32} />
      </div>
      <div class="flex flex-col gap-2.5">
        {request.from && (
          <Inset class="flex flex-col gap-2.5">
            <Fact label={`${request.app_name} says`} value={request.from} />
          </Inset>
        )}
        {picked.value ? (
          <Inset class="flex flex-col gap-2.5">
            <Fact
              label="The value is what this file holds"
              value={shown.value}
            />
            <div>
              <Button
                kind="quiet"
                disabled={busy.value}
                data-testid="secret-set-type"
                onClick$={() => (picked.value = null)}
              >
                Type it instead
              </Button>
            </div>
          </Inset>
        ) : (
          <>
            <Field
              label="The value"
              type="password"
              autocomplete="off"
              value={typed.value}
              onInput$={(v) => (typed.value = v)}
              data-testid="secret-set-value"
            />
            <div>
              <Button
                kind="quiet"
                disabled={busy.value}
                data-testid="secret-set-file"
                onClick$={pick}
              >
                From a file
              </Button>
            </div>
          </>
        )}
        <p data-testid="secret-set-warning" class="text-sm text-fg-2">
          {words.warning}
        </p>
        {error.value && <Alert tone="bad" title={error.value} />}
      </div>
      <div q:slot="actions" class="contents">
        <Button
          data-testid="secret-set-deny"
          disabled={busy.value}
          onClick$={() => onAnswer$(id, null)}
        >
          Not now
        </Button>
        <Button
          data-testid="secret-set-approve"
          kind="primary"
          disabled={busy.value || (typed.value.length === 0 && !picked.value)}
          onClick$={async () => {
            busy.value = true;
            error.value = picked.value
              ? await onAnswer$(id, null, picked.value)
              : await onAnswer$(id, typed.value);
            if (!error.value) typed.value = "";
            busy.value = false;
          }}
        >
          {words.yes}
        </Button>
      </div>
    </Dialog>
  );
});
