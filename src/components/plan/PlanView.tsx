/**
 * What "Your plan" shows: the plan the person is on, this month's count, the
 * plans, and where to pay. The page (src/routes/plan) hands in what it knows.
 */
import { component$, useSignal } from "@builder.io/qwik";
import { open } from "@tauri-apps/plugin-shell";
import { Button } from "~/components/ui/Button";
import { Card, SectionLabel } from "~/components/ui/Card";
import { Tabs } from "~/components/ui/Tabs";
import { isPaid, planGives, planLine, priceWords, type PlanInfo, type PlanOffer } from "~/lib/plan";

declare const __WEB_URL__: string;

const COLOR: Record<string, string | undefined> = { premium: "cyan", premium_plus: "violet" };

interface PlanViewProps {
  plan: PlanInfo | null;
  offers: (Omit<PlanOffer, "monthly_cents" | "annual_cents"> & Partial<PlanOffer>)[];
  /** True when the offers carry prices from the server. */
  priced: boolean;
  online: boolean;
}

export const PlanView = component$<PlanViewProps>(({ plan, offers, priced, online }) => {
  const yearly = useSignal(false);
  const mine = plan?.tier ?? null;
  const paid = mine !== null && isPaid(mine);
  // The plan being looked at to pay for: the first one that is not yours, until one is pressed.
  const pressed = useSignal<string | null>(null);
  const pick = pressed.value ?? offers.find((o) => o.id !== "free" && o.id !== mine)?.id ?? null;
  const picked = offers.find((o) => o.id === pick && o.id !== mine) ?? null;
  const pickedCents = picked ? (yearly.value ? picked.annual_cents : picked.monthly_cents) : undefined;
  return (
    <div class="flex flex-col gap-5" data-testid="plan-page">
      <div class="flex flex-wrap items-end justify-between gap-4">
        <div class="min-w-0">
          <h1 class="m-0 text-[clamp(30px,4vw,40px)] font-bold leading-tight tracking-[-0.03em] text-fg">Your plan</h1>
          <p class="mt-1.5 text-[16.5px] text-fg-2" data-testid="plan-line">
            {plan ? planLine(plan) : online ? "Looking up your plan" : "Your plan shows here when you are online"}
          </p>
        </div>
        {priced && (
          <Tabs
            items={["Monthly", "Yearly"]}
            active={yearly.value ? 1 : 0}
            onPick$={(i) => (yearly.value = i === 1)}
            data-testid="plan-how-often"
          />
        )}
      </div>

      <div class="grid gap-5 min-[1021px]:grid-cols-3">
        {offers.map((offer) => {
          const cents = yearly.value ? offer.annual_cents : offer.monthly_cents;
          return (
            <button
              key={offer.id}
              type="button"
              disabled={offer.id === "free"}
              aria-pressed={offer.id !== "free" && pick === offer.id}
              onClick$={() => (pressed.value = offer.id)}
              class="v-tier v-focus text-left"
              data-color={COLOR[offer.id]}
              data-testid={`plan-${offer.id}`}
            >
              <h2 class="m-0 flex w-full items-center justify-between gap-3 text-[19px] font-semibold">
                {offer.name}
                {mine === offer.id && <span class="v-tier-yours">Your plan</span>}
              </h2>
              {priced && cents !== undefined ? (
                <p class="v-tier-price">
                  {priceWords(cents)}
                  {offer.id !== "free" && <small> a {yearly.value ? "year" : "month"}</small>}
                </p>
              ) : (
                <span class="h-4" />
              )}
              {planGives(offer).map((line) => (
                <span key={line} class="py-[5px] text-[15.5px]">{line}</span>
              ))}
            </button>
          );
        })}
      </div>

      {(picked || paid) && (
        <Card data-testid="plan-pay-card">
          <SectionLabel>
            {picked
              ? priced && pickedCents !== undefined
                ? `${picked.name}, one ${yearly.value ? "year" : "month"}, ${priceWords(pickedCents)}`
                : picked.name
              : "Change or end your plan"}
          </SectionLabel>
          <p class="text-[15.5px] text-fg-2">
            {online
              ? picked
                ? "You pay on flowsta.com. It opens in your browser, and your new plan shows here a moment after."
                : "Your plan is changed or ended on flowsta.com. It opens in your browser."
              : "Paying needs a connection."}
          </p>
          <div class="flex flex-wrap justify-end gap-3">
            <Button
              kind="primary"
              disabled={!online}
              data-testid="plan-pay"
              onClick$={() => open(`${__WEB_URL__}/dashboard/premium/`)}
            >
              {picked ? "Pay on flowsta.com" : "Open flowsta.com"}
            </Button>
          </div>
        </Card>
      )}
    </div>
  );
});
