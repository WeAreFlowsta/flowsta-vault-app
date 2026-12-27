import { component$ } from "@builder.io/qwik";

export type ConnectionStatus = "online" | "dht-only" | "offline";

interface StatusIndicatorProps {
  status: ConnectionStatus;
}

const statusConfig: Record<
  ConnectionStatus,
  { color: string; label: string; pulse: boolean }
> = {
  online: { color: "bg-menu-ok", label: "Online", pulse: true },
  "dht-only": { color: "bg-menu-warn", label: "Flowsta's servers cannot be reached", pulse: false },
  offline: { color: "bg-menu-bad", label: "Offline", pulse: false },
};

export const StatusIndicator = component$<StatusIndicatorProps>((props) => {
  const config = statusConfig[props.status];

  return (
    <div class="flex items-center gap-2">
      <span class="relative flex h-2.5 w-2.5">
        {config.pulse && (
          <span
            class={`absolute inline-flex h-full w-full animate-ping rounded-full opacity-75 ${config.color}`}
          />
        )}
        <span
          class={`relative inline-flex h-2.5 w-2.5 rounded-full ${config.color}`}
        />
      </span>
      <span class="text-[13px] text-menu-fg-2">{config.label}</span>
    </div>
  );
});
