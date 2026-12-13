/**
 * Settings → Devices: the devices of this identity, adding one with a code
 * shown on the new device, and removing one.
 */
import { component$, useSignal, useVisibleTask$, $ } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { GlassButton } from "~/components/common/GlassButton";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { Dialog } from "~/components/ui/Dialog";
import { StateMark, type Mark } from "~/components/ui/StateMark";

declare const __API_URL__: string;

import {
  deviceRow,
  isThisDevice,
  knownDevices,
  ownRow,
  type RowColor,
  type SaidHolds,
} from "~/lib/device-rules";

export interface DeviceRow {
  install_id: string;
  name: string;
  platform: string;
  added_at: number;
  state:
    | "this_device"
    | "this_device_setting_up"
    | "up_to_date"
    | "setting_up"
    | "last_synced"
    | "not_seen_since"
    | "needs_update"
    | "removed";
  /** Removed, and the removal is not yet on the identity's public record. */
  removing?: boolean;
  /** The later of the device's own record time and when this Vault last heard it directly (ms). */
  at?: number;
  /** When the device last wrote its own record (ms). */
  record_at?: number;
  /** When this Vault last heard it directly this session (ms), if it has. */
  heard_at?: number;
  /** With `needs_update`: which side runs the older Vault ("this": this device). */
  needs_update_side?: "it" | "this";
  /** The two exchange records on the older network until the update. */
  syncing_on_older?: boolean;
  /** It was heard while locked and still syncing. */
  locked?: boolean;
}

/** What a device holds (devices_progress): its private records and the
 *  other devices' backups it should keep, with how much is still to come. */
export interface Holds {
  records: number;
  backups_wanted: number;
  backups_pending: number;
  setting_up: boolean;
}
/** Where this identity's records are (move_status): the line they are on,
 *  and what the move to the 0.7 line carried and when, once it has. */
export interface MoveStatus {
  moved: boolean;
  marker: {
    moved_at_ms: number;
    private_records: number;
    signatures: number;
    revocations: number;
    thumbnails: number;
    born?: boolean;
    restored?: boolean;
    web_era_carried?: boolean;
    web_era_signatures?: number;
  } | null;
  running: boolean;
  last_pass: {
    private_06: number;
    private_present: number;
    private_written: number;
    signatures_06: number;
    signatures_carried: number;
    error: string | null;
    skipped: string | null;
  } | null;
  line: "V06" | "V07";
}

/** One line while a move is running or stuck; nothing once it is done (the
 *  move is an event: the Activity page carries it, with the counts). */
export function moveNote(m: MoveStatus | null): string {
  if (!m) return "";
  // An identity created on 1.7.0 or later was never anywhere else, and one
  // restored or added on this version had nothing here to move: nothing to say.
  if (m.marker?.born || m.marker?.restored) return "";
  if (m.moved) return "";
  if (
    m.running ||
    (m.last_pass && !m.last_pass.error && !m.last_pass.skipped)
  ) {
    const p = m.last_pass;
    const done = p ? p.private_present + p.private_written : 0;
    return p && p.private_06 > 0
      ? `Syncing your Vault to the new network: ${Math.min(done, p.private_06).toLocaleString()} of ${p.private_06.toLocaleString()} records so far. Nothing to do.`
      : "Syncing your Vault to the new network. Nothing to do.";
  }
  if (m.last_pass?.error)
    return "Your Vault has not synced to the new network yet. It tries again every minute, nothing to do.";
  return "";
}

export interface DevicesProgress {
  setting_up: boolean;
  mine: Holds;
  siblings: { install_id: string; holds: Holds; at: number }[];
  /** Backups this device is still getting, by the device that holds them. */
  fetching?: { install_id: string; backups: number; bytes: number }[];
  /** Seconds since this Vault first asked for its other devices this session. */
  session_secs?: number | null;
}

export function sizeText(bytes: number): string {
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
  if (bytes >= 1e6) return `${Math.round(bytes / 1e6)} MB`;
  return `${Math.max(1, Math.round(bytes / 1e3))} KB`;
}

/** What this device is still getting from the others, in plain words:
 *  "Getting 1 backup from Erics-MacBook-Air (58 KB)". Empty when nothing is. */
export function gettingText(
  fetching: DevicesProgress["fetching"],
  names: Record<string, string>,
): string {
  const parts = (fetching ?? [])
    .filter((f) => f.backups > 0)
    .map(
      (f) =>
        `${f.backups.toLocaleString()} backup${f.backups === 1 ? "" : "s"} from ${names[f.install_id] || "another device"} (${sizeText(f.bytes)})`,
    );
  if (parts.length === 0) return "";
  const list =
    parts.length === 1
      ? parts[0]
      : `${parts.slice(0, -1).join(", ")} and ${parts[parts.length - 1]}`;
  return `Getting ${list}`;
}

interface Standing {
  device: "unknown" | "registered" | "needs_confirming";
  enrollment: "none" | "waiting" | "in_force" | null;
}

interface NewDevice {
  name: string;
  platform: string;
  install_id: string;
}

const PLATFORM_NAMES: Record<string, string> = {
  windows: "Windows",
  macos: "Mac",
  linux: "Linux",
};

/** One row's words and colour, from the rules in ~/lib/device-rules:
 *  where the device is (from contact heard here), then whether the two hold
 *  the same (from what it said). Nothing is read from the list's own state
 *  word but which row is this device, removal and the update notice. */
export function rowView(
  d: DeviceRow,
  said: SaidHolds[],
  mine: number,
  now = Date.now(),
): {
  presence: string;
  sync: string | null;
  color: RowColor;
  offerRemove: boolean;
} {
  if (isThisDevice(d)) {
    const settingUp = d.state === "this_device_setting_up";
    return {
      presence: ownRow(settingUp),
      sync: null,
      color: settingUp ? "amber" : "green",
      offerRemove: false,
    };
  }
  return deviceRow(knownDevices([d], said)[0], mine, now);
}

export const ROW_TEXT: Record<RowColor, string> = {
  green: "text-ok",
  grey: "text-fg-2",
  amber: "text-warn",
};
/** The row's state as a shape: in sync, waiting, not syncing. */
const ROW_MARK: Record<RowColor, Mark> = {
  green: "ok",
  amber: "wait",
  grey: "off",
};

// Whole class string: Tailwind only emits the classes it can read literally.
const AREA =
  "v-focus w-full resize-none rounded-2xl border border-control-line bg-field px-[18px] py-3 text-[15px] text-fg placeholder:text-fg-2 placeholder:opacity-60";

function claimError(e: unknown): string {
  const msg = String(e);
  if (msg.includes("invalid_code"))
    return "That doesn't look like a code. It has three groups of four letters.";
  if (
    msg.includes("code_not_found") ||
    msg.includes("already_claimed") ||
    msg.includes("pair_timeout")
  )
    return "That code wasn't found. Get a new one on the new device.";
  if (msg.includes("code_mismatch") || msg.includes("pair_closed"))
    return "That code didn't match. Get a new one on the new device.";
  if (msg.includes("update_that_vault_first"))
    return "That device has an older Flowsta Vault. Update Flowsta Vault there first, then add it again.";
  if (msg.includes("needs_phrase_once"))
    return "Enter your recovery phrase once (above), then add the device.";
  if (msg.includes("api_unreachable"))
    return "Couldn't reach Flowsta. Check your connection, or use your recovery phrase on the new device.";
  return "That didn't work. Get a new code on the new device.";
}

export const DevicesTab = component$(() => {
  const devices = useSignal<DeviceRow[] | null>(null);
  const checking = useSignal(false);
  // Renaming this device (the record's name, shown on every device).
  const renaming = useSignal(false);
  const renameValue = useSignal("");
  const renameError = useSignal("");
  // A device this one knows has not been heard from yet this session (the
  // first quarter hour after unlock): the list is not confirmed yet.
  const reaching = useSignal(false);
  // How far a device being set up has got (its own word, sent directly).
  const progress = useSignal<DevicesProgress | null>(null);
  /** Where this identity's records are, and what the move carried. */
  const moveStatus = useSignal<MoveStatus | null>(null);
  // False on an identity set up before 1.6.0 until the phrase is typed once.
  const handoverReady = useSignal(true);
  const adding = useSignal(false);
  const code = useSignal("");
  const busy = useSignal(false);
  const error = useSignal("");
  const asking = useSignal<NewDevice | null>(null);
  const added = useSignal("");
  // The install id of the device just approved here, until it is listed.
  const addedInstall = useSignal("");
  const addedName = useSignal("");
  const stillWaiting = useSignal(false);
  const removing = useSignal<DeviceRow | null>(null);
  // How the account sees this device, and the one-time recovery phrase step.
  const standing = useSignal<Standing>({ device: "unknown", enrollment: null });
  const phraseOpen = useSignal(false);
  const phrase = useSignal("");
  const phraseError = useSignal("");
  const phraseDone = useSignal("");
  // Confirming this device from another one: the code to type there.
  const confirmCode = useSignal("");
  const confirmWaiting = useSignal(false);

  const confirmWithDevice = $(async () => {
    phraseError.value = "";
    busy.value = true;
    try {
      const { listen } = await import("@tauri-apps/api/event");
      const unlisten = await listen<{ state: string; reason?: string }>(
        "pair-status",
        (ev) => {
          if (ev.payload.state === "waiting_for_approval") {
            confirmWaiting.value = true;
            return;
          }
          unlisten();
          confirmCode.value = "";
          confirmWaiting.value = false;
          if (ev.payload.state === "done") {
            phraseDone.value = "Done. This device is confirmed.";
            load();
          } else {
            error.value = claimError(ev.payload.reason || "");
          }
        },
      );
      confirmCode.value = await invoke<string>("pair_confirm_begin", {
        apiUrl: __API_URL__,
      });
    } catch (e) {
      error.value = claimError(e);
    } finally {
      busy.value = false;
    }
  });

  const load = $(async () => {
    try {
      devices.value = await invoke<DeviceRow[]>("devices_list");
      moveStatus.value = await invoke<MoveStatus>("move_status").catch(
        () => null,
      );
      reaching.value = await invoke<boolean>("devices_checking").catch(
        () => false,
      );
      progress.value = await invoke<DevicesProgress>("devices_progress").catch(
        () => null,
      );
      // The chip shows the same list at the same moment.
      window.dispatchEvent(
        new CustomEvent("devices-listed", { detail: devices.value }),
      );
      // The device approved here has started: the waiting line goes.
      if (
        addedInstall.value &&
        devices.value.some(
          (d) => d.install_id === addedInstall.value && d.state !== "removed",
        )
      ) {
        const name =
          devices.value.find((d) => d.install_id === addedInstall.value)
            ?.name || "The new device";
        addedInstall.value = "";
        stillWaiting.value = false;
        added.value = `${name} is listed as one of your devices.`;
        setTimeout(() => {
          added.value = "";
        }, 8_000);
      }
    } catch {
      // The cells are still starting (minutes after opening): say so
      // rather than spin as if the list were a moment away.
      checking.value = true;
    }
    try {
      standing.value = await invoke<Standing>("device_standing");
    } catch {
      /* locked */
    }
    try {
      handoverReady.value = await invoke<boolean>("can_hand_over");
    } catch {
      /* locked */
    }
  });

  const submitPhrase = $(async () => {
    phraseError.value = "";
    busy.value = true;
    try {
      const done = await invoke<{ keys_added: boolean; standing: Standing }>(
        "use_recovery_phrase_once",
        {
          apiUrl: __API_URL__,
          mnemonic: phrase.value,
        },
      );
      standing.value = done.standing;
      handoverReady.value = true;
      phrase.value = "";
      phraseOpen.value = false;
      phraseDone.value =
        done.standing.enrollment === "waiting"
          ? "Done."
          : "Done. Only you can add devices now.";
    } catch (e) {
      phraseError.value = String(e);
    } finally {
      busy.value = false;
    }
  });
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    load();
    const id = setInterval(load, 5_000);
    cleanup(() => clearInterval(id));
  });

  const submitCode = $(async () => {
    error.value = "";
    added.value = "";
    busy.value = true;
    try {
      asking.value = await invoke<NewDevice>("pair_claim", {
        apiUrl: __API_URL__,
        code: code.value,
      });
    } catch (e) {
      error.value = claimError(e);
      // This device was set up before it kept the keys a new device needs:
      // the phrase fills them in.
      if (String(e).includes("needs_phrase_once")) phraseOpen.value = true;
    } finally {
      busy.value = false;
    }
  });

  const approve = $(async () => {
    const device = asking.value;
    busy.value = true;
    try {
      await invoke("pair_approve");
      window.dispatchEvent(new Event("devices-changed-here"));
      added.value = device ? `Waiting for ${device.name} to start...` : "";
      addedInstall.value = device?.install_id || "";
      addedName.value = device?.name || "";
      stillWaiting.value = false;
      // Two minutes change the sentence, never the state: the wait goes on
      // until the device is listed or the person closes the line.
      const waitingFor = addedInstall.value;
      setTimeout(() => {
        if (waitingFor && addedInstall.value === waitingFor)
          stillWaiting.value = true;
      }, 120_000);
      adding.value = false;
      code.value = "";
    } catch (e) {
      error.value = claimError(e);
    } finally {
      asking.value = null;
      busy.value = false;
      load();
    }
  });

  const decline = $(async () => {
    asking.value = null;
    await invoke("pair_decline").catch(() => {});
  });

  const remove = $(async () => {
    const device = removing.value;
    if (!device) return;
    busy.value = true;
    error.value = "";
    try {
      await invoke("device_remove", {
        apiUrl: __API_URL__,
        installId: device.install_id,
      });
      window.dispatchEvent(new Event("devices-changed-here"));
    } catch (e) {
      error.value = String(e).includes("api_unreachable")
        ? "Couldn't reach Flowsta. Removing a device needs a connection."
        : "That device could not be removed. Try again.";
    } finally {
      removing.value = null;
      busy.value = false;
      load();
    }
  });

  // The 24 words, used once: shown under "Who can add devices" and, on a
  // device the account wants confirmed, in place of the code.
  const phraseForm = (
    <>
      <p class="mb-3 text-sm text-fg-2">
        Your 24 words are used now and not kept.
      </p>
      <textarea
        class={`mb-3 ${AREA}`}
        rows={3}
        placeholder="word1 word2 word3 ... word24"
        value={phrase.value}
        onInput$={(e) => {
          phrase.value = (e.target as HTMLTextAreaElement).value;
          phraseError.value = "";
        }}
      />
      {phraseError.value && (
        <p class="mb-3 text-sm text-bad">{phraseError.value}</p>
      )}
      <div class="flex flex-wrap justify-end gap-2">
        <Button
          disabled={busy.value}
          onClick$={() => {
            phraseOpen.value = false;
            phrase.value = "";
            phraseError.value = "";
          }}
        >
          Cancel
        </Button>
        <Button
          kind="primary"
          disabled={busy.value || !phrase.value.trim()}
          onClick$={submitPhrase}
        >
          {busy.value ? "Checking..." : "Confirm"}
        </Button>
      </div>
    </>
  );

  return (
    <div class="flex flex-col gap-5">
      <Card>
        <div class="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
          <h3>
            <SectionLabel>Your devices</SectionLabel>
          </h3>
          {!adding.value && (
            <Button
              kind="primary"
              data-testid="device-add"
              onClick$={() => {
                adding.value = true;
                error.value = "";
                added.value = "";
              }}
            >
              Add a device
            </Button>
          )}
        </div>
        {moveNote(moveStatus.value) && (
          <p class="text-[13px] text-fg-2" data-testid="move-note">
            {moveNote(moveStatus.value)}
          </p>
        )}

        {adding.value && (
          <Inset class="flex flex-col gap-3">
            <h4>
              <SectionLabel>Add a device</SectionLabel>
            </h4>
            {!handoverReady.value && (
              <div
                class="rounded-2xl border border-warn-line bg-warn-soft px-[18px] py-3.5"
                data-testid="phrase-first"
              >
                <p class="mb-2 text-sm text-fg">
                  First, your recovery phrase - once. This identity was made
                  before devices could be added, and the phrase fills in what a
                  new device needs.
                </p>
                {phraseForm}
              </div>
            )}
            <ol class="list-decimal space-y-1 pl-5 text-[15px] text-fg-2">
              <li>
                On the new device, open Flowsta Vault and choose "I already have
                an identity", then "Use another device".
              </li>
              <li>It shows a code. Type it here and approve.</li>
            </ol>
            <input
              class="v-focus min-h-12 w-full max-w-xs rounded-full border border-control-line bg-field px-[18px] font-mono text-lg font-bold uppercase tracking-widest text-fg placeholder:text-fg-2 placeholder:opacity-60"
              placeholder="XXXX-XXXX-XXXX"
              data-testid="device-code"
              maxLength={20}
              value={code.value}
              onInput$={(e) => {
                code.value = (e.target as HTMLInputElement).value;
                error.value = "";
              }}
            />
            <div class="flex flex-wrap items-center justify-end gap-x-4 gap-y-2">
              <p class="min-w-[200px] flex-1 text-[13px] text-fg-2">
                Without this device to hand, the new device can use your
                recovery phrase instead.
              </p>
              <div class="flex flex-wrap justify-end gap-2">
                <Button
                  onClick$={() => {
                    adding.value = false;
                    code.value = "";
                    error.value = "";
                  }}
                >
                  Cancel
                </Button>
                <Button
                  kind="primary"
                  data-testid="device-code-submit"
                  disabled={
                    busy.value ||
                    !handoverReady.value ||
                    code.value.replace(/[^a-zA-Z]/g, "").length !== 12
                  }
                  onClick$={submitCode}
                >
                  {busy.value ? "Checking..." : "Continue"}
                </Button>
              </div>
            </div>
          </Inset>
        )}

        {error.value && <p class="text-sm text-bad">{error.value}</p>}
        {added.value && (
          <p class="flex items-center gap-2 text-sm text-info">
            {addedInstall.value && (
              <svg
                class="h-4 w-4 shrink-0 animate-spin"
                fill="none"
                viewBox="0 0 24 24"
                aria-hidden="true"
              >
                <circle
                  class="opacity-25"
                  cx="12"
                  cy="12"
                  r="10"
                  stroke="currentColor"
                  stroke-width="4"
                />
                <path
                  class="opacity-75"
                  fill="currentColor"
                  d="M4 12a8 8 0 018-8v4a4 4 0 00-4 4H4z"
                />
              </svg>
            )}
            <span>{added.value}</span>
          </p>
        )}
        {addedInstall.value && stillWaiting.value && (
          <p
            class="flex flex-wrap items-center gap-3 text-sm text-fg-2"
            data-testid="device-still-waiting"
          >
            <span>
              Still waiting. Check Flowsta Vault is open on{" "}
              {addedName.value || "the new device"}.
            </span>
            <Button
              onClick$={() => {
                added.value = "";
                addedInstall.value = "";
                stillWaiting.value = false;
              }}
            >
              Close
            </Button>
          </p>
        )}
        {phraseDone.value && (
          <p class="text-sm text-info">{phraseDone.value}</p>
        )}

        {/* The account does not count this device yet: one question fixes it. */}
        {standing.value.device === "needs_confirming" && !phraseOpen.value && (
          <div class="rounded-2xl border border-warn-line bg-warn-soft px-[18px] py-3.5">
            <p class="mb-1 text-[15px] font-extrabold text-fg">
              Confirm this device
            </p>
            {confirmCode.value ? (
              <>
                <p class="mb-2 text-sm text-fg">
                  Type this code on your other device: Settings, Devices, Add a
                  device.
                </p>
                <p class="mb-2 select-all rounded-[14px] border border-control-line bg-field py-3 text-center font-mono text-2xl font-bold tracking-widest text-fg">
                  {confirmCode.value}
                </p>
                <p class="text-[13px] text-fg-2">
                  {confirmWaiting.value
                    ? "Now choose Add device there."
                    : "Waiting for your other device..."}
                </p>
              </>
            ) : (
              <>
                <p class="mb-3 text-sm text-fg">
                  Your account does not count this device yet. Confirm it once:
                </p>
                <div class="flex flex-wrap justify-end gap-2">
                  <Button disabled={busy.value} onClick$={confirmWithDevice}>
                    Use another device
                  </Button>
                  <Button
                    kind="primary"
                    disabled={busy.value}
                    onClick$={() => {
                      phraseOpen.value = true;
                      phraseError.value = "";
                    }}
                  >
                    Use my recovery phrase
                  </Button>
                </div>
              </>
            )}
          </div>
        )}
        {phraseOpen.value && standing.value.device === "needs_confirming" && (
          <Inset>{phraseForm}</Inset>
        )}

        {devices.value === null ? (
          <p class="flex items-center gap-2 text-sm text-fg-2">
            <svg
              class="h-4 w-4 shrink-0 animate-spin"
              fill="none"
              viewBox="0 0 24 24"
              aria-hidden="true"
            >
              <circle
                class="opacity-25"
                cx="12"
                cy="12"
                r="10"
                stroke="currentColor"
                stroke-width="4"
              />
              <path
                class="opacity-75"
                fill="currentColor"
                d="M4 12a8 8 0 018-8v4a4 4 0 00-4 4H4z"
              />
            </svg>
            <span>
              {checking.value
                ? "Checking your devices - this takes a few minutes after opening."
                : "Loading your devices..."}
            </span>
          </p>
        ) : devices.value.length === 0 ? (
          <p class="text-sm text-fg-2">
            This device appears here once its network has started.
          </p>
        ) : (
          <ul class="flex flex-col gap-2.5">
            {devices.value.map((d) => {
              const v = rowView(
                d,
                progress.value?.siblings ?? [],
                progress.value?.mine.records ?? 0,
              );
              return (
                <li key={d.install_id}>
                  <Inset
                    selected={isThisDevice(d)}
                    class="flex flex-wrap items-center gap-x-3.5 gap-y-2"
                  >
                    <svg
                      class="h-6 w-6 shrink-0 text-label"
                      fill="none"
                      viewBox="0 0 24 24"
                      stroke="currentColor"
                      stroke-width="1.8"
                      stroke-linecap="round"
                      stroke-linejoin="round"
                      aria-hidden="true"
                    >
                      <rect x="3" y="4" width="18" height="12" rx="2" />
                      <path d="M8 20h8" />
                      <path d="M12 16v4" />
                    </svg>
                    <div class="min-w-0 flex-1">
                      {d.state === "this_device" && renaming.value ? (
                        <form
                          preventdefault:submit
                          class="flex flex-wrap items-center gap-2"
                          onSubmit$={async () => {
                            try {
                              renameError.value = "";
                              await invoke("rename_this_device", {
                                name: renameValue.value,
                              });
                              renaming.value = false;
                              devices.value = await invoke<DeviceRow[]>(
                                "devices_list",
                              ).catch(() => devices.value);
                            } catch (e) {
                              renameError.value = String(e).replace(
                                /^Error:\s*/,
                                "",
                              );
                            }
                          }}
                        >
                          <input
                            type="text"
                            maxLength={40}
                            value={renameValue.value}
                            onInput$={(_, el) => (renameValue.value = el.value)}
                            class="v-focus min-h-11 w-56 rounded-full border border-control-line bg-field px-[18px] text-[15px] text-fg"
                            aria-label="Device name"
                            data-testid="device-rename-input"
                          />
                          <Button
                            type="button"
                            onClick$={() => {
                              renaming.value = false;
                              renameError.value = "";
                            }}
                          >
                            Cancel
                          </Button>
                          <Button type="submit" kind="primary">
                            Save
                          </Button>
                          {renameError.value && (
                            <span class="text-xs text-warn">
                              {renameError.value}
                            </span>
                          )}
                        </form>
                      ) : (
                        <p
                          class={[
                            "truncate text-[17px] font-extrabold leading-snug",
                            d.state === "removed" ? "text-fg-2" : "text-fg",
                          ].join(" ")}
                        >
                          {d.name}
                          <span class="ml-2 text-[13px] font-normal text-fg-2">
                            {PLATFORM_NAMES[d.platform] || d.platform}
                          </span>
                          {d.state === "this_device" && (
                            <button
                              type="button"
                              class="v-focus ml-2 rounded-full text-[13px] font-bold text-link hover:text-link-hover"
                              data-testid="device-rename"
                              onClick$={() => {
                                renameValue.value = d.name;
                                renaming.value = true;
                              }}
                            >
                              Rename
                            </button>
                          )}
                        </p>
                      )}
                      {v.sync && (
                        <p
                          class="text-[13px] text-fg-2"
                          data-testid="device-sync"
                        >
                          {v.sync}
                        </p>
                      )}
                      {(d.state === "this_device" ||
                        d.state === "this_device_setting_up") &&
                        (() => {
                          const names = Object.fromEntries(
                            (devices.value ?? []).map((x) => [
                              x.install_id,
                              x.name,
                            ]),
                          );
                          const text = gettingText(
                            progress.value?.fetching,
                            names,
                          );
                          return text ? (
                            <p
                              class="text-[13px] text-fg-2"
                              data-testid="device-getting"
                            >
                              {text}
                            </p>
                          ) : null;
                        })()}
                      {d.state === "setting_up" &&
                        (() => {
                          const theirs = progress.value?.siblings.find(
                            (x) => x.install_id === d.install_id,
                          )?.holds;
                          const text =
                            theirs && theirs.backups_wanted > 0
                              ? `${sizeText(theirs.backups_wanted - theirs.backups_pending)} of ${sizeText(theirs.backups_wanted)} of app backups`
                              : "";
                          return text ? (
                            <p
                              class="text-[13px] text-fg-2"
                              data-testid="device-progress"
                            >
                              {text}
                            </p>
                          ) : null;
                        })()}
                    </div>
                    <span data-testid="device-presence">
                      <StateMark
                        mark={ROW_MARK[v.color]}
                        class="whitespace-normal!"
                      >
                        {v.presence}
                      </StateMark>
                    </span>
                    {d.state !== "this_device" &&
                      d.state !== "this_device_setting_up" &&
                      d.state !== "removed" && (
                        <Button
                          onClick$={() => {
                            removing.value = d;
                            error.value = "";
                          }}
                        >
                          Remove
                        </Button>
                      )}
                  </Inset>
                </li>
              );
            })}
          </ul>
        )}
        {devices.value !== null &&
          devices.value.length > 0 &&
          reaching.value && (
            <p
              class="flex items-center gap-2 text-[13px] text-fg-2"
              data-testid="devices-reaching"
            >
              <svg
                class="h-3.5 w-3.5 shrink-0 animate-spin"
                fill="none"
                viewBox="0 0 24 24"
                aria-hidden="true"
              >
                <circle
                  class="opacity-25"
                  cx="12"
                  cy="12"
                  r="10"
                  stroke="currentColor"
                  stroke-width="4"
                />
                <path
                  class="opacity-75"
                  fill="currentColor"
                  d="M4 12a8 8 0 018-8v4a4 4 0 00-4 4H4z"
                />
              </svg>
              <span>Checking with your other devices...</span>
            </p>
          )}

        {standing.value.device === "registered" &&
          standing.value.enrollment === "none" &&
          !(adding.value && !handoverReady.value) && (
            <Inset class="flex flex-col gap-2" data-testid="who-can-add">
              <h4>
                <SectionLabel>Who can add devices</SectionLabel>
              </h4>
              <p class="text-sm text-fg-2">
                Today: anyone with your Vault password on one of your devices,
                or an export of it.
              </p>
              <p class="text-sm text-fg-2">
                Enter your recovery phrase once and adding a device will need
                the phrase, or your approval on a device you already have. It
                takes effect in 7 days.
              </p>
              {phraseOpen.value ? (
                <div>{phraseForm}</div>
              ) : (
                <div class="flex justify-end">
                  <Button
                    disabled={busy.value}
                    onClick$={() => {
                      phraseOpen.value = true;
                      phraseError.value = "";
                    }}
                  >
                    Enter recovery phrase
                  </Button>
                </div>
              )}
            </Inset>
          )}
        {standing.value.device === "registered" &&
          standing.value.enrollment === "waiting" && (
            <p class="text-sm text-fg-2" data-testid="who-can-add">
              From 7 days after you entered your recovery phrase, adding a
              device needs the phrase or your approval on a device you already
              have.
            </p>
          )}

        <p class="text-[13px] text-fg-2">
          Your private data goes to every one of your devices. Your devices keep
          syncing while this Vault is locked. Unlock to approve anything.
        </p>
      </Card>

      {asking.value && (
        <Dialog
          title={`Add ${asking.value.name} (${PLATFORM_NAMES[asking.value.platform] || asking.value.platform}) as one of your devices?`}
        >
          <p class="text-[15px] leading-normal text-fg-2">
            It will be able to sign in and approve as you, and will keep a copy
            of your private data.
          </p>
          <div q:slot="actions" class="contents">
            <Button disabled={busy.value} onClick$={decline}>
              Cancel
            </Button>
            <Button
              kind="primary"
              data-testid="device-approve"
              disabled={busy.value}
              onClick$={approve}
            >
              {busy.value ? "Adding..." : "Add device"}
            </Button>
          </div>
        </Dialog>
      )}

      {removing.value && (
        <Dialog title={`Remove ${removing.value.name}?`}>
          <p class="text-[15px] leading-normal text-fg-2">
            It will no longer sign in or approve as you. It stops syncing the
            next time it is online. Anything already on it stays there.
          </p>
          <div q:slot="actions" class="contents">
            <Button
              disabled={busy.value}
              onClick$={() => {
                removing.value = null;
              }}
            >
              Cancel
            </Button>
            <GlassButton
              variant="danger"
              disabled={busy.value}
              onClick$={remove}
            >
              {busy.value ? "Removing..." : "Remove device"}
            </GlassButton>
          </div>
        </Dialog>
      )}
    </div>
  );
});
