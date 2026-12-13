import { $, component$, useSignal, type QRL } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { Field } from "~/components/ui/Field";
import { shortDid, type Person } from "~/lib/agreements";
import {
  IS_A_OFFERED,
  MAX_WHAT,
  SETUP_FILLED,
  setupSentences,
  type Setup,
  type Share,
  parseDay,
} from "~/lib/teams";

const PICK =
  "v-focus min-h-12 w-full rounded-full border border-control-line bg-field px-[18px] text-base text-fg";

/** One answer of the setup: a label and its choices. */
const Pick = component$<{
  label: string;
  value: string;
  choices: [string, string][];
  testid: string;
  onPick$: QRL<(value: string) => void>;
}>(({ label, value, choices, testid, onPick$ }) => (
  <label class="flex flex-col gap-1.5">
    <span class="text-[13px] font-bold text-fg-2">{label}</span>
    <select
      class={PICK}
      data-testid={testid}
      onChange$={(_, el) => onPick$(el.value)}
    >
      {choices.map(([key, words]) => (
        <option key={key} value={key} selected={key === value}>
          {words}
        </option>
      ))}
    </select>
  </label>
));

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
    const day = useSignal("");
    const people = useSignal<{ did: string; name: string }[]>([]);
    const busy = useSignal(false);
    const failed = useSignal<string | null>(null);
    const setup = useSignal<Setup>(SETUP_FILLED);
    const set = $((change: Partial<Setup>) => {
      setup.value = { ...setup.value, ...change };
    });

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
      if (
        setup.value.kind !== "equals" &&
        setup.value.later?.when === "date" &&
        !setup.value.later.date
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
              later: setup.value.kind === "equals" ? null : setup.value.later,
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
                <Pick
                  label="Who can remove a member"
                  value={setup.value.remove}
                  testid="team-new-remove"
                  choices={[
                    ["any_owner", "Any owner"],
                    ["every_owner", "Every owner together"],
                  ]}
                  onPick$={(v) => set({ remove: v as Setup["remove"] })}
                />
                <Pick
                  label="What someone takes when they leave or are removed"
                  value={setup.value.added}
                  testid="team-new-added"
                  choices={[
                    ["team_keeps_and_copy", "A copy of what they added"],
                    ["team_keeps", "Nothing: what they added is the team's"],
                    [
                      "goes_with_them",
                      "What they added, and the team keeps none of it",
                    ],
                  ]}
                  onPick$={(v) => set({ added: v as Setup["added"] })}
                />
                {people.value.length > 0 && setup.value.kind === "owner" && (
                  <Pick
                    label="Who takes over if you cannot act"
                    value={
                      people.value.find(
                        (person) => person.did === setup.value.successor,
                      )?.did ?? people.value[0].did
                    }
                    testid="team-new-successor"
                    choices={people.value.map(
                      (person) => [person.did, person.name] as [string, string],
                    )}
                    onPick$={(v) => set({ successor: v })}
                  />
                )}
                <Pick
                  label={
                    setup.value.kind === "owners"
                      ? "How long before the others can replace an owner who cannot act"
                      : "How long before they take over"
                  }
                  value={String(setup.value.after_days)}
                  testid="team-new-after"
                  choices={[
                    ["7", "7 days"],
                    ["30", "30 days"],
                    ["90", "90 days"],
                  ]}
                  onPick$={(v) =>
                    set({ after_days: Number(v) as Setup["after_days"] })
                  }
                />
                <Pick
                  label="Who can pause an AI that is in the team"
                  value={setup.value.pause}
                  testid="team-new-pause"
                  choices={[
                    ["every_person", "Any person in the team"],
                    ["owners", "Its owners"],
                  ]}
                  onPick$={(v) => set({ pause: v as Setup["pause"] })}
                />
                <Pick
                  label="What changes later"
                  value={setup.value.later?.when ?? "nothing"}
                  testid="team-new-later"
                  choices={[
                    ["nothing", "Nothing, unless the agreement is changed"],
                    ["date", "From a date, everyone runs the team together"],
                    ["people", "At a size, everyone runs the team together"],
                    [
                      "confirmed",
                      "When the owners confirm something, everyone runs it together",
                    ],
                  ]}
                  onPick$={(v) =>
                    set({
                      later:
                        v === "date"
                          ? {
                              when: "date",
                              date: parseDay(day.value, Date.now()),
                              people: null,
                              what: null,
                              decide: setup.value.later?.decide ?? "two_thirds",
                            }
                          : v === "people"
                            ? {
                                when: "people",
                                people: Math.max(people.value.length + 2, 5),
                                what: null,
                                decide:
                                  setup.value.later?.decide ?? "two_thirds",
                              }
                            : v === "confirmed"
                              ? {
                                  when: "confirmed",
                                  people: null,
                                  what: "",
                                  decide:
                                    setup.value.later?.decide ?? "two_thirds",
                                }
                              : null,
                    })
                  }
                />
                {setup.value.later?.when === "date" && (
                  <Field
                    label="The day, as year-month-day. It starts at 00:00 UTC."
                    value={day.value}
                    placeholder="2028-01-31"
                    onInput$={(v) => {
                      day.value = v.slice(0, 10);
                      set({
                        later: {
                          when: "date",
                          date: parseDay(v, Date.now()),
                          people: null,
                          what: null,
                          decide: setup.value.later?.decide ?? "two_thirds",
                        },
                      });
                    }}
                    data-testid="team-new-later-date"
                  />
                )}
                {setup.value.later?.when === "people" && (
                  <Field
                    label="How many people the team has by then"
                    value={String(setup.value.later.people ?? "")}
                    placeholder="5"
                    onInput$={(v) =>
                      set({
                        later: {
                          when: "people",
                          people: /^\d{1,3}$/.test(v.trim())
                            ? Number(v.trim())
                            : null,
                          what: null,
                          decide: setup.value.later?.decide ?? "two_thirds",
                        },
                      })
                    }
                    data-testid="team-new-later-people"
                  />
                )}
                {setup.value.later?.when === "confirmed" && (
                  <Field
                    label="What they confirm, in a few words"
                    value={setup.value.later.what ?? ""}
                    placeholder="the cooperative is registered"
                    onInput$={(v) =>
                      set({
                        later: {
                          when: "confirmed",
                          people: null,
                          what: v.slice(0, MAX_WHAT),
                          decide: setup.value.later?.decide ?? "two_thirds",
                        },
                      })
                    }
                    data-testid="team-new-later-what"
                  />
                )}
                {setup.value.later && (
                  <Pick
                    label="From then on, changing the agreement takes"
                    value={setup.value.later.decide}
                    testid="team-new-later-decide"
                    choices={[
                      ["more_than_half", "More than half of the team"],
                      ["two_thirds", "Two thirds of the team"],
                      ["three_quarters", "Three quarters of the team"],
                      ["all", "Everyone"],
                    ]}
                    onPick$={(v) =>
                      set({
                        later: setup.value.later
                          ? {
                              ...setup.value.later,
                              decide: v as "all" | Share,
                            }
                          : null,
                      })
                    }
                  />
                )}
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
