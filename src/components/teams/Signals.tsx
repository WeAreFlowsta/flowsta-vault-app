import { $, component$, useSignal, type QRL } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "~/components/ui/Button";
import { Field } from "~/components/ui/Field";
import { StillWorking } from "~/components/ui/StillWorking";
import { Pick } from "~/components/teams/Pick";

/**
 * What people in a team said they think of a waiting change, and the way to
 * say it. It counts toward nothing: signing is what makes a change.
 */
export const Signals = component$<{
  team: string;
  proposal: string;
  /** What was said so far, each as a line. */
  lines: string[];
  /** What this person said last, when they did. */
  mine: string | null;
  /** This person is in the team and may say something. */
  maySay: boolean;
  /** An objection in words is offered: not where the page has Object for it. */
  offerObjection: boolean;
  onSaid$: QRL<() => void>;
}>(({ team, proposal, lines, mine, maySay, offerObjection, onSaid$ }) => {
  const open = useSignal(false);
  // What was said before is the start, unless it is no longer offered here.
  const says = useSignal(
    mine && (mine !== "objection" || offerObjection) ? mine : "support",
  );
  const words = useSignal("");
  const busy = useSignal(false);
  const problem = useSignal("");
  const say = $(async () => {
    if (busy.value) return;
    busy.value = true;
    problem.value = "";
    try {
      await invoke("team_change_signal", {
        team,
        proposal,
        says: says.value,
        words: words.value,
      });
      open.value = false;
      words.value = "";
      await onSaid$();
    } catch (e) {
      problem.value = String(e);
    }
    busy.value = false;
  });
  const choices: [string, string][] = [
    ["support", "Support"],
    ["concern", "Concern"],
  ];
  if (offerObjection) choices.push(["objection", "Objection"]);
  return (
    <div
      class="mt-1 flex flex-col items-start gap-2"
      data-testid="team-signals"
    >
      {lines.map((line) => {
        // Who and what on a line of its own; their words apart, so words
        // can never read as someone else's line.
        const cut = line.indexOf(": \u201c");
        const [head, words] =
          cut < 0 ? [line, ""] : [line.slice(0, cut), line.slice(cut + 2)];
        return (
          <span
            key={line}
            class="flex flex-col text-[13px] text-fg"
            data-testid="team-signal"
          >
            <span class="font-bold">{head}</span>
            {words && (
              <span class="border-l-2 border-line pl-2 text-fg-2">{words}</span>
            )}
          </span>
        );
      })}
      {maySay && !open.value && (
        <Button
          kind="quiet"
          data-testid="team-signal-open"
          onClick$={() => ((open.value = true), (problem.value = ""))}
        >
          Say what you think
        </Button>
      )}
      {open.value && (
        <div class="flex w-full flex-col gap-3">
          <Pick
            label="What do you think of it?"
            value={says.value}
            choices={choices}
            testid="team-signal-says"
            onPick$={(value) => {
              says.value = value;
            }}
          />
          <Field
            label="In your words (optional)"
            value={words.value}
            data-testid="team-signal-words"
            onInput$={(value) => {
              words.value = value;
            }}
          />
          <span class="text-[13px] text-fg-2">
            The team sees this beside the change. It does not sign it and it
            holds nothing up.
          </span>
          {problem.value && (
            <span class="text-sm text-fg" data-testid="team-signal-problem">
              {problem.value}
            </span>
          )}
          <StillWorking when={busy.value} />
          <div class="flex gap-2.5">
            <Button
              kind="primary"
              disabled={busy.value}
              data-testid="team-signal-say"
              onClick$={say}
            >
              Send
            </Button>
            <Button
              disabled={busy.value}
              data-testid="team-signal-cancel"
              onClick$={() => (open.value = false)}
            >
              Cancel
            </Button>
          </div>
        </div>
      )}
    </div>
  );
});
