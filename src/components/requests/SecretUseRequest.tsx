/**
 * A program on this device asks to be run with one of a team's secrets.
 * The person sees the exact command and the folder; the Vault starts it.
 */
import { component$, useSignal, type QRL } from "@builder.io/qwik";
import { secretUseAsk, standWords, type SecretUseAsk } from "~/lib/asks";
import { Ask } from "./Ask";

export interface SecretUseRequestInfo extends SecretUseAsk {
  id: string;
  env_name: string;
  /** A program asked: a yes needs the Vault's password too. */
  prove?: boolean;
}

export const SecretUseRequest = component$<{
  request: SecretUseRequestInfo;
  onAnswer$: QRL<(approved: boolean, again?: boolean) => void>;
}>(({ request, onAnswer$ }) => {
  const stand = useSignal(false);
  const words = standWords(request);
  return (
    <Ask
      words={secretUseAsk(request)}
      ids={{ box: "secret-use-dialog", no: "secret-use-deny", yes: "secret-use-approve" }}
      choice={words ? { label: words, on: stand, id: "secret-use-stand" } : undefined}
      prove={request.prove ? request.id : null}
      onAnswer$={(yes) => onAnswer$(yes, yes && stand.value)}
    />
  );
});
