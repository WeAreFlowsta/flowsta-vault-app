import { $, component$, useSignal, type QRL } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, SectionLabel } from "~/components/ui/Card";
import { Field } from "~/components/ui/Field";
import { SETUP_FILLED } from "~/lib/teams";

/**
 * Start a team: its name, and nothing else. The team exists at once, run
 * by whoever made it. People are invited, and how it works is changed,
 * from the team's own page.
 */
export const NewTeam = component$<{
  /** The new team's id, or nothing when it was not made. */
  onDone$: QRL<(team: string | null) => void>;
}>(({ onDone$ }) => {
  const title = useSignal("");
  const busy = useSignal(false);
  const failed = useSignal<string | null>(null);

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
        setup: SETUP_FILLED,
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
