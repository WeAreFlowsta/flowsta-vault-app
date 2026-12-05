import { component$, useSignal, $, type QRL, type Signal } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { GlassButton } from "~/components/common/GlassButton";
import { Dialog } from "~/components/ui/Dialog";
import { Inset } from "~/components/ui/Card";

/**
 * Revoke confirmation modal. Shared between the recent-signatures list
 * on the sign-it page and the all-signatures page so adding new
 * per-signature actions (Amend, etc.) keeps the two surfaces in sync.
 *
 * Parent owns the `target` signal (which signature is being revoked /
 * null when closed). Internal state - reason, in-flight flag, error -
 * lives in the modal because it's modal-scoped. On success, calls
 * onRevoked$ so the parent can update its local signature list.
 *
 * Talks to the local conductor via the `revoke_signature` Tauri command
 * (no API round-trip).
 */

interface Props {
  target: Signal<any | null>;
  onRevoked$: QRL<(actionHash: string, reason: string | null) => void>;
}

export default component$<Props>(({ target, onRevoked$ }) => {
  const reason = useSignal("");
  const submitting = useSignal(false);
  const error = useSignal("");

  const close = $(() => {
    target.value = null;
    reason.value = "";
    error.value = "";
  });

  const handleRevoke = $(async () => {
    if (!target.value?.action_hash) return;
    submitting.value = true;
    error.value = "";
    try {
      await invoke("revoke_signature", {
        actionHashHex: target.value.action_hash,
        reason: reason.value || null,
      });
      await onRevoked$(target.value.action_hash, reason.value || null);
      target.value = null;
      reason.value = "";
    } catch (e: any) {
      error.value = (typeof e === "string" ? e : e.message) || "Revocation failed";
    } finally {
      submitting.value = false;
    }
  });

  if (!target.value) return null;
  return (
    <Dialog title="Revoke Signature">
      <p class="text-[13px] leading-relaxed text-fg-2">
        This will publicly mark this signature as revoked. The original record stays on the DHT but verifiers will see it as revoked.
      </p>
      <Inset>
        <p class="truncate font-mono text-xs text-fg-2">
          {target.value.file_hash?.slice(0, 24)}...
        </p>
      </Inset>
        <div>
          <label class="mb-1.5 block text-[13px] font-bold text-fg-2">Reason (optional)</label>
          <input
            type="text"
            maxLength={280}
            placeholder="e.g. Replaced with updated version"
            class="v-focus min-h-11 w-full rounded-full border border-control-line bg-field px-4 text-sm text-fg placeholder:text-fg-2"
            value={reason.value}
            onInput$={(e) => { reason.value = (e.target as HTMLInputElement).value; }}
          />
        </div>
        {error.value && (
          <div class="rounded-[18px] border border-bad-line bg-bad-soft px-4 py-3">
            <p class="text-[13px] text-fg">{error.value}</p>
          </div>
        )}
      <GlassButton q:slot="actions" variant="secondary" onClick$={close}>Cancel</GlassButton>
      <GlassButton q:slot="actions" variant="danger" disabled={submitting.value} onClick$={handleRevoke}>
        {submitting.value ? "Revoking..." : "Revoke"}
      </GlassButton>
    </Dialog>
  );
});
