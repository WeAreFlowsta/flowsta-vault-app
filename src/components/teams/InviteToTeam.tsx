import { PersonField } from "~/components/ui/PersonField";
import { identityOf } from "~/lib/builder";
import { nameOfFound } from "~/lib/people";
import { $, component$, useSignal, type QRL } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { isValidEmail } from "~/lib/email";
import { type Person } from "~/lib/agreements";

/**
 * Invite one person to a team: by username, or by email when they may not
 * have a Vault yet. They accept in their own Vault; nobody is added
 * without their own signature.
 */
export const InviteToTeam = component$<{
  team: string;
  roles: string[];
  onDone$: QRL<(sentTo: string | null, byEmail: boolean) => void>;
}>(({ team, roles, onDone$ }) => {
  const typed = useSignal("");
  const role = useSignal(
    roles.includes("member") ? "member" : (roles[0] ?? ""),
  );
  const busy = useSignal(false);
  const failed = useSignal<string | null>(null);

  const send = $(async () => {
    // An identity is taken with or without "did:flowsta:" in front.
    const who = identityOf(typed.value) ?? typed.value.trim();
    if (busy.value || !who) return;
    busy.value = true;
    failed.value = null;
    try {
      let to = who;
      let shown = who;
      if (!isValidEmail(who)) {
        const pasted = who.startsWith("did:flowsta:");
        const found = await invoke<Person | null>("find_person", { who }).catch(
          (e) => {
            if (pasted) return null;
            throw e;
          },
        );
        if (found?.is_me) throw "That is you. You are in the team already.";
        if (!found && !pasted)
          throw `Nobody has the username ${who.replace(/^@/, "")}.`;
        to = found?.did ?? who;
        shown = (found && nameOfFound(found)) || "them";
      }
      const byEmail = await invoke<boolean>("team_invite", {
        team,
        who: to,
        role: role.value,
      });
      void invoke("agreements_deliver_now").catch(() => {});
      busy.value = false;
      await onDone$(shown, byEmail);
      return;
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });

  return (
    <div class="flex flex-col gap-3.5" data-testid="team-invite">
      {failed.value && (
        <Alert tone="warn" title="Not sent" data-testid="team-invite-failed">
          {failed.value}
        </Alert>
      )}
      <PersonField
        label="Their Flowsta username, DID or email"
        value={typed.value}
        placeholder="@username"
        email
        mine="That is you. You are in the team already."
        onInput$={(v) => (typed.value = v)}
        data-testid="team-invite-who"
      />
      {roles.length > 1 && (
        <label class="flex flex-col gap-1.5">
          <span class="text-[13px] font-bold text-fg-2">Their role</span>
          <select
            class="v-focus min-h-12 w-full rounded-full border border-control-line bg-field px-[18px] text-base text-fg"
            data-testid="team-invite-role"
            onChange$={(_, el) => (role.value = el.value)}
          >
            {roles.map((name) => (
              <option key={name} value={name} selected={name === role.value}>
                {name}
              </option>
            ))}
          </select>
        </label>
      )}
      <div class="flex flex-wrap justify-end gap-2.5">
        <Button
          kind="secondary"
          disabled={busy.value}
          data-testid="team-invite-cancel"
          onClick$={() => onDone$(null, false)}
        >
          Cancel
        </Button>
        <Button
          kind="primary"
          disabled={busy.value}
          data-testid="team-invite-send"
          onClick$={send}
        >
          {busy.value ? "Sending…" : "Send invite"}
        </Button>
      </div>
    </div>
  );
});
