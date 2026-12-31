import { $, component$, noSerialize, useContext, useSignal, useStore, useVisibleTask$, type NoSerialize, type QRL } from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open as openLink } from "@tauri-apps/plugin-shell";
import { About } from "~/components/settings/About";
import { Devices, type DeviceAsking } from "~/components/settings/Devices";
import { General, type Going, type SettingsPart } from "~/components/settings/General";
import { Alert, type Tone } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { StillWorking } from "~/components/ui/StillWorking";
import { Tabs } from "~/components/ui/Tabs";
import { dayWords } from "~/lib/activity";
import { autoLockContext } from "~/lib/context";
import { claimError, codeHereError, removeError, wordsError, type DeviceRow, type DevicesProgress, type MoveStatus, type NewDevice, type Standing } from "~/lib/devices-list";
import { normalizeEmail } from "~/lib/email";
import { knocked, REMOVE_FAILED, settingsError, versionSaid, type KnockingSite, type Updates } from "~/lib/settings";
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
  const unread = useSignal(false);
  const said = useSignal<{ tone: Tone; title: string; more?: string } | null>(null);
  const problem = useSignal("");
  const going = useStore<Going & { devices?: boolean }>({});

  // General.
  const open = useSignal<SettingsPart | null>(null);
  const findable = useSignal<Findable>({ name: null, on: true });
  const messages = useSignal<Messages | null>(null);
  const messagesUnread = useSignal(false);
  const days = useSignal<{ on: boolean; waiting: boolean } | null>(null);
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
  const stopConfirm = useSignal<NoSerialize<() => void>>();
  const renaming = useSignal(false);
  /** Counts the codes given: one the person turned away from says nothing any more. */
  const given = useSignal(0);

  // About.
  const developers = useSignal(false);
  const holochain = useSignal("");

  const loadMe = $(async () => {
    const answer = await invoke<Me>("get_identity").catch(() => null);
    if (answer) me.value = answer;
    unread.value = !me.value;
  });
  const loadKnocks = $(async () => {
    const sites = await invoke<KnockingSite[]>("get_connected_sites").catch(() => null);
    if (sites) knocks.value = sites.filter(knocked).sort((a, b) => b.last_request - a.last_request);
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
  const loadMessages = $(async () => {
    const answer = await invoke<Messages>("get_contact_preference", { apiUrl: __API_URL__ }).catch(() => null);
    messagesUnread.value = !answer;
    if (answer) messages.value = answer;
  });
  const loadDays = $(async () => {
    const answer = await invoke<{ on: boolean; waiting: boolean }>("agreement_days").catch(() => null);
    if (answer) days.value = answer;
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

  const ask = $((what: DeviceAsking) => {
    [asking.value, problem.value] = [what, ""];
  });
  const add = $(async () => {
    // Asked again: this page may have opened this moment.
    canAdd.value = await invoke<boolean>("can_hand_over").catch(() => canAdd.value);
    await ask(canAdd.value ? { what: "code" } : { what: "words", why: "first" });
  });

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    now.value = Date.now();
    look.value = readTheme();
    // The devices light, Home and Your Data open this page at Devices.
    const toDevices = () => {
      try {
        const wanted = sessionStorage.getItem("settings-tab");
        if (!wanted) return;
        sessionStorage.removeItem("settings-tab");
        [tab.value, open.value, problem.value, said.value] = [DEVICES, null, "", null];
        if (wanted === "add-device") void add();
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
      void loadMessages();
      void loadDays();
    });
    let round = 0;
    const again = setInterval(() => {
      void (tab.value === DEVICES || waiting.value ? loadDevices() : loadKnocks());
      if (!me.value) void loadMe();
      // Once a minute: signing in for it is limited at Flowsta's side.
      if (++round % 12 !== 0 || me.value?.hosting_model !== "device-hosted") return;
      if (me.value.pending_email) void checkEmail();
      if (!messages.value) void loadMessages();
      if (!days.value || days.value.waiting) void loadDays();
    }, 5000);
    cleanup(() => {
      clearInterval(again);
      window.removeEventListener("open-devices-tab", toDevices);
    });
  });

  /**
   * One thing the person asked for. What went wrong is said where it was
   * asked, and at the top of the page once they have moved on from there.
   */
  const act = $(async (where: keyof typeof going, what: QRL<() => Promise<unknown>>, words: (e: unknown) => string = settingsError): Promise<boolean> => {
    if (going[where]) return false;
    [going[where], problem.value, said.value] = [true, "", null];
    try {
      await what();
      return true;
    } catch (e) {
      console.error(`Settings, ${where}:`, e);
      const there = where === "devices" ? tab.value === DEVICES : where === "leave" ? leaving.value !== null : tab.value === GENERAL && open.value === where && where !== "knocks";
      if (there) problem.value = words(e);
      else said.value = { tone: "bad", title: where === "password" ? "Your password was not changed" : where === "email" ? "Your email was not changed" : "That was not changed", more: words(e) };
      return false;
    } finally {
      going[where] = false;
    }
  });
  const changeEmail = $((next: string) =>
    act(
      "email",
      $(async () => {
        await invoke<EmailChange>("request_email_change", { apiUrl: __API_URL__, newEmail: normalizeEmail(next) });
        await loadMe();
      }),
    ),
  );
  /** Takes identities off this device. However it ends, the Vault is locked by then: a fresh page shows what is there. */
  const leave = $(async (command: "reset_vault" | "erase_device") => {
    if (going.leave) return;
    going.leave = true;
    clearSignaturesCache();
    try {
      await invoke(command);
    } catch (e) {
      console.error(`${command} did not finish:`, e);
      sessionStorage.setItem(REMOVE_FAILED, me.value?.display_name || (me.value?.web_username ? `@${me.value.web_username}` : "") || "your identity");
    }
    window.location.reload();
  });

  return (
    <div class="flex flex-col gap-5">
      <div class="flex min-h-[50px] flex-wrap items-center justify-between gap-3">
        <h1 class="m-0 font-display text-[clamp(30px,4vw,40px)] font-bold leading-tight tracking-[-0.03em] text-fg">Settings</h1>
        {tab.value === DEVICES && (
          <Button size={50} kind="primary" data-testid="device-add" onClick$={add}>
            Add a device
          </Button>
        )}
      </div>
      <Tabs
        label="What to show"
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

      {/* A dialog that is open says it itself. */}
      <StillWorking when={!asking.value && !!(going.email || going.findable || going.messages || going.days || going.devices)} />
      {tab.value !== DEVICES && unread.value && (
        <Alert tone="warn" title="Your settings could not be read yet" data-testid="settings-unread">
          Your Vault keeps trying, and they show up here by themselves.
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
          going={going}
          onEmail$={changeEmail}
          onEmailAgain$={async () => {
            if (me.value?.pending_email && (await changeEmail(me.value.pending_email))) said.value = { tone: "ok", title: "Sent again" };
          }}
          onEmailKeep$={() =>
            act(
              "email",
              $(async () => {
                await invoke("cancel_email_change", { apiUrl: __API_URL__ });
                await loadMe();
              }),
            )
          }
          onPassword$={async (current, next) => {
            const args = { currentPassword: current, newPassword: next };
            const done = await act("password", $(() => invoke("change_vault_password", args)));
            if (!done) return false;
            if (open.value === "password") open.value = null;
            said.value = { tone: "ok", title: "Your password is changed on this device", more: identities.value > 1 ? "Your other identities here keep theirs." : undefined };
            return done;
          }}
          username={findable.value.name}
          findable={findable.value.on}
          onFindable$={(on) => act("findable", $(async () => (findable.value = await invoke<Findable>("name_set_findable", { on }))))}
          messages={messages.value && { on: messages.value.enabled, possible: messages.value.deliverable }}
          messagesUnread={messagesUnread.value}
          onMessages$={(on) => act("messages", $(async () => (messages.value = await invoke<Messages>("set_contact_preference", { apiUrl: __API_URL__, enabled: on }))))}
          days={days.value}
          onDays$={(on) => act("days", $(async () => (days.value = await invoke<{ on: boolean; waiting: boolean }>("set_agreement_days", { apiUrl: __API_URL__, on }))))}
          autoLock={autoLock.value}
          onAutoLock$={(minutes) =>
            act(
              "lock",
              $(async () => {
                await invoke("set_auto_lock_minutes", { minutes });
                autoLock.value = minutes;
              }),
            )
          }
          hidden={hidden.value}
          onHidden$={(on) => act("hidden", $(async () => (hidden.value = await invoke<boolean | null>("set_hide_from_capture", { on }))))}
          knocks={knocks.value}
          onClear$={async (origin) => {
            await act("knocks", $(() => invoke("revoke_site", { origin })));
            await loadKnocks();
          }}
          look={look.value}
          onLook$={(choice) => {
            look.value = choice;
            chooseTheme(choice);
          }}
          autostart={autostart.value}
          onAutostart$={(on) =>
            act(
              "start",
              $(async () => {
                await invoke("set_autostart_enabled", { enabled: on });
                autostart.value = on;
              }),
            )
          }
          updates={updates.value}
          onUpdates$={(auto) => act("updates", $(async () => (updates.value = await invoke<Updates>("set_update_prefs", { auto }))))}
          onQuit={!/Linux/.test(navigator.userAgent)}
          identities={identities.value}
          name={me.value.display_name || (me.value.web_username ? `@${me.value.web_username}` : "this identity")}
          asking={leaving.value}
          onAsk$={(what) => {
            [leaving.value, problem.value] = [what, ""];
          }}
          onRemove$={() => leave("reset_vault")}
          onErase$={() => leave("erase_device")}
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
              "devices",
              $(async () => {
                const end = await listen<{ state: string; reason?: string }>("pair-status", (event) => {
                  if (event.payload.state === "waiting_for_approval") {
                    if (confirm.value) confirm.value = { ...confirm.value, heard: true };
                    return;
                  }
                  end();
                  stopConfirm.value = undefined;
                  confirm.value = null;
                  if (event.payload.state === "done") {
                    said.value = { tone: "ok", title: "This device is confirmed" };
                    void loadDevices();
                  } else said.value = { tone: "bad", title: "This device is not confirmed", more: codeHereError(event.payload.reason || "") };
                });
                stopConfirm.value = noSerialize(end);
                try {
                  confirm.value = { code: await invoke<string>("pair_confirm_begin", { apiUrl: __API_URL__ }), heard: false };
                } catch (e) {
                  end();
                  stopConfirm.value = undefined;
                  throw e;
                }
              }),
              codeHereError,
            )
          }
          onConfirmStop$={async () => {
            stopConfirm.value?.();
            [stopConfirm.value, confirm.value] = [undefined, null];
            await invoke("pair_cancel").catch(() => {});
          }}
          renaming={renaming.value}
          onRenaming$={(on) => {
            [renaming.value, problem.value] = [on, ""];
          }}
          onRename$={(name) =>
            act(
              "devices",
              $(async () => {
                await invoke("rename_this_device", { name });
                renaming.value = false;
                await loadDevices();
              }),
            )
          }
          asking={asking.value}
          onAsk$={async (what) => {
            // Turned away while the new device was being looked for.
            if (asking.value?.what === "code") [given.value, going.devices] = [given.value + 1, false];
            await ask(what);
          }}
          busy={!!going.devices}
          problem={problem.value}
          onTyped$={() => {
            problem.value = "";
          }}
          onCode$={async (code) => {
            const mine = ++given.value;
            [going.devices, problem.value] = [true, ""];
            try {
              const device = await invoke<NewDevice>("pair_claim", { apiUrl: __API_URL__, code });
              if (given.value === mine) asking.value = { what: "yes", device };
              else if (asking.value?.what !== "yes") await invoke("pair_decline").catch(() => {});
            } catch (e) {
              console.error("The new device was not found:", e);
              if (given.value !== mine) return;
              // Set up before it kept what a new device needs: the words fill that in.
              if (String(e).includes("needs_phrase_once")) asking.value = { what: "words", why: "first" };
              else problem.value = claimError(e);
            } finally {
              if (given.value === mine) going.devices = false;
            }
          }}
          onYes$={async () => {
            const device = asking.value?.what === "yes" ? asking.value.device : null;
            if (!device) return;
            await act(
              "devices",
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
              claimError,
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
              "devices",
              $(async () => {
                await invoke("device_remove", { apiUrl: __API_URL__, installId: device.install_id });
                window.dispatchEvent(new Event("devices-changed-here"));
              }),
              removeError,
            );
            if (done) [asking.value, said.value] = [null, { tone: "ok", title: `${device.name || "That device"} is removed` }];
            await loadDevices();
          }}
          onWords$={async (words) => {
            const why = asking.value?.what === "words" ? asking.value.why : null;
            const done = await act(
              "devices",
              $(async () => {
                const answer = await invoke<{ standing: Standing }>("use_recovery_phrase_once", { apiUrl: __API_URL__, mnemonic: words });
                [standing.value, canAdd.value] = [answer.standing, true];
              }),
              wordsError,
            );
            if (!done) return;
            asking.value = why === "first" ? { what: "code" } : null;
            if (why === "confirm") said.value = { tone: "ok", title: "This device is confirmed" };
            else if (why === "guard") said.value = { tone: "ok", title: standing.value.enrollment === "waiting" ? "Done. In 7 days, only you can add devices" : "Only you can add devices now" };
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
