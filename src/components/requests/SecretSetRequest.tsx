/**
 * A program on this computer asks the person to supply one of a team's
 * secrets. The value is typed here, in the Vault's own field, or is the
 * contents of a file the person picks here, and goes into the team's home; the program learns only that it was set.
 */
import { $, component$, useSignal, type QRL } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Inset } from "~/components/ui/Card";
import { Field } from "~/components/ui/Field";
import { secretSetAsk, toProve } from "~/lib/asks";
import type { SecretSetRequestInfo } from "~/lib/teams";
import { Ask } from "./Ask";
import { Fact } from "./Row";

export const SecretSetRequest = component$<{
  request: SecretSetRequestInfo;
  /**
   * Gives the value, or `null` for "not now", for the request this dialog
   * was drawn for. Resolves to why it was not kept, if it was not: `same`
   * when another secret has this value, which `anyway` says yes to.
   */
  onAnswer$: QRL<
    (id: string, value: string | null, file?: string, anyway?: boolean) => Promise<{ why: string; same: boolean } | null>
  >;
}>(({ request, onAnswer$ }) => {
  const typed = useSignal("");
  const busy = useSignal(false);
  const error = useSignal<string | null>(null);
  /** Another secret has the value given: what the Vault says of it. */
  const same = useSignal<string | null>(null);
  const asked = secretSetAsk(request);
  const words = same.value ? { ...asked, yes: "Save anyway" } : asked;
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
    same.value = null;
    picked.value = path;
  });
  return (
    <Ask
      words={words}
      ids={{ box: "secret-set-dialog", no: "secret-set-deny", yes: "secret-set-approve" }}
      busy={busy.value}
      notYet={typed.value.length === 0 && !picked.value}
      prove={toProve(request)}
      proveLast
      onAnswer$={async (yes) => {
        if (!yes) return void (await onAnswer$(id, null));
        busy.value = true;
        const anyway = same.value !== null;
        const not = picked.value ? await onAnswer$(id, null, picked.value, anyway) : await onAnswer$(id, typed.value, undefined, anyway);
        error.value = not && !not.same ? not.why : null;
        same.value = not?.same ? not.why : null;
        if (!not) typed.value = "";
        busy.value = false;
      }}
    >
      <div class="flex flex-col gap-2.5">
        {picked.value ? (
          <Inset class="flex flex-col gap-2.5">
            <Fact
              label="The value is what this file holds"
              value={shown.value}
            />
            <div>
              <Button
                kind="quiet"
                class="!px-0"
                disabled={busy.value}
                data-testid="secret-set-type"
                onClick$={() => {
                  picked.value = null;
                  same.value = null;
                }}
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
              onInput$={(v) => {
                typed.value = v;
                same.value = null;
              }}
              data-testid="secret-set-value"
            />
            <div>
              <Button
                kind="quiet"
                class="!px-0"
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
        {same.value && (
          <Alert tone="warn" title="Before you save" data-testid="secret-set-same">
            {same.value}
          </Alert>
        )}
        {error.value && <Alert tone="bad" title={error.value} />}
      </div>
    </Ask>
  );
});
