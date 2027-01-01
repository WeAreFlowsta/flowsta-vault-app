/**
 * The one shape of every window that asks: who asks and from where, the
 * question as the heading, a warning where there is one, the facts, what it
 * means, and two buttons that say what they do. What it says comes from
 * src/lib/asks.ts. The default slot stands between the facts and the
 * buttons: a field, a list to read, "Details".
 */
import { $, component$, Slot, useSignal, useTask$, type QRL, type Signal } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Dialog } from "~/components/ui/Dialog";
import { Field } from "~/components/ui/Field";
import { LineIcon } from "~/components/ui/LineIcon";
import { Letter } from "~/components/ui/OpenRow";
import { StillWorking } from "~/components/ui/StillWorking";
import { Switch } from "~/components/ui/Switch";
import type { AskWords } from "~/lib/asks";

interface AskProps {
  words: AskWords;
  /** Test ids: the window, its no and its yes; and its title and warning, where a test reads them. */
  ids: { box: string; no: string; yes: string; title?: string; warn?: string };
  onAnswer$: QRL<(yes: boolean) => unknown>;
  /** A choice that goes with the yes. */
  choice?: { label: string; note?: string; on: Signal<boolean>; id: string };
  /** The yes cannot be given yet (something is to be typed or read first). */
  notYet?: boolean;
  busy?: boolean;
  /**
   * The id of a request whose yes needs the Vault's password too: a program
   * asked, and one that controls the screen could press the button.
   */
  prove?: string | null;
  /** The password is asked by itself after the yes: there is another field here. */
  proveLast?: boolean;
  /** Only one button: there is nothing to say no to any more. */
  only?: boolean;
  wide?: boolean;
}

export const Ask = component$<AskProps>(({ words, ids, onAnswer$, choice, notYet = false, busy = false, only = false, wide = false, prove = null, proveLast = false }) => {
  const password = useSignal("");
  const wrong = useSignal("");
  const checking = useSignal(false);
  const last = useSignal(false);
  // What was typed for one request is never there for the next.
  useTask$(({ track }) => {
    track(() => prove);
    [password.value, wrong.value, checking.value, last.value] = ["", "", false, false];
  });
  const proving = !!prove && (!proveLast || last.value);
  const working = busy || checking.value;
  const yes = $(async () => {
    if (!prove) return void (await onAnswer$(true));
    if (proveLast && !last.value) return void (last.value = true);
    if (!password.value || checking.value) return;
    checking.value = true;
    wrong.value = "";
    try {
      const right = await invoke<boolean>("prove_it_is_me", { id: prove, password: password.value });
      password.value = "";
      if (right) {
        await onAnswer$(true);
        // Still here: it could not be done. What is in the slot says why and
        // can be changed, so it is shown again; the next yes asks again.
        last.value = false;
      } else wrong.value = "That is not your Vault's password.";
    } catch (e) {
      password.value = "";
      wrong.value = typeof e === "string" ? e : "Your Vault could not check that. Try again.";
    } finally {
      checking.value = false;
    }
  });
  return (
  <Dialog data-testid={ids.box} titleTestId={ids.title} title={words.title} said={[`${words.name}, ${words.from}`, words.title.replace(/[?.]$/, "") + (words.title.endsWith("?") ? "?" : "."), ...(words.warn ?? [])].join(" ").trim()} wide={wide}>
    <div q:slot="who" class="flex items-center gap-[13px]" data-testid="ask-who">
      {words.line ? <LineIcon of={words.line} /> : <Letter name={words.name} />}
      <span class="flex min-w-0 flex-col [overflow-wrap:anywhere]">
        <span class="text-base font-semibold leading-snug text-fg">{words.name}</span>
        <span class="text-[14.5px] leading-snug text-fg-2">{words.from}</span>
      </span>
    </div>
    {words.warn && (
      <Alert tone="warn" title={words.warn[0]} data-testid={ids.warn}>
        {words.warn[1]}
      </Alert>
    )}
    {words.facts.length > 0 && (
      <dl class="v-ask-facts">
        {words.facts.map((fact) => [
          <dt key={`${fact.label}?`}>{fact.label}</dt>,
          <dd key={fact.label}>{fact.code ? <code>{fact.value}</code> : fact.value}</dd>,
        ])}
      </dl>
    )}
    {words.says.map((line) => (
      <p key={line} class="m-0 text-[15.5px] leading-normal text-fg-2">
        {line}
      </p>
    ))}
    {/* Kept in the page while the password is asked: what was typed there stays. */}
    <div class={proveLast && last.value ? "hidden" : "contents"}>
      <Slot />
    </div>
    {choice && <Switch label={choice.label} note={choice.note} on={choice.on.value} onFlip$={(on) => { choice.on.value = on; }} data-testid={choice.id} />}
    {proving && (
      <form preventdefault:submit onSubmit$={yes}>
        <Field
          label="Your Vault's password"
          type="password"
          autocomplete="off"
          value={password.value}
          disabled={checking.value}
          help="A program asked for this, so your Vault checks that it is you."
          error={wrong.value || undefined}
          onInput$={(typed) => {
            password.value = typed;
          }}
          data-testid="prove-password"
        />
      </form>
    )}
    <StillWorking when={working} />
    <div q:slot="actions" class="v-ask-end">
      {!only && (
        <Button size={50} disabled={working} data-testid={ids.no} onClick$={() => onAnswer$(false)}>
          {words.no}
        </Button>
      )}
      <Button size={50} kind={words.final ? "danger-filled" : "primary"} busy={working} disabled={notYet || (proving && !password.value)} data-testid={ids.yes} onClick$={yes}>
        {words.yes}
      </Button>
    </div>
  </Dialog>
  );
});
