/**
 * The person's plan: what the row above every page says, and the plans on
 * the "Your plan" page. Rules only. Prices come from the API and are never
 * kept here; what a plan gives is listed here so the page reads offline too.
 */
export interface PlanInfo {
  tier: string;
  used: number;
  limit: number;
  /** When the month's count starts again, if the server said. */
  resetsAt?: string | null;
}

export interface PlanOffer {
  id: string;
  name: string;
  monthly_cents: number;
  annual_cents: number;
  signatures: number;
  username_min: number;
}

/** What each plan gives, as known without the server. Prices are not known then. */
export const PLANS_KNOWN: Omit<PlanOffer, "monthly_cents" | "annual_cents">[] = [
  { id: "free", name: "Free", signatures: 2, username_min: 8 },
  { id: "premium", name: "Premium", signatures: 100, username_min: 6 },
  { id: "premium_plus", name: "Premium Plus", signatures: 1000, username_min: 5 },
];

export function planName(tier: string): string {
  return PLANS_KNOWN.find((p) => p.id === tier)?.name ?? tier.charAt(0).toUpperCase() + tier.slice(1).replace(/_/g, " ");
}

export const isPaid = (tier: string): boolean => tier !== "free";

/** "1 signature left", "12 signatures left", "No signatures left". */
export function leftWords(plan: Pick<PlanInfo, "used" | "limit">): string {
  const left = Math.max(0, plan.limit - plan.used);
  return left === 0 ? "No signatures left" : `${left.toLocaleString("en-US")} ${left === 1 ? "signature" : "signatures"} left`;
}

/**
 * The button in the row above every page. On Free: the plan, what is left
 * this month, and Upgrade. On a paid plan: its name alone. Nothing while the
 * plan is not known.
 */
export function planButton(plan: PlanInfo | null): { name: string; left: string | null; upgrade: boolean } | null {
  if (!plan) return null;
  if (isPaid(plan.tier)) return { name: planName(plan.tier), left: null, upgrade: false };
  return { name: "Free plan", left: leftWords(plan), upgrade: true };
}

/** "Free · 1 of 2 signatures used this month · resets January 1". */
export function planLine(plan: PlanInfo): string {
  const parts = [planName(plan.tier), `${plan.used.toLocaleString("en-US")} of ${plan.limit.toLocaleString("en-US")} signatures used this month`];
  const day = plan.resetsAt ? new Date(plan.resetsAt) : null;
  if (day && !Number.isNaN(day.getTime()))
    parts.push(`resets ${day.toLocaleDateString("en-US", { month: "long", day: "numeric", timeZone: "UTC" })}`);
  return parts.join(" · ");
}

/** What a plan gives, one line each. */
export function planGives(offer: Pick<PlanOffer, "id" | "signatures" | "username_min">): string[] {
  const lines = [
    `${offer.signatures.toLocaleString("en-US")} signatures a month`,
    offer.id === "free" ? `Usernames of ${offer.username_min} characters or more` : `Usernames from ${offer.username_min} characters`,
  ];
  if (offer.id !== "free") lines.push("Priority support");
  return lines;
}

/** "$10", "$0", "$12.50": a price in US dollars from cents. */
export function priceWords(cents: number): string {
  return cents % 100 === 0 ? `$${(cents / 100).toLocaleString("en-US")}` : `$${(cents / 100).toFixed(2)}`;
}

/** The plans to show: the server's when it answered with a well-formed list, else what is known without prices. */
export function plansShown(fromServer: unknown): { offers: (Omit<PlanOffer, "monthly_cents" | "annual_cents"> & Partial<PlanOffer>)[]; priced: boolean } {
  const ok =
    Array.isArray(fromServer) &&
    fromServer.length > 0 &&
    fromServer.every(
      (p) =>
        p && typeof p.id === "string" && typeof p.name === "string" &&
        [p.monthly_cents, p.annual_cents, p.signatures, p.username_min].every((n) => typeof n === "number" && Number.isFinite(n) && n >= 0),
    );
  return ok ? { offers: fromServer as PlanOffer[], priced: true } : { offers: PLANS_KNOWN, priced: false };
}

/** Where the last known plan is kept for an identity, to show it offline. */
export const planKey = (agentKey: string) => `vault.plan.${agentKey}`;

/** The plan as it was last kept, or nothing if what is there is not one. */
export function planFromKept(text: string | null): PlanInfo | null {
  if (!text) return null;
  try {
    const p = JSON.parse(text);
    if (typeof p?.tier === "string" && typeof p.used === "number" && typeof p.limit === "number")
      return { tier: p.tier, used: p.used, limit: p.limit, resetsAt: typeof p.resetsAt === "string" ? p.resetsAt : null };
  } catch { /* not a plan */ }
  return null;
}
