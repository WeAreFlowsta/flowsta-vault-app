/**
 * Clauses with their numbers, as the screen shows them. The numbers come
 * from the library and are never typed: a clause's number is its place in
 * the agreement.
 */
import { component$ } from "@builder.io/qwik";
import type { Section } from "~/lib/agreements";

const INDENT = { 1: "", 2: "pl-6", 3: "pl-12" } as const;

export const ClauseList = component$<{ sections: Section[] }>(
  ({ sections }) => (
    <div class="flex flex-col gap-4" data-testid="agreement-clauses">
      {sections.map((section) => (
        <div
          key={section.number}
          class="flex flex-col gap-1.5"
          data-testid="agreement-clause"
        >
          <span class="text-[15px] font-bold text-fg">
            <span class="tabular-nums">{section.number}.</span>{" "}
            {section.heading ?? ""}
          </span>
          {section.lines.map((line) => (
            <div
              key={line.reference + line.level}
              class={`flex gap-2.5 text-[15px] text-fg ${INDENT[line.level]}`}
            >
              {line.number && (
                <span class="shrink-0 tabular-nums text-fg-2">
                  {line.number}
                </span>
              )}
              <p class="min-w-0 whitespace-pre-wrap break-words">{line.text}</p>
            </div>
          ))}
        </div>
      ))}
    </div>
  ),
);
