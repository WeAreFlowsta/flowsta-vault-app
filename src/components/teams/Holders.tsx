/** Who holds a role of a team, by name and picture. */
import { component$ } from "@builder.io/qwik";
import type { Person } from "~/components/teams/BlockFields";
import { Picture } from "~/components/ui/Picture";

const MOST_NAMES = 12;

export const Holders = component$<{ role: string; people: Person[] }>(({ role, people }) => {
  const held = people.filter((one) => one.roles?.includes(role));
  if (held.length === 0) return null;
  return (
    <ul class="m-0 flex list-none flex-wrap gap-x-4 gap-y-2 p-0 pt-1" aria-label="Who holds it" data-testid="team-page-holders">
      {held.slice(0, MOST_NAMES).map((one) => (
        <li key={one.did} class="flex min-w-0 items-center gap-2 text-[15.5px] text-fg">
          <Picture id={one.did} size={26} label="" />
          <span class="min-w-0 [overflow-wrap:anywhere]">
            {one.name}
            {one.note && <span class="text-fg-2"> ({one.note})</span>}
          </span>
        </li>
      ))}
      {held.length > MOST_NAMES && <li class="flex items-center text-[15.5px] text-fg-2">and {held.length - MOST_NAMES} more</li>}
    </ul>
  );
});
