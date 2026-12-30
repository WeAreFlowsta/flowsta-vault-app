/**
 * Unlocking: reads which identities this device holds and what the locked
 * Vault is doing, and opens the one that is chosen. What is shown is in
 * ~/components/door/Unlock.
 */
import { $, component$, useSignal, useVisibleTask$, type QRL } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Unlock, type UnlockAsking } from "~/components/door/Unlock";
import { identityTitle, inOrder, noteUsed, readUsed, type IdentityEntry } from "~/lib/identities";
import { notAllRemoved, REMOVE_FAILED, unlockError } from "~/lib/settings";

interface UnlockScreenProps {
  onUnlock$: QRL<(password: string) => Promise<void>>;
  /** Takes the chosen identity off this device, then opens setup where the person goes on. Throws when it could not. */
  onResetVault$: QRL<(then: "restore" | "have" | "start") => Promise<void>>;
  onAddIdentity$: QRL<() => void>;
  /** Something is waiting on the unlock (a page's sign-in, a relay code). */
  notice?: { title: string; body: string } | null;
}

/** The identity that is open was used now. Read again: an old one's folder moves as it is unlocked. */
export const noteOpened = async () => {
  const opened = (await invoke<IdentityEntry[]>("list_identities").catch(() => [])).find((e) => e.active);
  if (opened) noteUsed(opened.key, Date.now());
};

export const UnlockScreen = component$<UnlockScreenProps>((props) => {
  const list = useSignal<IdentityEntry[]>([]);
  const problem = useSignal("");
  const busy = useSignal(false);
  const asking = useSignal<UnlockAsking>(null);
  // The unlock itself, which takes longer than choosing one does.
  const opening = useSignal(false);
  /** Null until it is read. */
  const status = useSignal<{ syncing: boolean; removed: boolean } | null>(null);

  const check = $(async () => {
    const now = await invoke<{ syncing_while_locked?: boolean; removed?: boolean }>("get_vault_status").catch(() => null);
    if (now) status.value = { syncing: !!now.syncing_while_locked, removed: !!now.removed };
  });
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ cleanup }) => {
    const id = setInterval(check, 5_000);
    cleanup(() => clearInterval(id));
    void check();
    // Settings could not take everything off this device.
    const whose = sessionStorage.getItem(REMOVE_FAILED);
    if (whose) {
      sessionStorage.removeItem(REMOVE_FAILED);
      problem.value = notAllRemoved(whose);
    }
    list.value = inOrder(await invoke<IdentityEntry[]>("list_identities").catch(() => []), readUsed());
  });

  const now = list.value.find((e) => e.active) ?? list.value[0] ?? null;
  return (
    <Unlock
      now={now}
      others={list.value.filter((e) => e !== now)}
      notice={props.notice ?? null}
      removed={!!status.value?.removed}
      syncing={status.value?.syncing ?? null}
      onStop$={async () => {
        await invoke("stop_syncing").catch(() => {});
        await check();
      }}
      busy={busy.value}
      opening={opening.value}
      problem={problem.value}
      onTyped$={() => {
        problem.value = "";
      }}
      onUnlock$={async (password) => {
        [busy.value, opening.value, problem.value] = [true, true, ""];
        try {
          await props.onUnlock$(password);
          await noteOpened();
          return true;
        } catch (e) {
          console.error("The Vault was not unlocked:", e);
          await check();
          problem.value = unlockError(e) || (status.value?.removed ? "" : "This device was removed from this identity.");
          return false;
        } finally {
          [busy.value, opening.value] = [false, false];
        }
      }}
      onPick$={async (key) => {
        [asking.value, problem.value] = [null, ""];
        if (list.value.find((e) => e.active)?.key === key) return;
        busy.value = true;
        try {
          await invoke("select_identity", { key });
          list.value = list.value.map((e) => ({ ...e, active: e.key === key }));
        } catch (e) {
          console.error("The identity was not chosen:", e);
          problem.value = "That identity could not be opened. Try again in a moment.";
        } finally {
          await check();
          busy.value = false;
        }
      }}
      onAdd$={props.onAddIdentity$}
      asking={asking.value}
      onAsk$={(what) => {
        [asking.value, problem.value] = [what, ""];
      }}
      onReset$={async (then) => {
        [busy.value, problem.value] = [true, ""];
        const going = list.value.find((e) => e.active);
        try {
          await props.onResetVault$(then);
        } catch (e) {
          console.error("The identity was not removed:", e);
          // Another one may be chosen by now: nothing on screen may still speak of the first.
          asking.value = null;
          let left = inOrder(await invoke<IdentityEntry[]>("list_identities").catch(() => []), readUsed());
          // The Vault points at none of them: at the one that is shown, then.
          if (left[0] && !left.some((e) => e.active) && (await invoke("select_identity", { key: left[0].key }).then(() => true, () => false)))
            left = left.map((e, i) => ({ ...e, active: i === 0 }));
          list.value = left;
          await check();
          problem.value = notAllRemoved(going ? identityTitle(going) : "that identity");
        } finally {
          busy.value = false;
        }
      }}
    />
  );
});
