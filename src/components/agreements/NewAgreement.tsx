/**
 * Starting an agreement: pick a template, name the other party (or leave
 * their place open), and write the first clause. It opens as a draft.
 */
import {
  $,
  component$,
  useSignal,
  useVisibleTask$,
  type QRL,
} from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { Field } from "~/components/ui/Field";
import {
  shortDid,
  suggestPeople,
  type KnownPerson,
  type Person,
  type Template,
} from "~/lib/agreements";

/** Reads as an email address, not a username written with an @. */
const isEmail = (typed: string) => /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(typed);

export const NewAgreement = component$<{
  onCancel$: QRL<() => void>;
  onMade$: QRL<(key: string) => void>;
}>(({ onCancel$, onMade$ }) => {
  const templates = useSignal<Template[]>([]);
  const chosen = useSignal("blank");
  const title = useSignal("");
  const other = useSignal("");
  const person = useSignal<Person | null>(null);
  const known = useSignal<KnownPerson[]>([]);
  const text = useSignal("");
  const busy = useSignal(false);
  const failed = useSignal<string | null>(null);

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    templates.value = await invoke<Template[]>("agreement_templates").catch(
      () => [],
    );
    known.value = await invoke<KnownPerson[]>("people_known").catch(() => []);
  });

  const choose = $((t: Template) => {
    chosen.value = t.id;
    text.value = t.starts_with;
  });

  // The other person, from a username or an identity. A pasted identity
  // stands by itself when Flowsta cannot be reached.
  const find = $(async (): Promise<string | null> => {
    const typed = other.value.trim();
    if (!typed) return "";
    if (person.value && typed === (person.value.username ?? person.value.did))
      return person.value.did;
    const pasted = typed.startsWith("did:flowsta:");
    try {
      const found = await invoke<Person | null>("find_person", { who: typed });
      if (found?.is_me) {
        failed.value = "That is you. Name the other person.";
        return null;
      }
      person.value = found;
      if (found) {
        other.value = found.username ?? found.did;
        return found.did;
      }
      if (pasted) return typed;
      failed.value = `Nobody has the username ${typed.replace(/^@/, "")}.`;
      return null;
    } catch (e) {
      if (pasted) return typed;
      failed.value = String(e);
      return null;
    }
  });

  const look = $(async () => {
    busy.value = true;
    failed.value = null;
    await find();
    busy.value = false;
  });

  const make = $(async () => {
    busy.value = true;
    failed.value = null;
    try {
      // An email address: they are invited by email when the draft is sent.
      const typed = other.value.trim();
      if (isEmail(typed)) {
        const key = await invoke<string>("agreement_new", {
          template: chosen.value,
          title: title.value,
          other: "",
          text: text.value,
        });
        await invoke("agreement_email_note", { key, email: typed });
        await onMade$(key);
        busy.value = false;
        return;
      }
      const did = await find();
      if (did !== null)
        await onMade$(
          await invoke<string>("agreement_new", {
            template: chosen.value,
            title: title.value,
            other: did,
            text: text.value,
          }),
        );
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });

  return (
    <div class="flex flex-col gap-5" data-testid="agreement-new">
      <div class="flex flex-col gap-1.5">
        <h1 class="text-[32px] font-extrabold leading-tight text-fg">
          New agreement
        </h1>
        <p class="text-[15px] text-fg-2">
          It opens as a draft. Nothing is sent until you send it.
        </p>
      </div>
      {failed.value && (
        <Alert tone="warn" title="The draft could not be made">
          {failed.value}
        </Alert>
      )}
      <Card>
        <SectionLabel>Start from</SectionLabel>
        <div class="grid gap-2.5 sm:grid-cols-2">
          {templates.value.map((t) => (
            <button
              key={t.id}
              type="button"
              class="v-focus rounded-[18px] text-left"
              onClick$={() => choose(t)}
              data-testid={`agreement-template-${t.id}`}
              aria-pressed={chosen.value === t.id}
            >
              <Inset selected={chosen.value === t.id} class="h-full">
                <div class="flex flex-col gap-0.5">
                  <span class="text-[15px] font-bold text-fg">{t.name}</span>
                  <span class="text-[13px] text-fg-2">{t.about}</span>
                </div>
              </Inset>
            </button>
          ))}
        </div>
      </Card>
      <Card>
        <Field
          label="Title"
          value={title.value}
          onInput$={(v) => (title.value = v)}
          data-testid="agreement-new-title"
        />
        <div class="flex flex-wrap items-end gap-2.5">
          <div class="min-w-0 flex-1">
            <Field
              label="The other person: their username or email (leave empty to add later)"
              value={other.value}
              placeholder="username or name@example.com"
              onInput$={(v) => {
                other.value = v;
                person.value = null;
              }}
              data-testid="agreement-new-other"
            />
          </div>
          <Button
            disabled={busy.value || !other.value.trim() || isEmail(other.value.trim())}
            onClick$={look}
            data-testid="agreement-new-find"
          >
            Find
          </Button>
        </div>
        {isEmail(other.value.trim()) && (
          <p class="text-[13px] text-fg-2" data-testid="agreement-new-by-email">
            They get an email invite when you send the draft.
          </p>
        )}
        {!person.value && suggestPeople(other.value, known.value).length > 0 && (
          <div class="flex flex-wrap gap-2" data-testid="agreement-new-suggested">
            {suggestPeople(other.value, known.value).map((p) => (
              <Button
                key={p.did}
                onClick$={() => {
                  other.value = p.username ?? p.did;
                  return look();
                }}
              >
                {p.username ? `@${p.username}` : shortDid(p.did)}
              </Button>
            ))}
          </div>
        )}
        {person.value && (
          <Inset data-testid="agreement-new-person">
            <div class="flex items-center gap-3.5">
              {person.value.profile_picture && (
                <img
                  src={person.value.profile_picture}
                  width={44}
                  height={44}
                  alt=""
                  class="h-11 w-11 shrink-0 rounded-full"
                />
              )}
              <div class="flex min-w-0 flex-col gap-0.5">
                <span class="truncate text-[15px] font-bold text-fg">
                  {person.value.display_name ??
                    (person.value.username
                      ? `@${person.value.username}`
                      : shortDid(person.value.did))}
                </span>
                <span class="truncate text-[13px] text-fg-2">
                  {person.value.display_name && person.value.username
                    ? `@${person.value.username} · `
                    : ""}
                  {shortDid(person.value.did)}
                </span>
                <span class="text-[13px] text-fg-2">
                  {person.value.known
                    ? "You have agreed with this person before."
                    : "You have never dealt with this identity."}
                  {person.value.has_vault
                    ? ""
                    : " No Vault answers for them yet: you can send them a link."}
                </span>
              </div>
            </div>
          </Inset>
        )}
        <label class="flex flex-col gap-1.5">
          <span class="text-[13px] font-bold text-fg-2">
            What you are agreeing
          </span>
          <textarea
            rows={6}
            value={text.value}
            onInput$={(_, el) => (text.value = el.value)}
            data-testid="agreement-new-text"
            class="v-focus w-full rounded-[18px] border border-control-line bg-field px-[18px] py-3 text-base text-fg placeholder:text-fg-2"
          />
        </label>
        <div class="flex flex-wrap justify-end gap-2.5">
          <Button
            disabled={busy.value}
            onClick$={onCancel$}
            data-testid="agreement-new-cancel"
          >
            Cancel
          </Button>
          <Button
            kind="primary"
            disabled={busy.value}
            onClick$={make}
            data-testid="agreement-new-make"
          >
            Make the draft
          </Button>
        </div>
      </Card>
    </div>
  );
});
