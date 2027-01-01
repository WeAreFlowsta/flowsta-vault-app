/**
 * Settings with example devices and websites. Development build only.
 * ?tab=devices|about, ?open=email|password|knocks|developers,
 * ?state=one|new|pending|confirm|old|loading|removed, ?ask=code|yes|remove|words|leave|erase,
 * ?problem=1, ?theme=light for the light look.
 */
import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { About } from "~/components/settings/About";
import { Devices, type DeviceAsking } from "~/components/settings/Devices";
import { General, type SettingsPart } from "~/components/settings/General";
import { Button } from "~/components/ui/Button";
import { Tabs } from "~/components/ui/Tabs";
import type { DeviceRow, DevicesProgress, Standing } from "~/lib/devices-list";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";
const NOW = Date.UTC(2026, 11, 30, 3);
const DAY = 24 * 60 * 60 * 1000;
const TABS = ["general", "devices", "about"];

const device = (install_id: string, name: string, platform: string, over: Partial<DeviceRow> = {}): DeviceRow => ({ install_id, name, platform, added_at: NOW - 90 * DAY, state: "up_to_date", record_at: NOW - DAY, ...over });
const LIST = [device("a", "This laptop", "linux", { state: "this_device" }), device("b", "Office desktop", "windows", { heard_at: NOW }), device("c", "Studio Mac", "macos", { record_at: NOW - 27 * DAY })];
const NEW = device("d", "Sam's laptop", "windows", { state: "setting_up", heard_at: NOW });
const PROGRESS: DevicesProgress = {
  setting_up: false,
  mine: { records: 40, backups_wanted: 0, backups_pending: 0, setting_up: false },
  siblings: [
    { install_id: "b", holds: { records: 40, backups_wanted: 0, backups_pending: 0, setting_up: false }, at: NOW },
    { install_id: "d", holds: { records: 12, backups_wanted: 210e6, backups_pending: 126e6, setting_up: true }, at: NOW },
  ],
};
const none = $(() => {});
const never = $(() => Promise.resolve(false));

export default component$(() => {
  const params = useSignal<Record<string, string> | null>(null);
  const tab = useSignal(0);
  const open = useSignal<string | null>(null);
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    const given = Object.fromEntries(new URLSearchParams(location.search));
    document.documentElement.dataset.theme = given.theme === "light" ? "light" : "dark";
    tab.value = Math.max(0, TABS.indexOf(given.tab));
    [open.value, params.value] = [given.open ?? null, given];
  });
  if (!SHOWN) return <p class="p-8 text-fg">This page is part of the development build only.</p>;
  if (!params.value) return null;
  const { state, ask, problem } = params.value;
  const one = state === "one";
  const devices = state === "loading" ? null : one ? LIST.slice(0, 1) : state === "new" ? [...LIST, NEW] : state === "removed" ? [...LIST, device("e", "Old phone", "linux", { state: "removed" })] : LIST;
  const standing: Standing = state === "confirm" ? { device: "needs_confirming", enrollment: null } : { device: "registered", enrollment: state === "old" ? "none" : state === "pending" ? "waiting" : "in_force" };
  const asking: DeviceAsking =
    ask === "code" ? { what: "code" } : ask === "yes" ? { what: "yes", device: NEW } : ask === "remove" ? { what: "remove", device: LIST[1] } : ask === "words" ? { what: "words", why: state === "confirm" ? "confirm" : "first" } : null;
  return (
    <div class="v-page min-h-screen">
      <div class="mx-auto flex max-w-[1120px] flex-col gap-5 p-[clamp(16px,3vw,44px)]">
        <div class="flex min-h-[50px] flex-wrap items-center justify-between gap-3">
          <h1 class="m-0 font-display text-[clamp(30px,4vw,40px)] font-bold leading-tight tracking-[-0.03em] text-fg">Settings</h1>
          {tab.value === 1 && (
            <Button size={50} kind="primary">
              Add a device
            </Button>
          )}
        </div>
        <Tabs
          items={["General", "Devices", "About"]}
          active={tab.value}
          onPick$={(i) => {
            tab.value = i;
          }}
        />
        {tab.value === 0 && (
          <General
            now={NOW}
            open={open.value as SettingsPart | null}
            onOpen$={(part) => {
              open.value = open.value === part ? null : part;
            }}
            own
            email="sam@example.com"
            pendingEmail={state === "pending" ? "sam.rivera@example.com" : null}
            problem={problem ? "Flowsta could not be reached. Check your connection and try again." : ""}
            going={{}}
            onEmail$={never}
            onEmailAgain$={none}
            onEmailKeep$={none}
            onPassword$={never}
            username="samrivera"
            findable
            onFindable$={none}
            messages={{ on: !one, possible: !one }}
            messagesUnread={state === "old"}
            onMessages$={none}
            days={{ on: !one, waiting: state === "old" }}
            onDays$={none}
            autoLock={15}
            onAutoLock$={none}
            hidden={true}
            onHidden$={none}
            knocks={one ? [] : [{ origin: "https://oldforum.example", last_request: (NOW - 6 * DAY) / 1000, request_count: 3, trusted: false, has_authenticated: false }, { origin: "https://quizfun.example", last_request: (NOW - 10 * DAY) / 1000, request_count: 1, trusted: false, has_authenticated: false }]}
            onClear$={none}
            look="dark"
            onLook$={none}
            autostart
            onAutostart$={none}
            updates={{ auto: true, version: "2.0.0", ready: null, notice: null, can_update: state !== "old" }}
            onUpdates$={none}
            onQuit
            identities={one ? 1 : 3}
            name="Sam Rivera"
            asking={ask === "leave" ? "remove" : ask === "erase" ? "erase" : null}
            onAsk$={none}
            onRemove$={none}
            onErase$={none}
          />
        )}
        {tab.value === 1 && (
          <Devices
            devices={devices}
            starting={state === "loading"}
            reaching={state === "new"}
            progress={PROGRESS}
            move={null}
            standing={standing}
            now={NOW}
            waiting={state === "new" ? { name: "Sam's laptop", long: false } : state === "removed" ? { name: "Sam's laptop", long: true } : null}
            onStopWaiting$={none}
            confirm={state === "confirm" && ask === "shown" ? { code: "ABCD-EFGH-IJKL", heard: false } : null}
            onConfirm$={none}
            onConfirmStop$={none}
            renaming={open.value === "rename"}
            onRenaming$={(on) => {
              open.value = on ? "rename" : null;
            }}
            onRename$={none}
            asking={asking}
            onAsk$={none}
            busy={false}
            problem={problem ? "That code wasn't found. Get a new one on the new device." : ""}
            onTyped$={none}
            onCode$={none}
            onYes$={none}
            onNo$={none}
            onRemove$={none}
            onWords$={none}
          />
        )}
        {tab.value === 2 && (
          <About
            version="2.0.0"
            versionSaid="Updates by itself"
            holochain="0.7.3"
            did="did:flowsta:uhCAkSamRiveraExampleKeyThatIsAsLongAsARealOne00000"
            since="December 3, 2025"
            open={open.value === "developers"}
            onFlip$={() => {
              open.value = open.value === "developers" ? null : "developers";
            }}
            onLink$={none}
          />
        )}
      </div>
    </div>
  );
});
