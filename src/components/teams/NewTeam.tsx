import { $, component$, useSignal, type QRL } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { Field } from "~/components/ui/Field";
import { shortDid, type Person } from "~/lib/agreements";

/**
 * Start a team: a name and the people. Everyone in it is a member, under
 * the agreement every small team starts with. It is signed here and sent
 * to the others; the team exists once each of them has signed.
 */
export const NewTeam = component$<{ onDone$: QRL<(started: boolean) => void> }>(
  ({ onDone$ }) => {
    const title = useSignal("");
    const typed = useSignal("");
    const people = useSignal<{ did: string; name: string }[]>([]);
    const busy = useSignal(false);
    const failed = useSignal<string | null>(null);

    // Adds whoever is typed, by username or identity. Gives false when nobody was added.
    const add = $(async (): Promise<boolean> => {
      const who = typed.value.trim();
      if (!who) return true;
      failed.value = null;
      const pasted = who.startsWith("did:flowsta:");
      let found: Person | null = null;
      try {
        found = await invoke<Person | null>("find_person", { who });
      } catch (e) {
        if (!pasted) {
          failed.value = String(e);
          return false;
        }
      }
      if (found?.is_me) {
        failed.value = "That is you. You are in the team already.";
        return false;
      }
      const did = found?.did ?? (pasted ? who : null);
      if (!did) {
        failed.value = `Nobody has the username ${who.replace(/^@/, "")}.`;
        return false;
      }
      if (people.value.some((person) => person.did === did)) {
        failed.value = "They are on the list already.";
        return false;
      }
      people.value = [
        ...people.value,
        { did, name: found?.username ? `@${found.username}` : shortDid(did) },
      ];
      typed.value = "";
      return true;
    });

    const start = $(async () => {
      if (busy.value) return;
      busy.value = true;
      // A name still in the field counts: nobody should have to press Add first.
      if (await add()) {
        try {
          await invoke<string>("team_new", {
            title: title.value,
            people: people.value.map((person) => person.did),
          });
          void invoke("agreements_deliver_now").catch(() => {});
          busy.value = false;
          await onDone$(true);
          return;
        } catch (e) {
          failed.value = String(e);
        }
      }
      busy.value = false;
    });

    return (
      <Card data-testid="team-new">
        <SectionLabel>New team</SectionLabel>
        {failed.value && (
          <Alert tone="warn" title="Not yet" data-testid="team-new-failed">
            {failed.value}
          </Alert>
        )}
        <Field
          label="The team's name"
          value={title.value}
          onInput$={(v) => (title.value = v)}
          data-testid="team-new-title"
        />
        <div class="flex flex-wrap items-end gap-2.5">
          <div class="min-w-0 flex-1">
            <Field
              label="Who is in it: a username"
              value={typed.value}
              placeholder="username"
              onInput$={(v) => (typed.value = v)}
              data-testid="team-new-person"
            />
          </div>
          <Button
            kind="secondary"
            size={48}
            disabled={busy.value}
            data-testid="team-new-add"
            onClick$={async () => void (await add())}
          >
            Add
          </Button>
        </div>
        {people.value.length > 0 && (
          <div class="flex flex-col gap-2.5" data-testid="team-new-people">
            {people.value.map((person) => {
              const did = person.did;
              return (
                <Inset key={person.did}>
                  <div class="flex items-center justify-between gap-4">
                    <span class="truncate text-[15px] font-bold text-fg">
                      {person.name}
                    </span>
                    <Button
                      kind="quiet"
                      disabled={busy.value}
                      onClick$={() =>
                        (people.value = people.value.filter(
                          (other) => other.did !== did,
                        ))
                      }
                    >
                      Take off
                    </Button>
                  </div>
                </Inset>
              );
            })}
          </div>
        )}
        <span class="text-[13px] text-fg-2">
          Everyone is a member. You sign the team's agreement now and each of
          them signs it in their own Vault. You can read it under Agreements.
        </span>
        <div class="flex flex-wrap justify-end gap-2.5">
          <Button
            kind="secondary"
            disabled={busy.value}
            data-testid="team-new-cancel"
            onClick$={() => onDone$(false)}
          >
            Cancel
          </Button>
          <Button
            kind="primary"
            disabled={busy.value}
            data-testid="team-new-start"
            onClick$={start}
          >
            {busy.value ? "Starting…" : "Sign and start"}
          </Button>
        </div>
      </Card>
    );
  },
);
