import { component$, useSignal } from "@builder.io/qwik";
import { CopyButton } from "~/components/ui/CopyButton";

interface IdentityCardProps {
  agentPubKey: string;
  did: string;
}

export const IdentityCard = component$<IdentityCardProps>((props) => {
  const showFull = useSignal(false);

  const truncate = (value: string, len = 40) =>
    value.length > len ? value.slice(0, len) + "..." : value;

  return (
    <div class="v-surface-shadow rounded-3xl border border-surface-line bg-surface px-[22px] py-5">
      <div class="mb-4 flex items-center justify-between">
        <h3 class="text-lg font-extrabold text-fg">Your Identity</h3>
        <button
          type="button"
          class="v-focus rounded text-xs font-bold text-link transition-colors hover:text-link-hover"
          onClick$={() => {
            showFull.value = !showFull.value;
          }}
        >
          {showFull.value ? "Hide full" : "Show full"}
        </button>
      </div>

      {/* DID */}
      <div class="mb-4">
        <label class="mb-1 block text-xs font-bold uppercase tracking-[0.12em] text-label">DID</label>
        <div class="flex items-center gap-2">
          <code class="flex-1 rounded-xl border border-inset-line bg-inset px-3 py-2 font-mono text-sm text-fg break-all">
            {showFull.value ? props.did : truncate(props.did)}
          </code>
          <CopyButton text={props.did} label="Copy DID" />
        </div>
      </div>

      {/* Agent Public Key */}
      <div>
        <label class="mb-1 block text-xs font-bold uppercase tracking-[0.12em] text-label">
          Agent Public Key
        </label>
        <div class="flex items-center gap-2">
          <code class="flex-1 rounded-xl border border-inset-line bg-inset px-3 py-2 font-mono text-sm text-fg-2 break-all">
            {showFull.value
              ? props.agentPubKey
              : truncate(props.agentPubKey, 30)}
          </code>
          <CopyButton text={props.agentPubKey} label="Copy Key" />
        </div>
      </div>
    </div>
  );
});
