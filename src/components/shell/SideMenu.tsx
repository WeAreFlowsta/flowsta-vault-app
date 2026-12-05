/**
 * The menu down the left side of the unlocked Vault: the pages, then the
 * three lights (online, Holochain, devices), "Approve a sign-in" and
 * "Lock Vault". Moved out of routes/layout.tsx unchanged (Vault 2.0, the
 * layout split); the layout still owns the state and hands it in.
 */
import { component$, type QRL, type Signal } from "@builder.io/qwik";
import { Link, useLocation } from "@builder.io/qwik-city";
import { DevicesChip } from "~/components/vault/DevicesChip";
import { StatusIndicator, type ConnectionStatus } from "~/components/vault/StatusIndicator";

declare const __APP_VERSION__: string;

const navItems = [
  { label: "Overview", href: "/", icon: "🏠" },
  { label: "Sign It", href: "/sign-it/", icon: "✍️" },
  { label: "Connections", href: "/identities/", icon: "🌐" },
  { label: "Your Data", href: "/your-data/", icon: "🔐" },
  { label: "Activity", href: "/activity/", icon: "🕒" },
  { label: "Settings", href: "/settings/", icon: "⚙️" },
];

interface SideMenuProps {
  connectionStatus: Signal<ConnectionStatus>;
  conductorStatus: Signal<"stopped" | "starting" | "ready" | "error">;
  cellsReady: Signal<boolean>;
  conductorMessage: Signal<string>;
  switchNotice: Signal<string | null>;
  onApproveSignIn$: QRL<() => void>;
  onLock$: QRL<() => void>;
}

export const SideMenu = component$<SideMenuProps>(
  ({ connectionStatus, conductorStatus, cellsReady, conductorMessage, switchNotice, onApproveSignIn$, onLock$ }) => {
    const loc = useLocation();
    return (
      <aside class="flex w-64 lg:w-72 flex-col bg-gray-900">
        {/* Navigation */}
        <nav class="flex-1 px-4 pt-5 sm:px-6 lg:px-8">
          {navItems.map((item) => {
            const isActive =
              item.href === "/"
                ? loc.url.pathname === "/"
                : loc.url.pathname.startsWith(item.href);

            return (
              <Link
                key={item.href}
                href={item.href}
                class={[
                  "mb-2 flex items-center rounded-full px-4 py-3 text-sm font-medium transition-colors relative",
                  isActive
                    ? "text-white"
                    : "text-gray-300 hover:bg-gray-800 hover:text-white",
                ].join(" ")}
              >
                {isActive && (
                  <span class="absolute left-2 h-1.5 w-1.5 rounded-full bg-current" />
                )}
                <span class="mr-3 text-xl">{item.icon}</span>
                {item.label}
              </Link>
            );
          })}
        </nav>

        {/* Status + Lock */}
        <div class="px-4 py-4 sm:px-6 lg:px-8">
          <div class="mb-2 flex items-center justify-between">
            <StatusIndicator status={connectionStatus.value} />
            <span class="text-xs text-gray-500">v{__APP_VERSION__}</span>
          </div>
          <div class="mb-3 flex items-center justify-between gap-2">
          <div
            class="flex min-w-0 items-center gap-2"
            title={conductorStatus.value === "ready" && !cellsReady.value
              ? "Still starting - your records answer a few minutes after opening or switching identity. What you see meanwhile is what this device last saw."
              : (conductorMessage.value || undefined)}
            data-testid="holochain-status"
            data-cells-ready={cellsReady.value ? "1" : "0"}
          >
            <span class="relative flex h-2.5 w-2.5 shrink-0">
              {(conductorStatus.value === "starting" || conductorStatus.value === "ready") && (
                <span class={[
                  "absolute inline-flex h-full w-full animate-ping rounded-full opacity-75",
                  conductorStatus.value === "ready" && cellsReady.value ? "bg-green-400" : "bg-blue-400",
                ].join(" ")} />
              )}
              <span
                class={[
                  "relative inline-flex h-2.5 w-2.5 rounded-full",
                  conductorStatus.value === "ready"
                    ? (cellsReady.value ? "bg-green-400" : "bg-blue-400")
                    : conductorStatus.value === "starting"
                      ? "bg-blue-400"
                      : conductorStatus.value === "error"
                        ? "bg-red-400"
                        : "bg-gray-500",
                ].join(" ")}
              />
            </span>
            <span class="text-xs text-gray-400 truncate">
              {conductorStatus.value === "starting"
                ? (switchNotice.value
                    ? "Switching identity - getting this Vault ready. Apps follow once it is."
                    : (conductorMessage.value || "Starting..."))
                : conductorStatus.value === "error"
                  ? "Holochain stopped"
                  : conductorStatus.value === "ready" && !cellsReady.value
                    ? "Starting up"
                    : "Holochain"}
            </span>
          </div>
          <DevicesChip ready={conductorStatus.value === "ready" && cellsReady.value} />
          </div>
          {conductorStatus.value === "error" && conductorMessage.value && (
            <p class="mb-3 rounded-md border border-red-900/60 bg-red-950/40 px-2 py-1.5 text-[11px] leading-snug text-red-200 line-clamp-4">
              {conductorMessage.value}
            </p>
          )}
          <button
            type="button"
            class="mb-2 flex w-full items-center justify-center gap-2 rounded-lg border border-gray-700 px-3 py-2 text-xs text-gray-400 hover:bg-gray-800 hover:text-gray-300 transition-colors"
            onClick$={onApproveSignIn$}
          >
            <svg class="h-3.5 w-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={2}>
              <path stroke-linecap="round" stroke-linejoin="round" d="M12 18h.01M8 21h8a2 2 0 002-2V5a2 2 0 00-2-2H8a2 2 0 00-2 2v14a2 2 0 002 2z" />
            </svg>
            Approve a sign-in
          </button>
          <button
            type="button"
            data-testid="lock-vault"
            class="flex w-full items-center justify-center gap-2 rounded-lg border border-gray-700 px-3 py-2 text-xs text-gray-400 hover:bg-gray-800 hover:text-gray-300 transition-colors"
            onClick$={onLock$}
          >
            <svg class="h-3.5 w-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={2}>
              <path stroke-linecap="round" stroke-linejoin="round" d="M12 15v2m-6 4h12a2 2 0 002-2v-6a2 2 0 00-2-2H6a2 2 0 00-2 2v6a2 2 0 002 2zm10-10V7a4 4 0 00-8 0v4h8z" />
            </svg>
            Lock Vault
          </button>
        </div>
      </aside>
    );
  },
);
