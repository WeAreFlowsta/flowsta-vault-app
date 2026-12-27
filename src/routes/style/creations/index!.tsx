/**
 * Creations, with example files. Development build only.
 * ?view=list (default) | creation | withdrawn | said | empty,
 * ?theme=light for the light look. Signing and changing are seen in the
 * Vault itself: they read real files.
 */
import { $, component$, useSignal, useStore, useVisibleTask$ } from "@builder.io/qwik";
import { Card } from "~/components/ui/Card";
import { Empty } from "~/components/ui/Row";
import { RichCard } from "~/components/ui/RichCard";
import { Button } from "~/components/ui/Button";
import { Creation } from "~/components/sign-it/Creation";
import { Gallery } from "~/components/sign-it/Gallery";
import { SayFields } from "~/components/sign-it/SayFields";
import { NOTHING_SAID, shown, standing, usesLine, type Creation as Sig } from "~/lib/creations";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";
const ME = "did:flowsta:uhCAkExfGdNq8BKJ07due4XwN7yKmQXKnkALCiB2kXdzOWvYHA2tC";
const DAY = 24 * 60 * 60 * 1000;
const NOW = Date.UTC(2026, 11, 27, 9);

const sig = (n: number, fileName: string, days: number, more: Partial<Sig> = {}): Sig => ({
  action_hash: `a${n}`,
  file_hash: `${n}`.repeat(64).slice(0, 64),
  signed_at: NOW - days * DAY,
  fileName,
  signing_app_id: "flowsta_signing_v1_5",
  ...more,
});

const ALL: Sig[] = [
  sig(1, "Harbor at dusk.jpg", 7, { supersedes: "a9", ai_generation: "None", content_rights: { license: "AllRightsReserved", ai_training: "NotAllowed", commercial_licensing: "OpenToLicensing", contact_preference: "AllowContactRequests" }, comment: "From the ferry, looking west. Part of the Harbor series." }),
  sig(9, "Harbor at dusk.jpg", 9, { superseded_by: "a1" }),
  sig(2, "Catalog 2027.pdf", 9, { content_rights: { license: "AllRightsReserved" } }),
  sig(3, "Night train (demo).wav", 18, { ai_generation: "Assisted", comment: "Demo with Noor on vocals." }),
  sig(4, "Walking map.png", 27, { content_rights: { license: "CCBY" } }),
  sig(5, "Field notes.pdf", 138),
  sig(6, "Opening scene.mp4", 178),
  sig(7, "Fair poster.svg", 222),
  { ...sig(8, "", 298), fileName: undefined, revoked: true, revoked_at: NOW - 269 * DAY, revocation_reason: "Replaced by the new one." },
];

export default component$(() => {
  const view = useSignal<string | null>(null);
  const say = useStore({ ...NOTHING_SAID });
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    const asked = new URLSearchParams(location.search);
    if (asked.get("theme") === "light") document.documentElement.dataset.theme = "light";
    view.value = asked.get("view") ?? "list";
  });
  if (!SHOWN || !view.value) return null;
  const nothing = $(() => {});
  const one = view.value === "withdrawn" ? ALL[8] : view.value === "said" ? ALL[5] : ALL[0];
  return (
    <div class="mx-auto flex w-full max-w-[1180px] flex-col gap-6 px-[clamp(14px,3vw,32px)] py-6">
      {(view.value === "list" || view.value === "empty") && (
        <>
          <div class="flex flex-wrap items-center justify-between gap-3.5">
            <div class="flex flex-col gap-1">
              <h1 class="m-0 text-[clamp(30px,4vw,40px)] font-bold leading-tight tracking-[-0.03em] text-fg">Creations</h1>
              <p class="text-[15px] text-fg-2">{view.value === "empty" ? 0 : standing(ALL)} signed</p>
            </div>
            <Button size={48}>Your public profile</Button>
          </div>
          <RichCard color="cyan" art="creations" id={ME} title="Drop files here to sign them" note="or click to choose files" onClick$={nothing} />
          {view.value === "empty" ? (
            <Card>
              <Empty title="Nothing signed yet">
                <span q:slot="note">What you sign shows up here, with proof that it was you. The files stay with you.</span>
              </Empty>
            </Card>
          ) : (
            <Gallery list={shown(ALL)} onOpen$={nothing} />
          )}
        </>
      )}
      {(view.value === "creation" || view.value === "withdrawn" || view.value === "said") && (
        <Creation
          sig={one}
          all={ALL}
          me={{ did: ME, name: "Sam Rivera", username: "samrivera" }}
          link="https://flowsta.com/sign-it/verify/1111/"
          onBack$={nothing}
          onChange$={nothing}
          onPicture$={nothing}
          onWithdrawn$={nothing}
        />
      )}
      {view.value === "sign" && (
        <div class="v-read">
          <div class="flex min-w-0 flex-col gap-5">
            <SayFields say={say} testid="rights" />
          </div>
          <div class="v-read-side flex min-w-0 flex-col gap-4">
            <Card>
              <h2 class="font-display text-[20px] font-bold tracking-[-0.02em] text-fg">Sign</h2>
              <p class="text-[15.5px] text-fg">Anyone can check that you signed it, and when. This stays for good. The file stays with you.</p>
              <div class="grid grid-cols-2 gap-2.5">
                <Button wide size={50}>Cancel</Button>
                <Button wide kind="primary" size={50}>Sign</Button>
              </div>
              <p class="text-[14px] text-fg-2">{usesLine(1, { used: 12, limit: 100 })}</p>
            </Card>
          </div>
        </div>
      )}
    </div>
  );
});
