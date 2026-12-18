import { component$ } from "@builder.io/qwik";
import { ruleGroups, type RuleFact } from "~/lib/teams";

/** A few of a team's rules, each a label and a few words. */
export const FactRows = component$<{ facts: RuleFact[] }>(({ facts }) => (
  <dl
    class="grid grid-cols-[auto_1fr] gap-x-6 gap-y-2"
    data-testid="rule-facts"
  >
    {facts.map((fact) => (
      <div key={fact.id} class="contents" data-testid={`rule-fact-${fact.id}`}>
        <dt class="text-sm text-fg-2">{fact.label}</dt>
        <dd class="text-sm font-bold text-fg">{fact.short}</dd>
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
      class="v-focus cursor-pointer rounded-xl text-sm font-bold text-link"
      data-testid="rule-sentences-more"
    >
      Everything the agreement says
    </summary>
    <div class="mt-3 flex flex-col gap-4">
      {ruleGroups(sentences).map((group) => (
        <div key={group.heading} class="flex flex-col gap-1.5">
          <span class="text-[13px] font-bold text-fg-2">{group.heading}</span>
          {group.sentences.map((sentence) => (
            <span key={sentence.id} class="text-sm text-fg">
              {sentence.says}
            </span>
          ))}
        </div>
      ))}
    </div>
  </details>
));
