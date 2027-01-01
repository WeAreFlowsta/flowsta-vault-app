/**
 * The page of a team as a diagram: a box for each role, and what holds for
 * everyone under them. Anything in it leads to where it stands on the page.
 */
import { $, component$, useSignal, useVisibleTask$, type QRL } from "@builder.io/qwik";
import type { Person } from "~/components/teams/BlockFields";
import { Holders } from "~/components/teams/Holders";
import { diagramOf, wire, type Spot } from "~/lib/team-diagram";
import { stepTitle, thingOf, type PageStore } from "~/lib/team-page";
import { marksAt, pageAt } from "~/lib/team-steps";

const LINK = "v-focus rounded-[6px] text-left font-semibold text-fg [overflow-wrap:anywhere] hover:underline";

/** What is another than just before the step that is looked at. */
const Mark = component$<{ what?: string }>(({ what }) => (what ? <small class="ml-2 inline-block rounded-full bg-selected px-2 py-[3px] text-[12.5px] font-semibold leading-none text-fg">{what}</small> : null));

export const TeamDiagram = component$<{ page: PageStore; people?: Person[]; onGo$: QRL<(spot: Spot) => void> }>(({ page: whole, people = [], onGo$: go$ }) => {
  /** Now (0), or from one of the changes that come later on. */
  const picked = useSignal(0);
  const steps = whole.blocks.filter((block) => block.step);
  const at = Math.min(picked.value, steps.length);
  const page = pageAt(whole, at);
  const marks = marksAt(whole, at);
  // From a later one on, everything in it stands on the page in that change.
  const step = at > 0 ? { key: steps[at - 1].key, part: steps[at - 1].part } : null;
  const onGo$ = $((spot: Spot) => go$(step ?? spot));
  const net = useSignal<HTMLElement>();
  const wires = useSignal<{ line: string; arrow: string }[]>([]);
  const { rows, everyone } = diagramOf(page);

  // The lines are drawn once the boxes have their places, and again whenever those change.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track, cleanup }) => {
    track(() => JSON.stringify(diagramOf(pageAt(whole, Math.min(picked.value, steps.length))).rows.map((row) => row.map((box) => [box.role, box.up]))));
    const draw = () => {
      const all = net.value;
      if (!all) return;
      const origin = all.getBoundingClientRect();
      const boxes = [...all.querySelectorAll<HTMLElement>("[data-role-box]")];
      const at = (role: string) => boxes.find((one) => one.dataset.roleBox === role)?.getBoundingClientRect();
      wires.value = boxes.flatMap((one) => {
        const to = one.getBoundingClientRect();
        return (one.dataset.up ?? "").split(" ").filter(Boolean).flatMap((role) => {
          const from = at(role);
          const line = from && wire({ x: from.left + from.width / 2 - origin.left, bottom: from.bottom - origin.top }, { x: to.left + to.width / 2 - origin.left, top: to.top - origin.top });
          return line ? [line] : [];
        });
      });
    };
    const sizes = new ResizeObserver(draw);
    if (net.value) for (const one of [net.value, ...net.value.querySelectorAll<HTMLElement>("[data-role-box]")]) sizes.observe(one);
    draw();
    cleanup(() => sizes.disconnect());
  });

  return (
    <section aria-label={`Diagram of the ${thingOf(page.is_a)}`} class="v-card flex min-w-0 flex-col gap-[30px] rounded-3xl px-[clamp(16px,3vw,32px)] py-6" data-testid="team-diagram">
      {steps.length > 0 && (
        <div role="group" aria-label="When" class="flex flex-wrap gap-2" data-testid="team-diagram-when">
          {["Now", ...steps.map((block) => stepTitle(block.step!))].map((name, n) => (
            <button
              key={n}
              type="button"
              aria-pressed={at === n}
              data-testid={`team-diagram-when-${n}`}
              onClick$={() => {
                picked.value = n;
              }}
              class={`v-focus flex min-h-[46px] max-w-full items-center rounded-full px-[18px] py-1.5 text-left text-[15px] text-fg [overflow-wrap:anywhere] ${at === n ? "font-semibold shadow-[inset_0_0_0_2px_var(--v-fg)]" : "font-medium shadow-[inset_0_0_0_1px_var(--v-control-line)]"}`}
            >
              {name}
            </button>
          ))}
        </div>
      )}
      <div ref={net} class="relative grid gap-[46px]">
        <svg aria-hidden="true" class="pointer-events-none absolute inset-0 h-full w-full overflow-visible" fill="none" stroke="var(--v-control-line)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
          {wires.value.map((one, n) => (
            <g key={n}>
              <path d={one.line} />
              <path d={one.arrow} />
            </g>
          ))}
        </svg>
        {rows.map((row, n) => (
          <div key={n} class="relative flex flex-wrap justify-center gap-6">
            {row.map((box) => (
              <div key={box.role} data-role-box={box.role} data-up={box.up.join(" ")} data-testid="team-diagram-role" class="flex min-w-[min(260px,100%)] max-w-full flex-[0_1_340px] flex-col rounded-[20px] bg-pop px-5 py-[18px] shadow-[inset_0_0_0_1px_var(--v-control-line)]">
                <h2 class="m-0 text-[18px] font-bold leading-[1.3]">
                  <button type="button" class={`${LINK} min-h-8 !font-bold`} onClick$={() => onGo$({ key: box.key, part: box.part })}>
                    {box.title || "No name yet"}
                  </button>
                </h2>
                {box.about && <p class="m-0 text-[14.5px] leading-[1.45] text-fg-2 [overflow-wrap:anywhere]">{`\u201c${box.about}\u201d`}</p>}
                <p class="m-0 text-[14.5px] leading-[1.45] text-fg-2 [overflow-wrap:anywhere]">{box.how}</p>
                {box.says && <p class="m-0 pt-1 text-[14.5px] leading-[1.45] text-fg [overflow-wrap:anywhere]">{box.says}</p>}
                {people.length > 0 && (people.some((one) => one.roles?.includes(box.role)) ? <Holders role={box.role} people={people} /> : <p class="m-0 pt-1 text-[14.5px] text-fg-2">Nobody yet</p>)}
                {box.decides.length > 0 && (
                  <ul class="m-0 mt-2.5 flex list-none flex-col p-0" aria-label="What it decides, and may do in apps">
                    {box.decides.map((one) => (
                      <li key={one.part} class="border-t border-inset-line py-2 text-[15px]">
                        <button type="button" class={`${LINK} min-h-6`} onClick$={() => onGo$({ key: one.key, part: one.part })}>
                          {one.title}
                        </button>
                        <Mark what={marks[one.part]} />
                        <span class="block text-[14.5px] leading-[1.4] text-fg-2 [overflow-wrap:anywhere]">{one.line}</span>
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            ))}
          </div>
        ))}
      </div>
      {everyone.length > 0 && (
        <div class="flex flex-col gap-2.5">
          <h2 class="m-0 text-[16px] font-bold text-fg">For everyone</h2>
          <div class="flex flex-wrap gap-2">
            {everyone.map((one) => (
              <button key={`${one.key}-${one.part}`} type="button" class="v-focus flex min-h-10 max-w-full items-center gap-2 rounded-full bg-inset px-[15px] py-1.5 text-left text-[15px] font-medium text-fg [overflow-wrap:anywhere] hover:underline" onClick$={() => onGo$({ key: one.key, part: one.part })}>
                {one.title}
                <Mark what={one.words ? ((one.key ?? 0) < 0 ? "New" : undefined) : marks[one.part]} />
                {one.words && <small class="flex-none text-[12.5px] font-semibold text-fg-2">Words only</small>}
              </button>
            ))}
          </div>
        </div>
      )}
    </section>
  );
});
