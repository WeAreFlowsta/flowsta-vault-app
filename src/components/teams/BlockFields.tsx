/**
 * The fields of one block of a team's page, while it is open. Each writes
 * its answer into the page; what the page then says is read by the Vault.
 */
import { $, component$, useConstant, useSignal, type QRL } from "@builder.io/qwik";
import { Button } from "~/components/ui/Button";
import { CROSS, focusOn, Line, ROUND } from "~/components/ui/Blocks";
import { DateField } from "~/components/ui/DateField";
import { DropDown } from "~/components/ui/DropDown";
import { Field } from "~/components/ui/Field";
import { Pick } from "~/components/ui/Pick";
import { utcToday } from "~/lib/calendar";
import {
  addedBlock,
  answer,
  answerPart,
  appMay,
  count,
  daysWords,
  DECISIONS,
  decisionsLeft,
  hasMore,
  howMany,
  isApp,
  moreIsSaid,
  MUST,
  neededOf,
  powerSays,
  reads,
  roleKey,
  roleOnPage,
  rolesOn,
  saysIn,
  thingOf,
  whoChanges,
  wholeNumber,
  type Answer,
  type PageStore,
  type Placed,
} from "~/lib/team-page";
import { confirmersOf, eventTyped, heirsOf, insideOf, isEveryone, setEvent, setKind, STEP_KINDS, stepChanges, stepKind } from "~/lib/team-steps";
import { PART_NAMES, roleTitle } from "~/lib/team-words";
import { listed, MAX_RULE_STEPS, secretChangeChoices, secretYesChoices, shownKind, takeoverKind } from "~/lib/teams";

export interface Person {
  did: string;
  name: string;
  /** Whoever is at this Vault: they never take over from themselves. */
  me?: boolean;
  /** The roles they hold, as the agreement names them. */
  roles?: string[];
  /** What else is to be said beside their name: "away", "joined with the link". */
  note?: string;
}

const LABEL = "text-[15px] font-semibold text-fg";
/** Short fields side by side, as many as there is room for. */
const SIDE_BY_SIDE = "grid grid-cols-[repeat(auto-fit,minmax(190px,1fr))] items-end gap-3";

/** A text of more than one line. It keeps what is typed while the page answers. */
const TextBox = component$<{ label: string; value: string; placeholder: string; rows?: number; testid: string; onInput$: QRL<(value: string) => void> }>(({ label, value, placeholder, rows = 3, testid, onInput$ }) => {
  const first = useConstant(() => value);
  return (
    <label class="flex flex-col gap-[7px]">
      <span class={LABEL}>{label}</span>
      <textarea
        rows={rows}
        value={first}
        placeholder={placeholder}
        data-testid={testid}
        onInput$={(_, el) => onInput$(el.value)}
        class="v-focus w-full resize-y rounded-[22px] border border-control-line bg-field px-5 py-3.5 text-base leading-[1.55] text-fg placeholder:text-fg-2"
      />
    </label>
  );
});

/** A whole number. One that does not read is said here, and keeps the page from being signed. */
const NumberField = component$<{
  label: string;
  value: number | null;
  least: number;
  most: number;
  /** Empty means this. Without it, a number is needed. */
  empty?: string;
  example?: string;
  testid: string;
  onSet$: QRL<(value: number | null) => void>;
  onReads$: QRL<(wrong: string | null) => void>;
}>(({ label, value, least, most, empty, example, testid, onSet$, onReads$ }) => {
  const typed = useSignal(value === null ? "" : String(value));
  const wrong = useSignal<string | null>(null);
  return (
    <Field
      label={label}
      value={typed.value}
      placeholder={empty ?? example}
      error={wrong.value ?? undefined}
      data-testid={testid}
      onInput$={async (text) => {
        typed.value = text;
        const number = wholeNumber(text, least, most);
        const fine = number !== undefined && (number !== null || empty !== undefined);
        wrong.value = fine ? null : `A whole number, ${least} to ${most}.`;
        await onReads$(fine ? null : `${label}: a whole number, ${least} to ${most}`);
        if (fine) await onSet$(number);
      }}
    />
  );
});

/**
 * What is picked, as a list of its own. A list handed over as it stands in
 * the page is kept as that one list, and the buttons would go on showing it
 * after another has taken its place.
 */
const asPicked = (list: string[]): string[] => [...list];

/** Roles to pick from by name. */
const RolePills = component$<{ label: string; roles: { key: string; name: string }[]; picked: string[]; testid: string; onPress$: QRL<(key: string) => void> }>(({ label, roles, picked, testid, onPress$ }) => (
  <div class="flex flex-wrap gap-2" role="group" aria-label={label} data-testid={testid}>
    {roles.map((role) => {
      const on = picked.includes(role.key);
      return (
        <button
          key={role.key}
          type="button"
          aria-pressed={on}
          data-testid={`${testid}-${role.key}`}
          onClick$={() => onPress$(role.key)}
          class={`v-focus flex min-h-[46px] items-center gap-[9px] rounded-full px-[18px] text-[15px] text-fg ${on ? "font-semibold shadow-[inset_0_0_0_2px_var(--v-fg)]" : "font-medium shadow-[inset_0_0_0_1px_var(--v-control-line)]"}`}
        >
          <span class="max-w-[24ch] truncate">{role.name}</span>
          {on && <Line d="M5 12l5 5 9-10" size={18} />}
        </button>
      );
    })}
  </div>
));

interface Part {
  page: PageStore;
  block: Placed;
  people: Person[];
  testid: string;
  /** On the page of a step, a rule that is there before it: it can be another from then on, and stays that rule. */
  stays?: boolean;
  /** Opens the page of a step. */
  onInside$?: QRL<() => void>;
}

const RoleFields = component$<Part & { role: string }>(({ page, block, testid, role }) => {
  const term = block.term;
  const held = !term ? "" : "until" in term ? "until" : String(term.days);
  const lengths: [string, string][] = [
    ["", "No end"],
    ["365", "A year"],
    ["730", "2 years"],
    ["1095", "3 years"],
  ];
  if (held && held !== "until" && !lengths.some(([key]) => key === held)) lengths.push([held, daysWords(Number(held)).replace(/^a /, "A ")]);
  lengths.push(["until", "Until a day"]);
  const say = saysIn(page.blocks, role, page.is_a);
  return (
    <>
      <Field
        label="What are they called?"
        value={block.name ?? roleTitle(role)}
        placeholder="Directors"
        data-testid={`${testid}-name`}
        onInput$={(value) => {
          block.name = value;
        }}
      />
      <TextBox
        label="What are they there for?"
        value={block.about ?? ""}
        placeholder="Run the company day to day"
        rows={2}
        testid={`${testid}-about`}
        onInput$={(value) => {
          // One line: it is shown in quote marks, as one sentence.
          block.about = value.replace(/\s*\n\s*/g, " ");
        }}
      />
      <div class={SIDE_BY_SIDE}>
        <NumberField
          label="At least"
          value={block.at_least ?? null}
          least={1}
          most={500}
          empty="No limit"
          testid={`${testid}-least`}
          onSet$={(value) => {
            block.at_least = value;
          }}
          onReads$={(wrong) => reads(block, "at_least", wrong)}
        />
        <NumberField
          label="At most"
          value={block.at_most ?? null}
          least={1}
          most={500}
          empty="No limit"
          testid={`${testid}-most`}
          onSet$={(value) => {
            block.at_most = value;
          }}
          onReads$={(wrong) => reads(block, "at_most", wrong)}
        />
        <DropDown
          label="Chosen for"
          value={held}
          choices={lengths.map(([value, label]) => ({ value, label }))}
          data-testid={`${testid}-term`}
          onPick$={(value) => {
            block.term = value === "" ? null : value === "until" ? { until: "" } : { days: Number(value) };
          }}
        />
      </div>
      {term && "until" in term && (
        <DateField
          label="The last day it is held (UTC)"
          value={term.until}
          first={utcToday()}
          data-testid={`${testid}-until`}
          onPick$={(value) => {
            block.term = { until: value };
          }}
        />
      )}
      {page.mine.includes(block.key) && (
        <p class="m-0 text-[15.5px] text-fg-2" data-testid={`${testid}-mine`}>
          You are in it from the start.
        </p>
      )}
      {say.length > 0 && (
        <p class="m-0 text-[15.5px] text-fg-2" data-testid={`${testid}-say`}>
          They have a say in: {listed(say)}.
        </p>
      )}
    </>
  );
});

/** Picked where anyone in the team confirms. No role has this key. */
const ANYONE = "-";

const StepFields = component$<Part>(({ page, block, testid, onInside$ }) => {
  const step = block.step ?? {};
  const kind = stepKind(block);
  const is = STEP_KINDS.find((one) => one.kind === kind)!;
  const typed = useSignal(eventTyped(block));
  const roles = rolesOn(page.blocks);
  const by = step.by ?? [];
  const may = confirmersOf(page, block.part);
  const anyone = isEveryone(by, page.blocks) && may.length < roles.length;
  const changes = stepChanges(insideOf(page, block.part));
  const first = step.first?.role ?? heirsOf(page, block)[0];
  return (
    <>
      <DropDown
        label="What has to happen?"
        value={kind}
        choices={STEP_KINDS.map((one) => ({ value: one.kind, label: one.name }))}
        data-testid={`${testid}-kind`}
        onPick$={(value) => {
          typed.value = "";
          setKind(block, value, page.blocks);
          return focusOn(`${testid}-kind`);
        }}
      />
      {kind === "date" ? (
        <DateField
          label={is.asks}
          value={step.day ?? ""}
          first={new Date(Date.now() + 86_400_000).toISOString().slice(0, 10)}
          data-testid={`${testid}-day`}
          onPick$={(value) => {
            block.step = { ...block.step, day: value };
          }}
        />
      ) : kind === "people" ? (
        <NumberField
          key="people"
          label={is.asks}
          value={step.people || null}
          least={2}
          most={500}
          example={is.example}
          testid={`${testid}-people`}
          onSet$={(value) => {
            block.step = { ...block.step, people: value ?? 0 };
          }}
          onReads$={(wrong) => reads(block, "people", wrong)}
        />
      ) : (
        <Field
          key={kind}
          label={is.asks}
          value={typed.value}
          placeholder={is.example}
          data-testid={`${testid}-event`}
          onInput$={(value) => {
            typed.value = value;
            setEvent(block, value);
          }}
        />
      )}
      {is.confirmed && (
        <div class="flex flex-col gap-2.5">
          <span class={LABEL}>Who confirms it happened?</span>
          <DropDown
            label="How many"
            bare
            value={String(step.needed ?? 1)}
            choices={howMany(step.needed ?? 1).map(([value, label]) => ({ value, label }))}
            data-testid={`${testid}-confirm-needed`}
            onPick$={(value) => {
              block.step = { ...block.step, needed: neededOf(value) };
            }}
          />
          <RolePills
            label="Of whom"
            roles={[...roles.filter((role) => may.includes(role.key) || (!anyone && by.includes(role.key))), ...(may.length < roles.length ? [{ key: ANYONE, name: "Anyone in the team" }] : [])]}
            picked={asPicked(anyone ? [ANYONE] : by)}
            testid={`${testid}-confirm`}
            onPress$={(key) => {
              const all = rolesOn(page.blocks).map((role) => role.key);
              block.step = { ...block.step, by: key === ANYONE ? (anyone ? [] : all) : anyone ? [key] : by.includes(key) ? by.filter((one) => one !== key) : [...by, key] };
            }}
          />
        </div>
      )}
      <Pick
        label="What happens then?"
        value={step.asks ? "ask" : "now"}
        choices={[
          ["now", "The change is made"],
          ["ask", "People decide then"],
        ]}
        testid={`${testid}-then`}
        onPick$={(value) => {
          block.step = { ...block.step, asks: value === "ask" };
        }}
      />
      <div class="flex flex-col gap-2.5">
        <span class={LABEL}>What changes?</span>
        {changes.length > 0 && (
          <ul class="m-0 flex list-none flex-col p-0" data-testid={`${testid}-changes`}>
            {changes.map((one, n) => (
              <li key={n} class="flex flex-wrap justify-between gap-x-3 border-t border-inset-line py-2 text-[15.5px] first:border-t-0">
                <b class="font-semibold text-fg [overflow-wrap:anywhere]">{one.title}</b>
                <span class="text-fg-2">{one.what}</span>
              </li>
            ))}
          </ul>
        )}
        <div>
          <Button data-testid={`${testid}-inside`} onClick$={async () => void (await onInside$?.())}>
            {changes.length > 0 ? "Change it" : "Choose what changes"}
          </Button>
        </div>
      </div>
      {first && (
        <NumberField
          key={`first-${first}`}
          label={`How many must hold the role ${roleOnPage(page.blocks, first)} first?`}
          value={step.first?.at_least ?? null}
          least={1}
          most={500}
          empty="It does not wait for them"
          testid={`${testid}-first`}
          onSet$={(value) => {
            block.step = { ...block.step, first: value === null ? null : { role: first, at_least: value } };
          }}
          onReads$={(wrong) => reads(block, "first", wrong)}
        />
      )}
    </>
  );
});

const DecisionFields = component$<Part>(({ page, block, people, testid, stays }) => {
  const roles = rolesOn(page.blocks);
  const steps = block.steps ?? [];
  const several = steps.length > 1;
  const free = roles.filter((role) => !steps.some((step) => step.of.includes(role.key)));
  const thing = thingOf(page.is_a);
  return (
    <>
      {!stays && !MUST.includes(block.part) && (
        <DropDown
          label="What is decided?"
          value={block.part}
          choices={[block.part, ...decisionsLeft(page.blocks)].map((part) => ({ value: part, label: PART_NAMES[part].replace("the team", `the ${thing}`) }))}
          data-testid={`${testid}-what`}
          onPick$={(part) => {
            const fresh = addedBlock(part, page);
            if (!fresh) return;
            block.part = part;
            block.answers = fresh.answers ?? {};
            block.says = [];
            block.bad = {};
            return focusOn(`${testid}-what`);
          }}
        />
      )}
      <div class="flex flex-col gap-[7px]">
        <span class={LABEL}>Who decides?</span>
        <div class="flex flex-col gap-2.5">
          {steps.map((step, at) => (
            <div key={at} class="flex flex-col gap-2.5">
              {at > 0 && <span class="text-[15px] text-fg-2">and</span>}
              <div class={several ? "grid grid-cols-[minmax(0,1fr)_44px] items-center gap-2 min-[700px]:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_44px]" : "flex flex-col gap-2.5"} data-testid={`${testid}-step`}>
                <DropDown
                  label="How many"
                  bare
                  value={String(step.needed)}
                  choices={howMany(step.needed).map(([value, label]) => ({ value, label }))}
                  data-testid={`${testid}-needed-${at}`}
                  onPick$={(value) => count(block, steps.map((one, n) => (n === at ? { ...one, needed: neededOf(value) } : one)))}
                />
                {several ? (
                  <>
                    <DropDown
                      label="Of whom"
                      bare
                      placeholder="Whom?"
                      class="max-[699px]:row-start-2"
                      value={step.of[0] ?? ""}
                      choices={roles.filter((role) => step.of.includes(role.key) || free.some((one) => one.key === role.key)).map((role) => ({ value: role.key, label: role.name }))}
                      data-testid={`${testid}-of-${at}`}
                      onPick$={(value) => count(block, steps.map((one, n) => (n === at ? { ...one, of: [value] } : one)))}
                    />
                    <button
                      type="button"
                      title="Take this out"
                      aria-label="Take this out"
                      class={`v-focus ${ROUND} max-[699px]:col-start-2 max-[699px]:row-start-1`}
                      data-testid={`${testid}-step-out-${at}`}
                      onClick$={() => {
                        count(block, steps.filter((_, n) => n !== at));
                        return focusOn(`${testid}-needed-${Math.max(0, at - 1)}`);
                      }}
                    >
                      <Line d={CROSS} />
                    </button>
                  </>
                ) : (
                  <RolePills
                    label="Of whom"
                    roles={roles}
                    picked={asPicked(step.of)}
                    testid={`${testid}-of`}
                    onPress$={(key) => count(block, [{ ...step, of: step.of.includes(key) ? step.of.filter((one) => one !== key) : [...step.of, key] }])}
                  />
                )}
              </div>
            </div>
          ))}
        </div>
      </div>
      {/* One after another, each is one role's: several counted together stay one. Signing is counted once. */}
      {block.part !== "sign" && free.length > 0 && steps.length < MAX_RULE_STEPS && steps.every((step) => step.of.length === 1) && (
        <div>
          <Button kind="quiet" class="-ml-3" data-testid={`${testid}-step-add`} onClick$={() => count(block, [...steps, { needed: 1, of: [free[0].key] }])}>
            And someone else too
          </Button>
        </div>
      )}
      {block.part === "remove_member" && <RemovalNotice page={page} block={block} people={people} testid={testid} />}
      {block.part === "end_team" && <TeamEnds page={page} block={block} people={people} testid={testid} />}
    </>
  );
});

/** No role has this key: one is small letters, digits and underscores. */
const NOBODY = "-";

/** What an app lets people do, and who may. */
const AppFields = component$<Part>(({ page, block, testid }) => {
  const roles = rolesOn(page.blocks);
  const powers = block.powers ?? [];
  return (
    <>
      {block.part !== "app.secrets" && <p class="m-0 text-[15.5px] text-fg-2">What it lets people do, in the app's own words.</p>}
      {powers.map((one, at) => (
        <div key={one.power} class="flex flex-col gap-2.5">
          <span class={`${LABEL} [overflow-wrap:anywhere]`}>{powerSays(block, one)}</span>
          <RolePills
            label={`Who can: ${one.says}`}
            roles={[...roles, { key: NOBODY, name: "Nobody" }]}
            picked={asPicked(one.of.length > 0 ? one.of : block.bad?.[`can:${one.power}`] ? [] : [NOBODY])}
            testid={`${testid}-can-${at}`}
            onPress$={(key) => appMay(block, one.power, key === NOBODY ? [] : one.of.includes(key) ? one.of.filter((role) => role !== key) : [...one.of, key])}
          />
        </div>
      ))}
    </>
  );
});

const RemovalNotice = component$<Part>(({ block, testid }) => {
  const now = block.answers?.removal_notice;
  const days = typeof now === "number" ? now : null;
  return (
    <>
      <Pick
        label="Is it shown to everyone first?"
        value={days === null ? "none" : "days"}
        choices={[
          ["none", "No"],
          ["days", "Yes, with the reason, and they can answer"],
        ]}
        testid={`${testid}-notice`}
        onPick$={(value) => answer(block, "removal_notice", value === "days" ? 7 : "none")}
      />
      {days !== null && (
        <div class={SIDE_BY_SIDE}>
          <NumberField label="Days it is shown" value={days} least={1} most={90} testid={`${testid}-notice-shown`} onSet$={(value) => answer(block, "removal_notice", value)} onReads$={(wrong) => reads(block, "removal_notice:days", wrong)} />
        </div>
      )}
    </>
  );
});

const TeamEnds = component$<Part>(({ page, block, testid }) => {
  const now = block.answers?.team_ends;
  const ends = now && typeof now === "object" && "below" in now ? (now as { on: string | null; below: number | null; after_days: number | null }) : null;
  const kind = !ends ? "none" : ends.on !== null && ends.below !== null ? "both" : ends.on !== null ? "day" : "people";
  return (
    <>
      <Pick
        label={`Does the ${thingOf(page.is_a)} end by itself?`}
        value={kind}
        choices={[
          ["none", "No"],
          ["day", "After a last day"],
          ["people", "When it has too few people"],
          ["both", "Whichever of the two comes first"],
        ]}
        testid={`${testid}-ends`}
        onPick$={(value) => {
          const [withDay, withPeople] = [value === "day" || value === "both", value === "people" || value === "both"];
          return answer(block, "team_ends", value === "none" ? "none" : { on: withDay ? (ends?.on ?? "") : null, below: withPeople ? (ends?.below ?? 2) : null, after_days: withPeople ? (ends?.after_days ?? 30) : null });
        }}
      />
      {ends && ends.on !== null && <DateField label="Its last day (UTC)" value={ends.on} first={utcToday()} data-testid={`${testid}-ends-last`} onPick$={(value) => answerPart(block, "team_ends", { on: value })} />}
      {ends && ends.below !== null && (
        <div class={SIDE_BY_SIDE}>
          <NumberField
            label="Fewer people than"
            value={ends.below}
            least={2}
            most={500}
            testid={`${testid}-ends-fewer`}
            onSet$={(value) => {
              answerPart(block, "team_ends", { below: value });
            }}
            onReads$={(wrong) => reads(block, "team_ends:people", wrong)}
          />
          <NumberField
            label="For this many days"
            value={ends.after_days}
            least={1}
            most={365}
            testid={`${testid}-ends-days`}
            onSet$={(value) => {
              answerPart(block, "team_ends", { after_days: value });
            }}
            onReads$={(wrong) => reads(block, "team_ends:days", wrong)}
          />
        </div>
      )}
    </>
  );
});

/** A number of days that is a rule by itself. */
const Length = component$<Part & { rule: string; label: string; most: number }>(({ block, testid, rule, label, most }) => (
  <NumberField label={label} value={Number(block.answers?.[rule] ?? 0) || null} least={1} most={most} testid={`${testid}-${rule.replace("lengths.", "")}`} onSet$={(value) => answer(block, rule, value)} onReads$={(wrong) => reads(block, rule, wrong)} />
));

/** A count of its own for a smaller change, or the same as any change. */
const OwnCount = component$<Part & { rule: string; label: string }>(({ block, testid, rule, label }) => {
  const now = block.answers?.[rule] ?? null;
  const steps = !!now && typeof now === "object";
  const choices: [string, string][] = [["", "What any change takes"], ...(steps ? [["steps", "What it takes now"] as [string, string]] : []), ...howMany(steps || now === null ? 1 : (now as string | number)).map(([key, says]): [string, string] => [key, `${says} them`])];
  return <Pick label={label} value={now === null ? "" : steps ? "steps" : String(now)} choices={choices} testid={`${testid}-${rule.replace("needed.", "")}`} onPick$={(value) => (value === "steps" ? undefined : answer(block, rule, value === "" ? null : neededOf(value)))} />;
});

const More = component$<Part>(({ page, block, people, testid }) => {
  const given = { page, block, people, testid };
  switch (block.part) {
    case "join":
      return (
        <div class={SIDE_BY_SIDE}>
          <Length {...given} rule="lengths.join_link_days" label="Days a link works" most={90} />
          <Length {...given} rule="lengths.join_ask_days" label="Days an ask waits" most={90} />
        </div>
      );
    case "change_agreement":
      return (
        <>
          <OwnCount {...given} rule="needed.tighten" label="A change that only takes powers away takes" />
          <OwnCount {...given} rule="needed.name" label="Changing only the name takes" />
          <Pick
            label="Who signs a new version?"
            value={block.answers?.everyone_signs === true ? "everyone" : "deciders"}
            choices={[
              ["deciders", "Those who decide"],
              ["everyone", `Everyone in the ${thingOf(page.is_a)}`],
            ]}
            testid={`${testid}-everyone`}
            onPick$={(value) => answer(block, "everyone_signs", value === "everyone")}
          />
        </>
      );
    case "cannot_act":
      return <NobodyLeft {...given} />;
    case "pause_ais":
      return (
        <div class={SIDE_BY_SIDE}>
          <Length {...given} rule="lengths.ai_days" label="Days each renewal gives an AI" most={365} />
          <DropDown
            label="Asked before the same command with a secret"
            value={String(block.answers?.["lengths.secret_yes_minutes"] ?? 60)}
            choices={secretYesChoices(Number(block.answers?.["lengths.secret_yes_minutes"] ?? 60)).map(([value, label]) => ({ value, label }))}
            data-testid={`${testid}-secret_yes_minutes`}
            onPick$={(value) => answer(block, "lengths.secret_yes_minutes", Number(value))}
          />
          <DropDown
            label="Reminded to change a secret"
            value={String(block.answers?.["lengths.secret_change_months"] ?? 12)}
            choices={secretChangeChoices(Number(block.answers?.["lengths.secret_change_months"] ?? 12)).map(([value, label]) => ({ value, label }))}
            data-testid={`${testid}-secret_change_months`}
            onPick$={(value) => answer(block, "lengths.secret_change_months", Number(value))}
          />
        </div>
      );
    case "keeping": {
      const days = block.answers?.["keeping.keep_days"];
      const notice = noticeOf(block);
      return (
        <>
          <div class={SIDE_BY_SIDE}>
            <NumberField label="Days things are kept" value={typeof days === "number" ? days : null} least={1} most={36500} empty="No limit" testid={`${testid}-keep_days`} onSet$={(value) => answer(block, "keeping.keep_days", value ?? "no_limit")} onReads$={(wrong) => reads(block, "keeping.keep_days", wrong)} />
          </div>
          {notice && (
            <div class="flex flex-col gap-[7px]">
              <span class={LABEL}>Only these give notice</span>
              <RolePills
                label="Only these give notice"
                roles={rolesOn(page.blocks)}
                picked={asPicked(notice.roles)}
                testid={`${testid}-notice-of`}
                onPress$={(key) => answerPart(block, "leave_notice", { roles: notice.roles.includes(key) ? notice.roles.filter((one) => one !== key) : [...notice.roles, key] })}
              />
              {notice.roles.length === 0 && <small class="text-sm text-fg-2">With none picked, everyone does.</small>}
            </div>
          )}
        </>
      );
    }
    default:
      return null;
  }
});

const noticeOf = (block: Placed): { days: number; roles: string[] } | null => {
  const now = block.answers?.leave_notice;
  return now && typeof now === "object" && "days" in now ? { days: now.days, roles: now.roles } : null;
};

const NobodyLeft = component$<Part>(({ page, block, people: all, testid }) => {
  const people = all.filter((one) => !one.me || (one.did === namedIn(block)));
  const now = block.answers?.cannot_act as Answer | undefined;
  const kind = now === undefined ? "the_others" : takeoverKind(now as Parameters<typeof takeoverKind>[0]);
  const days = now && typeof now === "object" && "after_days" in now ? (now.after_days ?? 30) : 30;
  const named = namedIn(block);
  const left = block.answers?.nobody_left;
  const rest = left && typeof left === "object" && "the_rest" in left ? left : null;
  return (
    <>
      <Pick
        label="Who replaces them?"
        value={kind}
        choices={[["the_others", "The others who run it"], ...(people.length > 0 || kind === "named" ? [["named", "Someone you name"] as [string, string]] : []), ["nobody_yet", "Nobody yet"]]}
        testid={`${testid}-kind`}
        onPick$={(value) => answer(block, "cannot_act", value === "nobody_yet" ? value : value === "named" ? { named: people[0]?.did ?? named, after_days: days } : { the_others: true, after_days: days })}
      />
      {kind === "named" && <Pick label="Who" value={named} choices={people.map((one) => [one.did, one.name])} testid={`${testid}-who`} onPick$={(value) => answer(block, "cannot_act", { named: value, after_days: days })} />}
      {kind === "the_others" && (
        <>
          <Pick
            label="If nobody is left who can replace someone, who says who takes over?"
            value={rest ? String(rest.the_rest) : "nobody"}
            choices={[
              ["nobody", "Nobody"],
              ["more_than_half", `More than half of the ${thingOf(page.is_a)}`],
              ["two_thirds", "Two thirds"],
              ["three_quarters", "Three quarters"],
              ["all", "All of them"],
            ]}
            testid={`${testid}-rest`}
            onPick$={(value) => answer(block, "nobody_left", value === "nobody" ? value : { the_rest: value, after_days: rest?.after_days ?? 30 })}
          />
          {rest && (
            <div class={SIDE_BY_SIDE}>
              <NumberField
                label="Days before they can"
                value={rest.after_days}
                least={7}
                most={365}
                testid={`${testid}-rest-days`}
                onSet$={(value) => answer(block, "nobody_left", { the_rest: rest.the_rest, after_days: value ?? 30 })}
                onReads$={(wrong) => reads(block, "nobody_left:days", wrong)}
              />
            </div>
          )}
        </>
      )}
    </>
  );
});

/** Who takes over, where the page names someone. */
const namedIn = (block: Placed): string => {
  const now = block.answers?.cannot_act;
  return now && typeof now === "object" && "named" in now ? now.named : "";
};

const RuleFields = component$<Part>(({ page, block, people, testid }) => {
  const now = (rule: string) => block.answers?.[rule];
  switch (block.part) {
    case "join":
      return (
        <Pick
          label="How do people join?"
          value={String(now("join") ?? "invite")}
          choices={[
            ["invite", "By invite"],
            ["ask", "Ask with a link"],
            ["anyone", "Join with a link"],
          ]}
          testid={`${testid}-join`}
          onPick$={(value) => answer(block, "join", value)}
        />
      );
    case "who_can_be": {
      const said = now("who_can_be");
      const who = said && typeof said === "object" && "says" in said ? said : null;
      return (
        <>
          <Field
            label="Who can be a member?"
            value={who?.says ?? ""}
            placeholder="People who work here"
            data-testid={`${testid}-who`}
            onInput$={(value) => {
              block.answers = { ...block.answers, who_can_be: value.trim() ? { says: value, again_every_months: who?.again_every_months ?? null } : "none" };
            }}
          />
          {who && (
            <div class={SIDE_BY_SIDE}>
              <NumberField
                label="Months between looks"
                value={who.again_every_months}
                least={1}
                most={60}
                empty="Never"
                testid={`${testid}-months`}
                onSet$={(value) => {
                  answerPart(block, "who_can_be", { again_every_months: value });
                }}
                onReads$={(wrong) => reads(block, "who_can_be:months", wrong)}
              />
            </div>
          )}
        </>
      );
    }
    case "objection": {
      const said = now("objection");
      const days = said && typeof said === "object" && "notice_days" in said ? said : null;
      const kind = shownKind(said as Parameters<typeof shownKind>[0]);
      const holds = days && "holds_days" in days ? days.holds_days : 7;
      return (
        <>
          <Pick
            label="Is a change shown to everyone first?"
            value={kind}
            choices={[
              ["holds", "Yes, and it waits if someone objects"],
              ["stops", "Yes, and it is not made while someone objects"],
              ["said", "No"],
            ]}
            testid={`${testid}-kind`}
            onPick$={(value) => answer(block, "objection", value === "said" ? value : value === "stops" ? { notice_days: days?.notice_days ?? 2, stops: true } : { notice_days: days?.notice_days ?? 2, holds_days: Math.max(holds, days?.notice_days ?? 2) })}
          />
          {days && (
            <div class={SIDE_BY_SIDE}>
              <NumberField
                label="Days it is shown"
                value={days.notice_days}
                least={1}
                most={90}
                testid={`${testid}-days`}
                onSet$={(value) => {
                  const { "ends.objection": _, ...others } = block.answers ?? {};
                  block.answers = others;
                  answerPart(block, "objection", { notice_days: value ?? 2 });
                }}
                onReads$={(wrong) => reads(block, "objection:days", wrong)}
              />
              {"holds_days" in days && (
                <NumberField
                  label="Days it waits if someone objects"
                  value={days.holds_days}
                  least={1}
                  most={90}
                  testid={`${testid}-holds`}
                  onSet$={(value) => {
                    const { "ends.objection": _, ...others } = block.answers ?? {};
                    block.answers = others;
                    answerPart(block, "objection", { holds_days: value ?? 7 });
                  }}
                  onReads$={(wrong) => reads(block, "objection:holds", wrong)}
                />
              )}
            </div>
          )}
        </>
      );
    }
    case "another_look": {
      const said = now("another_look");
      const look = said && typeof said === "object" && "from" in said ? said : null;
      return (
        <div class={SIDE_BY_SIDE}>
          <NumberField label="One in how many people?" value={look && "one_in" in look ? (look.one_in ?? null) : null} least={2} most={100} empty="Nobody asks" testid={`${testid}-one_in`} onSet$={(value) => answer(block, "another_look", value === null ? null : { from: look?.from ?? "every_person", one_in: value })} onReads$={(wrong) => reads(block, "another_look", wrong)} />
        </div>
      );
    }
    case "cannot_act": {
      const said = now("cannot_act");
      const days = said && typeof said === "object" && "after_days" in said ? said : null;
      return days ? (
        <div class={SIDE_BY_SIDE}>
          <NumberField
            label="Days before they can be replaced"
            value={days.after_days}
            least={1}
            most={365}
            testid={`${testid}-days`}
            onSet$={(value) => {
              answerPart(block, "cannot_act", { after_days: value ?? 30 });
            }}
            onReads$={(wrong) => reads(block, "cannot_act:days", wrong)}
          />
        </div>
      ) : null;
    }
    case "tie_breaker": {
      const said = now("tie_breaker");
      const tie = said && typeof said === "object" && "who" in said ? said : null;
      return (
        <>
          <Pick label="Who settles it when exactly half have signed?" value={tie?.who ?? "none"} choices={[["none", "Nobody: the change is not made"], ...people.map((one): [string, string] => [one.did, one.name])]} testid={`${testid}-who`} onPick$={(value) => answer(block, "tie_breaker", value === "none" ? value : { who: value, after_days: tie?.after_days ?? 7 })} />
          {tie && (
            <div class={SIDE_BY_SIDE}>
              <NumberField label="Days everyone sees it first" value={tie.after_days} least={1} most={90} testid={`${testid}-days`} onSet$={(value) => answer(block, "tie_breaker", { who: tie.who, after_days: value ?? 7 })} onReads$={(wrong) => reads(block, "tie_breaker:days", wrong)} />
            </div>
          )}
        </>
      );
    }
    case "pause_ais": {
      const said = now("pause.ais");
      const roles = said && typeof said === "object" && "roles" in said ? [...said.roles].sort() : null;
      const run = whoChanges(page.blocks);
      const kind = !roles ? "every_person" : roles.join() === run.join() ? "run" : "named";
      const apps = now("pause.tools");
      const named = apps && typeof apps === "object" && "roles" in apps ? apps.roles : null;
      return (
        <>
        <Pick
          label="Who can pause an AI?"
          value={kind}
          choices={[["every_person", "Anyone"], ["run", "Those who can change the rules"], ...(kind === "named" ? [["named", listed(rolesOn(page.blocks).filter((role) => roles!.includes(role.key)).map((role) => role.name)) || "Nobody on this page"] as [string, string]] : [])]}
          testid={`${testid}-pause`}
          onPick$={(value) => (value === "named" ? undefined : answer(block, "pause.ais", value === "run" ? { roles: run } : "every_person"))}
        />
        {page.blocks.some(isApp) && (
          <Pick
            label="Who can pause an app?"
            value={named ? "named" : apps === "every_person" ? "every_person" : "run"}
            choices={[["every_person", "Anyone"], ["run", "Those who can change the rules"], ...(named ? [["named", listed(rolesOn(page.blocks).filter((role) => named.includes(role.key)).map((role) => role.name)) || "Nobody on this page"] as [string, string]] : [])]}
            testid={`${testid}-pause-apps`}
            onPick$={(value) => (value === "named" ? undefined : answer(block, "pause.tools", value === "run" ? null : "every_person"))}
          />
        )}
        </>
      );
    }
    case "remind_days":
      return (
        <div class={SIDE_BY_SIDE}>
          <Length page={page} block={block} people={people} testid={testid} rule="lengths.remind_days" label="Days before, to be reminded" most={90} />
        </div>
      );
    case "keeping": {
      const removed = now("keeping.removed");
      const notice = noticeOf(block);
      const nothing = { added: "team_keeps", received: "no_rights" };
      const other = removed && typeof removed === "object" && "added" in removed && (removed.added !== nothing.added || removed.received !== nothing.received);
      return (
        <>
          <Pick
            label="What they added"
            value={String(now("keeping.added") ?? "")}
            choices={[
              ["team_keeps_and_copy", "Stays, they keep a copy"],
              ["team_keeps", "Stays, they keep nothing"],
            ]}
            testid={`${testid}-added`}
            onPick$={(value) => answer(block, "keeping.added", value)}
          />
          <Pick
            label="What others shared with them"
            value={String(now("keeping.received") ?? "")}
            choices={[
              ["keep", "They keep it"],
              ["no_rights", "They keep none of it"],
            ]}
            testid={`${testid}-received`}
            onPick$={(value) => answer(block, "keeping.received", value)}
          />
          <Pick
            label="If they are removed instead"
            value={!removed ? "same" : other ? "other" : "nothing"}
            choices={[["same", "The same"], ["nothing", "They keep nothing"], ...(other ? [["other", "As it is now"] as [string, string]] : [])]}
            testid={`${testid}-removed`}
            onPick$={(value) => (value === "other" ? undefined : answer(block, "keeping.removed", value === "same" ? null : nothing))}
          />
          <Pick
            label={`If the ${thingOf(page.is_a)} ends`}
            value={String(now("keeping.when_ended") ?? "")}
            choices={[
              ["keep", "Everyone keeps what they have"],
              ["no_rights", "Nobody keeps any of it"],
            ]}
            testid={`${testid}-when_ended`}
            onPick$={(value) => answer(block, "keeping.when_ended", value)}
          />
          <div class={SIDE_BY_SIDE}>
            <NumberField
              label="Days of notice before leaving"
              value={notice?.days ?? null}
              least={1}
              most={90}
              empty="None"
              testid={`${testid}-notice`}
              onSet$={(value) => answer(block, "leave_notice", value === null ? "none" : { days: value, roles: notice?.roles ?? [] })}
              onReads$={(wrong) => reads(block, "leave_notice:days", wrong)}
            />
          </div>
        </>
      );
    }
    default:
      return null;
  }
});

/** The fields of a block. Give it the block's key as its own, so that another block starts afresh. */
export const BlockFields = component$<Part>(({ page, block, people, testid, stays, onInside$ }) => {
  const more = useSignal(moreIsSaid(block));
  const given = { page, block, people, testid, stays };
  const role = roleKey(block.part);
  const show = $(() => {
    more.value = true;
  });
  if (role !== null) return <RoleFields {...given} role={role} />;
  if (isApp(block)) return <AppFields {...given} />;
  if (block.step) return <StepFields {...given} onInside$={onInside$} />;
  if (block.part === "words")
    return (
      <>
        <Field
          label="Heading (optional)"
          value={block.heading ?? ""}
          data-testid={`${testid}-heading`}
          onInput$={(value) => {
            block.heading = value;
          }}
        />
        <TextBox
          label="The words"
          value={block.text ?? ""}
          placeholder="Write it as you would say it"
          rows={5}
          testid={`${testid}-text`}
          onInput$={(value) => {
            block.text = value;
          }}
        />
      </>
    );
  return (
    <>
      {DECISIONS.includes(block.part) ? <DecisionFields {...given} /> : <RuleFields {...given} />}
      {hasMore(block) &&
        (more.value ? (
          <More {...given} />
        ) : (
          <div>
            <Button kind="quiet" class="-ml-3" data-testid={`${testid}-more`} onClick$={show}>
              More
            </Button>
          </div>
        ))}
    </>
  );
});
