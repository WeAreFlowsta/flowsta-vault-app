/**
 * "Your plan" with example numbers. Development build only.
 * ?theme=light, ?plan=premium, ?prices=0 (no answer from the server).
 */
import { component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { PlanView } from "~/components/plan/PlanView";
import { plansShown } from "~/lib/plan";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";
const OFFERS = [
  { id: "free", name: "Free", monthly_cents: 0, annual_cents: 0, signatures: 2, username_min: 8 },
  { id: "premium", name: "Premium", monthly_cents: 1000, annual_cents: 10000, signatures: 100, username_min: 6 },
  { id: "premium_plus", name: "Premium Plus", monthly_cents: 5000, annual_cents: 50000, signatures: 1000, username_min: 5 },
];

export default component$(() => {
  const tier = useSignal("free");
  const prices = useSignal(true);
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    const params = new URLSearchParams(location.search);
    document.documentElement.dataset.theme = params.get("theme") === "light" ? "light" : "dark";
    tier.value = params.get("plan") ?? "free";
    prices.value = params.get("prices") !== "0";
  });
  if (!SHOWN) {
    return <p class="p-8 text-fg">This page is part of the development build only.</p>;
  }
  const { offers, priced } = plansShown(prices.value ? OFFERS : null);
  const paid = tier.value !== "free";
  return (
    <div class="v-page min-h-screen">
      <div class="mx-auto max-w-[1120px] p-[clamp(16px,3vw,44px)]">
        <PlanView
          plan={{ tier: tier.value, used: paid ? 12 : 1, limit: paid ? 100 : 2, resetsAt: "2027-01-01T00:00:00.000Z" }}
          offers={offers}
          priced={priced}
          online={prices.value}
        />
      </div>
    </div>
  );
});
