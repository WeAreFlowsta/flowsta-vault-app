/**
 * A program on this computer asks the person to supply one of a team's
 * secrets. The value is typed here, in the Vault's own field, and goes
 * into the team's home; the program learns only that it was set.
 */
import { component$, useSignal, type QRL } from "@builder.io/qwik";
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
  onAnswer$: QRL<(id: string, value: string | null) => Promise<string | null>>;
}>(({ request, onAnswer$ }) => {
  const typed = useSignal("");
  const busy = useSignal(false);
  const error = useSignal<string | null>(null);
  const words = secretSetWords(request);
  // The request this field was opened for: what is typed here is never
  // answered to another one.
  const id = request.id;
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
        <Field
          label="The value"
          type="password"
          autocomplete="off"
          value={typed.value}
          onInput$={(v) => (typed.value = v)}
          data-testid="secret-set-value"
        />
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
          disabled={busy.value || typed.value.length === 0}
          onClick$={async () => {
            busy.value = true;
            error.value = await onAnswer$(id, typed.value);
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
