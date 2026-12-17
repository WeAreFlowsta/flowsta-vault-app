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
import { Card, SectionLabel } from "~/components/ui/Card";
import { Field } from "~/components/ui/Field";
import { Tabs } from "~/components/ui/Tabs";

/** What a team can start from: a name, one line, and the sentences it fills in. */
interface Template {
  id: string;
  name: string;
  line: string;
  sentences: { id: string; says: string }[];
}

/**
 * Start a team: its name, and what it starts from. "Start simple" is
 * picked already, so a name and Create is enough. A template only fills
 * in how the team works; every sentence can be changed afterward from
 * the team's own page, where people are invited too.
 */
export const NewTeam = component$<{
  /** The new team's id, or nothing when it was not made. */
  onDone$: QRL<(team: string | null) => void>;
}>(({ onDone$ }) => {
  const title = useSignal("");
  const busy = useSignal(false);
  const failed = useSignal<string | null>(null);
  const templates = useSignal<Template[]>([]);
  const picked = useSignal(0);

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    templates.value = await invoke<Template[]>("team_templates").catch(
      () => [],
    );
  });

  const start = $(async () => {
    if (busy.value) return;
    if (!title.value.trim()) {
      failed.value = "Give the team a name.";
      return;
    }
    busy.value = true;
    failed.value = null;
    try {
      const team = await invoke<string>("team_new", {
        title: title.value,
        people: [],
        template: templates.value[picked.value]?.id ?? "simple",
      });
      // The round that gives the team its home: the page opens on it after.
      await invoke("agreements_deliver_now").catch(() => {});
      busy.value = false;
      await onDone$(team);
      return;
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });

  const chosen = templates.value[picked.value];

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
        onInput$={(value) => (title.value = value)}
        data-testid="team-new-title"
      />
      {templates.value.length > 0 && (
        <div class="flex flex-col gap-2">
          <span class="text-[13px] font-bold text-fg-2">
            How do you want to start?
          </span>
          <Tabs
            items={templates.value.map((one) => one.name)}
            active={picked.value}
            onPick$={(index) => (picked.value = index)}
            data-testid="team-new-templates"
          />
          {chosen && (
            <span class="text-sm text-fg-2" data-testid="team-new-line">
              {chosen.line}
            </span>
          )}
        </div>
      )}
      {chosen && picked.value > 0 && (
        <div class="flex flex-col gap-2" data-testid="team-new-filled">
          <SectionLabel>The template filled these in</SectionLabel>
          <ul class="flex flex-col gap-1.5 text-sm text-fg">
            {chosen.sentences.map((sentence) => (
              <li key={sentence.id}>{sentence.says}</li>
            ))}
          </ul>
          <span class="text-sm text-fg-2">
            Each can be changed once the team exists.
          </span>
        </div>
      )}
      <div class="flex flex-wrap justify-end gap-2.5">
        <Button
          kind="secondary"
          disabled={busy.value}
          data-testid="team-new-cancel"
          onClick$={() => onDone$(null)}
        >
          Cancel
        </Button>
        <Button
          kind="primary"
          disabled={busy.value}
          data-testid="team-new-start"
          onClick$={start}
        >
          {busy.value ? "Creating…" : "Create team"}
        </Button>
      </div>
    </Card>
  );
});
