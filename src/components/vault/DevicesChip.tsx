/**
 * The identity's devices at a glance, beside the network chips: how many
 * there are and whether they hold the same things. A click opens
 * Settings → Devices.
 */
import { component$, useSignal, useTask$, useVisibleTask$, type Signal } from "@builder.io/qwik";
import type { DevicesLight } from "~/lib/status-line";
import { useNavigate } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import type { DeviceRow, DevicesProgress } from "~/components/vault/DevicesTab";
import { chip, knownDevices, type OtherDevice, type RowColor } from "~/lib/device-rules";

const DOT: Record<RowColor, string> = { green: "bg-menu-ok", grey: "bg-menu-off", amber: "bg-menu-warn" };

/** What the chip needs beside the list: whether this device joined an
 *  identity that existed, and the person's answer about another device. */
export interface ChipFacts { joined: boolean; answer: OtherDevice }

/** What the light says, from what is known so far (the rules are in ~/lib/device-rules). */
function viewOf(list: DeviceRow[] | null, progress: DevicesProgress | null, f: ChipFacts | null, known: number) {
  return !f
    ? { label: known > 1 ? `${known} devices` : "Checking devices", color: "grey" as RowColor, title: "Checking your devices" }
    : list && list.length > 0
      ? chip({
          joined: f.joined,
          answer: f.answer,
          listRead: true,
          settingUp: list.some((d) => d.state === "this_device_setting_up"),
          others: knownDevices(list, progress?.siblings ?? []),
          mine: progress?.mine.records ?? 0,
          now: Date.now(),
        })
      : known > 1
        ? { label: `${known} devices`, color: "grey" as RowColor, title: "Checking your devices" }
        : chip({ joined: f.joined, answer: f.answer, listRead: false, settingUp: true, others: [], mine: 0, now: Date.now() });
}

export const DevicesChip = component$<{ ready: boolean; light?: Signal<DevicesLight> }>((props) => {
  const nav = useNavigate();
  const devices = useSignal<DeviceRow[] | null>(null);
  const progress = useSignal<DevicesProgress | null>(null);
  // Null until this device's own facts are read: nothing is said from a guess.
  const facts = useSignal<ChipFacts | null>(null);
  // What this device already knew before the network came up.
  const known = useSignal(1);

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    const load = async () => {
      try {
        // This device's own facts first: they are local and answer at once.
        const id = await invoke<{ joined_existing?: boolean; has_other_device?: boolean | null } | null>("get_identity").catch(() => null);
        if (id) facts.value = { joined: !!id.joined_existing, answer: id.has_other_device == null ? null : id.has_other_device ? "yes" : "no" };
        devices.value = await invoke<DeviceRow[]>("devices_list");
        progress.value = await invoke<DevicesProgress>("devices_progress").catch(() => null);
      } catch {
        /* locked, or the network is still starting */
      }
    };
    invoke<number>("devices_known_count").then((n) => { known.value = n; }).catch(() => {});
    load();
    const id = setInterval(load, 30_000);
    // A change made on this device (remove, approve) or heard from another.
    window.addEventListener("devices-changed-here", load);
    // The Devices tab just loaded the list: show the same one now.
    const listed = (e: Event) => { devices.value = (e as CustomEvent<DeviceRow[]>).detail; };
    window.addEventListener("devices-listed", listed);
    let unlisten: (() => void) | null = null;
    import("@tauri-apps/api/event").then(({ listen }) => listen("devices-changed", load).then((u) => { unlisten = u; })).catch(() => {});
    cleanup(() => {
      clearInterval(id);
      window.removeEventListener("devices-changed-here", load);
      window.removeEventListener("devices-listed", listed);
      if (unlisten) unlisten();
    });
  });

  // Drawn from the start, so the panel never changes shape. Until the list
  // answers, the count is the one this device last saw, in grey; "1 device"
  // is said only when it is known (the rules in ~/lib/device-rules).
  const view = viewOf(devices.value, progress.value, facts.value, known.value);
  const summary = { label: view.label, color: DOT[view.color], title: view.title };
  // The menu's one status line reads what this light says.
  useTask$(({ track }) => {
    const now = viewOf(track(() => devices.value), track(() => progress.value), track(() => facts.value), track(() => known.value));
    const light = props.light;
    if (light && (light.value.label !== now.label || light.value.color !== now.color))
      light.value = { label: now.label, color: now.color };
  });
  // Shown from the first paint ("1 device", grey) and filled in later.
  void props.ready;
  return (
    <button
      type="button"
      class="v-focus flex min-h-6 shrink-0 items-center gap-2 rounded text-left"
      title={summary.title}
      data-testid="devices-chip"
      onClick$={async () => {
        try { sessionStorage.setItem("settings-tab", "devices"); } catch { /* no storage */ }
        window.dispatchEvent(new Event("open-devices-tab"));
        await nav("/settings/");
      }}
    >
      <span class={`h-2.5 w-2.5 shrink-0 rounded-full ${summary.color}`} />
      <span class="whitespace-nowrap text-[13px] text-menu-fg-2 hover:text-menu-fg">{summary.label}</span>
    </button>
  );
});
