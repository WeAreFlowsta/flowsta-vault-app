import { component$, type QRL } from "@builder.io/qwik";
import { Button } from "~/components/ui/Button";
import { Inset } from "~/components/ui/Card";
import { Field } from "~/components/ui/Field";
import {
  MAX_WHAT,
  newStep,
  parseDay,
  type Share,
  type Step,
} from "~/lib/teams";
import { Pick } from "./Pick";

/** The steps with one of them changed. */
export function withStep(
  steps: Step[],
  index: number,
  change: Partial<Step>,
): Step[] {
  return steps.map((other, at) =>
    at === index ? { ...other, ...change } : other,
  );
}

/**
 * What changes later, as a list: each step says what brings it and what
 * holds from then on. `everyone` says whether everyone runs the team
 * before the first of them; `room` is how many more the agreement can
 * list. `testid` names the fields ("team-new-later").
 */
export const Steps = component$<{
  steps: Step[];
  everyone: boolean;
  people: number;
  room: number;
  testid: string;
  disabled?: boolean;
  onSteps$: QRL<(steps: Step[]) => void>;
}>(({ steps, everyone, people, room, testid, disabled, onSteps$ }) => {
  // Whether everyone runs the team before each step.
  const before: boolean[] = [];
  steps.reduce((runs, step) => {
    before.push(runs);
    return runs || step.run === "everyone";
  }, everyone);
  const after = before.length
    ? before[before.length - 1] || steps[steps.length - 1].run === "everyone"
    : everyone;
  return (
    <div class="flex flex-col gap-2.5" data-testid={testid}>
      <span class="text-[13px] font-bold text-fg-2">What changes later</span>
      {steps.map((step, index) => {
        const all = before[index] || step.run === "everyone";
        const those = all ? "the team" : "the owners";
        return (
          <Inset key={index} data-testid={`${testid}-step`}>
            <div class="flex flex-col gap-3">
              <Pick
                label="What brings it"
                value={step.when}
                testid={`${testid}-when`}
                choices={[
                  ["people", "The team reaches a size"],
                  ["date", "A date"],
                  ["confirmed", "The owners confirm something"],
                ]}
                onPick$={(v) =>
                  onSteps$(
                    withStep(steps, index, {
                      when: v as Step["when"],
                      date:
                        v === "date" ? parseDay(step.day, Date.now()) : null,
                      people:
                        v === "people"
                          ? (step.people ?? Math.max(people + 1, 5))
                          : null,
                      what: v === "confirmed" ? (step.what ?? "") : null,
                    }),
                  )
                }
              />
              {step.when === "date" && (
                <Field
                  label="The day, as year-month-day. It starts at 00:00 UTC."
                  value={step.day}
                  placeholder="2028-01-31"
                  onInput$={(v) =>
                    onSteps$(
                      withStep(steps, index, {
                        day: v.slice(0, 10),
                        date: parseDay(v, Date.now()),
                      }),
                    )
                  }
                  data-testid={`${testid}-date`}
                />
              )}
              {step.when === "people" && (
                <Field
                  label="How many people the team has by then"
                  value={String(step.people ?? "")}
                  placeholder="5"
                  onInput$={(v) =>
                    onSteps$(
                      withStep(steps, index, {
                        people: /^\d{1,3}$/.test(v.trim())
                          ? Number(v.trim())
                          : null,
                      }),
                    )
                  }
                  data-testid={`${testid}-people`}
                />
              )}
              {step.when === "confirmed" && (
                <Field
                  label="What they confirm, in a few words"
                  value={step.what ?? ""}
                  placeholder="the cooperative is registered"
                  onInput$={(v) =>
                    onSteps$(
                      withStep(steps, index, { what: v.slice(0, MAX_WHAT) }),
                    )
                  }
                  data-testid={`${testid}-what`}
                />
              )}
              {(!before[index] || step.run === "owners") && (
                <Pick
                  label="From then on, who runs the team"
                  value={step.run}
                  testid={`${testid}-run`}
                  choices={[
                    ["everyone", "Everyone in the team, together"],
                    ["owners", "Its owners, as before"],
                  ]}
                  onPick$={(v) =>
                    onSteps$(
                      withStep(steps, index, {
                        run: v as Step["run"],
                        // Everyone running it starts from a share of the team; owners keep theirs unless told.
                        decide: v === "everyone" ? "two_thirds" : null,
                      }),
                    )
                  }
                />
              )}
              <Pick
                label="From then on, changing the agreement takes"
                value={step.decide ?? ""}
                testid={`${testid}-decide`}
                choices={[
                  ...(all && !before[index]
                    ? []
                    : [["", "What it took before"] as [string, string]]),
                  ["more_than_half", `More than half of ${those}`],
                  ["two_thirds", `Two thirds of ${those}`],
                  ["three_quarters", `Three quarters of ${those}`],
                  ["all", all ? "Everyone" : "Every owner"],
                ]}
                onPick$={(v) =>
                  onSteps$(
                    withStep(steps, index, {
                      decide: (v || null) as "all" | Share | null,
                    }),
                  )
                }
              />
              <Pick
                label="From then on, who can remove someone"
                value={step.remove ?? ""}
                testid={`${testid}-remove`}
                choices={[
                  ["", "Whoever could before"],
                  [
                    "any_owner",
                    all ? "Any one of those who run it" : "Any owner",
                  ],
                  [
                    "every_owner",
                    all
                      ? "All of those who run it, together"
                      : "Every owner together",
                  ],
                ]}
                onPick$={(v) =>
                  onSteps$(
                    withStep(steps, index, {
                      remove: (v || null) as Step["remove"],
                    }),
                  )
                }
              />
              <div class="flex justify-end">
                <Button
                  kind="quiet"
                  disabled={disabled}
                  data-testid={`${testid}-take-out`}
                  onClick$={() =>
                    onSteps$(steps.filter((_, at) => at !== index))
                  }
                >
                  Take this out
                </Button>
              </div>
            </div>
          </Inset>
        );
      })}
      {room > 0 && (
        <div>
          <Button
            kind="secondary"
            disabled={disabled}
            data-testid={`${testid}-add`}
            onClick$={() => onSteps$([...steps, newStep(people, after)])}
          >
            {steps.length === 0
              ? "Add something that changes later"
              : "Add another"}
          </Button>
        </div>
      )}
    </div>
  );
});
