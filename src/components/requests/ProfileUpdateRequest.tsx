/**
 * A Flowsta page asks to change the profile stored in this Vault (the web
 * dashboard hands the write to the device that holds the account).
 */
import { component$, type QRL } from "@builder.io/qwik";
import { profileAsk } from "~/lib/asks";
import { Ask } from "./Ask";
import { Shown } from "./Shown";

export interface ProfileUpdateRequestInfo {
  id: string;
  origin: string | null;
  display_name: string | null;
  picture_changed: boolean;
  picture_reset?: boolean;
  picture?: string | null;
  /** A program asked: a yes needs the Vault's password too. */
  prove?: boolean;
}

export const ProfileUpdateRequest = component$<{
  request: ProfileUpdateRequestInfo;
  onAnswer$: QRL<(approved: boolean) => void>;
}>(({ request, onAnswer$ }) => (
  <Ask words={profileAsk(request)} ids={{ box: "profile-update-dialog", no: "profile-update-deny", yes: "profile-update-approve" }} prove={request.prove ? request.id : null} onAnswer$={onAnswer$}>
    <Shown picture={request.picture} label="Your new picture" />
  </Ask>
));
