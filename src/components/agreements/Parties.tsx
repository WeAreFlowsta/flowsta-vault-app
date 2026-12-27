/**
 * Who is agreeing, a pill for each party: their picture, their name and
 * where they are with it. A press shows the rest: the username, the role,
 * the permanent ID, and what can be asked of them.
 */
import { $, component$, useOnDocument, useSignal, type QRL } from "@builder.io/qwik";
import { Button } from "~/components/ui/Button";
import { open as openLink } from "@tauri-apps/plugin-shell";
import { CopyButton } from "~/components/ui/CopyButton";
import { Field } from "~/components/ui/Field";
import { Picture } from "~/components/ui/Picture";
import { StateMark } from "~/components/ui/StateMark";
import { DELIVERY, askedLine, fullDid, signsForWords, type AgreementRow } from "~/lib/agreements";
import { partyName } from "~/lib/agreement-reading";

declare const __WEB_URL__: string;

const PARTY_STATE = { waiting: "Waiting", signed: "Signed", declined: "Declined", held_open: "Not named yet" } as const;
const PARTY_MARK = { waiting: "wait", signed: "ok", declined: "off", held_open: "warn" } as const;

export const Parties = component$<{
  row: AgreementRow;
  /** This person may ask another, who has not signed, to sign with a certain name. */
  canAsk: boolean;
  /** The other person can be blocked here: a request, or an invite used a second time. */
  canBlock: boolean;
  busy: boolean;
  onAsk$: QRL<(whom: string, name: string) => void>;
  onBlock$: QRL<() => void>;
}>(({ row, canAsk, canBlock, busy, onAsk$, onBlock$ }) => {
  const at = useSignal<string | null>(null);
  const asking = useSignal(false);
  const name = useSignal("");
  const root = useSignal<HTMLElement>();
  useOnDocument(
    "pointerdown",
    $((event) => {
      if (at.value && !root.value?.contains(event.target as Node)) at.value = null;
    }),
  );
  // Escape closes what is open, wherever the focus is.
  useOnDocument(
    "keydown",
    $((event) => {
      if ((event as KeyboardEvent).key === "Escape") at.value = null;
    }),
  );
  return (
    <div
      ref={root}
      role="group"
      aria-label="Who is agreeing"
      class="flex flex-wrap gap-2"
      data-testid="agreement-parties"
    >
      {row.parties.map((p) => {
        const key = p.role + p.who;
        const shown = p.is_me ? `${partyName(p, fullDid)} (you)` : partyName(p, fullDid);
        const open = at.value === key;
        return (
          <div key={key} class="relative min-w-0">
            <button
              type="button"
              aria-expanded={open}
              data-testid="agreement-party"
              class={`v-focus flex min-h-[58px] max-w-full items-center gap-2.5 rounded-full bg-surface py-[7px] pl-[7px] pr-5 text-left shadow-[inset_0_0_0_1px_var(--v-line)] hover:bg-hover ${open ? "shadow-[inset_0_0_0_2px_var(--v-fg)]" : ""}`}
              onClick$={() => {
                at.value = open ? null : key;
                asking.value = false;
                name.value = "";
              }}
            >
              {p.kind === "open" ? (
                <span class="flex h-11 w-11 flex-none items-center justify-center rounded-full bg-inset text-fg-2">
                  <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
                    <path d="M12 5v14M5 12h14" />
                  </svg>
                </span>
              ) : (
                <Picture id={p.who} size={44} label="" />
              )}
              <span class="flex min-w-0 flex-col">
                <span class="truncate text-[15.5px] font-semibold text-fg">{shown}</span>
                <StateMark mark={PARTY_MARK[p.state]} class="!text-[13.5px] !font-medium !text-fg-2">
                  {PARTY_STATE[p.state]}
                </StateMark>
              </span>
            </button>
            {open && (
              <div
                class="v-pop-shadow absolute left-0 top-full z-30 mt-2 flex w-[min(340px,calc(100vw-32px))] flex-col gap-2 rounded-[22px] bg-pop p-4 text-[14.5px] text-fg"
                data-testid="agreement-party-open"
              >
                {p.kind === "person" && p.name && p.name !== partyName(p, fullDid) && <span>{p.name}</span>}
                {signsForWords(p) && (
                  <span class="[overflow-wrap:anywhere]" data-testid="agreement-party-signs-for">
                    {p.is_me ? "You sign" : "Signs"} for {signsForWords(p)}. The agreement says so; nothing checks it.
                  </span>
                )}
                {p.kind === "person" && row.state !== "draft" && p.name && !p.is_me && (
                  <span class="text-fg-2" data-testid="agreement-party-name-from">
                    {p.signed_as ? "The name they signed with." : "The name they show now. They choose the name they sign with."}
                  </span>
                )}
                {(p.asked ?? []).map((ask) => (
                  <span key={ask.by} class="[overflow-wrap:anywhere]" data-testid="agreement-party-asked">
                    {askedLine(ask, p.is_me)}
                  </span>
                ))}
                <span class="text-fg-2">
                  Called the {p.role.replace(/_/g, " ")} in this agreement
                  {p.delivery ? ` · ${DELIVERY[p.delivery]}` : ""}
                </span>
                {p.kind !== "open" && (
                  <>
                    <span class="break-all text-[13.5px] leading-relaxed text-fg-2">Permanent ID: {p.who}</span>
                    <div>
                      <CopyButton text={p.who} label="Copy the permanent ID" />
                    </div>
                    {p.kind === "person" && !p.is_me && p.name?.startsWith("@") && (
                      <Button
                        kind="secondary"
                        wide
                        data-testid="agreement-party-profile"
                        onClick$={() => openLink(`${__WEB_URL__}/${p.name!.slice(1)}`)}
                      >
                        See public profile
                      </Button>
                    )}
                  </>
                )}
                {canAsk &&
                  p.kind === "person" &&
                  !p.is_me &&
                  p.state === "waiting" &&
                  (asking.value ? (
                    <div class="flex flex-col gap-2.5" data-testid="agreement-ask-name-open">
                      <Field
                        label="The name you would like them to sign with"
                        value={name.value}
                        onInput$={(v) => (name.value = v)}
                        help="They see this when they open it to sign. The name they sign with is still theirs to choose."
                        data-testid="agreement-ask-name-field"
                      />
                      <div class="flex flex-wrap justify-end gap-2.5">
                        <Button kind="quiet" disabled={busy} onClick$={() => (asking.value = false)}>
                          Cancel
                        </Button>
                        <Button
                          disabled={busy || name.value.trim() === ""}
                          data-testid="agreement-ask-name-send"
                          onClick$={async () => {
                            await onAsk$(p.who, name.value);
                            at.value = null;
                          }}
                        >
                          Ask
                        </Button>
                      </div>
                    </div>
                  ) : (
                    <Button kind="secondary" wide disabled={busy} data-testid="agreement-ask-name" onClick$={() => (asking.value = true)}>
                      Ask them to change their name
                    </Button>
                  ))}
                {canBlock && p.kind === "person" && !p.is_me && (
                  <Button
                    kind="danger"
                    wide
                    disabled={busy}
                    data-testid="agreement-party-block"
                    onClick$={async () => {
                      at.value = null;
                      await onBlock$();
                    }}
                  >
                    Block
                  </Button>
                )}
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
});
