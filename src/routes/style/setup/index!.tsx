/**
 * Setting up, step by step, with example words. Development build only.
 * ?step=start|details|...|ready, ?flow=create|restore|pair|move, ?filled=1,
 * ?adding=1, ?invited=1, ?problem=..., ?busy=1, ?theme=light.
 */
import { $, component$, useSignal, useStore, useVisibleTask$ } from "@builder.io/qwik";
import { Setup } from "~/components/door/Setup";
import { movingSays, newSetup, type SetupFlow, type SetupState, type SetupStep } from "~/lib/setup";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";
const WORDS = "harbor violet notice camera orbit lemon travel quiet basket winter copper garden signal ribbon planet mellow ticket forest anchor silver bridge candle meadow rocket";
const none = $(() => {});

export default component$(() => {
  const s = useStore<SetupState>(newSetup(), { deep: true });
  const given = useSignal<Record<string, string> | null>(null);
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    const said: Record<string, string> = Object.fromEntries(new URLSearchParams(location.search));
    document.documentElement.dataset.theme = said.theme === "light" ? "light" : "dark";
    const flow = (said.flow as SetupFlow) ?? "create";
    Object.assign(s, { step: (said.step as SetupStep) ?? "start", flow, words: WORDS, asked: [2, 10, 19], problem: said.problem ?? "", busy: said.busy ? "yes" : "", older: !!said.older, code: said.nocode ? "" : "TKQM-PXRA-HDVT", codeSeen: !!said.seen });
    s.doing = flow === "move" ? movingSays("import") : flow === "create" ? "Your keys are made on this device" : "Rebuilding your keys on this device";
    if (said.filled) Object.assign(s, { name: "Sam Rivera", email: "sam@example.com", password: "Harbor-9-lem", phrase: WORDS.slice(0, 90), typed: ["notice", "copper", "sliver"], login: "samrivera", loginPassword: "Harbor-9-lem", digits: "204117" });
    if (s.step === "ready") s.who = { id: "did:flowsta:uhCAkSamRivera", name: said.noname ? "" : "Sam Rivera" };
    if (s.step === "ready" && flow === "move") s.moved = { ownPassword: false };
    given.value = said;
  });
  if (!SHOWN) return <p class="p-8 text-fg">This page is part of the development build only.</p>;
  if (!given.value) return null;
  return <Setup s={s} act$={none} adding={!!given.value.adding} invited={!!given.value.invited} done={null} />;
});
