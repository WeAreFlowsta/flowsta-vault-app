/**
 * SignQuotaMeter - Vault edition.
 *
 * Mirrors the Website component but links out to the web dashboard for upgrades
 * (Vault is local-first; subscription management lives on flowsta.com).
 */
import { component$ } from "@builder.io/qwik";

export interface SignQuotaState {
  tier: string;
  used: number;
  limit: number;
  period_end: string | null;
  /** "online" = freshly fetched from API; "cache" = HMAC-signed local cache only (offline). */
  source: "online" | "cache";
}

interface Props {
  quota: SignQuotaState | null;
  loading?: boolean;
}

const tierLabel: Record<string, string> = {
  free: "Free",
  premium: "Premium",
  premium_plus: "Premium Plus",
};

const upgradeLabel: Record<string, string> = {
  free: "Upgrade to Premium for 100 signatures/month",
  premium: "Upgrade to Premium Plus for 1,000 signatures/month",
};

const WEB_DASHBOARD = "https://flowsta.com/dashboard/premium";

function formatResetsAt(iso: string | null): string {
  if (!iso) return "";
  const d = new Date(iso);
  return `${d.getDate()} ${d.toLocaleString("en-US", { month: "short" })}`;
}

export const SignQuotaMeter = component$<Props>(({ quota, loading }) => {
  if (loading) {
    return (
      <div class="animate-pulse rounded-[18px] border border-inset-line bg-inset px-4 py-3.5">
        <div class="mb-3 h-4 w-1/3 rounded bg-track"></div>
        <div class="h-2 w-full rounded bg-track"></div>
      </div>
    );
  }
  if (!quota) return null;

  const isUnlimited = !Number.isFinite(quota.limit);
  const pct = isUnlimited ? 0 : Math.min(100, (quota.used / quota.limit) * 100);
  const exhausted = !isUnlimited && quota.used >= quota.limit;
  const low = !isUnlimited && !exhausted && pct >= 75;
  const upgradeCta = upgradeLabel[quota.tier];

  const barColor = exhausted ? "bg-bad" : low ? "bg-warn" : "v-bar";
  const containerColor = exhausted
    ? "bg-bad-soft border-bad-line"
    : low
    ? "bg-warn-soft border-warn-line"
    : "bg-inset border-inset-line";

  return (
    <div class={`rounded-[18px] border px-4 py-3.5 ${containerColor}`}>
      <div class="flex items-center justify-between mb-2">
        <div>
          <p class="text-sm text-fg-2">
            Signature allowance - {tierLabel[quota.tier] || quota.tier}
            {quota.source === "cache" && (
              <span class="ml-2 text-xs text-fg-2">(offline cache)</span>
            )}
          </p>
          <p class="font-bold text-fg">
            {isUnlimited ? `${quota.used} signatures used` : `${quota.used} / ${quota.limit} signatures`}
          </p>
        </div>
        {quota.period_end && !isUnlimited && (
          <div class="text-right text-xs text-fg-2">
            Resets {formatResetsAt(quota.period_end)}
          </div>
        )}
      </div>

      {!isUnlimited && (
        <div class="mb-3 h-2 w-full overflow-hidden rounded-full bg-track">
          <div class={`h-full rounded-full ${barColor} transition-all`} style={{ width: `${pct}%` }}></div>
        </div>
      )}

      {exhausted && (
        <div class="mt-2">
          <p class="text-sm font-medium text-fg">
            You've used all {quota.limit} signature{quota.limit === 1 ? "" : "s"} for this period.
          </p>
          {upgradeCta && (
            <a
              href={WEB_DASHBOARD}
              target="_blank"
              rel="noopener"
              class="v-focus mt-2 inline-flex min-h-11 items-center rounded-full bg-accent px-[18px] text-sm font-bold text-on-accent transition-colors hover:bg-accent-hover"
            >
              {upgradeCta} →
            </a>
          )}
        </div>
      )}

      {low && !exhausted && upgradeCta && (
        <p class="mt-1 text-xs text-fg-2">
          Running low?{" "}
          <a href={WEB_DASHBOARD} target="_blank" rel="noopener" class="font-bold text-link underline hover:text-link-hover">
            {upgradeCta}
          </a>
        </p>
      )}
    </div>
  );
});
