/**
 * What a person declares about a file they sign: whether an AI made it,
 * its license, and how they can be asked about it. The same five answers
 * when signing one file, signing several, and changing a signature.
 * Each answer is written straight into the store it is given.
 */
import { component$ } from "@builder.io/qwik";
import { Pick } from "~/components/ui/Pick";

export interface Rights {
  aiGeneration: string;
  license: string;
  commercialLicensing: string;
  aiTraining: string;
  contactPreference: string;
}

const NONE: [string, string] = ["", "Not declared"];

export const RightsFields = component$<{ rights: Rights; testid?: string }>(
  ({ rights, testid = "rights" }) => (
    <div class="flex flex-col gap-4">
      <Pick
        label="AI Generation"
        value={rights.aiGeneration}
        testid={`${testid}-ai`}
        choices={[NONE, ["none", "No AI"], ["generated", "AI Generated"], ["assisted", "Part AI Generated"]]}
        onPick$={(value) => {
          rights.aiGeneration = value;
        }}
      />
      <Pick
        label="License"
        value={rights.license}
        testid={`${testid}-license`}
        choices={[
          NONE,
          ["all-rights-reserved", "Copyright protected"],
          ["cc0", "Public domain (CC0)"],
          ["cc-by", "Free to share with credit (CC BY)"],
          ["cc-by-sa", "Free to share with credit, same license (CC BY-SA)"],
          ["cc-by-nc", "Free for non-commercial use with credit (CC BY-NC)"],
          ["cc-by-nc-sa", "Non-commercial, credit, same license (CC BY-NC-SA)"],
          ["mit", "MIT License"],
          ["apache-2", "Apache 2.0 License"],
          ["gpl-3", "GPL 3.0 License"],
        ]}
        onPick$={(value) => {
          rights.license = value;
        }}
      />
      <Pick
        label="Commercial Licensing"
        value={rights.commercialLicensing}
        testid={`${testid}-commercial`}
        choices={[NONE, ["not_available", "Not available for licensing"], ["open_to_licensing", "Open to licensing inquiries"]]}
        onPick$={(value) => {
          rights.commercialLicensing = value;
          // Open to inquiries means people can ask.
          if (value === "open_to_licensing") rights.contactPreference = "allow_contact_requests";
        }}
      />
      <Pick
        label="AI Training"
        value={rights.aiTraining}
        testid={`${testid}-training`}
        choices={[
          NONE,
          ["not_allowed", "Do not use to train AI"],
          ["requires_license", "Get permission before training AI"],
          ["allowed_with_attribution", "Can train AI if they credit me"],
          ["allowed", "Anyone can use this to train AI"],
        ]}
        onPick$={(value) => {
          rights.aiTraining = value;
          if (value === "requires_license") rights.contactPreference = "allow_contact_requests";
        }}
      />
      <div class="flex flex-col gap-[7px]">
        <Pick
          label="Contact Preference"
          value={rights.contactPreference}
          testid={`${testid}-contact`}
          choices={[NONE, ["no_contact", "Do not contact me"], ["allow_contact_requests", "Allow contact requests"]]}
          onPick$={(value) => {
            rights.contactPreference = value;
          }}
        />
        {rights.contactPreference === "allow_contact_requests" && (
          <small class="text-sm text-fg-2">
            Your email and contact details are never shared. Messages are relayed privately through Flowsta.
          </small>
        )}
      </div>
    </div>
  ),
);
