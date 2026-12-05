/**
 * The builder: a draft edited as people and sections, with the Vault's own
 * summary beside it as the other person will read it. The summary and the
 * problems come from the one checker, asked again after every change, so
 * what is shown is what the format says and not what the builder hopes.
 *
 * Sections the builder does not edit (an AI that is named, a team's
 * blocks, anything a program wrote) are listed and carried through as they
 * were written.
 */
import {
  $,
  component$,
  isBrowser,
  useSignal,
  useStore,
  useVisibleTask$,
  useTask$,
  type QRL,
} from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { Field } from "~/components/ui/Field";
import {
  shortDid,
  broughtLine,
  type CheckedText,
  type Detail,
  type Person,
} from "~/lib/agreements";
import {
  fromDocument,
  moved,
  needsWins,
  neededPick,
  newAi,
  newSection,
  rolesOf,
  roleName,
  SECTION_NAMES,
  toDocument,
  type Draft,
  type Section,
} from "~/lib/builder";

const AREA =
  "v-focus w-full rounded-[18px] border border-control-line bg-field px-[18px] py-3 text-base text-fg placeholder:text-fg-2";
const PICK =
  "v-focus min-h-12 w-full rounded-full border border-control-line bg-field px-[18px] text-base text-fg";

export const Builder = component$<{
  detail: Detail;
  onCancel$: QRL<() => void>;
  onSaved$: QRL<(key: string) => void>;
}>(({ detail, onCancel$, onSaved$ }) => {
  const draft = useStore<Draft>(fromDocument(detail.document), { deep: true });
  // "I cover everyone" is offered on a paid plan only.
  const canCover = useSignal(false);
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    canCover.value = await invoke<boolean>(
      "agreement_can_cover_everyone",
    ).catch(() => false);
  });
  // What is typed for each person: a username, an identity, or nothing.
  const typed = useStore<{ list: string[] }>({
    list: fromDocument(detail.document).people.map((p) =>
      p.kind === "person" ? p.who : "",
    ),
  });
  const names = useStore<Record<string, string>>({});
  const checked = useSignal<CheckedText>(detail.checked);
  const busy = useSignal(false);
  const failed = useSignal<string | null>(null);

  useTask$(({ track, cleanup }) => {
    const text = track(() =>
      JSON.stringify(toDocument(draft, detail.document)),
    );
    if (!isBrowser) return;
    const timer = setTimeout(async () => {
      try {
        checked.value = await invoke<CheckedText>("agreement_check", { text });
      } catch {
        // The last answer stays up.
      }
    }, 300);
    cleanup(() => clearTimeout(timer));
  });

  // Each typed username becomes the identity it names. Returns false, with
  // the reason shown, when one cannot be found.
  const settle = $(async (): Promise<boolean> => {
    for (let i = 0; i < draft.people.length; i++) {
      const row = draft.people[i];
      if (row.kind === "other") continue;
      const value = (typed.list[i] ?? "").trim();
      if (!value) {
        draft.people[i] = {
          role: row.role,
          kind: "open",
          who: row.kind === "open" ? row.who : "",
        };
        continue;
      }
      if (value.startsWith("did:flowsta:")) {
        draft.people[i] = { role: row.role, kind: "person", who: value };
        continue;
      }
      try {
        const found = await invoke<Person | null>("find_person", {
          who: value,
        });
        if (!found) {
          failed.value = `Nobody has the username ${value.replace(/^@/, "")}.`;
          return false;
        }
        names[found.did] =
          found.display_name ?? (found.username ? `@${found.username}` : "");
        typed.list[i] = found.did;
        draft.people[i] = { role: row.role, kind: "person", who: found.did };
      } catch (e) {
        failed.value = String(e);
        return false;
      }
    }
    // A witness or an AI typed as a username becomes the identity it names.
    const identityOf = async (value: string): Promise<string | null> => {
      const typedIn = value.trim();
      if (!typedIn || typedIn.startsWith("did:flowsta:")) return typedIn;
      const found = await invoke<Person | null>("find_person", {
        who: typedIn,
      });
      if (!found) {
        failed.value = `Nobody has the username ${typedIn.replace(/^@/, "")}.`;
        return null;
      }
      names[found.did] =
        found.display_name ?? (found.username ? `@${found.username}` : "");
      return found.did;
    };
    try {
      for (const section of draft.sections) {
        if (section.kind === "witnesses") {
          for (let i = 0; i < section.who.length; i++) {
            const did = await identityOf(section.who[i]);
            if (did === null) return false;
            section.who[i] = did;
          }
        } else if (section.kind === "ais") {
          for (const row of section.named) {
            const did = await identityOf(row.ai);
            if (did === null) return false;
            row.ai = did;
          }
        }
      }
    } catch (e) {
      failed.value = String(e);
      return false;
    }
    return true;
  });

  const save = $(async () => {
    busy.value = true;
    failed.value = null;
    try {
      if (await settle()) {
        await onSaved$(
          await invoke<string>("agreement_save_draft", {
            key: detail.row.key,
            document: toDocument(draft, detail.document),
          }),
        );
      }
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });

  const addPerson = $(() => {
    draft.people.push({ role: "", kind: "open", who: "" });
    typed.list.push("");
  });
  const removePerson = $((i: number) => {
    draft.people.splice(i, 1);
    typed.list.splice(i, 1);
  });
  const add = $((kind: Exclude<Section["kind"], "other">) => {
    draft.sections.push(newSection(kind, draft));
  });

  const summary = checked.value.summary;
  const roles = rolesOf(draft);

  return (
    <div class="flex flex-col gap-5" data-testid="agreement-builder">
      <div class="flex flex-col gap-1.5">
        <h1 class="text-[32px] font-extrabold leading-tight text-fg">
          Edit the draft
        </h1>
        <p class="text-[15px] text-fg-2">
          Nothing is sent until you send it. The right side is how it will be
          read.
        </p>
      </div>
      {broughtLine(detail.brought_from) && (
        <Alert
          tone="info"
          title="Brought in from a document"
          data-testid="builder-brought-from"
        >
          {broughtLine(detail.brought_from)}
        </Alert>
      )}
      {failed.value && (
        <Alert
          tone="warn"
          title="That did not work"
          data-testid="builder-failed"
        >
          {failed.value}
        </Alert>
      )}
      <div class="grid items-start gap-5 lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
        <div class="flex flex-col gap-5">
          <Card>
            <Field
              label="Title"
              value={draft.title}
              onInput$={(v) => (draft.title = v)}
              data-testid="builder-title"
            />
            <label class="flex flex-col gap-1.5">
              <span class="text-[13px] font-bold text-fg-2">How public</span>
              <select
                class={PICK}
                value={draft.public}
                onChange$={(_, el) =>
                  (draft.public = el.value as Draft["public"])
                }
                data-testid="builder-public"
              >
                <option value="sealed" selected={draft.public === "sealed"}>
                  Private, with a public seal that proves the date
                </option>
                <option value="none" selected={draft.public === "none"}>
                  Private, with no public record
                </option>
                <option value="open" selected={draft.public === "open"}>
                  Open: the parties and signatures are public
                </option>
              </select>
            </label>
            {canCover.value && (
              <label class="flex flex-col gap-1.5">
                <span class="text-[13px] font-bold text-fg-2">
                  Who pays for the signatures
                </span>
                <select
                  class={PICK}
                  value={draft.coverEveryone ? "me" : "each"}
                  onChange$={(_, el) =>
                    (draft.coverEveryone = el.value === "me")
                  }
                  data-testid="builder-cover"
                >
                  <option value="each" selected={!draft.coverEveryone}>
                    Each person their own; yours covers anyone who has run out
                  </option>
                  <option value="me" selected={draft.coverEveryone}>
                    I cover everyone's signatures on this agreement
                  </option>
                </select>
              </label>
            )}
          </Card>

          <Card data-testid="builder-people">
            <SectionLabel>Who is agreeing</SectionLabel>
            {draft.people.map((row, i) => (
              <Inset key={i}>
                {row.kind === "other" ? (
                  <span class="text-[15px] text-fg">
                    A team, as {row.role.replace(/_/g, " ")} (kept as written)
                  </span>
                ) : (
                  <div class="flex flex-wrap items-end gap-2.5">
                    <div class="w-44">
                      <Field
                        label="As"
                        value={row.role.replace(/_/g, " ")}
                        placeholder="client"
                        onInput$={(v) => (draft.people[i].role = roleName(v))}
                        data-testid="builder-person-role"
                      />
                    </div>
                    <div class="min-w-0 flex-1">
                      <Field
                        label={
                          names[typed.list[i]]
                            ? names[typed.list[i]]
                            : "Username or identity (empty if they have none yet)"
                        }
                        value={
                          typed.list[i]?.startsWith("did:flowsta:")
                            ? shortDid(typed.list[i])
                            : (typed.list[i] ?? "")
                        }
                        onInput$={(v) => (typed.list[i] = v)}
                        data-testid="builder-person-who"
                      />
                    </div>
                    <Button
                      kind="quiet"
                      onClick$={() => removePerson(i)}
                      data-testid="builder-person-remove"
                    >
                      Remove
                    </Button>
                  </div>
                )}
              </Inset>
            ))}
            <div class="flex justify-end">
              <Button onClick$={addPerson} data-testid="builder-person-add">
                Add a person
              </Button>
            </div>
          </Card>

          <Card data-testid="builder-sections">
            <SectionLabel>What it says</SectionLabel>
            {draft.sections.map((section, i) => (
              <Inset key={i}>
                <div class="flex flex-col gap-2.5">
                  <div class="flex flex-wrap items-center justify-between gap-2">
                    <span class="text-[13px] font-bold text-fg-2">
                      {section.kind === "other"
                        ? `${SECTION_NAMES.other}: ${String(section.block.block).replace(/_/g, " ")} (kept as written)`
                        : SECTION_NAMES[section.kind]}
                    </span>
                    <div class="flex gap-1.5">
                      <Button
                        kind="quiet"
                        disabled={i === 0}
                        onClick$={() =>
                          (draft.sections = moved(draft.sections, i, -1))
                        }
                        data-testid="builder-section-up"
                      >
                        Up
                      </Button>
                      <Button
                        kind="quiet"
                        disabled={i === draft.sections.length - 1}
                        onClick$={() =>
                          (draft.sections = moved(draft.sections, i, 1))
                        }
                        data-testid="builder-section-down"
                      >
                        Down
                      </Button>
                      <Button
                        kind="quiet"
                        onClick$={() => draft.sections.splice(i, 1)}
                        data-testid="builder-section-remove"
                      >
                        Remove
                      </Button>
                    </div>
                  </div>
                  <SectionFields
                    section={section}
                    roles={roles}
                    people={draft.people.flatMap((p) =>
                      p.kind === "person" && p.who.startsWith("did:flowsta:")
                        ? [
                            {
                              did: p.who,
                              label: `${names[p.who] || shortDid(p.who)} (${p.role.replace(/_/g, " ")})`,
                            },
                          ]
                        : [],
                    )}
                  />
                </div>
              </Inset>
            ))}
            <div class="flex flex-wrap justify-end gap-2.5">
              <Button
                onClick$={() => add("words")}
                data-testid="builder-add-words"
              >
                Add words
              </Button>
              <Button
                onClick$={() => add("dates")}
                data-testid="builder-add-dates"
              >
                Add dates
              </Button>
              <Button
                onClick$={() => add("review")}
                data-testid="builder-add-review"
              >
                Add a review
              </Button>
              <Button
                onClick$={() => add("ending")}
                data-testid="builder-add-ending"
              >
                Add how it ends
              </Button>
              <Button
                onClick$={() => add("changing")}
                data-testid="builder-add-changing"
              >
                Add how it changes
              </Button>
              <Button
                onClick$={() => add("witnesses")}
                data-testid="builder-add-witnesses"
              >
                Add witnesses
              </Button>
              <Button onClick$={() => add("ais")} data-testid="builder-add-ais">
                Name an AI
              </Button>
            </div>
            {needsWins(draft) && (
              <label class="flex flex-col gap-1.5">
                <span class="text-[13px] font-bold text-fg-2">
                  If the words and the rules disagree
                </span>
                <select
                  class={PICK}
                  value={draft.wins}
                  onChange$={(_, el) =>
                    (draft.wins = el.value as Draft["wins"])
                  }
                  data-testid="builder-wins"
                >
                  <option value="words" selected={draft.wins === "words"}>
                    The words win
                  </option>
                  <option value="rules" selected={draft.wins === "rules"}>
                    The rules win
                  </option>
                </select>
              </label>
            )}
          </Card>

          <div class="flex flex-wrap justify-end gap-2.5">
            <Button
              disabled={busy.value}
              onClick$={onCancel$}
              data-testid="builder-cancel"
            >
              Cancel
            </Button>
            <Button
              kind="primary"
              disabled={busy.value}
              onClick$={save}
              data-testid="builder-save"
            >
              Save the draft
            </Button>
          </div>
        </div>

        <div class="flex flex-col gap-5" data-testid="builder-reading">
          {!checked.value.ok && (
            <Alert
              tone="warn"
              title="Not a valid agreement yet"
              data-testid="builder-problems"
            >
              <ul class="flex list-disc flex-col gap-1 pl-5">
                {checked.value.problems.map((p) => (
                  <li key={p.at + p.says}>
                    {p.at ? (
                      <span class="font-mono text-[13px]">{p.at}</span>
                    ) : null}{" "}
                    {p.says}
                  </li>
                ))}
              </ul>
            </Alert>
          )}
          {checked.value.ok && checked.value.before_sending.length > 0 && (
            <Alert
              tone="info"
              title="Before it can be sent"
              data-testid="builder-before-sending"
            >
              <ul class="flex list-disc flex-col gap-1 pl-5">
                {checked.value.before_sending.map((p) => (
                  <li key={p.at + p.says}>
                    {p.at} {p.says}
                  </li>
                ))}
              </ul>
            </Alert>
          )}
          {summary && (
            <Card>
              <SectionLabel>As it will be read</SectionLabel>
              {summary.which_wins.length > 0 && (
                <p class="text-[15px] font-bold text-fg">
                  {summary.which_wins.join(" ")}
                </p>
              )}
              <SectionLabel>What the Vault enforces</SectionLabel>
              <ul class="flex list-disc flex-col gap-1.5 pl-5 text-[15px] text-fg">
                {summary.enforced.map((line) => (
                  <li key={line}>{line}</li>
                ))}
              </ul>
              <SectionLabel>How public it is</SectionLabel>
              <p class="text-[15px] text-fg">{summary.public}</p>
              {summary.written.length > 0 && (
                <>
                  <SectionLabel>What you wrote</SectionLabel>
                  {summary.written.map((w, i) => (
                    <div key={i} class="flex flex-col gap-1">
                      {w.heading && (
                        <span class="text-[15px] font-bold text-fg">
                          {w.heading}
                        </span>
                      )}
                      <p class="whitespace-pre-wrap break-words text-[15px] text-fg">
                        {w.text}
                      </p>
                    </div>
                  ))}
                </>
              )}
            </Card>
          )}
        </div>
      </div>
    </div>
  );
});

/** The fields of one section. The section is a part of the builder's store, so a change here is a change there. */
const SectionFields = component$<{
  section: Section;
  roles: string[];
  people: { did: string; label: string }[];
}>(({ section, roles, people }) => {
  switch (section.kind) {
    case "words":
      return (
        <>
          <Field
            label="Heading (optional)"
            value={section.heading}
            onInput$={(v) => (section.heading = v)}
            data-testid="builder-words-heading"
          />
          <textarea
            rows={5}
            value={section.text}
            onInput$={(_, el) => (section.text = el.value)}
            class={AREA}
            data-testid="builder-words-text"
          />
        </>
      );
    case "dates":
      return (
        <div class="flex flex-wrap gap-2.5">
          <label class="flex flex-1 flex-col gap-1.5">
            <span class="text-[13px] font-bold text-fg-2">Starts</span>
            <input
              type="date"
              value={section.from.date}
              onInput$={(_, el) => (section.from.date = el.value)}
              class={PICK}
              data-testid="builder-dates-from"
            />
          </label>
          <label class="flex flex-1 flex-col gap-1.5">
            <span class="text-[13px] font-bold text-fg-2">Ends</span>
            <input
              type="date"
              value={section.until.date}
              onInput$={(_, el) => (section.until.date = el.value)}
              class={PICK}
              data-testid="builder-dates-until"
            />
          </label>
        </div>
      );
    case "review":
      return (
        <Field
          label="Everyone looks at it again every (days)"
          value={section.everyDays}
          onInput$={(v) => (section.everyDays = v)}
          data-testid="builder-review-days"
        />
      );
    case "ending":
      return (
        <>
          <span class="text-[13px] font-bold text-fg-2">Who can end it</span>
          <div class="flex flex-wrap gap-x-5 gap-y-1.5">
            {roles.map((role) => (
              <label
                key={role}
                class="flex items-center gap-2 text-[15px] text-fg"
              >
                <input
                  type="checkbox"
                  checked={section.who.includes(role)}
                  onChange$={(_, el) => {
                    section.who = el.checked
                      ? [...section.who.filter((r) => r !== role), role]
                      : section.who.filter((r) => r !== role);
                  }}
                  data-testid="builder-ending-who"
                />
                {role.replace(/_/g, " ")}
              </label>
            ))}
          </div>
          <Field
            label="Days of notice"
            value={section.noticeDays}
            onInput$={(v) => (section.noticeDays = v)}
            data-testid="builder-ending-notice"
          />
        </>
      );
    case "changing":
      return (
        <>
          <span class="text-[13px] font-bold text-fg-2">
            Who must agree to a change
          </span>
          <div class="flex flex-wrap gap-x-5 gap-y-1.5">
            {roles.map((role) => (
              <label
                key={role}
                class="flex items-center gap-2 text-[15px] text-fg"
              >
                <input
                  type="checkbox"
                  checked={section.who.includes(role)}
                  onChange$={(_, el) => {
                    section.who = el.checked
                      ? [...section.who.filter((r) => r !== role), role]
                      : section.who.filter((r) => r !== role);
                  }}
                  data-testid="builder-changing-who"
                />
                {role.replace(/_/g, " ")}
              </label>
            ))}
          </div>
          <label class="flex flex-col gap-1.5">
            <span class="text-[13px] font-bold text-fg-2">
              How many of them
            </span>
            <select
              class={PICK}
              value={neededPick(section.needed)}
              onChange$={(_, el) =>
                (section.needed =
                  el.value === "all" ? undefined : Number(el.value))
              }
              data-testid="builder-changing-needed"
            >
              <option
                value="all"
                selected={neededPick(section.needed) === "all"}
              >
                All of them
              </option>
              <option value="1" selected={neededPick(section.needed) === "1"}>
                Any one of them
              </option>
              {!["all", "1"].includes(neededPick(section.needed)) && (
                <option value={neededPick(section.needed)} selected>
                  {`${neededPick(section.needed)} of them`}
                </option>
              )}
            </select>
          </label>
        </>
      );
    case "witnesses":
      return (
        <>
          {section.who.map((who, i) => (
            <div key={i} class="flex flex-wrap items-end gap-2.5">
              <div class="min-w-0 flex-1">
                <Field
                  label="A witness: username or identity"
                  value={who.startsWith("did:flowsta:") ? shortDid(who) : who}
                  onInput$={(v) => (section.who[i] = v)}
                  data-testid="builder-witness-who"
                />
              </div>
              <Button
                kind="quiet"
                onClick$={() => section.who.splice(i, 1)}
                data-testid="builder-witness-remove"
              >
                Remove
              </Button>
            </div>
          ))}
          <div class="flex justify-end">
            <Button
              onClick$={() => section.who.push("")}
              data-testid="builder-witness-add"
            >
              Add a witness
            </Button>
          </div>
        </>
      );
    case "ais":
      return (
        <>
          {section.named.map((row, i) => (
            <div key={i} class="flex flex-col gap-2.5">
              <div class="flex flex-wrap items-end gap-2.5">
                <div class="min-w-0 flex-1">
                  <Field
                    label="The AI's name"
                    value={row.name}
                    onInput$={(v) => (row.name = v)}
                    data-testid="builder-ai-name"
                  />
                </div>
                <Button
                  kind="quiet"
                  onClick$={() => section.named.splice(i, 1)}
                  data-testid="builder-ai-remove"
                >
                  Remove
                </Button>
              </div>
              <label class="flex flex-col gap-1.5">
                <span class="text-[13px] font-bold text-fg-2">
                  Who answers for it
                </span>
                <select
                  class={PICK}
                  value={row.answersTo}
                  onChange$={(_, el) => (row.answersTo = el.value)}
                  data-testid="builder-ai-answers-to"
                >
                  <option value="" selected={!row.answersTo}>
                    Pick one of the people agreeing
                  </option>
                  {people.map((p) => (
                    <option
                      key={p.did}
                      value={p.did}
                      selected={row.answersTo === p.did}
                    >
                      {p.label}
                    </option>
                  ))}
                  {row.answersTo &&
                    !people.some((p) => p.did === row.answersTo) && (
                      <option value={row.answersTo} selected>
                        {shortDid(row.answersTo)}
                      </option>
                    )}
                </select>
              </label>
              <span class="text-[13px] font-bold text-fg-2">
                What it may do
              </span>
              <textarea
                rows={3}
                value={row.may}
                onInput$={(_, el) => (row.may = el.value)}
                class={AREA}
                data-testid="builder-ai-may"
              />
              <div class="flex flex-wrap gap-2.5">
                <label class="flex flex-1 flex-col gap-1.5">
                  <span class="text-[13px] font-bold text-fg-2">Until</span>
                  <input
                    type="date"
                    value={row.until.date}
                    onInput$={(_, el) => (row.until.date = el.value)}
                    class={PICK}
                    data-testid="builder-ai-until"
                  />
                </label>
                <div class="min-w-0 flex-1">
                  <Field
                    label="Its own identity (optional)"
                    value={
                      row.ai.startsWith("did:flowsta:")
                        ? shortDid(row.ai)
                        : row.ai
                    }
                    onInput$={(v) => (row.ai = v)}
                    data-testid="builder-ai-identity"
                  />
                </div>
              </div>
            </div>
          ))}
          <div class="flex justify-end">
            <Button
              onClick$={() => section.named.push(newAi())}
              data-testid="builder-ai-add"
            >
              Name another AI
            </Button>
          </div>
        </>
      );
    case "other":
      return (
        <p class="whitespace-pre-wrap break-words text-[13px] text-fg-2">
          {typeof section.block.text === "string"
            ? section.block.text
            : "The builder does not edit this kind of section yet."}
        </p>
      );
  }
});
