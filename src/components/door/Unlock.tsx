/**
 * The unlock screen: whose Vault it is, one password, and the other
 * identities of this device. What each is called and the order they stand
 * in is in ~/lib/identities; reading and unlocking is UnlockScreen's.
 */
import { $, component$, useSignal, useVisibleTask$, type QRL } from "@builder.io/qwik";
import { Door } from "~/components/door/Door";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Dialog } from "~/components/ui/Dialog";
import { Field } from "~/components/ui/Field";
import { Picture } from "~/components/ui/Picture";
import { BESIDE, identitiesFound, identityId, identityLine, identityTitle, type IdentityEntry } from "~/lib/identities";

export type UnlockAsking = "forgot" | "erase" | "all" | null;

export interface UnlockProps {
  /** The one an unlock opens; null for the moment before it is read. */
  now: IdentityEntry | null;
  /** The others, in the order they are shown. */
  others: IdentityEntry[];
  /** Something waits on the unlock. */
  notice: { title: string; body: string } | null;
  /** This device was removed from the identity. */
  removed: boolean;
  /** Locked, with this identity's devices still syncing. */
  syncing: boolean;
  onStop$: QRL<() => void>;
  busy: boolean;
  problem: string;
  /** The person typed again: what was wrong is no longer said. */
  onTyped$: QRL<() => void>;
  /** Resolves true once it is open. */
  onUnlock$: QRL<(password: string) => Promise<boolean>>;
  onPick$: QRL<(key: string) => void>;
  onAdd$: QRL<() => void>;
  asking: UnlockAsking;
  onAsk$: QRL<(what: UnlockAsking) => void>;
  /** The identity goes from this device; where setup then opens. */
  onReset$: QRL<(then: "restore" | "have" | "start") => void>;
}

export const Unlock = component$<UnlockProps>((props) => {
  const password = useSignal("");
  const shown = useSignal(false);
  const find = useSignal("");
  const box = useSignal<HTMLInputElement>();
  // The password is what is typed next: at the start, after choosing another
  // identity, and after a wrong one.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track }) => {
    track(() => props.now?.key);
    const wrong = track(() => props.problem);
    const asking = track(() => props.asking);
    if (asking) return;
    if (!wrong) password.value = "";
    box.value?.focus();
    if (wrong) box.value?.select();
  });
  const name = props.now ? identityTitle(props.now) : "";
  const all = props.others.length + 1;
  const found = identitiesFound(props.now ? [props.now, ...props.others] : props.others, find.value);
  const pick = $((key: string) => {
    find.value = "";
    return props.onPick$(key);
  });
  return (
    <>
      <Door id={props.now ? identityId(props.now) : ""} data-testid="unlock">
        <h1 data-testid="identity-now" data-key={props.now?.key} data-long={name.length > 24 || undefined} data-name={props.now?.label?.display_name ?? ""}>
          {name}
        </h1>
        {props.notice && (
          <div class="v-door-tell" role="status" data-testid="unlock-notice">
            <svg aria-hidden="true" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" class="flex-none">
              <path d="M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 8v4l3 2" />
            </svg>
            <div>
              <b>{props.notice.title}</b>
              {props.notice.body}
            </div>
          </div>
        )}
        {props.removed ? (
          <>
            <div class="v-door-tell" data-testid="unlock-removed">
              <svg aria-hidden="true" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" class="flex-none">
                <path d="M12 4l9 15.500H3zM12 10v4.500M12 17v.5" />
              </svg>
              <div>
                <b>This device was removed</b>
                It no longer signs in or syncs for this identity.
              </div>
            </div>
            {props.problem && (
              <p role="alert" class="m-0 font-semibold text-bad">
                {props.problem}
              </p>
            )}
            <button type="button" class="v-door-go !min-h-[50px]" disabled={props.busy} data-testid="unlock-add-back" onClick$={() => props.onReset$("have")}>
              Add it back
            </button>
            <button type="button" class="v-door-link" disabled={props.busy} data-testid="unlock-erase" onClick$={() => props.onAsk$("erase")}>
              Erase its copy
            </button>
          </>
        ) : (
          <form
            preventdefault:submit
            class="flex w-full flex-col gap-2"
            onSubmit$={async () => {
              if (!props.busy && password.value && (await props.onUnlock$(password.value))) password.value = "";
            }}
          >
            <div class="v-door-field" data-wrong={props.problem ? true : undefined}>
              <input
                ref={box}
                type={shown.value ? "text" : "password"}
                placeholder="Password"
                aria-label={`Password for ${name}`}
                aria-describedby="unlock-problem"
                aria-invalid={props.problem ? true : undefined}
                autocomplete="current-password"
                value={password.value}
                disabled={props.busy}
                data-testid="unlock-password"
                onInput$={(_, el) => {
                  password.value = el.value;
                  if (props.problem) return props.onTyped$();
                }}
              />
              <button type="button" class="v-door-eye" aria-label={shown.value ? "Hide the password" : "Show the password"} aria-pressed={shown.value} onClick$={() => (shown.value = !shown.value)}>
                <svg aria-hidden="true" width="21" height="21" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                  <path d="M2.500 12s3.500-6.500 9.500-6.500 9.500 6.500 9.500 6.500-3.500 6.500-9.500 6.500S2.500 12 2.500 12zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z" />
                  {shown.value && <path d="M4 4l16 16" />}
                </svg>
              </button>
              <button type="submit" class="v-door-go" disabled={props.busy || !password.value} aria-busy={props.busy || undefined} data-testid="unlock-submit">
                {props.busy && <span aria-hidden="true" class="v-spin" />}
                {props.busy ? "Unlocking" : "Unlock"}
              </button>
            </div>
            <p id="unlock-problem" role="alert" class="m-0 min-h-[22px] font-semibold text-bad" data-testid="unlock-problem">
              {props.problem}
            </p>
          </form>
        )}

        {props.others.length > 0 && (
          <div class="v-door-others" role="group" aria-label="Your other identities">
            {props.others.slice(0, BESIDE).map((e) => (
              <button key={e.key} type="button" disabled={props.busy} title={identityLine(e)} data-testid="identity-row" data-key={e.key} data-name={e.label?.display_name ?? ""} onClick$={() => pick(e.key)}>
                <Picture id={identityId(e)} size={34} label="" />
                <span>{identityTitle(e)}</span>
              </button>
            ))}
            {props.others.length > BESIDE && (
              <button key="all" type="button" class="!px-[18px]" disabled={props.busy} data-testid="identity-all" onClick$={() => props.onAsk$("all")}>
                <span>All {all}</span>
              </button>
            )}
          </div>
        )}
        <div class="flex flex-wrap justify-center">
          {!props.removed && (
            <button type="button" class="v-door-link" disabled={props.busy} data-testid="unlock-forgot" onClick$={() => props.onAsk$("forgot")}>
              Forgot your password?
            </button>
          )}
          <button type="button" class="v-door-link" disabled={props.busy} data-testid="identity-add" onClick$={props.onAdd$}>
            Add another identity
          </button>
        </div>
        {!props.removed && (
          <p class="v-door-state" data-on={props.syncing || undefined} data-testid="unlock-syncing">
            {props.syncing ? "Locked, and still syncing" : "Locked. Not syncing"}
            {props.syncing && (
              <button type="button" class="v-door-link !px-2" data-testid="unlock-stop" onClick$={props.onStop$}>
                Stop
              </button>
            )}
          </p>
        )}
      </Door>

      {props.asking === "forgot" && (
        <Dialog title={`Set ${name} up again on this device?`} data-testid="unlock-ask">
          <p class="m-0 text-fg-2">Nobody can look up a password, Flowsta included. Your 24 words bring your identity back, and you pick a new password. Your private data comes back from your other devices, or from an export.</p>
          {props.problem && <Alert tone="bad" title={props.problem} />}
          <Button q:slot="actions" size={50} disabled={props.busy} data-testid="unlock-ask-cancel" onClick$={() => props.onAsk$(null)}>
            Cancel
          </Button>
          <Button q:slot="actions" size={50} kind="danger-filled" busy={props.busy} data-testid="unlock-ask-yes" onClick$={() => props.onReset$("restore")}>
            Set it up again
          </Button>
        </Dialog>
      )}
      {props.asking === "erase" && (
        <Dialog title={`Erase ${name} from this device?`} data-testid="unlock-ask">
          <p class="m-0 text-fg-2">The keys and private data here are deleted. Your identity stays on your other devices, and your 24 words still work.</p>
          {props.problem && <Alert tone="bad" title={props.problem} />}
          <Button q:slot="actions" size={50} disabled={props.busy} data-testid="unlock-ask-cancel" onClick$={() => props.onAsk$(null)}>
            Cancel
          </Button>
          <Button q:slot="actions" size={50} kind="danger-filled" busy={props.busy} data-testid="unlock-ask-yes" onClick$={() => props.onReset$("start")}>
            Erase
          </Button>
        </Dialog>
      )}
      {props.asking === "all" && (
        <form
          preventdefault:submit
          class="contents"
          onSubmit$={() => {
            if (found[0] && find.value.trim()) return pick(found[0].key);
          }}
        >
          <Dialog title="Your identities" data-testid="identity-list">
            <Field label="Find by name" hideLabel placeholder="Find by name" value={find.value} onInput$={(value) => (find.value = value)} data-testid="identity-find" />
            <ul class="-mx-3 my-0 flex max-h-[min(46vh,400px)] list-none flex-col overflow-y-auto p-0">
              {found.map((e) => (
                <li key={e.key}>
                  <button
                    type="button"
                    aria-current={e.active || undefined}
                    data-testid="identity-listed"
                    data-name={e.label?.display_name ?? ""}
                    class="v-focus flex min-h-[60px] w-full items-center gap-3.5 rounded-[18px] px-3.5 py-1.5 text-left hover:bg-hover"
                    onClick$={() => pick(e.key)}
                  >
                    <Picture id={identityId(e)} size={42} label="" />
                    <span class="flex min-w-0 flex-1 flex-col [overflow-wrap:anywhere]">
                      <span class="font-semibold text-fg">{identityTitle(e)}</span>
                      <span class="text-[14.5px] text-fg-2">{identityLine(e)}</span>
                    </span>
                    {e.active && (
                      <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="flex-none text-fg">
                        <path d="M5 12.500l4.500 4.500L19 7.500" />
                      </svg>
                    )}
                  </button>
                </li>
              ))}
              {found.length === 0 && <li class="px-3.5 py-4 text-fg-2">None of your identities has that name.</li>}
            </ul>
            <Button q:slot="actions" size={50} onClick$={() => props.onAsk$(null)}>
              Cancel
            </Button>
            <Button q:slot="actions" size={50} onClick$={props.onAdd$}>
              Add another
            </Button>
          </Dialog>
        </form>
      )}
    </>
  );
});
