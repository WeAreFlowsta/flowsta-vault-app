import { component$ } from "@builder.io/qwik";
import { ruleGroups, type RuleFact } from "~/lib/teams";

/** A few of a team's rules, each a label and a few words. */
export const FactRows = component$<{ facts: RuleFact[] }>(({ facts }) => (
  <dl
    class="m-0 grid grid-cols-[auto_1fr] gap-x-[22px] gap-y-[9px] max-[480px]:grid-cols-[2fr_3fr] max-[480px]:gap-x-4"
    data-testid="rule-facts"
  >
    {facts.map((fact) => (
      <div key={fact.id} class="contents" data-testid={`rule-fact-${fact.id}`}>
        <dt class="text-fg-2">{fact.label}</dt>
        <dd class="m-0 text-fg">{fact.short}</dd>
      </div>
    ))}
  </dl>
));

/** Everything a team's agreement says, in full sentences under a few headings, closed until asked for. */
export const AllSentences = component$<{
  sentences: { id: string; says: string }[];
}>(({ sentences }) => (
  <details>
    <summary
      class="v-focus cursor-pointer rounded-xl text-[15.5px] font-semibold text-link"
      data-testid="rule-sentences-more"
    >
      Everything it says
    </summary>
    <div class="mt-3 flex flex-col gap-4">
      {ruleGroups(sentences).map((group) => (
        <div key={group.heading} class="flex flex-col gap-1.5">
          <span class="text-[14px] font-semibold text-fg-2">{group.heading}</span>
          {group.sentences.map((sentence) => (
            <span key={sentence.id} class="text-[15px] text-fg">
              {sentence.says}
            </span>
          ))}
        </div>
      ))}
    </div>
  </details>
));
