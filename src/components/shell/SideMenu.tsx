/**
 * The menu down the left side of the unlocked Vault: the logo, the pages,
 * then the three lights (online, Holochain, devices), "Approve a sign-in"
 * and "Lock Vault". Navy in both themes (the menu tokens in src/theme.css).
 * The layout owns the state and hands it in.
 */
import {
  component$,
  useSignal,
  useVisibleTask$,
  type QRL,
  type Signal,
} from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { VaultLogo } from "~/components/ui/Logo";
import { Link, useLocation } from "@builder.io/qwik-city";
import { DevicesChip } from "~/components/vault/DevicesChip";
import {
  StatusIndicator,
  type ConnectionStatus,
} from "~/components/vault/StatusIndicator";

declare const __APP_VERSION__: string;

const ICONS = {
  home: ["M4 11l8-7 8 7v8a1 1 0 0 1-1 1h-4v-6h-6v6H5a1 1 0 0 1-1-1z"],
  agree: [
    "M7 3h7l5 5v12a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z",
    "M14 3v5h5",
    "M9 14l2 2 4-4",
  ],
  sign: ["M4 20h4l10-10-4-4L4 16z", "M13 7l4 4"],
  team: [
    "M9 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6z",
    "M3 19a6 6 0 0 1 12 0",
    "M16 5.500a3 3 0 0 1 0 5.500",
    "M17.500 14a6 6 0 0 1 3.500 5",
  ],
  link: [
    "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1",
    "M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1",
  ],
  data: [
    "M5 13a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2z",
    "M8 11V8a4 4 0 0 1 8 0v3",
  ],
  clock: ["M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16z", "M12 8v4l3 2"],
  sliders: [
    "M4 7h10",
    "M18 7h2",
    "M14 7a2 2 0 1 0 4 0 2 2 0 0 0-4 0z",
    "M4 17h2",
    "M10 17h10",
    "M6 17a2 2 0 1 0 4 0 2 2 0 0 0-4 0z",
  ],
  shield: ["M12 3l7 3v6c0 4.500-3 7.500-7 9-4-1.500-7-4.500-7-9V6z"],
} as const;

const Icon = component$<{
  name: keyof typeof ICONS;
  size?: number;
  class?: string;
}>(({ name, size = 20, class: extra = "" }) => (
  <svg
    aria-hidden="true"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="2"
    stroke-linecap="round"
    stroke-linejoin="round"
    class={`shrink-0 ${extra}`}
  >
    {ICONS[name].map((d) => (
      <path key={d} d={d} />
    ))}
  </svg>
));

const navItems: { label: string; href: string; icon: keyof typeof ICONS }[] = [
  { label: "Home", href: "/", icon: "home" },
  { label: "Agreements", href: "/agreements/", icon: "agree" },
  { label: "Signatures", href: "/sign-it/", icon: "sign" },
  { label: "Teams", href: "/teams/", icon: "team" },
  { label: "Connections", href: "/identities/", icon: "link" },
  { label: "Your Data", href: "/your-data/", icon: "data" },
  { label: "Activity", href: "/activity/", icon: "clock" },
  { label: "Settings", href: "/settings/", icon: "sliders" },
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

const MENU_BUTTON =
  "v-focus flex min-h-[46px] w-full items-center justify-center gap-2 rounded-full border border-menu-line bg-transparent px-4 text-sm font-medium text-menu-fg transition-colors hover:border-menu-accent";

export const SideMenu = component$<SideMenuProps>(
  ({
    connectionStatus,
    conductorStatus,
    cellsReady,
    conductorMessage,
    switchNotice,
    onApproveSignIn$,
    onLock$,
  }) => {
    const loc = useLocation();
    // How many agreements have something new since they were last opened.
    const newAgreements = useSignal(0);
    // eslint-disable-next-line qwik/no-use-visible-task
    useVisibleTask$(async ({ cleanup }) => {
      const count = async () => {
        newAgreements.value = await invoke<number>(
          "agreements_news_count",
        ).catch(() => 0);
      };
      await count();
      const stops = [
        listen("agreements-changed", count),
        listen("agreements-news", count),
      ];
      cleanup(() => stops.forEach((stop) => stop.then((u) => u())));
    });
    const ready = conductorStatus.value === "ready" && cellsReady.value;
    const light =
      conductorStatus.value === "ready"
        ? ready
          ? "bg-menu-ok"
          : "bg-menu-busy"
        : conductorStatus.value === "starting"
          ? "bg-menu-busy"
          : conductorStatus.value === "error"
            ? "bg-menu-bad"
            : "bg-menu-off";
    return (
      <aside class="v-menu flex w-60 shrink-0 flex-col gap-[22px] overflow-y-auto px-5 py-[26px] lg:w-64">
        <VaultLogo size={34} menu class="px-2" />

        <nav aria-label="Main" class="flex flex-col gap-1">
          {navItems.map((item) => {
            const isActive =
              item.href === "/"
                ? loc.url.pathname === "/"
                : loc.url.pathname.startsWith(item.href);
            const href = item.href;
            return (
              <Link
                key={item.href}
                href={item.href}
                aria-current={isActive ? "page" : undefined}
                // Pressed while on that page: the page goes back to its
                // own first screen, out of whatever was open inside it.
                onClick$={() => {
                  if (isActive)
                    window.dispatchEvent(
                      new CustomEvent("vault-menu-home", { detail: href }),
                    );
                }}
                class={[
                  "v-focus flex min-h-[46px] items-center gap-3 rounded-full px-3 text-[15px] transition-colors",
                  isActive
                    ? "border border-menu-line bg-menu-active font-bold text-menu-fg"
                    : "border border-transparent font-medium text-menu-fg-2 hover:bg-menu-active hover:text-menu-fg",
                ].join(" ")}
              >
                <Icon
                  name={item.icon}
                  class={isActive ? "text-menu-accent" : ""}
                />
                <span>{item.label}</span>
                {item.href === "/agreements/" && newAgreements.value > 0 && (
                  <span
                    class="ml-auto min-w-6 rounded-full bg-menu-accent px-2 text-center text-[13px] font-bold text-menu-on-accent"
                    aria-label={`${newAgreements.value} new`}
                    data-testid="menu-agreements-new"
                  >
                    {newAgreements.value}
                  </span>
                )}
              </Link>
            );
          })}
        </nav>

        <div class="flex-1" />

        <div class="flex flex-col gap-2.5 px-1">
          <div class="flex items-center justify-between gap-2 px-2">
            <StatusIndicator status={connectionStatus.value} />
            <span class="text-xs text-menu-label">v{__APP_VERSION__}</span>
          </div>
          {/* One light to a line: the words beside each can be long. */}
          <div class="flex flex-col items-start gap-2.5 px-2">
            <div
              class="flex max-w-full min-w-0 items-center gap-2"
              title={
                conductorStatus.value === "ready" && !cellsReady.value
                  ? "Still starting - your records answer a few minutes after opening or switching identity. What you see meanwhile is what this device last saw."
                  : conductorMessage.value || undefined
              }
              data-testid="holochain-status"
              data-cells-ready={cellsReady.value ? "1" : "0"}
            >
              <span class="relative flex h-2.5 w-2.5 shrink-0">
                {(conductorStatus.value === "starting" ||
                  conductorStatus.value === "ready") && (
                  <span
                    class={`absolute inline-flex h-full w-full animate-ping rounded-full opacity-75 ${light}`}
                  />
                )}
                <span
                  class={`relative inline-flex h-2.5 w-2.5 rounded-full ${light}`}
                />
              </span>
              <span class="truncate text-[13px] text-menu-fg-2">
                {conductorStatus.value === "starting"
                  ? switchNotice.value
                    ? "Switching identity - getting this Vault ready. Apps follow once it is."
                    : conductorMessage.value || "Starting..."
                  : conductorStatus.value === "error"
                    ? "Holochain stopped"
                    : conductorStatus.value === "ready" && !cellsReady.value
                      ? "Starting up"
                      : "Holochain"}
              </span>
            </div>
            <DevicesChip ready={ready} />
          </div>
          {conductorStatus.value === "error" && conductorMessage.value && (
            <p class="line-clamp-4 rounded-xl border border-menu-bad bg-menu-bad-soft px-3 py-2 text-xs leading-snug text-menu-fg">
              {conductorMessage.value}
            </p>
          )}
          <button type="button" class={MENU_BUTTON} onClick$={onApproveSignIn$}>
            <Icon name="shield" size={18} />
            Approve a sign-in
          </button>
          <button
            type="button"
            data-testid="lock-vault"
            class={MENU_BUTTON}
            onClick$={onLock$}
          >
            <Icon name="data" size={18} />
            Lock Vault
          </button>
        </div>
      </aside>
    );
  },
);
