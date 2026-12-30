import { $, component$, useContext, useSignal, useVisibleTask$, type QRL } from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open as openLink } from "@tauri-apps/plugin-shell";
import { About } from "~/components/settings/About";
import { Devices, type DeviceAsking } from "~/components/settings/Devices";
import { General, type SettingsPart } from "~/components/settings/General";
import { Alert, type Tone } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Tabs } from "~/components/ui/Tabs";
import { dayWords } from "~/lib/activity";
import { autoLockContext } from "~/lib/context";
import { claimError, wordsError, type DeviceRow, type DevicesProgress, type MoveStatus, type NewDevice, type Standing } from "~/lib/devices-list";
import { normalizeEmail } from "~/lib/email";
import { knocked, settingsError, versionSaid, type KnockingSite, type Updates } from "~/lib/settings";
import { clearSignaturesCache } from "~/lib/signatures-cache";
import { chooseTheme, readTheme, type ThemeChoice } from "~/lib/theme";

declare const __API_URL__: string;
declare const __APP_VERSION__: string;

const CODE = "https://github.com/WeAreFlowsta/flowsta-vault-app";
const TABS = ["General", "Devices", "About"];
const [GENERAL, DEVICES] = [0, 1];

interface Me {
  did: string;
  agent_pub_key: string;
  created_at: number;
  display_name: string | null;
  web_username: string | null;
  web_email: string | null;
  pending_email: string | null;
  hosting_model: string | null;
}
interface EmailChange {
  status: "pending" | "applied" | "current" | "expired" | "cancelled";
  email: string | null;
}
type Findable = { name: string | null; on: boolean };
type Messages = { enabled: boolean; deliverable: boolean };

/**
 * Settings: this page reads and does; what is shown is in
 * ~/components/settings and the rules behind it in ~/lib/settings and
 * ~/lib/devices-list.
 */
export default component$(() => {
  const autoLock = useContext(autoLockContext);
  const tab = useSignal(GENERAL);
  const now = useSignal(0);
  const me = useSignal<Me | null>(null);
  const said = useSignal<{ tone: Tone; title: string; more?: string } | null>(null);
  const problem = useSignal("");
  const busy = useSignal(false);

  // General.
  const open = useSignal<SettingsPart | null>(null);
  const findable = useSignal<Findable>({ name: null, on: true });
  const messages = useSignal<Messages | null>(null);
  const hidden = useSignal<boolean | null>(null);
  const knocks = useSignal<KnockingSite[]>([]);
  const look = useSignal<ThemeChoice>("dark");
  const autostart = useSignal(true);
  const updates = useSignal<Updates | null>(null);
  const identities = useSignal(1);
  const leaving = useSignal<"remove" | "erase" | null>(null);

  // Devices.
  const devices = useSignal<DeviceRow[] | null>(null);
  const starting = useSignal(false);
  const reaching = useSignal(false);
  const progress = useSignal<DevicesProgress | null>(null);
  const move = useSignal<MoveStatus | null>(null);
  const standing = useSignal<Standing>({ device: "unknown", enrollment: null });
  /** False on an identity set up before devices could be added, until the 24 words are typed once. */
  const canAdd = useSignal(true);
  const asking = useSignal<DeviceAsking>(null);
  const waiting = useSignal<{ install_id: string; name: string; long: boolean } | null>(null);
  const confirm = useSignal<{ code: string; heard: boolean } | null>(null);
  const renaming = useSignal(false);

  // About.
  const developers = useSignal(false);
  const holochain = useSignal("");

  const loadMe = $(async () => {
    const answer = await invoke<Me>("get_identity").catch(() => null);
    if (answer) me.value = answer;
  });
  const loadKnocks = $(async () => {
    const sites = await invoke<KnockingSite[]>("get_connected_sites").catch(() => null);
    if (sites) knocks.value = sites.filter((site) => !site.trusted && knocked(site.origin)).sort((a, b) => b.last_request - a.last_request);
  });
  const loadDevices = $(async () => {
    const list = await invoke<DeviceRow[]>("devices_list").catch(() => null);
    // The Vault's own records are still starting (minutes after opening).
    starting.value = !list;
    [move.value, reaching.value, progress.value] = await Promise.all([
      invoke<MoveStatus>("move_status").catch(() => null),
      invoke<boolean>("devices_checking").catch(() => false),
      invoke<DevicesProgress>("devices_progress").catch(() => null),
    ]);
    const [stands, can] = await Promise.all([invoke<Standing>("device_standing").catch(() => null), invoke<boolean>("can_hand_over").catch(() => null)]);
    if (stands) standing.value = stands;
    if (can !== null) canAdd.value = can;
    now.value = Date.now();
    if (!list) return;
    devices.value = list;
    // The devices light in the menu shows the same list at the same moment.
    window.dispatchEvent(new CustomEvent("devices-listed", { detail: list }));
    const here = waiting.value && list.find((d) => d.install_id === waiting.value!.install_id && d.state !== "removed");
    if (here) {
      waiting.value = null;
      said.value = { tone: "ok", title: `${here.name || "The new device"} is one of your devices now` };
    }
  });
  /** What became of an email change: also one made on the web, or a link opened while the Vault was closed. */
  const checkEmail = $(async () => {
    const pending = me.value?.pending_email;
    const answer = await invoke<EmailChange>("check_email_change", { apiUrl: __API_URL__ }).catch(() => null);
    if (answer?.status === "applied") said.value = { tone: "ok", title: `Your email is now ${answer.email}` };
    else if (pending && answer?.status === "expired") said.value = { tone: "warn", title: "The link was not opened in time", more: "Your email is as it was. You can start again." };
    else if (pending && answer?.status === "cancelled") said.value = { tone: "info", title: "The change was stopped. Your email is as it was" };
    await loadMe();
  });

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    now.value = Date.now();
    look.value = readTheme();
    // The devices light, Home and Your Data open this page at Devices.
    const toDevices = () => {
      try {
        if (sessionStorage.getItem("settings-tab") !== "devices") return;
        sessionStorage.removeItem("settings-tab");
        tab.value = DEVICES;
      } catch { /* no storage: the page opens at its start */ }
    };
    toDevices();
    window.addEventListener("open-devices-tab", toDevices);
    void loadDevices();
    void loadKnocks();
    void invoke<Findable>("name_findable").then((answer) => (findable.value = answer)).catch(() => {});
    void invoke<boolean | null>("get_hide_from_capture").then((answer) => (hidden.value = answer)).catch(() => {});
    void invoke<boolean>("get_autostart_enabled").then((answer) => (autostart.value = answer)).catch(() => {});
    void invoke<Updates>("update_status").then((answer) => (updates.value = answer)).catch(() => {});
    void invoke<unknown[]>("list_identities").then((list) => (identities.value = Math.max(1, list.length))).catch(() => {});
    void invoke<string>("holochain_version").then((answer) => (holochain.value = answer)).catch(() => {});
    void loadMe().then(() => {
      if (me.value?.hosting_model !== "device-hosted") return;
      void checkEmail();
      void invoke<Messages>("get_contact_preference", { apiUrl: __API_URL__ }).then((answer) => (messages.value = answer)).catch(() => {});
    });
    let round = 0;
    const again = setInterval(() => {
      void (tab.value === DEVICES || waiting.value ? loadDevices() : loadKnocks());
      // Once a minute: signing in for it is limited at Flowsta's side.
      if (++round % 12 === 0 && me.value?.hosting_model === "device-hosted" && me.value.pending_email) void checkEmail();
    }, 5000);
    cleanup(() => {
      clearInterval(again);
      window.removeEventListener("open-devices-tab", toDevices);
    });
  });

  /** One thing the person asked for: what went wrong is said where it was asked. */
  const act = $(async (what: QRL<() => Promise<unknown>>, words: "settings" | "claim" | "words" = "settings"): Promise<boolean> => {
    if (busy.value) return false;
    [busy.value, problem.value, said.value] = [true, "", null];
    try {
      await what();
      return true;
    } catch (e) {
      console.error("Settings:", e);
      problem.value = words === "claim" ? claimError(e) : words === "words" ? wordsError(e) : settingsError(e);
      return false;
    } finally {
      busy.value = false;
    }
  });
  /** A switch acts at once; when it cannot, it stays as it was and the page says so. */
  const flip = $(async (what: QRL<() => Promise<unknown>>) => {
    if (await act(what)) return;
    if (problem.value) [said.value, problem.value] = [{ tone: "bad", title: "That was not changed", more: problem.value }, ""];
  });
  const ask = $((what: DeviceAsking) => {
    [asking.value, problem.value] = [what, ""];
  });
  const changeEmail = $((next: string) =>
    act(
      $(async () => {
        await invoke<EmailChange>("request_email_change", { apiUrl: __API_URL__, newEmail: normalizeEmail(next) });
        await loadMe();
      }),
    ),
  );

  return (
    <div class="flex flex-col gap-5">
      <div class="flex min-h-[50px] flex-wrap items-center justify-between gap-3">
        <h1 class="m-0 font-display text-[clamp(30px,4vw,40px)] font-bold leading-tight tracking-[-0.03em] text-fg">Settings</h1>
        {tab.value === DEVICES && (
          <Button size={50} kind="primary" data-testid="device-add" onClick$={() => ask(canAdd.value ? { what: "code" } : { what: "words", why: "first" })}>
            Add a device
          </Button>
        )}
      </div>
      <Tabs
        data-testid="settings-tabs"
        items={TABS}
        active={tab.value}
        onPick$={(i) => {
          [tab.value, said.value, problem.value, open.value] = [i, null, "", null];
          if (i === DEVICES) void loadDevices();
        }}
      />
      {said.value && (
        <Alert key={said.value.title} tone={said.value.tone} title={said.value.title} data-testid="settings-said">
          {said.value.more ?? null}
        </Alert>
      )}

      {tab.value === GENERAL && me.value && (
        <General
          now={now.value}
          open={open.value}
          onOpen$={(part) => {
            [open.value, problem.value, said.value] = [open.value === part ? null : part, "", null];
          }}
          own={me.value.hosting_model === "device-hosted"}
          email={me.value.web_email ?? ""}
          pendingEmail={me.value.pending_email}
          problem={problem.value}
          busy={busy.value}
          onEmail$={changeEmail}
          onEmailAgain$={async () => {
            if (me.value?.pending_email && (await changeEmail(me.value.pending_email))) said.value = { tone: "ok", title: "Sent again" };
          }}
          onEmailKeep$={() =>
            act(
              $(async () => {
                await invoke("cancel_email_change", { apiUrl: __API_URL__ });
                await loadMe();
              }),
            )
          }
          onPassword$={async (current, next) => {
            const args = { currentPassword: current, newPassword: next };
            const done = await act($(() => invoke("change_vault_password", args)));
            if (done) [open.value, said.value] = [null, { tone: "ok", title: "Your password is changed on this device" }];
            return done;
          }}
          username={findable.value.name}
          findable={findable.value.on}
          onFindable$={(on) => flip($(async () => (findable.value = await invoke<Findable>("name_set_findable", { on }))))}
          messages={messages.value && { on: messages.value.enabled, possible: messages.value.deliverable }}
          onMessages$={(on) => flip($(async () => (messages.value = await invoke<Messages>("set_contact_preference", { apiUrl: __API_URL__, enabled: on }))))}
          autoLock={autoLock.value}
          onAutoLock$={(minutes) =>
            flip(
              $(async () => {
                await invoke("set_auto_lock_minutes", { minutes });
                autoLock.value = minutes;
              }),
            )
          }
          hidden={hidden.value}
          onHidden$={(on) => flip($(async () => (hidden.value = await invoke<boolean | null>("set_hide_from_capture", { on }))))}
          knocks={knocks.value}
          onClear$={async (origin) => {
            await flip($(() => invoke("revoke_site", { origin })));
            await loadKnocks();
          }}
          look={look.value}
          onLook$={(choice) => {
            look.value = choice;
            chooseTheme(choice);
          }}
          autostart={autostart.value}
          onAutostart$={(on) =>
            flip(
              $(async () => {
                await invoke("set_autostart_enabled", { enabled: on });
                autostart.value = on;
              }),
            )
          }
          updates={updates.value}
          onUpdates$={(auto) => flip($(async () => (updates.value = await invoke<Updates>("set_update_prefs", { auto }))))}
          identities={identities.value}
          name={me.value.display_name || (me.value.web_username ? `@${me.value.web_username}` : "this identity")}
          asking={leaving.value}
          onAsk$={(what) => {
            [leaving.value, problem.value] = [what, ""];
          }}
          onRemove$={async () => {
            // The Vault locks on one of the identities that stay: a fresh page shows its unlock screen.
            clearSignaturesCache();
            if (await act($(() => invoke("reset_vault")))) window.location.reload();
          }}
          onErase$={async () => {
            clearSignaturesCache();
            if (await act($(() => invoke("erase_device")))) window.location.reload();
          }}
        />
      )}

      {tab.value === DEVICES && (
        <Devices
          devices={devices.value}
          starting={starting.value}
          reaching={reaching.value}
          progress={progress.value}
          move={move.value}
          standing={standing.value}
          now={now.value}
          waiting={waiting.value}
          onStopWaiting$={() => {
            waiting.value = null;
          }}
          confirm={confirm.value}
          onConfirm$={() =>
            act(
              $(async () => {
                const end = await listen<{ state: string; reason?: string }>("pair-status", (event) => {
                  if (event.payload.state === "waiting_for_approval") {
                    if (confirm.value) confirm.value = { ...confirm.value, heard: true };
                    return;
                  }
                  end();
                  confirm.value = null;
                  if (event.payload.state === "done") {
                    said.value = { tone: "ok", title: "This device is confirmed" };
                    void loadDevices();
                  } else problem.value = claimError(event.payload.reason || "");
                });
                try {
                  confirm.value = { code: await invoke<string>("pair_confirm_begin", { apiUrl: __API_URL__ }), heard: false };
                } catch (e) {
                  end();
                  throw e;
                }
              }),
              "claim",
            )
          }
          renaming={renaming.value}
          onRenaming$={(on) => {
            [renaming.value, problem.value] = [on, ""];
          }}
          onRename$={(name) =>
            act(
              $(async () => {
                await invoke("rename_this_device", { name });
                renaming.value = false;
                await loadDevices();
              }),
            )
          }
          asking={asking.value}
          onAsk$={ask}
          busy={busy.value}
          problem={problem.value}
          onTyped$={() => {
            problem.value = "";
          }}
          onCode$={(code) =>
            act(
              $(async () => {
                try {
                  asking.value = { what: "yes", device: await invoke<NewDevice>("pair_claim", { apiUrl: __API_URL__, code }) };
                } catch (e) {
                  // Set up before it kept what a new device needs: the words fill that in.
                  if (!String(e).includes("needs_phrase_once")) throw e;
                  asking.value = { what: "words", why: "first" };
                }
              }),
              "claim",
            )
          }
          onYes$={async () => {
            const device = asking.value?.what === "yes" ? asking.value.device : null;
            if (!device) return;
            await act(
              $(async () => {
                await invoke("pair_approve");
                window.dispatchEvent(new Event("devices-changed-here"));
                waiting.value = { ...device, name: device.name || "the new device", long: false };
                // The time changes the sentence, never the state: the wait goes
                // on until the device is listed or the person closes it.
                setTimeout(() => {
                  if (waiting.value?.install_id === device.install_id) waiting.value = { ...waiting.value, long: true };
                }, 120_000);
              }),
              "claim",
            );
            asking.value = null;
            await loadDevices();
          }}
          onNo$={async () => {
            asking.value = null;
            await invoke("pair_decline").catch(() => {});
          }}
          onRemove$={async (device) => {
            const done = await act(
              $(async () => {
                await invoke("device_remove", { apiUrl: __API_URL__, installId: device.install_id });
                window.dispatchEvent(new Event("devices-changed-here"));
              }),
            );
            if (done) asking.value = null;
            await loadDevices();
          }}
          onWords$={async (words) => {
            const why = asking.value?.what === "words" ? asking.value.why : null;
            const done = await act(
              $(async () => {
                const answer = await invoke<{ standing: Standing }>("use_recovery_phrase_once", { apiUrl: __API_URL__, mnemonic: words });
                [standing.value, canAdd.value] = [answer.standing, true];
              }),
              "words",
            );
            if (!done) return;
            asking.value = why === "first" ? { what: "code" } : null;
            if (why === "confirm") said.value = { tone: "ok", title: "This device is confirmed" };
            else if (why === "guard" && standing.value.enrollment === "in_force") said.value = { tone: "ok", title: "Only you can add devices now" };
          }}
        />
      )}

      {tab.value !== GENERAL && tab.value !== DEVICES && me.value && (
        <About
          version={updates.value?.version ?? __APP_VERSION__}
          versionSaid={versionSaid(updates.value)}
          holochain={holochain.value}
          did={me.value.did}
          since={dayWords(me.value.created_at)}
          open={developers.value}
          onFlip$={() => {
            developers.value = !developers.value;
          }}
          onLink$={(to) => openLink(to === "code" ? CODE : to === "news" ? `${CODE}/releases` : `${__API_URL__}/did/${me.value!.agent_pub_key}`)}
        />
      )}
    </div>
  );
});

export const head: DocumentHead = {
  title: "Settings - Flowsta Vault",
};
