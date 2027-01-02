/**
 * Settings, Devices: every device of this identity with one mark each, and
 * what is done about them: adding one with the code it shows, naming this
 * one, removing one, and the 24 words where an older identity needs them.
 * What may be said of a device is decided in ~/lib/devices-list; the page
 * (routes/settings) reads and does.
 */
import { $, component$, useSignal, useVisibleTask$, type QRL } from "@builder.io/qwik";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, SectionLabel } from "~/components/ui/Card";
import { Dialog } from "~/components/ui/Dialog";
import { LineIcon } from "~/components/ui/LineIcon";
import { MenuItem, MoreMenu } from "~/components/ui/MoreMenu";
import { Loading, Row, RowNote, Rows, RowTitle } from "~/components/ui/Row";
import { StillWorking } from "~/components/ui/StillWorking";
import { StateMark } from "~/components/ui/StateMark";
import { isThisDevice } from "~/lib/device-rules";
import { codeWhole, confirmFor, devicesCounted, deviceSaid, gettingText, moveNote, platformName, savesSaid, wordsProblem, type DeviceRow, type DevicesProgress, type MoveStatus, type NewDevice, type Standing } from "~/lib/devices-list";

/** What a dialog asks. `words` says why they are wanted. */
export type DeviceAsking = { what: "code" } | { what: "yes"; device: NewDevice } | { what: "remove"; device: DeviceRow } | { what: "words"; why: "first" | "confirm" | "guard" } | null;

export interface DevicesProps {
  /** Null while the list is on its way. */
  devices: DeviceRow[] | null;
  /** The Vault's records are still starting: the list takes minutes, not moments. */
  starting: boolean;
  /** A device this one knows has not been heard yet since the Vault opened. */
  reaching: boolean;
  progress: DevicesProgress | null;
  move: MoveStatus | null;
  standing: Standing;
  now: number;
  /** The device just added here, until it is listed; `long` once it has taken a while. */
  waiting: { name: string; long: boolean } | null;
  onStopWaiting$: QRL<() => void>;
  /** The code to type on another device, to confirm this one. */
  confirm: { code: string; heard: boolean } | null;
  onConfirm$: QRL<() => void>;
  onConfirmStop$: QRL<() => void>;
  renaming: boolean;
  onRenaming$: QRL<(on: boolean) => void>;
  onRename$: QRL<(name: string) => void>;
  asking: DeviceAsking;
  onAsk$: QRL<(what: DeviceAsking) => void>;
  busy: boolean;
  /** What went wrong with what is being done. */
  problem: string;
  onTyped$: QRL<() => void>;
  onCode$: QRL<(code: string) => void>;
  onYes$: QRL<() => void>;
  onNo$: QRL<() => void>;
  onRemove$: QRL<(device: DeviceRow) => void>;
  onWords$: QRL<(words: string) => void>;
}

const INPUT = "v-focus w-full border border-control-line bg-field text-base text-fg placeholder:text-fg-2";

export const Devices = component$<DevicesProps>((props) => {
  const list = props.devices;
  const note = moveNote(props.move);
  const { device, enrollment } = props.standing;
  const names = Object.fromEntries((list ?? []).map((d) => [d.install_id, d.name]));
  return (
    <>
      {note && (
        <p class="m-0 text-[15px] text-fg-2" data-testid="move-note">
          {note}
        </p>
      )}
      {props.waiting && (
        <Alert tone="info" title={props.waiting.long ? `Still waiting for ${props.waiting.name}` : `Waiting for ${props.waiting.name} to start`} data-testid={props.waiting.long ? "device-still-waiting" : "device-waiting"}>
          {props.waiting.long ? "Check that Flowsta Vault is open there." : "This usually takes a minute or two."}
          {props.waiting.long && (
            <Button q:slot="actions" onClick$={props.onStopWaiting$}>
              Close
            </Button>
          )}
        </Alert>
      )}
      {!props.asking && !props.renaming && props.problem && <Alert tone="bad" title={props.problem} data-testid="devices-problem" />}

      {confirmFor(props.standing) && !props.confirm && (
        <Alert tone="warn" title="Confirm this device" data-testid="device-confirm">
          {confirmFor(props.standing) === "teams" ? "Teams do not count what it signs yet. You do this once." : "Your account does not count it yet. You do this once."}
          <Button q:slot="actions" disabled={props.busy} data-testid="device-confirm-other" onClick$={props.onConfirm$}>
            Use another device
          </Button>
          <Button q:slot="actions" kind="primary" disabled={props.busy} data-testid="device-confirm-words" onClick$={() => props.onAsk$({ what: "words", why: "confirm" })}>
            Use my 24 words
          </Button>
        </Alert>
      )}
      {props.confirm && (
        <Card data-testid="device-confirm-code">
          <SectionLabel>Type this code on your other device</SectionLabel>
          <p class="m-0 text-fg-2">There, open Settings, Devices, and choose Add a device.</p>
          <p class="m-0 select-all rounded-[22px] bg-inset px-5 py-4 text-center font-mono text-2xl font-bold tracking-widest text-fg">{props.confirm.code}</p>
          <p role="status" class="m-0 text-[15px] text-fg-2">
            {props.confirm.heard ? "Now choose Add device there." : "Waiting for your other device. The code works for 5 minutes."}
          </p>
          <Button class="self-start" data-testid="device-confirm-stop" onClick$={props.onConfirmStop$}>
            Stop
          </Button>
        </Card>
      )}

      <Card class="!gap-2 !px-3.5 !pb-3 !pt-[22px]" data-testid="devices-list">
        <SectionLabel class="mx-3.5">{list?.length ? devicesCounted(list) : "Your devices"}</SectionLabel>
        {!list?.length ? (
          <Loading words={props.starting || list ? "Your Vault is still starting. Your devices show here in a few minutes." : "Reading your devices..."} explained={props.starting || !!list} rows={2} />
        ) : (
          <Rows>
            {list.map((d) => {
              const mine = isThisDevice(d);
              const said = deviceSaid(d, props.progress?.siblings ?? [], props.progress?.mine.records ?? 0, props.now);
              const saves = d.state === "setting_up" ? savesSaid(props.progress?.siblings.find((s) => s.install_id === d.install_id)?.holds) : null;
              const more = [platformName(d.platform), said.more].filter(Boolean).join(" · ");
              const getting = mine ? gettingText(props.progress?.fetching, names) : "";
              if (mine && props.renaming)
                return (
                  <Row key={`${d.install_id}-name`} wrap>
                    <LineIcon q:slot="lead" of={d.platform === "macos" ? "mac" : "device"} />
                    <NameForm name={d.name} busy={props.busy} problem={props.problem} onTyped$={props.onTyped$} onCancel$={() => props.onRenaming$(false)} onName$={props.onRename$} />
                  </Row>
                );
              return (
                <Row key={d.install_id} wrap data-testid="device-row">
                  <LineIcon q:slot="lead" of={d.platform === "macos" ? "mac" : "device"} />
                  <RowTitle class={d.state === "removed" ? "!text-fg-2" : ""}>{d.name}</RowTitle>
                  <RowNote>{more}</RowNote>
                  {(saves || getting) && <RowNote>{saves ? saves.says : getting}</RowNote>}
                  {saves && (
                    <span aria-hidden="true" class="mt-2 block h-1.5 max-w-[320px] overflow-hidden rounded-full bg-inset">
                      <span class="block h-full rounded-full bg-accent" style={{ width: `${Math.round(saves.part * 100)}%` }} />
                    </span>
                  )}
                  <span q:slot="end" class="flex items-center gap-2 max-[640px]:-mr-3 max-[640px]:-mt-2 max-[640px]:w-[calc(100%+12px)] max-[640px]:gap-0 max-[640px]:justify-between max-[640px]:pl-[59px]">
                    <span data-testid="device-state" data-name={d.name} data-mine={mine || undefined} data-more={said.more ?? undefined}>
                      <StateMark mark={said.mark}>{said.says}</StateMark>
                    </span>
                    {d.state === "this_device" ? (
                      <MoreMenu key="mine" dots label={`More about ${d.name}`} data-testid="device-menu">
                        <MenuItem data-testid="device-rename" onClick$={() => props.onRenaming$(true)}>
                          Rename
                        </MenuItem>
                      </MoreMenu>
                    ) : !mine && d.state !== "removed" ? (
                      <MoreMenu key="other" dots label={`More about ${d.name}`} data-testid="device-menu">
                        <MenuItem danger data-testid="device-remove" onClick$={() => props.onAsk$({ what: "remove", device: d })}>
                          Remove
                        </MenuItem>
                      </MoreMenu>
                    ) : (
                      // As wide as the menu, so the marks stand under each other.
                      <span aria-hidden="true" class="block w-10" />
                    )}
                  </span>
                </Row>
              );
            })}
          </Rows>
        )}
      </Card>
      {props.reaching && !!list?.length && (
        <p role="status" class="m-0 flex items-center gap-2.5 text-[15px] text-fg-2" data-testid="devices-reaching">
          <span aria-hidden="true" class="v-spin" />
          Looking for your other devices. After opening, this can take a few minutes.
        </p>
      )}
      <p class="m-0 text-[15px] text-fg-2">Your data is kept on every device. Once you have unlocked one, it goes on syncing after it locks.</p>

      {device === "registered" && (enrollment === "none" || enrollment === "waiting") && (
        <Card class="!gap-2 !px-3.5 !pb-3 !pt-[22px]" data-testid="who-can-add">
          <SectionLabel class="mx-3.5">Who can add a device</SectionLabel>
          {enrollment === "none" ? (
            <Row key="none" wrap>
              <LineIcon q:slot="lead" of="key" />
              <RowTitle>Anyone with your Vault password on one of your devices, or an export</RowTitle>
              <RowNote>Enter your 24 words once. From 7 days later, adding a device needs them, or a yes on a device you have</RowNote>
              <Button q:slot="end" kind="primary" disabled={props.busy} class="max-[640px]:ml-[59px]" data-testid="who-can-add-words" onClick$={() => props.onAsk$({ what: "words", why: "guard" })}>
                Enter my 24 words
              </Button>
            </Row>
          ) : (
            <Row key="waiting" wrap>
              <LineIcon q:slot="lead" of="key" />
              <RowTitle>Soon, only you</RowTitle>
              <RowNote>From 7 days after you entered your 24 words, adding a device needs them, or a yes on a device you have</RowNote>
              <StateMark q:slot="end" mark="wait">
                Within 7 days
              </StateMark>
            </Row>
          )}
        </Card>
      )}

      {props.asking?.what === "code" && (
        <CodeDialog busy={props.busy} problem={props.problem} onTyped$={props.onTyped$} onCancel$={() => props.onAsk$(null)} onCode$={props.onCode$} />
      )}
      {props.asking?.what === "words" && (
        <WordsDialog why={props.asking.why} busy={props.busy} problem={props.problem} onTyped$={props.onTyped$} onCancel$={() => props.onAsk$(null)} onWords$={props.onWords$} />
      )}
      {props.asking?.what === "yes" && (
        <Dialog title={`Add ${props.asking.device.name || "the new device"}?`} data-testid="device-yes">
          <p class="m-0 text-fg-2">{platformName(props.asking.device.platform)}. It will be able to sign in and approve as you, and it keeps a copy of your private data.</p>
          <StillWorking when={props.busy} />
          <Button q:slot="actions" size={50} disabled={props.busy} data-testid="device-decline" onClick$={props.onNo$}>
            Don't add
          </Button>
          <Button q:slot="actions" size={50} kind="primary" busy={props.busy} data-testid="device-approve" onClick$={props.onYes$}>
            Add device
          </Button>
        </Dialog>
      )}
      {props.asking?.what === "remove" && <RemoveDialog device={props.asking.device} busy={props.busy} problem={props.problem} onCancel$={() => props.onAsk$(null)} onRemove$={props.onRemove$} />}
    </>
  );
});

const RemoveDialog = component$<{ device: DeviceRow; busy: boolean; problem: string; onCancel$: QRL<() => void>; onRemove$: QRL<(device: DeviceRow) => void> }>((props) => (
  <Dialog title={`Remove ${props.device.name}?`} data-testid="device-remove-ask">
    <p class="m-0 text-fg-2">It can no longer sign in or approve as you, and it stops syncing the next time it is online. What is already on it stays there.</p>
    {props.problem && <Alert tone="bad" title={props.problem} />}
    <StillWorking when={props.busy} />
    <Button q:slot="actions" size={50} disabled={props.busy} onClick$={props.onCancel$}>
      Cancel
    </Button>
    <Button q:slot="actions" size={50} kind="danger-filled" busy={props.busy} data-testid="device-remove-yes" onClick$={() => props.onRemove$(props.device)}>
      Remove
    </Button>
  </Dialog>
));

const NameForm = component$<TypedDialog & { name: string; onName$: QRL<(name: string) => void> }>((props) => {
  const box = useSignal<HTMLInputElement>();
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    box.value?.focus();
    box.value?.select();
    // The keyboard goes back to where it was: this device's menu.
    cleanup(() => setTimeout(() => document.querySelector<HTMLButtonElement>('[data-testid="device-state"][data-mine] ~ div button')?.focus()));
  });
  const leave = $((event: KeyboardEvent) => {
    if (event.key === "Escape") return props.onCancel$();
  });
  return (
    <form preventdefault:submit class="flex flex-wrap items-center gap-2.5" onKeyDown$={leave} onSubmit$={() => props.onName$(box.value?.value ?? "")}>
      <input
        ref={box}
        type="text"
        maxLength={40}
        value={props.name}
        aria-label="Device name"
        aria-invalid={props.problem ? true : undefined}
        data-testid="device-rename-input"
        class={`${INPUT} min-h-11 min-w-0 flex-1 basis-[180px] rounded-full px-[18px]`}
        onInput$={props.onTyped$}
      />
      <Button onClick$={props.onCancel$}>Cancel</Button>
      <Button type="submit" kind="primary" busy={props.busy} data-testid="device-rename-save">
        Save
      </Button>
      {props.problem && (
        <span class="w-full">
          <Wrong text={props.problem} />
        </span>
      )}
    </form>
  );
});

const Wrong = component$<{ text: string }>(({ text }) => (
  <p role="alert" class="m-0 text-sm font-medium text-bad" data-testid="devices-wrong">
    {text}
  </p>
));

interface TypedDialog {
  busy: boolean;
  problem: string;
  /** The person typed again: what was wrong is no longer said. */
  onTyped$: QRL<() => void>;
  onCancel$: QRL<() => void>;
}

const CodeDialog = component$<TypedDialog & { onCode$: QRL<(code: string) => void> }>((props) => {
  const code = useSignal("");
  const box = useSignal<HTMLInputElement>();
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => box.value?.focus());
  return (
    <form
      preventdefault:submit
      class="contents"
      onSubmit$={() => {
        if (codeWhole(code.value) && !props.busy) return props.onCode$(code.value);
      }}
    >
      <Dialog title="Add a device" data-testid="device-add-ask">
        <ol class="m-0 grid list-decimal gap-1.5 pl-5 text-fg-2">
          <li>Open Flowsta Vault on the new device.</li>
          <li>Choose "I already have one", then "Use another device".</li>
          <li>Type the code it shows.</li>
        </ol>
        <input
          ref={box}
          class={`${INPUT} min-h-[54px] rounded-full px-5 text-center font-mono !text-lg font-bold uppercase tracking-widest`}
          placeholder="XXXX-XXXX-XXXX"
          aria-label="Code from the new device"
          autocomplete="off"
          autocapitalize="characters"
          spellcheck={false}
          maxLength={20}
          data-testid="device-code"
          onInput$={(_, el) => {
            code.value = el.value;
            return props.onTyped$();
          }}
        />
        {props.problem && <Wrong text={props.problem} />}
        <p class="m-0 text-[14.5px] text-fg-2">{props.busy ? "Finding the new device. This can take a minute or so." : "With your 24 words, the new device does not need this one."}</p>
        <Button q:slot="actions" size={50} onClick$={props.onCancel$}>
          Cancel
        </Button>
        <Button q:slot="actions" size={50} type="submit" kind="primary" busy={props.busy} disabled={!codeWhole(code.value)} data-testid="device-code-submit">
          Next
        </Button>
      </Dialog>
    </form>
  );
});

const WHY = {
  first: "This identity was made before devices could be added. Your 24 words, typed once, fill in what a new device needs.",
  confirm: "They show that this device is yours.",
  guard: "From 7 days later, adding a device needs them, or a yes on a device you have.",
};

const WordsDialog = component$<TypedDialog & { why: keyof typeof WHY; onWords$: QRL<(words: string) => void> }>((props) => {
  const words = useSignal("");
  const wrong = useSignal("");
  const box = useSignal<HTMLTextAreaElement>();
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => box.value?.focus());
  return (
    <form
      preventdefault:submit
      class="contents"
      onSubmit$={async () => {
        wrong.value = wordsProblem(words.value) ?? "";
        if (!wrong.value && !props.busy) await props.onWords$(words.value.trim().split(/\s+/).join(" ").toLowerCase());
      }}
    >
      <Dialog title="Your 24 words" data-testid={props.why === "first" ? "phrase-first" : "device-words-ask"}>
        <p class="m-0 text-fg-2">{WHY[props.why]} They are used now and not kept.</p>
        <textarea
          ref={box}
          class={`${INPUT} min-h-[120px] resize-none rounded-3xl px-[18px] py-3.5`}
          aria-label="Your 24 words, with spaces between"
          autocomplete="off"
          autocapitalize="none"
          spellcheck={false}
          data-testid="device-words"
          onInput$={(_, el) => {
            [words.value, wrong.value] = [el.value, ""];
            return props.onTyped$();
          }}
        />
        {(wrong.value || props.problem) && <Wrong text={wrong.value || props.problem} />}
        <Button q:slot="actions" size={50} disabled={props.busy} onClick$={props.onCancel$}>
          Cancel
        </Button>
        <Button q:slot="actions" size={50} type="submit" kind="primary" busy={props.busy} disabled={!words.value.trim()} data-testid="device-words-done">
          Done
        </Button>
      </Dialog>
    </form>
  );
});
