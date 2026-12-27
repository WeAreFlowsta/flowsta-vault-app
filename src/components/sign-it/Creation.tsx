/**
 * One creation: its picture, its name, when it was signed and by whom,
 * Share, and under More the things done rarely. Then what the person says
 * about it, what has happened, and what the public can see.
 */
import { $, component$, useSignal, type QRL } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-shell";
import { Button } from "~/components/ui/Button";
import { Dialog } from "~/components/ui/Dialog";
import { Field } from "~/components/ui/Field";
import { MenuItem, MenuRule, MoreMenu } from "~/components/ui/MoreMenu";
import { Picture } from "~/components/ui/Picture";
import { StateMark } from "~/components/ui/StateMark";
import { dayOf, happened, shortDayOf, nameOf, pictureCanChange, pictureOf, saidRows, type Creation as Sig } from "~/lib/creations";

export interface Signer {
  did: string;
  name: string | null;
  username: string | null;
}

export const Creation = component$<{
  sig: Sig;
  all: Sig[];
  me: Signer | null;
  /** The address of its public page. */
  link: string;
  onBack$: QRL<() => void>;
  onChange$: QRL<() => void>;
  onPicture$: QRL<() => void>;
  onWithdrawn$: QRL<(actionHash: string, reason: string | null) => void>;
}>(({ sig, all, me, link, onBack$, onChange$, onPicture$, onWithdrawn$ }) => {
  const copied = useSignal("");
  const asking = useSignal(false);
  const why = useSignal("");
  const busy = useSignal(false);
  const failed = useSignal("");
  const said = saidRows(sig);
  const name = nameOf(sig);

  const copy = $(async (what: string, text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      copied.value = what;
      setTimeout(() => {
        if (copied.value === what) copied.value = "";
      }, 2000);
    } catch {
      /* no clipboard: nothing is said */
    }
  });

  const withdraw = $(async () => {
    if (!sig.action_hash || busy.value) return;
    busy.value = true;
    failed.value = "";
    try {
      const reason = why.value.trim() || null;
      await invoke("revoke_signature", { actionHashHex: sig.action_hash, reason });
      await onWithdrawn$(sig.action_hash, reason);
      asking.value = false;
      why.value = "";
    } catch (e) {
      failed.value = typeof e === "string" ? e : "It could not be withdrawn. Try again.";
    } finally {
      busy.value = false;
    }
  });

  return (
    <div class="flex flex-col gap-6" data-testid="creation">
      <button
        type="button"
        onClick$={onBack$}
        data-testid="creation-back"
        class="v-focus -ml-2 flex min-h-11 items-center gap-1 self-start rounded-full px-2 text-[15.5px] font-medium text-fg-2 hover:text-fg"
      >
        <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
          <path d="M15 5l-7 7 7 7" />
        </svg>
        Creations
      </button>

      <div class="flex flex-wrap items-start gap-x-8 gap-y-5">
        <span class="block aspect-[4/3] w-[min(100%,360px)] flex-none overflow-hidden rounded-[24px] bg-inset shadow-[inset_0_0_0_1px_var(--v-line)]">
          <img src={pictureOf(sig)} alt="" width={360} height={270} class={["h-full w-full object-cover", sig.revoked && "opacity-50 grayscale"]} />
        </span>
        <div class="flex min-w-0 flex-[1_1_280px] flex-col gap-3">
          <h1 class="font-display text-[clamp(26px,4vw,38px)] font-bold leading-[1.1] tracking-[-0.03em] text-fg [overflow-wrap:anywhere]" data-testid="creation-name">
            {name}
          </h1>
          <span class="flex items-center gap-2 text-[15.5px] font-medium text-fg" data-testid="creation-state">
            <StateMark mark={sig.revoked ? "off" : "ok"} />
            {sig.revoked ? "Withdrawn" : "Signed"}
          </span>
          <p class="text-[15.5px] text-fg-2">
            {sig.revoked
              ? `You withdrew it${sig.revoked_at ? ` on ${dayOf(sig.revoked_at)}` : ""}.${sig.revocation_reason ? ` ${sig.revocation_reason}` : ""}`
              : `On ${dayOf(sig.signed_at)}`}
          </p>
          {me && (
            <div class="flex items-center gap-3">
              <Picture id={me.did} size={44} label="" />
              <span class="flex min-w-0 flex-col">
                <span class="truncate text-[15.5px] font-semibold text-fg">{me.name || (me.username ? `@${me.username}` : "You")}</span>
                {me.name && me.username && <span class="truncate text-[13.5px] text-fg-2">@{me.username}</span>}
              </span>
            </div>
          )}
          <div class="mt-1 flex flex-wrap items-center gap-2.5">
            <Button kind="primary" size={50} onClick$={() => copy("link", link)} data-testid="creation-share">
              {copied.value === "link" ? "Link copied" : "Share"}
            </Button>
            <MoreMenu data-testid="creation-more">
              <MenuItem onClick$={() => open(link)} data-testid="creation-public-page">
                See its public page
              </MenuItem>
              {!sig.revoked && (
                <>
                  <MenuItem onClick$={onChange$} data-testid="creation-change">
                    Change what you say
                  </MenuItem>
                  {pictureCanChange(sig) && (
                    <MenuItem onClick$={onPicture$} data-testid="creation-picture">
                      Change the picture
                    </MenuItem>
                  )}
                </>
              )}
              <MenuItem
                onClick$={() => copy("details", `File fingerprint (SHA-256): ${sig.file_hash ?? ""}\nRecord: ${sig.action_hash ?? ""}`)}
                data-testid="creation-details"
              >
                Copy the technical details
              </MenuItem>
              {!sig.revoked && (
                <>
                  <MenuRule />
                  <MenuItem danger onClick$={() => (asking.value = true)} data-testid="creation-withdraw">
                    Withdraw it
                  </MenuItem>
                </>
              )}
            </MoreMenu>
            <span role="status" class="text-[14px] text-fg-2">
              {copied.value === "details" ? "Copied" : ""}
            </span>
          </div>
        </div>
      </div>

      <div class="grid items-start gap-5 lg:grid-cols-2">
        <section class="v-card flex flex-col gap-4 rounded-3xl p-6" data-testid="creation-said">
          <h2 class="font-display text-[20px] font-bold tracking-[-0.02em] text-fg">What you say about it</h2>
          {said.length > 0 ? (
            <dl class="grid grid-cols-[auto_1fr] gap-x-5 gap-y-2.5 text-[15.5px]">
              {said.map(([label, value]) => (
                <>
                  <dt key={`${label}-t`} class="text-fg-2">
                    {label}
                  </dt>
                  <dd key={`${label}-d`} class="min-w-0 whitespace-pre-wrap text-fg [overflow-wrap:anywhere]">
                    {value}
                  </dd>
                </>
              ))}
            </dl>
          ) : (
            <>
              <p class="text-[15.5px] text-fg-2">Nothing yet.</p>
              {!sig.revoked && (
                <div>
                  <Button onClick$={onChange$} data-testid="creation-say-something">
                    Say something
                  </Button>
                </div>
              )}
            </>
          )}
        </section>
        <div class="flex flex-col gap-5">
          <section class="v-card flex flex-col gap-3 rounded-3xl p-6" data-testid="creation-happened">
            <h2 class="font-display text-[20px] font-bold tracking-[-0.02em] text-fg">What has happened</h2>
            <ol class="flex flex-col">
              {happened(sig, all).map((line, i) => (
                <li key={i} class={["flex gap-4 py-2.5 text-[15.5px]", i > 0 && "border-t border-line"]}>
                  <time class="w-28 flex-none text-fg-2">{shortDayOf(line.at)}</time>
                  <span class="font-medium text-fg">{line.line}</span>
                </li>
              ))}
            </ol>
          </section>
          <section class="v-card flex flex-col gap-3 rounded-3xl p-6" data-testid="creation-public">
            <h2 class="text-[17px] font-semibold text-fg">What the public can see</h2>
            <div class="flex items-start gap-3.5">
              <svg aria-hidden="true" class="mt-0.5 flex-none text-fg-2" width="26" height="26" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                <path d="M12 3l7 3v6c0 4.500-3 7.500-7 9-4-1.500-7-4.500-7-9V6z" />
              </svg>
              <p class="text-[15.5px] text-fg-2">
                <b class="block font-semibold text-fg">That you signed it, and when</b>
                The picture, what you say about it, and what the check of the file found. Not the file, and not its name.
              </p>
            </div>
          </section>
        </div>
      </div>

      {asking.value && (
        <Dialog title={`Withdraw ${name}?`} data-testid="creation-withdraw-ask">
          <p class="text-[15.5px] text-fg-2">Anyone who checks it sees that you withdrew it. That you once signed it stays on record.</p>
          <Field label="Why? (optional, public)" value={why.value} placeholder="Replaced by a newer one" onInput$={(v) => (why.value = v.slice(0, 280))} data-testid="creation-withdraw-why" />
          {failed.value && (
            <p role="alert" class="text-[15px] text-bad">
              {failed.value}
            </p>
          )}
          <Button q:slot="actions" disabled={busy.value} onClick$={() => (asking.value = false)} data-testid="creation-withdraw-no">
            Keep it
          </Button>
          <Button q:slot="actions" kind="danger-filled" busy={busy.value} onClick$={withdraw} data-testid="creation-withdraw-yes">
            Withdraw
          </Button>
        </Dialog>
      )}
    </div>
  );
});
