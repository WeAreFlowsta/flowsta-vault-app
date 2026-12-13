import { component$, type QRL } from "@builder.io/qwik";
import { type Setup, type Share } from "~/lib/teams";
import { Pick } from "./Pick";

/**
 * The answers of a team with owners and members that are the same
 * whether the team is being started or changed. `takeover` are the
 * people who could take over from a single owner. `testid` names the
 * fields ("team-new").
 */
export const SetupRules = component$<{
  setup: Setup;
  takeover: { did: string; name: string }[];
  testid: string;
  /** The person answering is the owner: "you". */
  mine?: boolean;
  onSet$: QRL<(change: Partial<Setup>) => void>;
}>(({ setup, takeover, testid, mine, onSet$ }) => {
  const all = setup.kind === "everyone";
  const those = all ? "the team" : "the owners";
  return (
    <>
      <Pick
        label="Who can remove a member"
        value={setup.remove}
        testid={`${testid}-remove`}
        choices={
          all
            ? [
                ["any_owner", "Any one person in the team"],
                ["every_owner", "Everyone together"],
              ]
            : [
                ["any_owner", "Any owner"],
                ["every_owner", "Every owner together"],
              ]
        }
        onPick$={(v) => onSet$({ remove: v as Setup["remove"] })}
      />
      <Pick
        label="What someone takes when they leave or are removed"
        value={setup.added}
        testid={`${testid}-added`}
        choices={[
          ["team_keeps_and_copy", "A copy of what they added"],
          ["team_keeps", "Nothing: what they added is the team's"],
          ["goes_with_them", "What they added, and the team keeps none of it"],
        ]}
        onPick$={(v) => onSet$({ added: v as Setup["added"] })}
      />
      {takeover.length > 0 && setup.kind === "owner" && (
        <Pick
          label={
            mine
              ? "Who takes over if you cannot act"
              : "Who takes over if the owner cannot act"
          }
          value={
            takeover.find((person) => person.did === setup.successor)?.did ??
            takeover[0].did
          }
          testid={`${testid}-successor`}
          choices={takeover.map(
            (person) => [person.did, person.name] as [string, string],
          )}
          onPick$={(v) => onSet$({ successor: v })}
        />
      )}
      <Pick
        label={
          setup.kind === "owner"
            ? "How long before they take over"
            : "How long before the others can replace someone who cannot act"
        }
        value={String(setup.after_days)}
        testid={`${testid}-after`}
        choices={[
          ["7", "7 days"],
          ["30", "30 days"],
          ["90", "90 days"],
        ]}
        onPick$={(v) =>
          onSet$({ after_days: Number(v) as Setup["after_days"] })
        }
      />
      <Pick
        label="Who can pause an AI that is in the team"
        value={setup.pause}
        testid={`${testid}-pause`}
        choices={[
          ["every_person", "Any person in the team"],
          ["owners", all ? "Those who hold the first role" : "Its owners"],
        ]}
        onPick$={(v) => onSet$({ pause: v as Setup["pause"] })}
      />
      {!all && (
        <Pick
          label="Changing the agreement takes"
          value={setup.everyone_signs ? "everyone" : "owners"}
          testid={`${testid}-signs`}
          choices={[
            ["owners", setup.kind === "owner" ? "The owner" : "The owners"],
            ["everyone", "Everyone in the team"],
          ]}
          onPick$={(v) => onSet$({ everyone_signs: v === "everyone" })}
        />
      )}
      {setup.kind !== "owner" && (
        <Pick
          label={
            all
              ? "How many of the team have to agree to a change"
              : "How many of the owners have to agree to a change"
          }
          value={setup.decide}
          testid={`${testid}-decide`}
          choices={[
            ["all", all ? "Everyone" : "Every owner"],
            ["three_quarters", `Three quarters of ${those}`],
            ["two_thirds", `Two thirds of ${those}`],
            ["more_than_half", `More than half of ${those}`],
          ]}
          onPick$={(v) => onSet$({ decide: v as "all" | Share })}
        />
      )}
    </>
  );
});
