/**
 * A Flowsta page asks to change the profile stored in this Vault (the web
 * dashboard hands the write to the device that holds the account).
 */
import { component$, type QRL } from "@builder.io/qwik";
import { ToneIcon } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Inset } from "~/components/ui/Card";
import { Dialog } from "~/components/ui/Dialog";
import { Fact } from "./Row";

export interface ProfileUpdateRequestInfo {
  id: string;
  origin: string | null;
  display_name: string | null;
  picture_changed: boolean;
  picture_reset?: boolean;
}

export const ProfileUpdateRequest = component$<{
  request: ProfileUpdateRequestInfo;
  onAnswer$: QRL<(approved: boolean) => void>;
}>(({ request, onAnswer$ }) => (
  <Dialog
    data-testid="profile-update-dialog"
    title="Update Your Profile"
    from={`${request.origin || "A Flowsta page"} wants to update the profile stored in your Vault.`}
  >
    <div q:slot="mark" class="contents">
      <ToneIcon tone="info" size={32} />
    </div>
    <Inset class="flex flex-col gap-2.5">
      {request.display_name && <Fact label="New display name" value={request.display_name} />}
      {request.picture_changed && (
        <Fact label="Profile picture" value={request.picture_reset ? "back to the default" : "will be replaced"} />
      )}
    </Inset>
    <div q:slot="actions" class="contents">
      <Button data-testid="profile-update-deny" onClick$={() => onAnswer$(false)}>
        Deny
      </Button>
      <Button data-testid="profile-update-approve" kind="primary" onClick$={() => onAnswer$(true)}>
        Update
      </Button>
    </div>
  </Dialog>
));
