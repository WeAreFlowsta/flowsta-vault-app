import { PersonField } from "~/components/ui/PersonField";
import { identityOf } from "~/lib/builder";
import { nameOfFound } from "~/lib/people";
import { $, component$, useSignal, type QRL } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { Field } from "~/components/ui/Field";
import { type Person } from "~/lib/agreements";
import {
  IS_A_OFFERED,
  MAX_STEPS,
  SETUP_FILLED,
  setupSentences,
  stepsOut,
  type Setup,
} from "~/lib/teams";
import { Pick } from "./Pick";
import { SetupRules } from "./SetupRules";
import { Steps } from "./Steps";

/**
 * Start a team: a name, the people, and how the team works. Each answer
 * is filled in and says what it is; the choices are one step away. The
 * agreement written from them is signed here and sent to the others; the
 * team exists once each of them has signed.
 */
export const NewTeam = component$<{ onDone$: QRL<(started: boolean) => void> }>(
  ({ onDone$ }) => {
    const title = useSignal("");
    const typed = useSignal("");
    const people = useSignal<{ did: string; name: string }[]>([]);
    const busy = useSignal(false);
    const failed = useSignal<string | null>(null);
    const setup = useSignal<Setup>(SETUP_FILLED);
    const set = $((change: Partial<Setup>) => {
      setup.value = { ...setup.value, ...change };
    });

    // Adds whoever is typed, by username or identity. Gives false when nobody was added.
    const add = $(async (): Promise<boolean> => {
      // An identity is taken with or without "did:flowsta:" in front.
      const who = identityOf(typed.value) ?? typed.value.trim();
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
        { did, name: (found && nameOfFound(found)) || did },
      ];
      typed.value = "";
      return true;
    });

    const start = $(async () => {
      if (
        setup.value.kind !== "equals" &&
        setup.value.later.some((step) => step.when === "date" && !step.date)
      ) {
        failed.value =
          "Type the day the change comes as year-month-day, like 2028-01-31. It has to be after today.";
        return;
      }
      if (busy.value) return;
      busy.value = true;
      // A name still in the field counts: nobody should have to press Add first.
      if (await add()) {
        try {
          await invoke<string>("team_new", {
            title: title.value,
            people: people.value.map((person) => person.did),
            setup: {
              ...setup.value,
              is_a: setup.value.is_a?.trim() || null,
              owner_name: setup.value.owner_name?.trim() || null,
              member_name: setup.value.member_name?.trim() || null,
              later:
                setup.value.kind === "equals"
                  ? []
                  : stepsOut(setup.value.later),
              owners: setup.value.owners.filter((did) =>
                people.value.some((person) => person.did === did),
              ),
              // Someone taken off the list is not who takes over.
              successor: people.value.some(
                (person) => person.did === setup.value.successor,
              )
                ? setup.value.successor
                : null,
            },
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
            <PersonField
              label="Who is in it: their Flowsta username or DID"
              value={typed.value}
              placeholder="@username"
              mine="That is you. You are in the team already."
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
        <details data-testid="team-new-setup">
          <summary class="v-focus flex cursor-pointer list-none flex-col gap-1.5 rounded-xl">
            <SectionLabel>How this team works</SectionLabel>
            {setupSentences(setup.value, people.value).map((sentence) => (
              <span key={sentence} class="text-sm text-fg">
                {sentence}
              </span>
            ))}
            <span class="text-[13px] font-bold text-fg-2">Change</span>
          </summary>
          <div class="mt-3 flex flex-col gap-3">
            <Pick
              label="Who runs it"
              value={setup.value.kind}
              testid="team-new-kind"
              choices={[
                ["owner", "You own it, the others are members"],
                ["owners", "Several owners who decide together"],
                ["equals", "Everyone together, as equals"],
              ]}
              onPick$={(v) => set({ kind: v as Setup["kind"] })}
            />
            <div class="flex flex-wrap items-end gap-2.5">
              <div class="min-w-0 flex-1">
                <Field
                  label="What it is, in your own word (you can leave this empty)"
                  value={setup.value.is_a ?? ""}
                  placeholder="a cooperative"
                  onInput$={(v) => set({ is_a: v })}
                  data-testid="team-new-is"
                />
              </div>
              <div class="w-56">
                <Pick
                  label="Or pick one"
                  value={
                    IS_A_OFFERED.includes(setup.value.is_a ?? "")
                      ? (setup.value.is_a ?? "")
                      : ""
                  }
                  testid="team-new-is-offered"
                  choices={[
                    ["", ""],
                    ...IS_A_OFFERED.map(
                      (word) => [word, word] as [string, string],
                    ),
                  ]}
                  onPick$={(v) => set({ is_a: v || null })}
                />
              </div>
            </div>
            {setup.value.kind === "owners" && (
              <div class="flex flex-col gap-1.5" data-testid="team-new-owners">
                <span class="text-[13px] font-bold text-fg-2">
                  Who owns it with you
                </span>
                {people.value.length === 0 && (
                  <span class="text-[13px] text-fg-2">
                    Add the people first.
                  </span>
                )}
                {people.value.map((person) => {
                  const did = person.did;
                  const on = setup.value.owners.includes(did);
                  return (
                    <label key={person.did} class="flex items-center gap-2.5">
                      <input
                        type="checkbox"
                        class="v-focus size-5"
                        checked={on}
                        onChange$={() =>
                          set({
                            owners: on
                              ? setup.value.owners.filter((o) => o !== did)
                              : [...setup.value.owners, did],
                          })
                        }
                      />
                      <span class="text-[15px] text-fg">{person.name}</span>
                    </label>
                  );
                })}
              </div>
            )}
            {setup.value.kind !== "equals" && (
              <div class="flex flex-wrap gap-2.5">
                <div class="min-w-0 flex-1">
                  <Field
                    label="What an owner is called"
                    value={setup.value.owner_name ?? ""}
                    placeholder="owner"
                    onInput$={(v) => set({ owner_name: v })}
                    data-testid="team-new-owner-name"
                  />
                </div>
                <div class="min-w-0 flex-1">
                  <Field
                    label="What a member is called"
                    value={setup.value.member_name ?? ""}
                    placeholder="member"
                    onInput$={(v) => set({ member_name: v })}
                    data-testid="team-new-member-name"
                  />
                </div>
              </div>
            )}
            {setup.value.kind !== "equals" && (
              <>
                <SetupRules
                  setup={setup.value}
                  takeover={people.value}
                  testid="team-new"
                  mine
                  onSet$={set}
                />
                <Steps
                  steps={setup.value.later}
                  everyone={false}
                  people={people.value.length + 1}
                  room={MAX_STEPS - setup.value.later.length}
                  testid="team-new-later"
                  disabled={busy.value}
                  onSteps$={(later) => set({ later })}
                />
              </>
            )}
          </div>
        </details>
        <span class="text-[13px] text-fg-2">
          You sign the team's agreement now and each of them signs it in their
          own Vault. You can read it under Agreements.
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
