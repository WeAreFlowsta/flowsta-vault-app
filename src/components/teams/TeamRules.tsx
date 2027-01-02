import {
  $,
  component$,
  Slot,
  useSignal,
  useVisibleTask$,
  type QRL,
} from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { DateField } from "~/components/ui/DateField";
import { utcToday } from "~/lib/calendar";
import { Field } from "~/components/ui/Field";
import { Pick } from "~/components/teams/Pick";
import { TeamWords } from "~/components/teams/TeamWords";
import type { NamedPerson, RoleAbout, TeamWordsPart } from "~/lib/team-words";
import {
  heldUntilDay,
  holdersOf,
  besideLabel,
  MORE_POWERS,
  newRole,
  POWERS,
  roleEdit,
  whoAnswer,
  MAX_RULE_STEPS,
  ruleGroups,
  ruleLabel,
  secretChangeChoices,
  secretYesChoices,
  ruleSteps,
  shownAnswer,
  noticeAnswer,
  tieAnswer,
  teamEndsAnswer,
  leaveNoticeAnswer,
  shownKind,
  restAnswer,
  restKind,
  takeoverAnswer,
  takeoverKind,
  withStep,
  type RuleAnswer as Answer,
  type RuleFact,
  type RuleStep,
  roleSays,
} from "~/lib/teams";

interface Sentence {
  id: string;
  says: string;
}

interface Rules {
  sentences: Sentence[];
  /** The few rules shown first, each in a few words. */
  facts: RuleFact[];
  i_may_change: boolean;
  version: string;
  answers: Record<string, Answer>;
  ask_who_takes_over: boolean;
  /** The team's roles, for a step to be of. */
  roles: string[];
  /** The words its people wrote, and what each role is there for. */
  words?: TeamWordsPart[];
  about?: RoleAbout[];
  named?: NamedPerson[];
  /** The agreement holds something that is not shown here. */
  holds_more?: boolean;
  /** Those of them that can be taken away. */
  free_roles?: string[];
  /** For each count that can become steps: the role its first step would be of. */
  step_starts: Record<string, string>;
}

interface RuleChange {
  id: string;
  before: string | null;
  now: string | null;
  /** For something in a change that comes later: what brings it. */
  comes?: string;
}

/** What brings a change that comes later, before what it says. Not where that is the sentence itself. */
const brings = (change: RuleChange) =>
  change.comes && change.comes !== (change.now ?? change.before)
    ? `${change.comes} `
    : "";

const HOW_MANY: [string, string][] = [
  ["1", "Any one of them"],
  ["more_than_half", "More than half"],
  ["two_thirds", "Two thirds"],
  ["three_quarters", "Three quarters"],
  ["all", "All of them"],
];

/** One answer as it is sent: with the day it holds until, where one is given. */
const edit = (rule: string, value: Answer, until: string) =>
  until && timed(rule) ? { rule, value, until } : { rule, value };

/** The rules that can be changed until a day and then go back. */
const timed = (rule: string) =>
  rule.startsWith("needed.") || rule === "objection";

/** The label of each length that is a number of days. */
const LENGTH_DAYS: Record<string, string> = {
  "lengths.join_link_days": "Days a link to join works (90 at most)",
  "lengths.join_ask_days": "Days an ask to join waits (90 at most)",
  "lengths.ai_days": "Days each renewal gives an AI",
  "lengths.remind_days": "Days before, to be reminded (90 at most)",
};

/** The choices of a rule that is one word. */
const WORDS: Record<string, { label: string; choices: [string, string][] }> = {
  "keeping.added": {
    label: "What someone added, when they go",
    choices: [
      ["team_keeps_and_copy", "Stays with the team, and they keep a copy"],
      ["team_keeps", "Stays with the team"],
    ],
  },
  "keeping.received": {
    label: "What they had already received",
    choices: [
      ["keep", "They keep it"],
      ["no_rights", "They have no rights to it"],
    ],
  },
  "keeping.when_ended": {
    label: "If the team ends",
    choices: [
      ["keep", "Everyone keeps what they have"],
      ["no_rights", "Nobody has rights to what they hold"],
    ],
  },
};

/**
 * How a team works, as sentences made from its rules. Whoever may change
 * the agreement has Change beside each sentence that can be changed from
 * here: one answer, what it would say, then their signature. What the
 * page puts inside is shown only where no sentence can be changed here.
 */
export const TeamRules = component$<{
  team: string;
  /** The people in the team who can be named to take over, with their names. */
  people: { did: string; name: string }[];
  /** The reader, who can be named to settle a tie as anyone in the team can. */
  me: { did: string; name: string };
  /** How many changes the team's history holds: the rules are read again with each. */
  number: number;
  onDone$: QRL<(inForce: boolean) => void>;
}>(({ team, people, me, number, onDone$ }) => {
  const rules = useSignal<Rules | null>(null);
  const open = useSignal<string | null>(null);
  const answer = useSignal<Answer | null>(null);
  const kind = useSignal("nobody_yet");
  const who = useSignal("");
  const days = useSignal("30");
  const holds = useSignal("7");
  const words = useSignal("");
  // How many hold a role: at least, at most. Empty for no number.
  const least = useSignal("");
  const most = useSignal("");
  const until = useSignal("");
  // A role's name and what it can do, as they are being changed.
  const called = useSignal("");
  const may = useSignal<string[]>([]);
  const allPowers = useSignal(false);
  const steps = useSignal<RuleStep[]>([]);
  const preview = useSignal<RuleChange[] | null>(null);
  const problem = useSignal<string | null>(null);
  const more = useSignal(false);
  const busy = useSignal(false);
  const asked = useSignal(0);
  // The agreement changed under a rule that was being changed.
  const moved = useSignal(false);

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ track }) => {
    track(() => number);
    // A development build can show an example team: /style/team/
    if (import.meta.env.DEV && location.pathname.startsWith("/style/")) {
      rules.value = (await import("~/lib/team-sample")).SAMPLE_RULES as unknown as Rules;
      return;
    }
    const read = await invoke<Rules>("team_rules", { team }).catch(() => null);
    // What someone else did in the team leaves a rule being changed open. A
    // new version of the agreement closes it, and says so.
    if (open.value && !busy.value && read && read.version !== rules.value?.version) {
      asked.value++;
      open.value = null;
      moved.value = true;
    }
    rules.value = read;
  });

  const look = $(async (next: Answer | null) => {
    answer.value = next;
    [preview.value, problem.value] = [null, null];
    if (next === null || !rules.value || !open.value) return;
    const mine = ++asked.value;
    try {
      const changed = await invoke<RuleChange[]>("team_rule_preview", {
        team,
        version: rules.value.version,
        edits: [edit(open.value, next, until.value)],
      });
      if (mine === asked.value) preview.value = changed;
    } catch (e) {
      if (mine !== asked.value) return;
      const why = String(e);
      problem.value = why === "Nothing is changed yet." ? null : why;
    }
  });

  const start = $((id: string) => {
    const stands = rules.value?.answers[id];
    open.value = id;
    moved.value = false;
    asked.value++;
    until.value = "";
    steps.value = ruleSteps(stands);
    [answer.value, preview.value, problem.value] = [null, null, null];
    // A rule that holds until a day has one change here: to keep it.
    if (id.startsWith("ends.")) return look("keep");
    if (id === "cannot_act") {
      kind.value = takeoverKind(stands);
      who.value =
        stands && typeof stands === "object" && "named" in stands
          ? stands.named
          : (people[0]?.did ?? "");
      days.value =
        stands && typeof stands === "object" && "after_days" in stands
          ? String(stands.after_days)
          : "30";
    } else if (id === "join") {
      kind.value = typeof stands === "string" ? stands : "invite";
    } else if (id === "nobody_left") {
      kind.value = restKind(stands);
      days.value =
        stands && typeof stands === "object" && "after_days" in stands
          ? String(stands.after_days)
          : "30";
    } else if (id === "leave_notice") {
      const asked = stands && typeof stands === "object" && "roles" in stands ? stands : null;
      kind.value = !asked ? "none" : asked.roles.length > 0 ? "role" : "everyone";
      who.value = asked?.roles[0] ?? rules.value?.roles[0] ?? "";
      days.value = asked ? String(asked.days) : "30";
    } else if (id === "team_ends") {
      const ends = stands && typeof stands === "object" && "below" in stands ? stands : null;
      kind.value = !ends ? "none" : ends.on && ends.below ? "both" : ends.on ? "day" : "people";
      words.value = ends?.on ?? "";
      least.value = ends?.below ? String(ends.below) : "3";
      days.value = ends?.after_days ? String(ends.after_days) : "30";
    } else if (id === "tie_breaker") {
      const named = stands && typeof stands === "object" && "who" in stands ? stands : null;
      kind.value = named ? "named" : "none";
      who.value = named ? named.who : (people[0]?.did ?? me.did);
      days.value = named ? String(named.after_days) : "7";
    } else if (id === "removal_notice") {
      kind.value = typeof stands === "number" ? "days" : "none";
      days.value = typeof stands === "number" ? String(stands) : "7";
    } else if (id === "objection") {
      const set = stands && typeof stands === "object" ? stands : null;
      kind.value = shownKind(stands);
      days.value = set && "notice_days" in set ? String(set.notice_days) : "2";
      holds.value = set && "holds_days" in set ? String(set.holds_days) : "7";
    } else if (id.startsWith("lengths.")) {
      days.value = typeof stands === "number" ? String(stands) : "";
    } else if (id === "keeping.keep_days") {
      days.value = typeof stands === "number" ? String(stands) : "";
    } else if (id === "title" || id === "is") {
      words.value = typeof stands === "string" ? stands : "";
    } else if (id === "who_can_be") {
      const said = stands && typeof stands === "object" && "says" in stands ? stands : null;
      words.value = said?.says ?? "";
      days.value = said?.again_every_months ? String(said.again_every_months) : "";
    } else if (id === "roles.add") {
      called.value = "";
      may.value = ["read", "contribute"];
      allPowers.value = false;
    } else if (id.startsWith("role.")) {
      const can = rules.value?.answers[`may.${id.slice(5)}`];
      called.value = ruleLabel(id);
      may.value = Array.isArray(can) ? can : [];
      allPowers.value = MORE_POWERS.some(([power]) => may.value.includes(power));
      words.value = heldUntilDay(stands);
      [least.value, most.value] = holdersOf(rules.value?.answers[`holders.${id.slice(5)}`]);
    }
  });

  const sign = $(async () => {
    if (busy.value || !rules.value || !open.value || answer.value === null)
      return;
    busy.value = true;
    try {
      const inForce = await invoke<boolean>("team_rule_change", {
        team,
        version: rules.value.version,
        edits: [edit(open.value, answer.value, until.value)],
      });
      busy.value = false;
      open.value = null;
      await onDone$(inForce);
      rules.value = await invoke<Rules>("team_rules", { team }).catch(
        () => rules.value,
      );
      return;
    } catch (e) {
      problem.value = String(e);
    }
    busy.value = false;
  });

  const all = rules.value;
  if (!all) return null;
  // First the few rules in a few words; and, while it waits to be asked,
  // who takes over.
  const top = all.facts.map((fact) => fact.id);
  if (all.ask_who_takes_over) top.push("cannot_act");
  const first = top
    .map((id) => all.sentences.find((s) => s.id === id))
    .filter((s): s is Sentence => !!s);
  const rest = all.sentences.filter((s) => !top.includes(s.id));

  const row = (sentence: Sentence) => {
    const fact = all.facts.find((one) => one.id === sentence.id);
    const stands = all.answers[sentence.id];
    const editing = open.value === sentence.id;
    const asks = sentence.id === "cannot_act" && all.ask_who_takes_over;
    const picked = answer.value;
    // Who the answer being looked at names, never who the field shows.
    const chosen =
      picked && typeof picked === "object" && "named" in picked
        ? picked.named
        : picked && typeof picked === "object" && "who" in picked
          ? picked.who
          : null;
    const gone = (preview.value ?? []).filter((change) => !change.now);
    return (
      <div
        key={sentence.id}
        class="v-row relative flex flex-col gap-2.5 px-3.5 py-[13px]"
        data-testid={`team-rule-${sentence.id}`}
      >
        <div class="flex items-center justify-between gap-3">
          {fact ? (
            <span class="flex min-w-0 flex-1 flex-col gap-0.5 min-[900px]:flex-row min-[900px]:items-baseline min-[900px]:gap-4">
              <span class="text-[14.5px] text-fg-2 min-[900px]:w-[230px] min-[900px]:shrink-0 min-[900px]:text-[15.5px]">{fact.label}</span>
              <span class="text-[16.5px] font-semibold text-fg [overflow-wrap:anywhere]">{fact.short}</span>
            </span>
          ) : ruleLabel(sentence.id) ? (
            <span class="flex min-w-0 flex-1 flex-col gap-0.5 min-[900px]:flex-row min-[900px]:items-baseline min-[900px]:gap-4">
              <span class="text-[14.5px] text-fg-2 min-[900px]:w-[230px] min-[900px]:shrink-0 min-[900px]:text-[15.5px]">{ruleLabel(sentence.id)}</span>
              <span class="text-[15.5px] text-fg [overflow-wrap:anywhere]">{besideLabel(sentence)}</span>
            </span>
          ) : (
            <span class="text-[15.5px] text-fg [overflow-wrap:anywhere]">{sentence.says}</span>
          )}
          {stands !== undefined && !editing && sentence.id !== "another_look" && (
            <Button
              kind="quiet"
              disabled={busy.value}
              data-testid={`team-rule-change-${sentence.id}`}
              onClick$={() => start(sentence.id)}
            >
              {asks
                ? "Choose who"
                : sentence.id.startsWith("ends.")
                  ? "Keep it"
                  : "Change"}
            </Button>
          )}
        </div>
        {editing && (
          <div class="flex flex-col gap-2.5 rounded-2xl border border-line p-4">
            {sentence.id.startsWith("needed.") && steps.value.length > 0 && (
              <div class="flex flex-col gap-2.5" data-testid="team-rule-steps">
                <span class="text-[13px] font-bold text-fg-2">
                  How many it takes
                </span>
                {steps.value.map((step, index) => (
                  <div
                    key={step.of}
                    class="flex flex-wrap items-end gap-2.5"
                    data-testid={`team-rule-step-${index}`}
                  >
                    <div class="min-w-40 flex-1">
                      <Pick
                        label="How many"
                        value={String(step.needed)}
                        choices={
                          HOW_MANY.some(([key]) => key === String(step.needed))
                            ? HOW_MANY
                            : [
                                [String(step.needed), `${step.needed} of them`],
                                ...HOW_MANY,
                              ]
                        }
                        testid={`team-rule-step-many-${index}`}
                        onPick$={(value) => {
                          steps.value = steps.value.map((one, at) =>
                            at === index
                              ? {
                                  ...one,
                                  needed: /^\d+$/.test(value)
                                    ? Number(value)
                                    : value,
                                }
                              : one,
                          );
                          return look({ steps: steps.value });
                        }}
                      />
                    </div>
                    <div class="min-w-40 flex-1">
                      <Pick
                        label="Of the role"
                        value={step.of}
                        choices={all.roles
                          .filter(
                            (role) =>
                              role === step.of ||
                              !steps.value.some((one) => one.of === role),
                          )
                          .map((role) => [role, roleSays(role)])}
                        testid={`team-rule-step-role-${index}`}
                        onPick$={(value) => {
                          steps.value = steps.value.map((one, at) =>
                            at === index ? { ...one, of: value } : one,
                          );
                          return look({ steps: steps.value });
                        }}
                      />
                    </div>
                    {steps.value.length > 1 && (
                      <Button
                        kind="quiet"
                        data-testid={`team-rule-step-remove-${index}`}
                        onClick$={() => {
                          steps.value = steps.value.filter(
                            (_, at) => at !== index,
                          );
                          return look({ steps: steps.value });
                        }}
                      >
                        Remove
                      </Button>
                    )}
                  </div>
                ))}
              </div>
            )}
            {sentence.id.startsWith("needed.") &&
              (steps.value.length > 0 || all.step_starts[sentence.id]) &&
              steps.value.length < MAX_RULE_STEPS &&
              all.roles.length > Math.max(steps.value.length, 1) && (
                <div>
                  <Button
                    kind="quiet"
                    data-testid="team-rule-step-add"
                    onClick$={() => {
                      const more = withStep(
                        steps.value,
                        all.roles,
                        all.step_starts[sentence.id],
                        answer.value ?? stands,
                      );
                      if (more.length === steps.value.length) return;
                      steps.value = more;
                      until.value = "";
                      return look({ steps: more });
                    }}
                  >
                    Add a step
                  </Button>
                </div>
              )}
            {sentence.id.startsWith("needed.") && steps.value.length === 0 && (
              <Pick
                label="How many it takes"
                value={String(stands)}
                choices={
                  HOW_MANY.some(([key]) => key === String(stands))
                    ? HOW_MANY
                    : [[String(stands), `${stands} of them`], ...HOW_MANY]
                }
                testid="team-rule-pick"
                onPick$={(value) =>
                  look(/^\d+$/.test(value) ? Number(value) : value)
                }
              />
            )}
            {WORDS[sentence.id] && (
              <Pick
                label={WORDS[sentence.id].label}
                value={String(stands)}
                choices={WORDS[sentence.id].choices}
                testid="team-rule-pick"
                onPick$={(value) => look(value)}
              />
            )}
            {(sentence.id === "title" || sentence.id === "is") && (
              <Field
                label={
                  sentence.id === "title"
                    ? "The team's name"
                    : "What the team calls itself (empty for nothing)"
                }
                value={words.value}
                data-testid="team-rule-words"
                onInput$={(value) => {
                  words.value = value;
                  return look(value.trim());
                }}
              />
            )}
            {sentence.id === "who_can_be" && (
              <>
                <Field
                  label="Who can be a member (empty to say nothing)"
                  help="In the team's own words, like: People who work here"
                  value={words.value}
                  data-testid="team-rule-words"
                  onInput$={(value) => {
                    words.value = value;
                    return look(whoAnswer(value, days.value));
                  }}
                />
                {words.value.trim() !== "" && (
                  <Field
                    label="Months until the team looks at it again (empty for never)"
                    value={days.value}
                    data-testid="team-rule-months"
                    onInput$={(value) => {
                      days.value = value;
                      return look(whoAnswer(words.value, value));
                    }}
                  />
                )}
              </>
            )}
            {(sentence.id.startsWith("role.") || sentence.id === "roles.add") && (
              <>
                <Field
                  label="What the role is called"
                  value={called.value}
                  data-testid="team-rule-role-name"
                  onInput$={(value) => {
                    called.value = value;
                    return look(sentence.id === "roles.add" ? newRole(value, may.value) : roleEdit(sentence.id.slice(5), words.value, least.value, most.value, value, may.value));
                  }}
                />
                <fieldset class="m-0 flex flex-col gap-2 border-0 p-0" data-testid="team-rule-powers">
                  <legend class="mb-2 p-0 text-[15px] font-semibold text-fg">What it can do</legend>
                  {[...POWERS, ...(allPowers.value ? MORE_POWERS : [])].map(([power, label]) => (
                    <label key={power} class="flex min-h-8 cursor-pointer items-center gap-2.5 text-[15.5px] text-fg">
                      <input
                        type="checkbox"
                        class="v-focus h-[18px] w-[18px]"
                        checked={may.value.includes(power)}
                        data-testid={`team-rule-power-${power}`}
                        onChange$={(_, el) => {
                          may.value = el.checked ? [...may.value, power] : may.value.filter((one) => one !== power);
                          return look(sentence.id === "roles.add" ? newRole(called.value, may.value) : roleEdit(sentence.id.slice(5), words.value, least.value, most.value, called.value, may.value));
                        }}
                      />
                      {label}
                    </label>
                  ))}
                  {!allPowers.value && (
                    <button type="button" class="v-focus inline-flex min-h-9 cursor-pointer items-center self-start rounded-xl text-[15px] font-semibold text-link" data-testid="team-rule-powers-more" onClick$={() => (allPowers.value = true)}>
                      More it can do
                    </button>
                  )}
                </fieldset>
              </>
            )}
            {sentence.id.startsWith("role.") && (
              <>
                <DateField
                  label="The last day this role is held (UTC)"
                  value={words.value}
                  first={utcToday()}
                  data-testid="team-rule-until"
                  onPick$={(value) => {
                    words.value = value;
                    return look(roleEdit(sentence.id.slice(5), value, least.value, most.value, called.value, may.value));
                  }}
                />
                {words.value !== "" && (
                  <Button
                    kind="quiet"
                    data-testid="team-rule-no-end"
                    onClick$={() => {
                      words.value = "";
                      return look(roleEdit(sentence.id.slice(5), "", least.value, most.value, called.value, may.value));
                    }}
                  >
                    No end date
                  </Button>
                )}
                <div class="flex flex-wrap gap-3">
                  <Field
                    label="The team needs at least (empty for no number)"
                    value={least.value}
                    data-testid="team-rule-least"
                    onInput$={(value) => {
                      least.value = value;
                      return look(roleEdit(sentence.id.slice(5), words.value, value, most.value, called.value, may.value));
                    }}
                  />
                  <Field
                    label="It has room for (empty for no limit)"
                    value={most.value}
                    data-testid="team-rule-most"
                    onInput$={(value) => {
                      most.value = value;
                      return look(roleEdit(sentence.id.slice(5), words.value, least.value, value, called.value, may.value));
                    }}
                  />
                </div>
                {all.free_roles?.includes(sentence.id.slice(5)) && (
                  <div>
                    <Button kind="quiet" data-testid="team-rule-role-gone" onClick$={() => look("take_away")}>
                      Take this role away
                    </Button>
                  </div>
                )}
              </>
            )}
            {sentence.id === "keeping.keep_days" && (
              <Field
                label="Days the team's data is kept (empty for no limit)"
                value={days.value}
                data-testid="team-rule-days"
                onInput$={(value) => {
                  days.value = value;
                  const count = Number(value);
                  return look(
                    value.trim() === ""
                      ? "no_limit"
                      : Number.isInteger(count) && count > 0
                        ? count
                        : null,
                  );
                }}
              />
            )}
            {sentence.id === "lengths.secret_yes_minutes" && (
              <Pick
                label="How often a person is asked for the same command"
                value={days.value}
                choices={secretYesChoices(Number(stands))}
                testid="team-rule-pick"
                onPick$={(value) => {
                  days.value = value;
                  return look(Number(value));
                }}
              />
            )}
            {sentence.id === "lengths.secret_change_months" && (
              <Pick
                label="When someone is reminded to change a secret"
                value={days.value}
                choices={secretChangeChoices(Number(stands))}
                testid="team-rule-pick"
                onPick$={(value) => {
                  days.value = value;
                  return look(Number(value));
                }}
              />
            )}
            {LENGTH_DAYS[sentence.id] && (
              <Field
                label={LENGTH_DAYS[sentence.id]}
                value={days.value}
                data-testid="team-rule-days"
                onInput$={(value) => {
                  days.value = value;
                  return look(/^\d{1,4}$/.test(value.trim()) ? Number(value) : null);
                }}
              />
            )}
            {sentence.id === "leave_notice" && (
              <>
                <Pick
                  label="Do people give notice before leaving?"
                  value={kind.value}
                  choices={[
                    ["none", "No, anyone leaves whenever they choose"],
                    ["role", "Yes, people who hold a certain role"],
                    ["everyone", "Yes, every person"],
                  ]}
                  testid="team-rule-pick"
                  onPick$={(value) => {
                    kind.value = value;
                    return look(leaveNoticeAnswer(value, who.value, days.value));
                  }}
                />
                {kind.value === "role" && (
                  <Pick
                    label="Which role"
                    value={who.value}
                    choices={all.roles.map((role) => [role, roleSays(role)])}
                    testid="team-rule-role"
                    onPick$={(value) => {
                      who.value = value;
                      return look(leaveNoticeAnswer(kind.value, value, days.value));
                    }}
                  />
                )}
                {kind.value !== "none" && (
                  <Field
                    label="Days of notice"
                    value={days.value}
                    data-testid="team-rule-days"
                    onInput$={(value) => {
                      days.value = value;
                      return look(leaveNoticeAnswer(kind.value, who.value, value));
                    }}
                  />
                )}
              </>
            )}
            {sentence.id === "team_ends" && (
              <>
                <Pick
                  label="Does the team end by itself?"
                  value={kind.value}
                  choices={[
                    ["none", "No, it goes on until the people who can end it do"],
                    ["day", "Yes, after a last day"],
                    ["people", "Yes, when it has too few people"],
                    ["both", "Yes, whichever of the two comes first"],
                  ]}
                  testid="team-rule-pick"
                  onPick$={(value) => {
                    kind.value = value;
                    return look(teamEndsAnswer(value, words.value, least.value, days.value));
                  }}
                />
                {(kind.value === "day" || kind.value === "both") && (
                  <DateField
                    label="The team's last day (UTC)"
                    value={words.value}
                    first={utcToday()}
                    data-testid="team-rule-until"
                    onPick$={(value) => {
                      words.value = value;
                      return look(teamEndsAnswer(kind.value, value, least.value, days.value));
                    }}
                  />
                )}
                {(kind.value === "people" || kind.value === "both") && (
                  <>
                    <Field
                      label="It ends with fewer people than"
                      value={least.value}
                      data-testid="team-rule-people"
                      onInput$={(value) => {
                        least.value = value;
                        return look(teamEndsAnswer(kind.value, words.value, value, days.value));
                      }}
                    />
                    <Field
                      label="After this many days like that"
                      value={days.value}
                      data-testid="team-rule-days"
                      onInput$={(value) => {
                        days.value = value;
                        return look(teamEndsAnswer(kind.value, words.value, least.value, value));
                      }}
                    />
                  </>
                )}
              </>
            )}
            {sentence.id === "tie_breaker" && (
              <>
                <Pick
                  label="Does someone settle a tie?"
                  value={kind.value}
                  choices={[
                    ["none", "No, a change that exactly half signed is not made"],
                    ["named", "Yes, someone in the team"],
                  ]}
                  testid="team-rule-pick"
                  onPick$={(value) => {
                    kind.value = value;
                    return look(tieAnswer(value, who.value, days.value));
                  }}
                />
                {kind.value === "named" && (
                  <>
                    <Pick
                      label="Who"
                      value={who.value}
                      choices={[...people, me].map((person) => [person.did, person.name])}
                      testid="team-rule-who"
                      onPick$={(value) => {
                        who.value = value;
                        return look(tieAnswer(kind.value, value, days.value));
                      }}
                    />
                    <Field
                      label="Days the team sees it first"
                      value={days.value}
                      data-testid="team-rule-days"
                      onInput$={(value) => {
                        days.value = value;
                        return look(tieAnswer(kind.value, who.value, value));
                      }}
                    />
                  </>
                )}
              </>
            )}
            {sentence.id === "removal_notice" && (
              <>
                <Pick
                  label="Is removing a person shown to the team first?"
                  value={kind.value}
                  choices={[
                    ["none", "No, they are removed as soon as enough have signed"],
                    ["days", "Yes, with the reason, and they can answer"],
                  ]}
                  testid="team-rule-pick"
                  onPick$={(value) => {
                    kind.value = value;
                    return look(noticeAnswer(value, days.value));
                  }}
                />
                {kind.value === "days" && (
                  <Field
                    label="Days it is shown for"
                    value={days.value}
                    data-testid="team-rule-days"
                    onInput$={(value) => {
                      days.value = value;
                      return look(noticeAnswer(kind.value, value));
                    }}
                  />
                )}
              </>
            )}
            {sentence.id === "objection" && (
              <>
                <Pick
                  label="Is a change shown to the team before it is made?"
                  value={kind.value}
                  choices={[
                    ["said", "No, it is made as soon as enough have signed"],
                    ["holds", "Yes, and an objection makes it wait longer"],
                    ["stops", "Yes, and it is not made while someone objects"],
                  ]}
                  testid="team-rule-pick"
                  onPick$={(value) => {
                    kind.value = value;
                    return look(shownAnswer(value, days.value, holds.value));
                  }}
                />
                {kind.value !== "said" && (
                  <Field
                    label="Days it is shown for"
                    value={days.value}
                    data-testid="team-rule-days"
                    onInput$={(value) => {
                      days.value = value;
                      return look(shownAnswer(kind.value, value, holds.value));
                    }}
                  />
                )}
                {kind.value === "holds" && (
                  <Field
                    label="Days it waits when someone objects"
                    value={holds.value}
                    data-testid="team-rule-holds"
                    onInput$={(value) => {
                      holds.value = value;
                      return look(shownAnswer(kind.value, days.value, value));
                    }}
                  />
                )}
                {kind.value === "stops" && (
                  <span class="text-[13px] text-fg-2">
                    The way past an objection is the team's own: it is
                    withdrawn, or the person is removed by those who remove
                    people, which no objection slows.
                  </span>
                )}
              </>
            )}
            {sentence.id === "cannot_act" && (
              <>
                <Pick
                  label="Who takes over"
                  value={kind.value}
                  choices={[
                    ["named", "Someone in the team"],
                    ["the_others", "The others who run it"],
                    ["nobody_yet", "Nobody yet"],
                  ]}
                  testid="team-rule-pick"
                  onPick$={(value) => {
                    kind.value = value;
                    return look(takeoverAnswer(value, who.value, days.value));
                  }}
                />
                {kind.value === "named" && (
                  <Pick
                    label="Who"
                    value={who.value}
                    choices={people.map((person) => [person.did, person.name])}
                    testid="team-rule-who"
                    onPick$={(value) => {
                      who.value = value;
                      return look(
                        takeoverAnswer(kind.value, value, days.value),
                      );
                    }}
                  />
                )}
                {kind.value !== "nobody_yet" && (
                  <Field
                    label="After how many days"
                    value={days.value}
                    data-testid="team-rule-days"
                    onInput$={(value) => {
                      days.value = value;
                      return look(takeoverAnswer(kind.value, who.value, value));
                    }}
                  />
                )}
              </>
            )}
            {sentence.id === "join" && (
              <Pick
                label="How people join"
                value={kind.value}
                choices={[
                  ["invite", "By invitation only"],
                  ["ask", "Anyone with the link asks to join"],
                  ["anyone", "Anyone with the link joins"],
                ]}
                testid="team-rule-pick"
                onPick$={(value) => {
                  kind.value = value;
                  return look(value);
                }}
              />
            )}
            {sentence.id === "nobody_left" && (
              <>
                <Pick
                  label="Who can name someone to take over"
                  value={kind.value}
                  choices={[
                    ["nobody", "Nobody"],
                    ["more_than_half", "More than half of the others"],
                    ["two_thirds", "Two thirds of the others"],
                    ["three_quarters", "Three quarters of the others"],
                    ["all", "All of the others"],
                  ]}
                  testid="team-rule-rest"
                  onPick$={(value) => {
                    kind.value = value;
                    return look(restAnswer(value, days.value));
                  }}
                />
                {kind.value !== "nobody" && (
                  <Field
                    label="After how many days (7 or more)"
                    value={days.value}
                    data-testid="team-rule-rest-days"
                    onInput$={(value) => {
                      days.value = value;
                      return look(restAnswer(kind.value, value));
                    }}
                  />
                )}
              </>
            )}
            {timed(sentence.id) && answer.value !== null && steps.value.length === 0 && (
              <DateField
                label="Only until the end of a day (UTC), then as it is now. Empty for no end."
                value={until.value}
                first={utcToday()}
                data-testid="team-rule-ends"
                onPick$={(value) => {
                  until.value = value;
                  return look(answer.value);
                }}
              />
            )}
            {problem.value && (
              <Alert
                tone="warn"
                title="Not yet"
                data-testid="team-rule-problem"
              >
                {problem.value}
              </Alert>
            )}
            {preview.value && (
              <div class="flex flex-col gap-1" data-testid="team-rule-preview">
                <span class="text-[13px] font-bold text-fg-2">
                  It would say
                </span>
                {preview.value
                  .filter((change) => change.now)
                  .map((change) => (
                    <span key={change.id} class="text-sm text-fg">
                      {brings(change)}
                      {change.now}
                      {(change.id === "cannot_act" || change.id === "tie_breaker") &&
                        chosen &&
                        ` That is ${chosen === me.did ? "you" : (people.find((person) => person.did === chosen)?.name ?? "the person chosen")}.`}
                    </span>
                  ))}
                {gone.length > 0 && (
                  <span class="text-[13px] font-bold text-fg-2">
                    It would no longer say
                  </span>
                )}
                {gone.map((change) => (
                  <span key={change.id} class="text-sm text-fg">
                    {brings(change)}
                    {change.before}
                  </span>
                ))}
              </div>
            )}
            <div class="flex flex-wrap justify-end gap-2.5">
              <Button
                kind="secondary"
                disabled={busy.value}
                data-testid="team-rule-cancel"
                onClick$={() => {
                  asked.value++;
                  open.value = null;
                }}
              >
                Cancel
              </Button>
              <Button
                kind="primary"
                disabled={busy.value || !preview.value}
                data-testid="team-rule-sign"
                onClick$={sign}
              >
                Sign the change
              </Button>
            </div>
          </div>
        )}
      </div>
    );
  };

  // Everything else, asked for: deciding first, the name and the roles last.
  const shown = more.value || rest.some((sentence) => sentence.id === open.value);
  const ORDER = ["Deciding", "Leaving and ending", "AIs and apps", "What changes later", "Name", "Who does what"];
  const groups = ruleGroups(rest)
    .sort((a, b) => ORDER.indexOf(a.heading) - ORDER.indexOf(b.heading))
    .map((group) => (group.heading === "Who does what" ? { ...group, heading: "What each role can do" } : group));

  return (
    <div class="flex flex-col" data-testid="team-rules">
      {moved.value && (
        <Alert tone="info" title="The agreement changed" data-testid="team-rules-moved" class="mx-3.5 mb-2">
          It changed while you were changing a rule, so nothing was signed. This is how it stands now.
        </Alert>
      )}
      <div class="v-rows flex flex-col">{first.map(row)}</div>
      {rest.length > 0 && (
        <>
          <div class={shown ? "flex flex-col gap-3" : "hidden"}>
            {groups.map((group) => (
              <div key={group.heading} class="flex flex-col">
                <span class="mx-3.5 mt-2 text-[14px] font-semibold uppercase tracking-[0.04em] text-fg-2">
                  {group.heading}
                </span>
                <div class="v-rows flex flex-col">
                  {group.sentences.map(row)}
                  {group.heading === "What each role can do" && open.value === "roles.add" && row({ id: "roles.add", says: "" })}
                </div>
                {group.heading === "What each role can do" && open.value !== "roles.add" && Object.keys(all.answers).length > 0 && (
                  <div class="mx-3.5 mt-1">
                    <Button kind="quiet" disabled={busy.value} data-testid="team-rule-role-add" onClick$={() => start("roles.add")}>
                      Add a role
                    </Button>
                  </div>
                )}
              </div>
            ))}
          </div>
          <button
            type="button"
            class="v-focus mx-3.5 my-2 inline-flex min-h-9 cursor-pointer items-center self-start rounded-xl text-[15.5px] font-semibold text-link"
            aria-expanded={shown}
            data-testid="team-rules-more"
            onClick$={() => (more.value = !shown)}
          >
            {shown ? "Show less" : "Show everything"}
          </button>
        </>
      )}
      {(all.words?.length ?? 0) + (all.about?.length ?? 0) + (all.named?.length ?? 0) > 0 && (
        <div class="mx-3.5 my-2">
          <TeamWords
            words={all.words}
            about={all.about}
            named={all.named?.map((one) => ({ ...one, name: [me, ...people].find((person) => person.did === one.who)?.name }))}
          />
        </div>
      )}
      {all.holds_more && (
        <span class="mx-3.5 my-2 text-[14.5px] text-fg-2" data-testid="team-rules-holds-more">
          This agreement holds more than Flowsta Vault can show here.
        </span>
      )}
      {/* An agreement that holds more than is changed sentence by sentence
          keeps the way to change it that the page gives. */}
      {all.i_may_change && Object.keys(all.answers).length === 0 && <Slot />}
    </div>
  );
});
