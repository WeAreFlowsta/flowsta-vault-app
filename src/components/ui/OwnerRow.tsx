/**
 * The row of names above a list that holds the person's things and their
 * teams': All, You, then each team, with a count where something waits.
 * A press narrows the list. With more than four teams the teams are one
 * drop-down, so the row stays one line.
 *
 * For a test: each name is `<testid>-name` with `data-value`.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { DropDown } from "~/components/ui/DropDown";
import { Picture } from "~/components/ui/Picture";
import { ALL, YOU, type Owner } from "~/lib/agreement-list";

interface OwnerRowProps {
  owners: Owner[];
  value: string;
  /** The person's own permanent ID, for the picture beside "You". */
  me: string | null;
  /** What a screen reader calls the row: "Whose agreements". */
  label: string;
  onPick$: QRL<(id: string) => void>;
  "data-testid"?: string;
}

const PILL =
  "v-focus flex min-h-[46px] flex-none items-center gap-2.5 rounded-full bg-surface text-[15.5px] text-fg shadow-[inset_0_0_0_1px_var(--v-line)] hover:bg-hover aria-pressed:font-semibold aria-pressed:shadow-[inset_0_0_0_2px_var(--v-fg)]";

export const OwnerRow = component$<OwnerRowProps>(({ owners, value, me, label, onPick$, ...rest }) => {
  const id = rest["data-testid"] ?? "owners";
  const teams = owners.filter((o) => o.id !== ALL && o.id !== YOU);
  const few = teams.length <= 4;
  const shown = few ? owners : owners.filter((o) => o.id === ALL || o.id === YOU);
  return (
    <div role="group" aria-label={label} data-testid={id} class="-mx-[3px] flex flex-wrap gap-2 p-[3px]">
      {shown.map((o) => {
        const picture = o.id === YOU ? me : o.id === ALL ? null : o.id;
        return (
          <button
            key={o.id}
            type="button"
            aria-pressed={value === o.id}
            data-testid={`${id}-name`}
            data-value={o.id}
            class={`${PILL} ${picture ? "pl-[7px] pr-[18px]" : "px-[18px]"}`}
            onClick$={() => onPick$(o.id)}
          >
            {picture && <Picture id={picture} size={34} label="" />}
            <span class="max-w-[22ch] truncate">{o.name}</span>
            {o.waiting > 0 && o.id !== ALL && (
              <span
                aria-label={`${o.waiting} waiting`}
                class="min-w-[21px] rounded-full bg-accent px-1.5 py-px text-center text-[13px] font-semibold text-on-accent"
              >
                {o.waiting}
              </span>
            )}
          </button>
        );
      })}
      {!few && (
        <DropDown
          shape="pill"
          label="Team"
          placeholder="Teams"
          value={teams.some((t) => t.id === value) ? value : ""}
          choices={teams.map((t) => ({ value: t.id, label: t.name, count: t.waiting || undefined }))}
          onPick$={onPick$}
          data-testid={`${id}-teams`}
        />
      )}
    </div>
  );
});
