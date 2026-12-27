/**
 * The menu of the unlocked Vault. The layout owns the state and hands it in.
 *
 * In a window 800 wide or more it stands down the left side: the logo, the
 * pages, then one status line, "Approve a sign-in" and "Lock Vault". The
 * status line says "All working", or names what is not; a press opens the
 * three lights behind it (online, Holochain, devices).
 *
 * In a narrower window the same menu is the "More" sheet that `BottomBar`
 * opens: the first four pages are in the bar, so the sheet holds the rest.
 * It is one menu drawn two ways, so the lights are read once.
 */
import {
  $,
  component$,
  useOnDocument,
  useSignal,
  useVisibleTask$,
  type QRL,
  type Signal,
} from "@builder.io/qwik";
import {
  holochainLight,
  statusLine,
  type DevicesLight,
  type Tone,
} from "~/lib/status-line";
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

export const MenuIcon = component$<{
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

export const navItems: { label: string; href: string; icon: keyof typeof ICONS }[] = [
  { label: "Home", href: "/", icon: "home" },
  { label: "Agreements", href: "/agreements/", icon: "agree" },
  { label: "Creations", href: "/sign-it/", icon: "sign" },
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
  /** What the devices light says: written here, read by the row above the page. */
  devicesLight: Signal<DevicesLight>;
  /** In a narrow window: whether the "More" sheet is open. */
  moreOpen: Signal<boolean>;
}

/** The first pages are in the bottom bar of a narrow window; the sheet holds the rest. */
export const IN_BAR = 4;

export const DOT: Record<Tone, string> = {
  ok: "bg-menu-ok",
  busy: "bg-menu-busy",
  warn: "bg-menu-warn",
  bad: "bg-menu-bad",
  off: "bg-menu-off",
};

const MENU_BUTTON =
  "v-focus flex min-h-11 w-full items-center justify-center gap-2 rounded-full bg-menu-active px-4 text-[15px] font-medium text-menu-fg hover:brightness-125";

export const SideMenu = component$<SideMenuProps>(
  ({
    connectionStatus,
    conductorStatus,
    cellsReady,
    conductorMessage,
    switchNotice,
    onApproveSignIn$,
    onLock$,
    devicesLight,
    moreOpen,
  }) => {
    // The three lights behind the one line: closed until it is pressed.
    const lightsOpen = useSignal(false);
    // The lights open upward over the menu: a press anywhere else, or
    // Escape, closes them.
    useOnDocument(
      "click",
      $((event: Event) => {
        if (lightsOpen.value && !(event.target as HTMLElement | null)?.closest?.("[data-menu-lights]")) lightsOpen.value = false;
      }),
    );
    useOnDocument(
      "keydown",
      $((event: Event) => {
        if ((event as KeyboardEvent).key === "Escape") lightsOpen.value = false;
      }),
    );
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
    const facts = {
      connection: connectionStatus.value,
      conductor: conductorStatus.value,
      cellsReady: cellsReady.value,
      devices: devicesLight.value,
    };
    const line = statusLine(facts);
    const hc = holochainLight(facts);
    const light = DOT[hc.tone];
    return (
      <aside
        data-testid="side-menu"
        data-more={moreOpen.value ? "open" : "closed"}
        class={[
          "v-menu shrink-0 flex-col gap-[22px] overflow-y-auto",
          // Wide: down the left side.
          "min-[800px]:flex min-[800px]:w-[244px] min-[800px]:px-4 min-[800px]:py-7",
          // Narrow: the More sheet above the bottom bar.
          "v-more-sheet max-[799px]:fixed max-[799px]:inset-x-3 max-[799px]:bottom-[76px] max-[799px]:z-40 max-[799px]:max-h-[calc(100vh-150px)] max-[799px]:gap-3 max-[799px]:rounded-[30px] max-[799px]:p-3",
          moreOpen.value ? "max-[799px]:flex" : "max-[799px]:hidden",
        ].join(" ")}
      >
        <VaultLogo size={43} menu class="px-2.5 max-[799px]:hidden" />

        <nav aria-label="Main" class="flex flex-col gap-1">
          {navItems.map((item, at) => {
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
                  moreOpen.value = false;
                  if (isActive)
                    window.dispatchEvent(
                      new CustomEvent("vault-menu-home", { detail: href }),
                    );
                }}
                class={[
                  "v-focus min-h-[42px] items-center gap-3 rounded-full px-4 text-base",
                  // What you make and who with stand apart from the Vault's own pages.
                  item.href === "/identities/" && "min-[800px]:mt-5",
                  at < IN_BAR ? "flex max-[799px]:hidden" : "flex",
                  isActive
                    ? "bg-menu-active font-semibold text-menu-fg"
                    : "font-medium text-menu-fg-2 hover:bg-menu-active hover:text-menu-fg",
                ].filter(Boolean).join(" ")}
              >
                <MenuIcon name={item.icon} />
                <span>{item.label}</span>
                {item.href === "/agreements/" && newAgreements.value > 0 && (
                  <span
                    class="ml-auto min-w-6 rounded-full bg-accent px-2 text-center text-[13px] font-semibold text-on-accent"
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

        <div class="flex-1 max-[799px]:hidden" />

        <div class="relative flex flex-col gap-2.5 px-1" data-menu-lights>
          {/* One line for the three lights. It says what is not right, in that light's color. */}
          <button
            type="button"
            aria-expanded={lightsOpen.value}
            aria-controls="menu-lights"
            data-testid="menu-status"
            data-tone={line.tone}
            onClick$={() => (lightsOpen.value = !lightsOpen.value)}
            class="v-focus flex min-h-11 w-full items-center gap-2.5 rounded-full px-3 text-left hover:bg-menu-active"
          >
            <span class={`h-2.5 w-2.5 shrink-0 rounded-full ${DOT[line.tone]}`} />
            <span class={`min-w-0 flex-1 truncate text-sm ${line.tone === "ok" ? "text-menu-fg-2" : "font-semibold text-menu-fg"}`}>
              {line.words}
            </span>
            {/* The version stands beside "All working"; words about a fault get the whole line. */}
            {line.tone === "ok" && (
              <span class="shrink-0 text-[13px] text-menu-label">v{__APP_VERSION__}</span>
            )}
          </button>
          {/* Always in the page, so the lights are read while closed too. */}
          <div
            id="menu-lights"
            data-testid="menu-lights"
            class={`v-raised-shadow absolute inset-x-1 bottom-full z-30 mb-2 flex-col items-start gap-3 rounded-[22px] bg-menu-raised px-4 py-3.5 shadow-[inset_0_0_0_1px_var(--v-menu-line)] ${lightsOpen.value ? "flex" : "hidden"}`}
          >
            <StatusIndicator status={connectionStatus.value} />
            <div
              class="flex max-w-full min-w-0 items-start gap-2"
              data-testid="holochain-status"
              data-cells-ready={cellsReady.value ? "1" : "0"}
            >
              <span class="relative mt-[5px] flex h-2.5 w-2.5 shrink-0">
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
              <span class="flex min-w-0 flex-col">
                <span class="text-[13px] text-menu-fg-2">
                  {conductorStatus.value === "error"
                    ? "Holochain stopped"
                    : conductorStatus.value === "starting" || !cellsReady.value
                      ? "Holochain is starting"
                      : "Holochain"}
                  {conductorStatus.value !== "error" && conductorStatus.value !== "starting" && cellsReady.value && (
                    <span class="ml-2 text-menu-label" data-testid="holochain-running">Running</span>
                  )}
                </span>
                {/* What is happening while it starts, for the person who wants to know. */}
                {(conductorStatus.value === "starting" || (conductorStatus.value === "ready" && !cellsReady.value)) && (
                  <span class="text-[13px] leading-snug text-menu-label" data-testid="holochain-doing">
                    {conductorStatus.value === "starting"
                      ? switchNotice.value
                        ? "Switching identity. Apps follow once this Vault is ready."
                        : conductorMessage.value || "Starting"
                      : "Your records answer a few minutes after opening. What you see meanwhile is what this device last saw."}
                  </span>
                )}
              </span>
            </div>
            <DevicesChip ready={ready} light={devicesLight} />
            {conductorStatus.value === "error" && conductorMessage.value && (
              <p class="line-clamp-4 rounded-2xl border border-menu-bad bg-menu-bad-soft px-3 py-2 text-[13px] leading-snug text-menu-fg">
                {conductorMessage.value}
              </p>
            )}
            {line.tone !== "ok" && (
              <span class="text-[13px] text-menu-label">Version {__APP_VERSION__}</span>
            )}
          </div>
          <button
            type="button"
            class={MENU_BUTTON}
            onClick$={async () => {
              moreOpen.value = false;
              await onApproveSignIn$();
            }}
          >
            <MenuIcon name="shield" size={18} />
            Approve a sign-in
          </button>
          <button
            type="button"
            data-testid="lock-vault"
            class={MENU_BUTTON}
            onClick$={async () => {
              moreOpen.value = false;
              await onLock$();
            }}
          >
            <MenuIcon name="data" size={18} />
            Lock Vault
          </button>
        </div>
      </aside>
    );
  },
);
