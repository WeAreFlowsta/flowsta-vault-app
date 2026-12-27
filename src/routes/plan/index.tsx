/**
 * "Your plan": the plan the person is on, this month's count, and the three
 * plans. Paying is on flowsta.com: a card is never entered in the Vault.
 * ("Pay with HoloFuel" joins it here when that server runs.)
 *
 * Prices come from the API each time the page opens and are never kept: with
 * no answer the plans show what they give, without a price. The plan and
 * count are the layout's (the last known ones when offline).
 */
import { component$, useContext, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { PlanView } from "~/components/plan/PlanView";
import { connectionStatusContext, planContext } from "~/lib/context";
import { plansShown } from "~/lib/plan";

declare const __API_URL__: string;

export default component$(() => {
  const plan = useContext(planContext);
  const connection = useContext(connectionStatusContext);
  const fromServer = useSignal<unknown>(null);

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ track }) => {
    const status = track(() => connection.value);
    if (status !== "online" || fromServer.value) return;
    try {
      const grant = await invoke<{ token: string }>("vault_grant_login", { apiUrl: __API_URL__ });
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), 8000);
      const resp = await fetch(`${__API_URL__}/api/v1/community/pricing`, {
        headers: { authorization: `Bearer ${grant.token}` },
        cache: "no-store",
        signal: controller.signal,
      });
      clearTimeout(timer);
      if (resp.ok) fromServer.value = (await resp.json())?.plans ?? null;
    } catch { /* no answer: the plans show without prices */ }
  });

  const { offers, priced } = plansShown(fromServer.value);
  return <PlanView plan={plan.value} offers={offers} priced={priced} online={connection.value === "online"} />;
});

export const head: DocumentHead = {
  title: "Your plan - Flowsta Vault",
};
