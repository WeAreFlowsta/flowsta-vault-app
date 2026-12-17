import { component$, $ } from "@builder.io/qwik";
import { useNavigate } from "@builder.io/qwik-city";
import { PillButton } from "~/components/ui/PillButton";
import {
  OPEN_AGREEMENT,
  signatureLine,
  stateWord,
  type AgreementSignature,
} from "~/lib/agreements";

/**
 * One agreement in the Signatures lists: a single row however many records
 * the person signed on it. The newest record is shown; the earlier ones
 * open under it. "Open agreement" goes to the agreement itself.
 */

const date = (ms: number) =>
  new Date(ms).toLocaleDateString(undefined, {
    day: "numeric",
    month: "short",
    year: "numeric",
  });

interface Props {
  /** Every record on the agreement, newest first. */
  records: AgreementSignature[];
  /** The short form, for the recent list. */
  compact?: boolean;
}

export const AgreementSignatureRow = component$<Props>(
  ({ records, compact = false }) => {
    const nav = useNavigate();
    const [current, ...earlier] = records;
    const open = $(async () => {
      sessionStorage.setItem(OPEN_AGREEMENT, current.thing_id);
      await nav("/agreements/");
    });
    if (!current) return null;
    const state = stateWord(current.state);
    return (
      <div
        data-testid="signature-row"
        data-kind="agreement"
        data-agreement={current.thing_id}
        class={[
          "v-surface-shadow rounded-3xl border border-surface-line bg-surface",
          compact ? "p-3" : "px-[22px] py-4",
        ]}
      >
        <div class="flex items-center gap-3 min-w-0">
          <img
            src="/sign-it/thumbnails/agreement.svg"
            alt=""
            width={compact ? 40 : 48}
            height={compact ? 40 : 48}
            class={[
              "shrink-0 rounded-lg object-cover",
              compact ? "h-10 w-10" : "h-12 w-12",
            ]}
          />
          <div class="min-w-0 flex-1">
            <p
              class={[
                "truncate text-fg",
                compact ? "text-sm" : "text-base font-bold",
              ]}
            >
              {current.title}
            </p>
            <div class="mt-0.5 flex flex-wrap items-center gap-1.5 text-xs text-fg-2">
              <span class="rounded-full border border-inset-line bg-inset px-2 py-0.5 text-fg">
                Agreement
              </span>
              {state && (
                <span class="rounded-full border border-inset-line bg-inset px-2 py-0.5">
                  {state}
                </span>
              )}
              <span class="px-1" data-testid="signature-agreement-line">
                {date(current.signed_at)}: {signatureLine(current)}
              </span>
            </div>
          </div>
          <PillButton
            accent="sky"
            onClick$={open}
            data-testid="signature-open-agreement"
          >
            Open agreement
          </PillButton>
        </div>
        {earlier.length > 0 && (
          <details class="mt-2 text-xs text-fg-2">
            <summary class="v-focus cursor-pointer font-bold text-link hover:text-link-hover">
              {earlier.length === 1
                ? "1 earlier record"
                : `${earlier.length} earlier records`}
            </summary>
            <ul class="mt-1 flex flex-col gap-1">
              {earlier.map((record) => (
                <li key={record.action_hash}>
                  {date(record.signed_at)}: {signatureLine(record)}
                </li>
              ))}
            </ul>
          </details>
        )}
      </div>
    );
  },
);
