/**
 * The first step of making an agreement, and the step bar at each place.
 * Development build only. ?theme=light for the light look.
 * The Vault's list of templates is stood in for here.
 */
import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { NewAgreement } from "~/components/agreements/NewAgreement";
import { Steps } from "~/components/agreements/Steps";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";

const STAND_IN = `window.__TAURI_INTERNALS__ = { invoke: async (cmd) => {
  if (cmd === "agreement_templates") return [
    { id: "blank", name: "Blank", about: "Two people to begin with, and whatever you add.", roles: ["first_party", "second_party"], notice_days: null },
    { id: "loan", name: "A loan between friends", about: "Who lends, who borrows, and how it is repaid. The Vault records the promise; it does not move or enforce money.", roles: ["lender", "borrower"], notice_days: null },
    { id: "contractor", name: "Work for a client", about: "What is delivered, by when, and how either side can end it.", roles: ["client", "contractor"], notice_days: 14 },
    { id: "confidentiality", name: "Keeping something confidential", about: "One side shares something; the other agrees to keep it to themselves.", roles: ["discloser", "recipient"], notice_days: null },
    { id: "consent", name: "Consent", about: "One side agrees to something the other asks, and can take it back.", roles: ["asking", "consenting"], notice_days: 0 },
  ];
  throw new Error("not in the style pages");
} };`;

export default component$(() => {
  const ready = useSignal(false);
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    const asked = new URLSearchParams(location.search);
    if (asked.get("theme") === "light") document.documentElement.dataset.theme = "light";
    ready.value = true;
  });
  if (!SHOWN) return null;
  return (
    <div class="mx-auto flex w-full max-w-[1180px] flex-col gap-8 px-[clamp(14px,3vw,32px)] py-6">
      <script dangerouslySetInnerHTML={STAND_IN} />
      {ready.value && (
        <NewAgreement onCancel$={$(() => {})} onMade$={$(() => {})} onFile$={$(() => {})} />
      )}
      <div class="flex flex-col gap-3">
        <Steps at={2} can={[3]} onGo$={$(() => {})} />
        <Steps at={3} can={[2, 4]} onGo$={$(() => {})} />
        <Steps at={4} can={[2, 3]} onGo$={$(() => {})} />
      </div>
    </div>
  );
});
