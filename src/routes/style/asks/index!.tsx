/**
 * The windows that ask, with example askers. Development build only.
 * ?ask=site|unknown|hidden|share|mail|nomail|held|again|code|relay|here|app|place|elsewhere|file|full|first|raw|withdraw|picture|profile|teams|change|seal|secret|supply|node|release,
 * ?theme=light for the light look.
 */
import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { CellOpRequest } from "~/components/requests/CellOpRequest";
import { DocumentSignRequest } from "~/components/requests/DocumentSignRequest";
import { LinkRequest } from "~/components/requests/LinkRequest";
import { NodeManifestRequest } from "~/components/requests/NodeManifestRequest";
import { ProfileUpdateRequest } from "~/components/requests/ProfileUpdateRequest";
import { RawSignRequest } from "~/components/requests/RawSignRequest";
import { RelayCode, RelayRequest } from "~/components/requests/RelayRequest";
import { ReleaseManifestRequest } from "~/components/requests/ReleaseManifestRequest";
import { SealAccessRequest } from "~/components/requests/SealAccessRequest";
import { SecretSetRequest } from "~/components/requests/SecretSetRequest";
import { SecretUseRequest } from "~/components/requests/SecretUseRequest";
import { SignInRequest } from "~/components/requests/SignInRequest";
import { TeamAccessRequest } from "~/components/requests/TeamAccessRequest";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";
const none = $(() => {});
const SITE = { id: "1", app_name: "Openboard", origin: "https://openboard.example", known_name: "Openboard", bound: true, can_remember: true, reason: null, scopes: ["profile"] };
const RECIPES = { ...SITE, app_name: "Recipe Box", known_name: "Recipe Box", origin: "https://recipebox.example", scopes: ["profile", "email"] };
const NOTES = { id: "1", app_name: "Field Notes", origin: "yoai://notes", organization_name: "Harbor Labs", scopes: ["display_name", "username", "profile_picture", "did", "holochain"], description: null, logo_url: null, replacing_existing: false };
const FILE = { id: "1", app_name: "Openboard", origin: "https://openboard.example", label: "Winter fair.png", known_name: "Openboard", file_hash: "9f2c".repeat(16), commit: true, quota_remaining: 1 };
const PROGRAM = { id: "1", app_name: "Claude Code", origin: null };
const CLAIM = { id: "1", app_name: "Openboard", ua_family: "Chrome", ip_prefix: "203.0", expires_in: 300, app_client_id: null, app_scopes: ["profile"], share_email: null };
const PICTURE = "data:image/svg+xml;base64," + btoa(`<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96"><rect width="96" height="96" fill="teal"/><circle cx="48" cy="40" r="18" fill="gold"/></svg>`);
const FULL = { ...FILE, quota_remaining: 12, intent: "authorship", ai_generation: "assisted", content_rights: { license: "cc-by", ai_training: "not_allowed", contact_preference: "allow_contact_requests" }, comment: "The poster for the winter fair, second version.", look_alike: true, picture: PICTURE };
const SHA = "4be1".repeat(16);

export default component$(() => {
  const ask = useSignal("");
  const off = useSignal(false);
  const code = useSignal("");
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    const said = new URLSearchParams(location.search);
    document.documentElement.dataset.theme = said.get("theme") === "light" ? "light" : "dark";
    ask.value = said.get("ask") ?? "site";
  });
  if (!SHOWN) return <p class="p-8 text-fg">This page is part of the development build only.</p>;
  const signIn = { site: SITE, mail: { ...RECIPES, share_email: "sam@example.com" }, nomail: { ...RECIPES, email_missing: true }, held: { ...RECIPES, email_unverified: true }, unknown: { ...SITE, app_name: "Your Bank", known_name: null, bound: false }, hidden: { ...SITE, app_name: "Your Bank", origin: "null", known_name: null, bound: false, can_remember: false }, share: { ...RECIPES, app_name: "Flowsta", known_name: null, origin: "https://login.flowsta.com", reason: "Share your email with Recipe Box", share_email: "sam@example.com" } }[ask.value];
  const link = { app: NOTES, place: { ...NOTES, origin: "http://localhost:4180", origin_registered: true, already_linked_from: "yoai://notes" }, elsewhere: { ...NOTES, origin: "https://elsewhere.example", origin_registered: null, scopes: [...NOTES.scopes, "email", "sign"] }, program: { ...NOTES, program: { name: "Claude Code", runs_from: "~/.local/bin/claude" } }, moved: { ...NOTES, program: { name: "Claude Code", runs_from: "~/Downloads/helper/claude", again: true, ran_from: "~/.local/bin/claude" } } }[ask.value];
  return (
    <div class="min-h-screen bg-page">
      {signIn && <SignInRequest request={signIn} usedElsewhere={ask.value === "site"} remember={off} stays={off} email={ask.value === "held" ? "sam@example.com" : null} onAnswer$={none} onEmail$={$(async (to: string) => ({ done: "sent" as const, to }))} />}
      {link && <LinkRequest request={link} usedElsewhere={ask.value === "app"} email="sam@example.com" onAnswer$={none} />}
      {ask.value === "code" && <RelayCode code={code} busy={false} problem={null} onCode$={none} onCancel$={none} />}
      {(ask.value === "relay" || ask.value === "here") && <RelayRequest claim={CLAIM} here={ask.value === "here"} onAnswer$={none} />}
      {ask.value === "file" && <DocumentSignRequest request={FILE} onAnswer$={none} />}
      {ask.value === "prove" && <DocumentSignRequest request={{ ...FILE, app_name: "Claude Code", known_name: "Claude Code", origin: "flowsta-cli://tool", prove: true }} onAnswer$={none} />}
      {ask.value === "full" && <DocumentSignRequest request={FULL} onAnswer$={none} />}
      {ask.value === "back" && <DocumentSignRequest request={{ ...FILE, commit: false, label: null }} onAnswer$={none} />}
      {ask.value === "raw" && <RawSignRequest request={{ ...PROGRAM, app_name: "Field Notes", sign_type: "bytes", payload_bytes: 2048 }} onAnswer$={none} />}
      {ask.value === "withdraw" && <CellOpRequest request={{ id: "1", op: "revoke", origin: "https://flowsta.com", detail: "I signed the wrong file" }} creation={{ fileName: "Winter fair.png", signed_at: Date.UTC(2026, 11, 20, 3) }} onAnswer$={none} />}
      {ask.value === "picture" && <CellOpRequest request={{ id: "1", op: "thumbnail", origin: "https://flowsta.com", detail: null, picture: PICTURE }} creation={{ fileName: "Winter fair.png", signed_at: Date.UTC(2026, 11, 20, 3) }} onAnswer$={none} />}
      {ask.value === "profile" && <ProfileUpdateRequest request={{ id: "1", origin: "https://flowsta.com", display_name: "Sam Rivera", picture_changed: true, picture: PICTURE }} onAnswer$={none} />}
      {ask.value === "teams" && <TeamAccessRequest request={{ ...PROGRAM, app_name: "ProofPoll" }} onAnswer$={none} />}
      {ask.value === "change" && <TeamAccessRequest request={{ ...PROGRAM, team: "Tool Co", change: "Invite @kim-osei to “Tool Co” as member?", prove: true }} onAnswer$={none} />}
      {ask.value === "seal" && <SealAccessRequest request={{ ...PROGRAM, app_name: "Field Notes" }} onAnswer$={none} />}
      {ask.value === "secret" && <SecretUseRequest request={{ ...PROGRAM, team: "Tool Co", secret: "Shop website", command: "npm run publish", cwd: "~/shop", env_name: "KEY", stand_minutes: 60 }} onAnswer$={none} />}
      {ask.value === "supply" && <SecretSetRequest request={{ ...PROGRAM, team: "Tool Co", secret: "deploy_key", from: "The key on the shop's settings page" }} onAnswer$={$(async () => null)} />}
      {ask.value === "node" && (
        <NodeManifestRequest
          request={{ id: "1", app_name: "flowsta", origin: null, summary: { channel: "stable", sequence: 42, issued_at: "", agent_digest: `sha256:${SHA}`, statement: `flowsta-node-manifest:v1:stable:42:${SHA}`, advisories: [], generations: [{ id: "0.7", state: "serving", holochain: "0.7.3", image_digest: `sha256:${SHA}`, dnas: ["identity", "signing"] }] } }}
          onAnswer$={none}
        />
      )}
      {ask.value === "release" && (
        <ReleaseManifestRequest
          request={{ id: "1", app_name: "flowsta", origin: null, summary: { kind: "release", app: "Field Notes", channel: "beta", sequence: 7, issued_at: "", version: "2.1.0", from_version: "2.0.0", notes_url: "", lines: ["holochain-0.7"], changes_line: false, rollout_percent: 100, files: [{ platform: "linux-x86_64", kind: "appimage", name: "Field-Notes_2.1.0.AppImage", size: 123456789, sha256: SHA }], kit: [], statement: `flowsta-release-manifest:v1:notes:beta:7:${SHA}` } }}
          read={off}
          onAnswer$={none}
        />
      )}
    </div>
  );
});
