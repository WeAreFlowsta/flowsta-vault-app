/**
 * A connected app asks, once, to see the person's teams that use it.
 */
import { component$, type QRL } from "@builder.io/qwik";
import { teamAsk } from "~/lib/asks";
import type { TeamAccessRequestInfo } from "~/lib/teams";
import { Ask } from "./Ask";

export type { TeamAccessRequestInfo };

export const TeamAccessRequest = component$<{
  request: TeamAccessRequestInfo;
  onAnswer$: QRL<(approved: boolean) => void>;
}>(({ request, onAnswer$ }) => (
  <Ask words={teamAsk(request)} ids={{ box: "team-access-dialog", no: "team-access-deny", yes: "team-access-approve" }} prove={request.prove ? request.id : null} onAnswer$={onAnswer$} />
));
