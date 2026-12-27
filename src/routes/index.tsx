import { $, component$, useContext, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";
import { Link, useNavigate } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-shell";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open as pickFiles } from "@tauri-apps/plugin-dialog";
import { CopyButton } from "~/components/ui/CopyButton";
import { PillButton } from "~/components/ui/PillButton";
import { Button } from "~/components/ui/Button";
import { Card, SectionLabel } from "~/components/ui/Card";
import { Alert } from "~/components/ui/Alert";
import { Band } from "~/components/ui/Band";
import { Field } from "~/components/ui/Field";
import { RichCard } from "~/components/ui/RichCard";
import { Row, RowNote, Rows, RowTitle, Skeleton } from "~/components/ui/Row";
import { Dialog } from "~/components/ui/Dialog";
import { Picture } from "~/components/ui/Picture";
import { useWaitingRows, WaitingList } from "~/components/home/Waiting";
import { CHANGE_USERNAME } from "~/components/shell/TopBar";
import { InvitesOnTheWay } from "~/components/home/InvitesOnTheWay";
import { GlassButton } from "~/components/common/GlassButton";
import Callout from "~/components/dashboard/Callout";
import ImageCropper from "~/components/sign-it/ImageCropper";
import { UpgradeAccountCard } from "~/components/vault/UpgradeAccountCard";
import { connectionStatusContext, devicesLightContext, pendingSignPathsContext, signaturesContext } from "~/lib/context";
import { NEW_AGREEMENT } from "~/lib/agreements";
import { allowanceNearlyUsed, asUsername, usernameProblem, usernameSay, USERNAME_MAX, type UsernameCheck } from "~/lib/home";
import { normalizeEmail, isValidEmail, emailsMatch, EMAIL_INVALID, EMAIL_MISMATCH } from "~/lib/email";
import { sizeText, type DevicesProgress, type DeviceRow } from "~/components/vault/DevicesTab";
import { arrivingFrom, asksForEmail, cardBars, cardWords, knownDevices, overviewCard, CONTINUE_HINT, type OtherDevice } from "~/lib/device-rules";
import { buildFeed, timeAgo, type ActivityLogEntry } from "~/lib/activity";


declare const __API_URL__: string;
declare const __WEB_URL__: string;

interface VaultIdentity {
  agent_pub_key: string;
  did: string;
  installed_app_ids: string[];
  created_at: number;
  display_name: string | null;
  profile_picture: string | null;
  web_email: string | null;
  joined_existing?: boolean;
  /** The person's answer to whether the identity is on another device they still have; null: not asked yet. */
  has_other_device?: boolean | null;
  /** Flowsta's confirmation of that address; null = not learned yet. */
  email_verified: boolean | null;
  web_username: string | null;
  web_agent_pub_key: string | null;
  hosting_model: string | null;
  pending_reconcile: boolean;
  pending_registration: boolean;
  registration_conflict: boolean;
}

interface BackupRecordSummary {
  counts_by_entry_type: Record<string, number>;
  total_records: number;
}

interface BackupStats {
  app_count: number;
  total_backups: number;
  total_size: number;
  apps: {
    app_name: string;
    last_backup_at: number;
    /** Latest backup's per-entry-type summary, if canonical-shape. */
    latest_summary?: BackupRecordSummary | null;
  }[];
}

interface LinkedApp {
  app_name: string;
  app_agent_pub_key: string;
  linked_at: number;
  client_id?: string | null;
}


export default component$(() => {
  const identity = useSignal<VaultIdentity | null>(null);
  // The Vault's own log (sign-ins, grants, changes) - the rest of the feed
  // is derived from signatures, backups and links.
  const activityLog = useSignal<ActivityLogEntry[]>([]);
  // Restored vault: re-enter the registered email (confirmed against the hash).
  const confirmEmailInput = useSignal("");
  const confirmEmailInput2 = useSignal("");
  const confirmEmailNote = useSignal("");
  const confirmEmailBusy = useSignal(false);
  // A device that joined is "being set up" until its first full round has
  // brought the other devices' profile, connections and app backups over
  // (a marker the round writes). The banner stays until then, including
  // while the cells are still starting.
  const settingUp = useSignal(false);
  // Whether the round has answered once: the email callout below waits for
  // that on a device that joined, so it does not flash before the answer.
  const setupKnown = useSignal(false);
  // How far it has got: this device's records and the backups it fetches,
  // against what the other devices say they hold.
  const setupProgress = useSignal<DevicesProgress | null>(null);
  // The identity's devices as this one knows them (names, contact heard
  // here, what each said it holds), read while this device is being set up
  // and afterwards too: a device heard later that holds more is said
  // plainly ("is back"). The card's rules are in ~/lib/device-rules.
  const otherDevices = useSignal<DeviceRow[]>([]);
  // Whether this device reaches the network; null until the backend says.
  const reachesNetwork = useSignal<boolean | null>(null);
  // When the count of records here last moved (ms), for "arriving slowly".
  const lastMoved = useSignal<{ records: number; at: number } | null>(null);
  const continuing = useSignal(false);
  const checkSettingUp = $(async () => {
    try {
      settingUp.value = await invoke<boolean>("joined_setup_pending");
      setupKnown.value = true;
      const progress = await invoke<DevicesProgress>("devices_progress").catch(() => null);
      setupProgress.value = progress;
      if (progress && lastMoved.value?.records !== progress.mine.records) {
        lastMoved.value = { records: progress.mine.records, at: Date.now() };
      }
      otherDevices.value = await invoke<DeviceRow[]>("devices_list").catch(() => [] as DeviceRow[]);
      reachesNetwork.value = await invoke<boolean | null>("reaches_network").catch(() => null);
    } catch { /* locked */ }
  });
  const answerOtherDevice = $(async (yes: boolean) => {
    try {
      await invoke("set_has_other_device", { yes });
      if (identity.value) identity.value = { ...identity.value, has_other_device: yes };
      await checkSettingUp();
    } catch { /* locked: the card stays and asks again */ }
  });
  const continueWithout = $(async () => {
    continuing.value = true;
    try {
      await invoke("continue_without_other_device");
      await checkSettingUp();
    } catch { /* locked */ }
    continuing.value = false;
  });
  // Another install of this identity runs as the identity's own key, as
  // this one does (both set up from the phrase before 1.6.0): each keeps
  // its own copy of the private data and the two do not sync. The notice
  // offers this computer a key of its own.
  const sameKey = useSignal<{ elsewhere: boolean; carrying: boolean; told_by_other?: boolean } | null>(null);
  const ownKeyBusy = useSignal(false);
  const ownKeyNote = useSignal("");
  const ownKeyAsksPhrase = useSignal(false);
  const ownKeyPhrase = useSignal("");
  const ownKeyDone = useSignal(false);
  const checkSameKey = $(async () => {
    sameKey.value = await invoke<{ elsewhere: boolean; carrying: boolean; told_by_other?: boolean }>("same_key_status").catch(() => null);
  });
  const giveOwnKey = $(async () => {
    if (ownKeyBusy.value) return;
    ownKeyBusy.value = true;
    ownKeyNote.value = "";
    try {
      await invoke<number>("give_this_computer_its_own_key", {
        apiUrl: __API_URL__,
        mnemonic: ownKeyAsksPhrase.value ? ownKeyPhrase.value : null,
      });
      ownKeyPhrase.value = "";
      ownKeyAsksPhrase.value = false;
      ownKeyDone.value = true;
    } catch (e) {
      const msg = String(e);
      if (msg.includes("needs_phrase")) {
        ownKeyAsksPhrase.value = true;
      } else {
        ownKeyNote.value = msg.includes("phrase_mismatch")
          ? "That is not this identity's recovery phrase."
          : msg.includes("api_unreachable")
            ? "Couldn't reach Flowsta. Are you online?"
            : msg.includes("still_moving")
              ? "Flowsta Vault is still moving your data to its new version. Try again in a few minutes."
              : msg.includes("not_ready") || msg.includes("already_running")
                ? "Flowsta Vault is still starting. Try again in a minute."
                : "That did not work, and nothing was changed. Try again in a minute.";
      }
    } finally {
      ownKeyBusy.value = false;
      await checkSameKey();
    }
  });
  // Defined before the task below uses it: the optimizer does not pass a
  // QRL declared later into a task, which then fails on the bare name.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ cleanup }) => {
    const unlisten = await listen("activity-recorded", async () => {
      activityLog.value = await invoke<ActivityLogEntry[]>("get_activity", { limit: 20 }).catch(() => []);
    });
    const unlistenProfile = await listen("profile-changed", async () => {
      try { identity.value = await invoke<VaultIdentity>("get_identity"); } catch { /* locked */ }
    });
    const unlistenDevices = await listen("devices-changed", checkSettingUp);
    const unlistenSetup = await listen("setup-complete", checkSettingUp);
    checkSettingUp();
    checkSameKey();
    const everyHalfMinute = setInterval(() => { if (settingUp.value) checkSettingUp(); checkSameKey(); }, 30_000);
    cleanup(() => { unlisten(); unlistenProfile(); unlistenDevices(); unlistenSetup(); clearInterval(everyHalfMinute); });
  });
  const backupStats = useSignal<BackupStats | null>(null);
  const linkedApps = useSignal<LinkedApp[]>([]);
  const loading = useSignal(true);
  // Plan/quota status - public endpoint, keyed to the account the
  // subscription is attached to. Upgrading is a web (Stripe) flow.
  const planInfo = useSignal<{ tier: string; used: number; limit: number } | null>(null);
  // Restore-or-fresh question after an identity restore: while pending,
  // the bridge refuses third-party backup writes.
  const restoreChoicePending = useSignal(false);
  const resolvingChoice = useSignal(false);
  const startFresh = $(async () => {
    resolvingChoice.value = true;
    try {
      await invoke("resolve_restore_choice");
      restoreChoicePending.value = false;
    } finally {
      resolvingChoice.value = false;
    }
  });
  // Offline-create email collision: retry with a different address.
  const conflictEmail = useSignal("");
  const conflictEmail2 = useSignal("");
  const conflictBusy = useSignal(false);
  const conflictNote = useSignal("");
  const retryRegistrationEmail = $(async () => {
    const email = normalizeEmail(conflictEmail.value);
    if (!isValidEmail(email)) {
      conflictNote.value = EMAIL_INVALID;
      return;
    }
    if (!emailsMatch(email, conflictEmail2.value)) {
      conflictNote.value = EMAIL_MISMATCH;
      return;
    }
    conflictBusy.value = true;
    conflictNote.value = "";
    try {
      await invoke("update_pending_registration_email", {
        apiUrl: __API_URL__,
        email,
      });
      conflictNote.value = "";
      conflictEmail.value = "";
      conflictEmail2.value = "";
      identity.value = await invoke<VaultIdentity>("get_identity");
    } catch (e) {
      conflictNote.value = String(e).includes("email_already_registered")
        ? "That address is registered to another account too - try a different one."
        : String(e);
    } finally {
      conflictBusy.value = false;
    }
  });
  // Plan fetch is retryable: it aborts fast while offline (fire-drill
  // finding) and re-runs when connectivity returns or the profile syncs.
  const fetchPlan = $(async () => {
    const id = identity.value;
    if (!id) return;
    try {
      const key = id.hosting_model === "device-hosted"
        ? id.agent_pub_key
        : (id.web_agent_pub_key || id.agent_pub_key);
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), 5000);
      const resp = await fetch(
        `${__API_URL__}/api/v1/sign-it/quota/by-agent?agent_pub_key=${encodeURIComponent(key)}`,
        { cache: "no-store", signal: controller.signal },
      );
      clearTimeout(timer);
      if (resp.ok) {
        const q = await resp.json();
        planInfo.value = { tier: q.tier || "free", used: q.used ?? 0, limit: q.limit ?? 0 };
      }
    } catch { /* offline - plan card shows a dash */ }
  });

  // Username claim/change - the registrar lives server-side (uniqueness,
  // login lookup, the public URL, billing tiers); the command authenticates
  // with a vault-grant and mirrors the result on-device.
  const usernameEditing = useSignal(false);
  const usernameInput = useSignal("");
  const usernameBusy = useSignal(false);
  const usernameError = useSignal("");
  // Set when a claim is refused for an unverified email - offers resend.
  const usernameNeedsVerify = useSignal(false);
  const resendBusy = useSignal(false);
  const resendNote = useSignal("");
  // After a phrase restore the vault doesn't know the email (the server
  // holds only a hash) - the user types it, the API verifies it against
  // the hash, and we remember it on success.
  const resendEmailInput = useSignal("");
  const resendEmailInput2 = useSignal("");

  // Copy-link feedback on the profile link row.
  const copiedLink = useSignal(false);
  const copyProfileLink = $(async () => {
    const u = identity.value?.web_username;
    if (!u) return;
    try {
      await navigator.clipboard.writeText(`${__WEB_URL__}/${u}`);
      copiedLink.value = true;
      setTimeout(() => (copiedLink.value = false), 1800);
    } catch { /* clipboard unavailable - the link itself still opens */ }
  });
  // The verify-first step reads the Vault's cached flag; while it says
  // "not verified" the person may have clicked the emailed link since, so
  // ask once on arrival and again on "check again".
  const verifyChecking = useSignal(false);
  const verifyChecked = useSignal(false);
  const checkVerified = $(async () => {
    if (verifyChecking.value) return;
    verifyChecking.value = true;
    try {
      const v = await invoke<boolean | null>("refresh_email_verified");
      if (identity.value && v !== null) {
        identity.value = { ...identity.value, email_verified: v };
        if (v) usernameNeedsVerify.value = false;
      }
    } catch { /* offline - the cached state stands */ }
    finally { verifyChecking.value = false; }
  });
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track }) => {
    const id = track(() => identity.value);
    if (!id || verifyChecked.value) return;
    if (id.hosting_model === "device-hosted" && id.email_verified !== true && !id.web_username) {
      verifyChecked.value = true;
      checkVerified();
    }
  });

  // In-app profile edits - name inline, picture via the cropper modal.
  const nameInput = useSignal("");
  const nameBusy = useSignal(false);
  const nameError = useSignal("");
  const avatarImage = useSignal<string | null>(null);
  const avatarCanvas = useSignal<HTMLCanvasElement | null>(null);
  const avatarBusy = useSignal(false);
  const avatarError = useSignal("");

  // Push the edit to the server's public-profile cache (what flowsta.com/<u>
  // and Sign It verification enrichment show). Best-effort: the Vault write
  // is canonical; offline just means the cache catches up on a later edit.
  const refreshServerProfile = $(async (body: { displayName?: string; profilePicture?: string }) => {
    try {
      const grant = await invoke<{ token: string }>("vault_grant_login", {
        apiUrl: __API_URL__,
      });
      const path = body.profilePicture ? "/auth/profile-picture" : "/auth/profile";
      await fetch(`${__API_URL__}${path}`, {
        method: "PUT",
        headers: {
          "content-type": "application/json",
          authorization: `Bearer ${grant.token}`,
        },
        body: JSON.stringify(body),
      });
    } catch { /* offline - cache refreshes on a later edit */ }
  });

  const saveDisplayName = $(async () => {
    const n = nameInput.value.trim();
    if (!n || nameBusy.value) return;
    nameBusy.value = true;
    nameError.value = "";
    try {
      await invoke("update_local_profile", { displayName: n });
      if (identity.value) identity.value = { ...identity.value, display_name: n };
      await refreshServerProfile({ displayName: n });
    } catch (e) {
      nameError.value = `${e}`;
    } finally {
      nameBusy.value = false;
    }
  });

  const handleAvatarChosen = $((_: Event, el: HTMLInputElement) => {
    const file = el.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = (e) => {
      avatarImage.value = e.target?.result as string;
    };
    reader.readAsDataURL(file);
    el.value = "";
  });

  const saveAvatar = $(async () => {
    if (!avatarCanvas.value || avatarBusy.value) return;
    avatarBusy.value = true;
    avatarError.value = "";
    try {
      const pic = avatarCanvas.value.toDataURL("image/jpeg", 0.85);
      await invoke("update_local_profile", { profilePicture: pic });
      if (identity.value) identity.value = { ...identity.value, profile_picture: pic };
      avatarImage.value = null;
      avatarCanvas.value = null;
      await refreshServerProfile({ profilePicture: pic });
    } catch (e) {
      avatarError.value = `${e}`;
    } finally {
      avatarBusy.value = false;
    }
  });

  const resendVerification = $(async () => {
    if (resendBusy.value) return;
    const typed = !identity.value?.web_email;
    const email = identity.value?.web_email || normalizeEmail(resendEmailInput.value);
    if (!email) {
      resendNote.value = "Enter your account email above first.";
      return;
    }
    if (typed && !isValidEmail(email)) {
      resendNote.value = EMAIL_INVALID;
      return;
    }
    if (typed && !emailsMatch(email, resendEmailInput2.value)) {
      resendNote.value = EMAIL_MISMATCH;
      return;
    }
    resendBusy.value = true;
    resendNote.value = "";
    try {
      const grant = await invoke<{ token: string }>("vault_grant_login", {
        apiUrl: __API_URL__,
      });
      const resp = await fetch(`${__API_URL__}/auth/resend-verification`, {
        method: "POST",
        headers: {
          "content-type": "application/json",
          authorization: `Bearer ${grant.token}`,
        },
        body: JSON.stringify({ email }),
      });
      const data = await resp.json().catch(() => null);
      if (resp.ok) {
        resendNote.value = `Verification email sent to ${email} - click the link, then claim your username.`;
        // The API accepted it (hash-verified) - remember it in the vault.
        if (!identity.value?.web_email) {
          try {
            await invoke("set_web_email", { email });
            if (identity.value) {
              identity.value = { ...identity.value, web_email: email };
            }
          } catch (e) {
            console.warn("Could not persist email to vault config:", e);
          }
        }
      } else if (data?.error === "email_mismatch") {
        resendNote.value =
          "That address doesn't match the one this account registered with.";
      } else {
        resendNote.value =
          data?.error || "Could not send the verification email. Try again in a few minutes.";
      }
    } catch (e) {
      resendNote.value = `${e}`;
    } finally {
      resendBusy.value = false;
    }
  });

  const claimUsername = $(async () => {
    const u = usernameInput.value.trim().toLowerCase();
    if (!u || usernameBusy.value) return;
    usernameBusy.value = true;
    usernameError.value = "";
    try {
      const confirmed = await invoke<string>("claim_web_username", {
        apiUrl: __API_URL__,
        username: u,
      });
      if (identity.value) {
        identity.value = { ...identity.value, web_username: confirmed };
      }
      usernameEditing.value = false;
      usernameInput.value = "";
    } catch (e) {
      usernameError.value = `${e}`;
      usernameNeedsVerify.value = `${e}`.toLowerCase().includes("verify your email");
    } finally {
      usernameBusy.value = false;
    }
  });

  // Shared signatures store from layout - count + last-known list are
  // already populated from cache by the time the user reaches Overview.
  const sigStore = useContext(signaturesContext);
  const connectionStatus = useContext(connectionStatusContext);

  // Back online with an empty plan card (offline unlock / fire-drill
  // reconnect): fetch it now instead of waiting for a page reload.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track }) => {
    const status = track(() => connectionStatus.value);
    if (status === "online" && planInfo.value === null) {
      fetchPlan();
    }
  });

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ cleanup }) => {
    try {
      const [id, stats, apps, choicePending, log] = await Promise.all([
        invoke<VaultIdentity>("get_identity"),
        invoke<BackupStats>("get_backup_stats"),
        invoke<LinkedApp[]>("get_linked_third_party_apps"),
        invoke<boolean>("restore_choice_pending").catch(() => false),
        invoke<ActivityLogEntry[]>("get_activity", { limit: 20 }).catch(() => []),
      ]);
      identity.value = id;
      backupStats.value = stats;
      linkedApps.value = apps;
      activityLog.value = log;
      restoreChoicePending.value = choicePending;
      // Paint NOW - everything above is local. The plan fetch below is
      // network-bound and must never hold the identity render hostage: on
      // a black-holed API (fire-drill finding) an untimed fetch hangs for
      // the OS TCP retry cycle and the page sat in its loading skeleton
      // for minutes.
      loading.value = false;
      await fetchPlan();
    } catch {
      // Vault might be locked
    } finally {
      loading.value = false;
    }

    // Refresh identity when the profile changes - synced from the web
    // account, edited in-app, or written via an approved bridge request.
    const refreshIdentity = async () => {
      try {
        identity.value = await invoke<VaultIdentity>("get_identity");
        fetchPlan();
      } catch { /* ignore */ }
    };
    const unlisten = await listen("profile-synced", refreshIdentity);
    // Bridge-approved edits carry the changed fields; push them to the
    // server's public-profile cache through the same best-effort path an
    // in-app edit uses. In-app edits emit an empty payload (their caller
    // already refreshed the cache) - nothing to push then.
    const unlistenEdit = await listen<{ display_name?: string; profile_picture?: string }>(
      "profile-updated",
      async (event) => {
        await refreshIdentity();
        const changed = event.payload ?? {};
        if (changed.display_name) {
          await refreshServerProfile({ displayName: changed.display_name });
        }
        if (changed.profile_picture) {
          await refreshServerProfile({ profilePicture: changed.profile_picture });
        }
      },
    );
    cleanup(() => unlisten());
    cleanup(() => unlistenEdit());

    // Keep the connected-apps list live: the IPC server emits these when an app
    // links or is revoked, so refetch instead of waiting for a manual reload.
    const refreshApps = async () => {
      try {
        linkedApps.value = await invoke<LinkedApp[]>("get_linked_third_party_apps");
      } catch { /* Vault may be locked */ }
    };
    const unlistenAdded = await listen("linked-app-added", refreshApps);
    const unlistenRevoked = await listen("linked-app-revoked", refreshApps);
    cleanup(() => unlistenAdded());
    cleanup(() => unlistenRevoked());
  });

  // ---- Home in the new look ----
  const nav = useNavigate();
  // Everything that needs the person, in one list.
  const waiting = useWaitingRows();
  const devicesLight = useContext(devicesLightContext);
  // The name opens what is behind it: the name itself, the picture, the
  // profile link and the permanent ID.
  const profileOpen = useSignal(false);
  const copiedName = useSignal(false);

  // The line under the username field: asked half a second after typing stops.
  const usernameCheck = useSignal<UsernameCheck | "checking" | "offline" | "failed" | null>(null);
  const checkToken = useSignal("");
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track, cleanup }) => {
    const typed = track(() => usernameInput.value);
    const status = track(() => connectionStatus.value);
    if (usernameProblem(typed) !== null) {
      usernameCheck.value = null;
      return;
    }
    if (status !== "online") {
      usernameCheck.value = "offline";
      return;
    }
    usernameCheck.value = "checking";
    let stale = false;
    const timer = setTimeout(async () => {
      const ask = async () => {
        if (!checkToken.value) {
          const grant = await invoke<{ token: string }>("vault_grant_login", { apiUrl: __API_URL__ });
          checkToken.value = grant.token;
        }
        return fetch(`${__API_URL__}/api/v1/community/username/check`, {
          method: "POST",
          headers: { "content-type": "application/json", authorization: `Bearer ${checkToken.value}` },
          body: JSON.stringify({ username: asUsername(typed) }),
        });
      };
      try {
        let resp = await ask();
        if (resp.status === 401 || resp.status === 403) {
          // The pass ran out while the person was thinking: one new one.
          checkToken.value = "";
          resp = await ask();
        }
        const data = resp.ok ? ((await resp.json()) as UsernameCheck) : null;
        if (!stale) usernameCheck.value = data && typeof data.available === "boolean" ? data : "failed";
      } catch {
        if (!stale) usernameCheck.value = "failed";
      }
    }, 500);
    cleanup(() => {
      stale = true;
      clearTimeout(timer);
    });
  });

  // "Change username" in the person's menu: the band asks, with its warning.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    const start = () => {
      try {
        if (!sessionStorage.getItem(CHANGE_USERNAME)) return;
        sessionStorage.removeItem(CHANGE_USERNAME);
      } catch { /* no storage: the event alone is the word */ }
      usernameInput.value = "";
      usernameError.value = "";
      usernameEditing.value = true;
    };
    start();
    window.addEventListener(CHANGE_USERNAME, start);
    cleanup(() => window.removeEventListener(CHANGE_USERNAME, start));
  });

  // Files dropped on Home, or picked from its first card, go to Creations.
  const pendingSignPaths = useContext(pendingSignPathsContext);
  const filesOver = useSignal(false);
  const signFiles = $(async (paths: string[]) => {
    const files = paths.filter((p) => !p.toLowerCase().endsWith(".flowsta-agreement"));
    if (files.length === 0) return;
    pendingSignPaths.value = files;
    await nav("/sign-it/");
  });
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    const unlisten = getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === "enter" || event.payload.type === "over") filesOver.value = true;
      else {
        filesOver.value = false;
        if (event.payload.type === "drop") signFiles(((event.payload as { paths?: string[] }).paths ?? []) as string[]);
      }
    });
    cleanup(() => {
      unlisten.then((un) => un());
    });
  });

  if (loading.value) {
    return (
      <div class="flex flex-col gap-5" data-testid="home-loading">
        <div class="v-card rounded-[28px] px-10 py-12">
          <Skeleton lines={3} class="max-w-md" />
        </div>
        <div class="grid gap-5 sm:grid-cols-2">
          <div class="v-card rounded-3xl p-7"><Skeleton lines={2} /></div>
          <div class="v-card rounded-3xl p-7"><Skeleton lines={2} /></div>
        </div>
      </div>
    );
  }

  const id = identity.value;
  if (!id) return null;

  const sigsLoaded = sigStore.loaded.value;
  const currentSigs = sigStore.signatures.value.filter((s: any) => !(s as any).superseded_by);
  const sigCount = currentSigs.length;
  // Lately: the newest three of the Vault's log, signatures, backups and
  // connected apps. The Activity page has all of it.
  const lately = buildFeed({
    log: activityLog.value,
    sigs: currentSigs,
    sigsLoaded,
    stats: backupStats.value,
    linkedApps: linkedApps.value,
  }).slice(0, 3);
  // What this device knows, and the card that follows from it. No timer
  // changes the card's state; five quiet minutes change one sentence.
  const now = Date.now();
  const answer: OtherDevice = identity.value?.has_other_device == null ? null : identity.value.has_other_device ? "yes" : "no";
  const joined = !!identity.value?.joined_existing;
  const others = knownDevices(otherDevices.value, setupProgress.value?.siblings ?? []);
  const mine = setupProgress.value?.mine.records ?? 0;
  const arriving = arrivingFrom(others, mine, now);
  const card = identity.value?.hosting_model === "device-hosted"
    ? overviewCard({
        joined,
        settingUp: settingUp.value,
        known: setupKnown.value,
        answer,
        online: reachesNetwork.value,
        others,
        arriving,
        quietSecs: lastMoved.value ? Math.floor((now - lastMoved.value.at) / 1000) : null,
        mine,
        backupsPending: setupProgress.value?.mine.backups_pending ?? 0,
        sessionSecs: setupProgress.value?.session_secs ?? null,
        now,
      })
    : null;
  const words = card ? cardWords(card) : null;
  const emailView = { webEmail: identity.value?.web_email ?? null, joined, settingUp: settingUp.value, known: setupKnown.value };

  const web = __WEB_URL__.replace(/^https?:\/\//, "");
  const deviceHosted = id.hosting_model === "device-hosted";
  const needsVerify = deviceHosted && (id.email_verified === false || usernameNeedsVerify.value);
  const TEXT_INPUT = "v-focus rounded-full border border-control-line bg-field px-[18px] py-2.5 text-sm text-fg placeholder:text-fg-2";

  // What the band asks for, where the username will stand: nothing once
  // there is one (unless it is being changed), the email first while it is
  // not confirmed, else the field.
  const changing = usernameEditing.value && !!id.web_username;
  const asks: "nothing" | "confirm" | "email" | "name" =
    id.web_username && !usernameEditing.value
      ? "nothing"
      : needsVerify && !usernameEditing.value && (id.web_email || !joined)
        ? id.web_email
          ? "confirm"
          : "email"
        : "name";
  const online = connectionStatus.value === "online";
  const say = usernameSay(usernameInput.value, online ? usernameCheck.value : "offline", web, id.web_username);
  const inSync = devicesLight.value.color === "green" ? `${devicesLight.value.label} in sync` : null;
  const nearlyUsed = allowanceNearlyUsed(planInfo.value);

  return (
    <div class="flex flex-col gap-5">
      {/* Who you are: the name, the username, and your picture large on the
          right. The profile link and the permanent ID are behind the name. */}
      <Band id={id.did} data-testid="home-band">
        <div class="flex items-center gap-4">
          {id.profile_picture && <img src={id.profile_picture} alt="" width={72} height={72} class="v-band-photo" />}
          <div class="min-w-0">
            <h1>
              <button
                type="button"
                class="rounded-lg text-left"
                title="Your profile"
                data-testid="home-name"
                onClick$={() => {
                  nameInput.value = id.display_name || "";
                  nameError.value = "";
                  profileOpen.value = true;
                }}
              >
                {id.display_name || "Add your name"}
              </button>
            </h1>
            {id.web_username && asks === "nothing" && (
              <p class="v-band-line">
                <button
                  type="button"
                  class="v-band-link"
                  title="Copy your username"
                  data-testid="home-username"
                  onClick$={async () => {
                    try {
                      await navigator.clipboard.writeText(`@${id.web_username}`);
                      copiedName.value = true;
                      setTimeout(() => (copiedName.value = false), 1800);
                    } catch { /* no clipboard: the username is on screen */ }
                  }}
                >
                  @{id.web_username}
                </button>
                {copiedName.value && <span class="ml-3 text-[15px]" role="status">Copied</span>}
              </p>
            )}
          </div>
        </div>

        {asks === "nothing" && inSync && (
          <p class="v-band-ok">
            <button
              type="button"
              class="rounded"
              title="Opens Settings, Devices"
              data-testid="home-devices"
              onClick$={async () => {
                try { sessionStorage.setItem("settings-tab", "devices"); } catch { /* no storage */ }
                window.dispatchEvent(new Event("open-devices-tab"));
                await nav("/settings/");
              }}
            >
              {inSync}
            </button>
          </p>
        )}

        {asks === "email" && (
          <div class="v-band-ask" data-testid="home-ask-email">
            <p>Add your email to pick a username. People use it to send you agreements and invite you to teams.</p>
          </div>
        )}

        {asks === "confirm" && (
          <div class="v-band-ask" data-testid="home-ask-confirm">
            <p>Confirm your email, then pick your username. Open the link we sent to:</p>
            <form class="v-band-field" preventdefault:submit onSubmit$={resendVerification}>
              <input type="email" value={id.web_email ?? ""} aria-label="Your email" readOnly />
              <button type="submit" class="v-band-go" disabled={resendBusy.value}>
                {resendBusy.value ? "Sending" : "Send again"}
              </button>
            </form>
            <p class="v-band-say" aria-live="polite">
              {resendNote.value ? (
                <span>{resendNote.value}</span>
              ) : (
                <>
                  <span>
                    Opened it?{" "}
                    <button type="button" disabled={verifyChecking.value} onClick$={checkVerified}>
                      {verifyChecking.value ? "Checking" : "Check again"}
                    </button>
                  </span>
                  <span>
                    Wrong address? <button type="button" onClick$={() => nav("/settings/")}>Change it</button>
                  </span>
                </>
              )}
            </p>
          </div>
        )}

        {asks === "name" && (
          <div class="v-band-ask" data-testid="home-ask-username">
            {changing ? (
              <div class="v-band-lose" data-testid="home-username-warning">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                  <path d="M12 4l9 15.5H3zM12 10v4.5M12 17v.5" />
                </svg>
                <span>
                  <b>@{id.web_username} stops working right away</b>
                  People need your new username to find you, and your profile address changes. Your agreements and
                  teams stay as they are. We hold the old one for you for 90 days.
                </span>
              </div>
            ) : (
              <p>Pick your username. People use it to send you agreements and invite you to teams.</p>
            )}
            <form class="v-band-field" preventdefault:submit onSubmit$={() => { if (say.ok) claimUsername(); }}>
              <span aria-hidden="true">@</span>
              <input
                type="text"
                aria-label="Username"
                aria-describedby="home-username-say"
                autocomplete="off"
                autoCapitalize="none"
                spellcheck={false}
                maxLength={USERNAME_MAX}
                placeholder="yourname"
                data-testid="home-username-field"
                value={usernameInput.value}
                disabled={!online || usernameBusy.value}
                onInput$={(_, el) => {
                  usernameInput.value = el.value;
                  usernameError.value = "";
                }}
              />
              {changing && (
                <button
                  type="button"
                  class="v-band-cancel"
                  disabled={usernameBusy.value}
                  onClick$={() => {
                    usernameEditing.value = false;
                    usernameInput.value = "";
                    usernameError.value = "";
                  }}
                >
                  Cancel
                </button>
              )}
              <button type="submit" class="v-band-go" data-testid="home-username-save" disabled={!say.ok || usernameBusy.value}>
                {usernameBusy.value ? "Saving" : changing ? "Change" : "Save"}
              </button>
            </form>
            <p class="v-band-say" id="home-username-say" aria-live="polite" data-testid="home-username-say">
              {usernameError.value ? (
                <b data-tone="bad">{usernameError.value}</b>
              ) : (
                <>
                  {say.tone === "plain" ? <span>{say.words}</span> : <b data-tone={say.tone}>{say.words}</b>}
                  {say.more && <span>{say.more}</span>}
                  {say.plans && (
                    <button type="button" onClick$={() => nav("/plan/")}>See plans</button>
                  )}
                </>
              )}
            </p>
          </div>
        )}
      </Band>

      {/* The card stays exactly as long as the round says this device is
          being set up. It used to stay while the email was missing too,
          waiting for the other device's profile record to bring it; an
          identity without that record kept the card forever (Billz,
          10-27). The email is asked for below instead, once setup is done. */}
      {identity.value && (sameKey.value?.elsewhere || ownKeyBusy.value) && !ownKeyDone.value && (
        <Callout
          intent="warning"
          title={sameKey.value?.told_by_other ? "One more step to keep your devices syncing" : "This device and another one are not syncing"}
          class=""
          testId="same-key-callout"
        >
          {sameKey.value?.told_by_other ? (
            <p class="mb-3" data-testid="same-key-second">
              Your other device was set up to sync. Do the same here and both work the same way from now on. Your
              data is kept.
            </p>
          ) : (
            <p class="mb-3">
              Both were set up from your recovery phrase in an older Flowsta Vault, so each keeps its own copy of your
              private data. Set this one up to sync and the two share everything from then on. Your data is kept. Your
              other device will ask for the same.
            </p>
          )}
          {ownKeyAsksPhrase.value && (
            <div class="mb-3">
              <p class="mb-2">This account asks for your recovery phrase to add a device.</p>
              <textarea
                rows={2}
                autocomplete="off"
                spellcheck={false}
                placeholder="Your 24-word recovery phrase"
                data-testid="same-key-phrase"
                class="v-focus w-full rounded-2xl border border-control-line bg-field px-4 py-2.5 text-sm text-fg placeholder:text-fg-2"
                value={ownKeyPhrase.value}
                onInput$={(_, el) => { ownKeyPhrase.value = el.value; ownKeyNote.value = ""; }}
              />
            </div>
          )}
          {ownKeyNote.value && <p class="mb-3 text-xs text-bad" data-testid="same-key-note">{ownKeyNote.value}</p>}
          <div class="flex items-center justify-end gap-3">
            {ownKeyBusy.value && <span class="text-xs text-fg-2" data-testid="same-key-busy">This takes a minute or two. You can keep using Flowsta Vault.</span>}
            <GlassButton
              variant="warning"
              class="text-sm"
              testId="same-key-go"
              disabled={ownKeyBusy.value || (ownKeyAsksPhrase.value && !ownKeyPhrase.value.trim())}
              onClick$={giveOwnKey}
            >
              {ownKeyBusy.value ? "Working…" : "Set this device up to sync"}
            </GlassButton>
          </div>
        </Callout>
      )}
      {identity.value && ownKeyDone.value && (
        <Callout
          intent="success"
          title="This device is set up to sync"
          class=""
          testId="same-key-done"
          dismissible
          onDismiss$={() => { ownKeyDone.value = false; }}
        >
          Your devices sync whenever they are on with Flowsta Vault running. If your other device asks for the same step, do it there too.
        </Callout>
      )}
      {identity.value && card && words && (
        // Keyed by its title: the card is drawn again whenever what it says
        // changes. Passed as a prop alone, the title stayed at its first
        // value while the body changed (the UI suite, 11-18: the question
        // stayed as the title after Yes).
        <Callout key={`${card.kind}:${words.title}`} intent="info" title={words.title} class="" testId="setup-card">
          <div data-card={card.kind}>
            {card.kind === "ask" ? (
              <>
                <p class="mb-3 text-xs text-fg-2" data-testid="other-device-hint">{words.line}</p>
                <div class="flex flex-wrap items-center justify-end gap-3">
                  <GlassButton variant="secondary" class="text-sm" testId="other-device-no" onClick$={() => answerOtherDevice(false)}>No, only here</GlassButton>
                  <GlassButton variant="primary" class="text-sm" testId="other-device-yes" onClick$={() => answerOtherDevice(true)}>Yes, on another device</GlassButton>
                </div>
              </>
            ) : (
              <>
                {words.line && (
                  <p class="flex items-center gap-2" data-testid="setup-line">
                    {(card.kind === "looking" || card.kind === "back" || card.kind === "finishing" || (card.kind === "on_device" && card.connecting)) && (
                      <svg class="h-4 w-4 shrink-0 animate-spin" fill="none" viewBox="0 0 24 24" aria-hidden="true">
                        <circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4" />
                        <path class="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8v4a4 4 0 00-4 4H4z" />
                      </svg>
                    )}
                    <span>{words.line}</span>
                  </p>
                )}
                {(() => {
                  // Progress against what the heard devices SAID they hold.
                  const p = setupProgress.value;
                  if (!p) return null;
                  const rows = cardBars(card, { mine: p.mine.records, others, backupsWanted: p.mine.backups_wanted, backupsPending: p.mine.backups_pending }).map((b) => ({
                    ...b,
                    text: b.label === "Records" ? `${b.done.toLocaleString()} of ${b.of.toLocaleString()}` : `${sizeText(b.done)} of ${sizeText(b.of)}`,
                  }));
                  if (rows.length === 0) return null;
                  return (
                    <div class="mt-3 space-y-2" data-testid="setup-progress">
                      {rows.map((r) => (
                        <div key={r.label}>
                          <div class="flex justify-between text-xs text-fg">
                            <span>{r.label}</span>
                            <span class="tabular-nums">{r.text}</span>
                          </div>
                          <div class="mt-1 h-1.5 w-full overflow-hidden rounded-full bg-track">
                            <div class="v-bar h-full rounded-full transition-all" style={{ width: `${r.of > 0 ? Math.round((r.done / r.of) * 100) : 0}%` }} />
                          </div>
                        </div>
                      ))}
                    </div>
                  );
                })()}
                {words.canContinue && (
                  <div class="mt-3 flex flex-wrap items-center justify-between gap-3">
                    {words.lostHint ? <p class="text-xs text-fg-2" data-testid="continue-hint">{CONTINUE_HINT}</p> : <span />}
                    <GlassButton variant="secondary" class="text-sm" testId="continue-without" disabled={continuing.value} onClick$={continueWithout}>Continue without it</GlassButton>
                  </div>
                )}
              </>
            )}
          </div>
        </Callout>
      )}
      {/* A restored vault holds no email: Flowsta keeps only its hash, so the
          person re-enters the address and the server confirms it. Until
          then no app can be offered the email. A device that joined waits
          for setup first: the other devices' profile record usually brings
          the email with it. */}
      {identity.value && identity.value.hosting_model === "device-hosted" && asksForEmail(emailView) && (
        <Callout intent="info" title="Add the email you registered with" class="" testId="email-callout">
          <p class="mb-3">
            This Vault doesn't hold your email yet - Flowsta keeps only a fingerprint of it and can't send it back.
            Enter the address you registered this identity with and apps you allow can ask for it. A wrong address is
            simply refused; nothing is changed or sent.
          </p>
          <form
            preventdefault:submit
            class="flex flex-col gap-2 sm:flex-row sm:items-start"
            onSubmit$={async () => {
              const email = normalizeEmail(confirmEmailInput.value);
              if (!isValidEmail(email)) { confirmEmailNote.value = EMAIL_INVALID; return; }
              if (!emailsMatch(email, confirmEmailInput2.value)) { confirmEmailNote.value = EMAIL_MISMATCH; return; }
              confirmEmailBusy.value = true;
              confirmEmailNote.value = "";
              try {
                await invoke<boolean>("confirm_account_email", { apiUrl: __API_URL__, email });
                identity.value = { ...identity.value!, web_email: email };
                confirmEmailInput.value = "";
                confirmEmailInput2.value = "";
              } catch (e) {
                const msg = String(e);
                confirmEmailNote.value = msg.includes("email_mismatch")
                  ? "That address doesn't match the one this account registered with."
                  : msg.includes("rate_limited")
                    ? "Too many tries. Wait a few minutes."
                    : "Couldn't reach Flowsta to confirm it. Are you online?";
              } finally {
                confirmEmailBusy.value = false;
              }
            }}
          >
            <div class="flex min-w-0 flex-1 flex-col gap-2">
              <input
                type="email"
                autocomplete="email"
                placeholder="Your account email"
                class="v-focus w-full rounded-2xl border border-control-line bg-field px-4 py-2.5 text-sm text-fg placeholder:text-fg-2"
                value={confirmEmailInput.value}
                onInput$={(_, el) => { confirmEmailInput.value = el.value; confirmEmailNote.value = ""; }}
              />
              <input
                type="email"
                autocomplete="off"
                placeholder="Repeat your email"
                class="v-focus w-full rounded-2xl border border-control-line bg-field px-4 py-2.5 text-sm text-fg placeholder:text-fg-2"
                value={confirmEmailInput2.value}
                onInput$={(_, el) => { confirmEmailInput2.value = el.value; confirmEmailNote.value = ""; }}
              />
              {confirmEmailNote.value && <p class="text-xs text-bad">{confirmEmailNote.value}</p>}
            </div>
            <GlassButton type="submit" disabled={confirmEmailBusy.value || !confirmEmailInput.value}>
              {confirmEmailBusy.value ? "Checking…" : "Confirm"}
            </GlassButton>
          </form>
        </Callout>
      )}

      {/* The restore-or-fresh question - the one instruction the product
          never used to give: import your export BEFORE you open your
          apps. While unanswered, the bridge refuses third-party backup
          writes so an app launched too early can't claim an empty slot
          the export was about to fill. */}
      {restoreChoicePending.value && (
        <Callout intent="warning" title="Restore your app backups, or start fresh?" class="">
          <p class="mb-3">
            If you kept a Vault export file, import it now - your private
            records, app backups and email come back before you open your
            apps.
          </p>
          <div class="flex flex-wrap items-center justify-end gap-3">
            <Button disabled={resolvingChoice.value} onClick$={startFresh}>
              Start fresh
            </Button>
            <GlassButton onClick$={() => (window.location.href = "/your-data/#restore")}>
              Import
            </GlassButton>
          </div>
        </Callout>
      )}

      {/* Account upgrade: a vault from the custodial-linked era (or an
          upgrade interrupted before the account flipped) finishes moving
          the account onto this device from here. The card verifies for
          itself that there is an upgrade to run. */}
      {id && !id.pending_reconcile && !id.pending_registration && (
        <UpgradeAccountCard
          hostingModel={id.hosting_model}
          webEmail={id.web_email}
          onUpgraded$={() => {
            window.location.reload();
          }}
        />
      )}

      {/* Offline-restore reconcile banner: identity is network-confirmed;
          only the account-layer conveniences are still detached. Clears
          itself when the reconcile task lands (profile-synced refetch). */}
      {(id?.pending_reconcile || id?.pending_registration) && (
        <Callout
          intent="info"
          class=""
          title={
            id?.pending_registration
              ? "Created offline. Your identity is active on the Flowsta network"
              : connectionStatus.value === "online"
                // Flowsta answers now: the account is being read, which
                // takes a moment. "Restored offline" beside a green
                // "Online" read as a contradiction (Eric, 11-18).
                ? "Reattaching your Flowsta account. Your identity is active on the Flowsta network"
                : "Restored offline. Your identity is active on the Flowsta network"
          }
        >
          <p class="text-xs">
            {sigCount > 0
              ? `✓ ${sigCount} record${sigCount === 1 ? "" : "s"} found via community nodes - the network itself confirms this identity.`
              : sigsLoaded
                ? "No public records yet for this identity - that's normal for identities that haven't signed anything."
                : "Looking for your records on the community network…"}
            {" "}
            {id?.pending_registration
              ? "Your Flowsta account attaches automatically when Flowsta is reachable - your email is checked and confirmed then (it isn't reserved until that moment)."
              // Only what the account can give back, and only if it has
              // them: Flowsta keeps a fingerprint of the email, never the
              // email, so that is asked for again and not promised here.
              : "Any username, display name and picture on your Flowsta account come back when Flowsta is reachable."}
          </p>
          {id?.registration_conflict && (
            <div class="mt-3 border-t border-info-line pt-3">
              <p class="mb-2 text-xs text-warn">
                That email already belongs to another Flowsta account. Use a
                different address - or if that account is yours, restore it
                with its recovery phrase instead.
              </p>
              <div class="flex flex-wrap gap-2">
                <input
                  type="email"
                  autocomplete="email"
                  value={conflictEmail.value}
                  onInput$={(e) => {
                    conflictEmail.value = (e.target as HTMLInputElement).value;
                    conflictNote.value = "";
                  }}
                  placeholder="you@example.com"
                  class={`min-w-[12rem] flex-1 ${TEXT_INPUT}`}
                />
                <input
                  type="email"
                  autocomplete="off"
                  value={conflictEmail2.value}
                  onInput$={(e) => {
                    conflictEmail2.value = (e.target as HTMLInputElement).value;
                    conflictNote.value = "";
                  }}
                  onPaste$={(e) => e.preventDefault()}
                  placeholder="Repeat your email"
                  class={`min-w-[12rem] flex-1 ${TEXT_INPUT}`}
                />
                <PillButton
                  accent="sky"
                  disabled={conflictBusy.value || !normalizeEmail(conflictEmail.value) || !normalizeEmail(conflictEmail2.value)}
                  onClick$={retryRegistrationEmail}
                >
                  {conflictBusy.value ? "Attaching…" : "Use this email"}
                </PillButton>
              </div>
              {conflictNote.value && (
                <p class="mt-2 text-xs text-bad">{conflictNote.value}</p>
              )}
            </div>
          )}
        </Callout>
      )}

      {nearlyUsed && planInfo.value && (
        <Alert
          tone="info"
          title={`You have used ${planInfo.value.used} of ${planInfo.value.limit} signatures this month`}
          data-testid="home-allowance"
        >
          <div q:slot="actions" class="contents">
            <Button onClick$={() => nav("/plan/")}>See plans</Button>
          </div>
        </Alert>
      )}

      {/* What can I do. */}
      <div class="grid gap-5 sm:grid-cols-2">
        <RichCard
          color="cyan"
          art="creations"
          id={id.did}
          title="Sign your creations"
          note="Drop files here or click"
          over={filesOver.value}
          data-testid="home-sign"
          onClick$={async () => {
            const picked = await pickFiles({ multiple: true, title: "Select files to sign" });
            if (picked) await signFiles(Array.isArray(picked) ? picked : [picked as string]);
          }}
        />
        <RichCard
          color="violet"
          art="agreements"
          id={id.did}
          title="Create and sign agreements"
          note="From a template, or your own"
          data-testid="home-agree"
          onClick$={async () => {
            try { sessionStorage.setItem(NEW_AGREEMENT, "1"); } catch { /* no storage: the list opens */ }
            await nav("/agreements/");
          }}
        />
      </div>

      {/* What needs me, and what happened lately: each only when it has something in it. */}
      {(waiting.value.length > 0 || lately.length > 0) && (
        <div class={`grid items-start gap-5 ${waiting.value.length > 0 && lately.length > 0 ? "lg:grid-cols-[1.5fr_1fr]" : ""}`}>
          {waiting.value.length > 0 && <WaitingList rows={waiting.value} />}
          {lately.length > 0 && (
            <Card class="!gap-2 !px-3.5 !pb-3 !pt-[22px]" data-testid="home-lately">
              <div class="mx-3.5 flex items-center justify-between gap-3">
                <SectionLabel>Lately</SectionLabel>
                <Link href="/activity/" class="v-focus rounded text-[14.5px] font-semibold text-link hover:text-link-hover">
                  All activity
                </Link>
              </div>
              <Rows>
                {lately.map((item) => (
                  <Row
                    key={item.key}
                    // Each line opens what it is about.
                    href={item.icon === "signature" ? "/sign-it/" : item.icon === "backup" ? "/your-data/" : "/activity/"}
                    data-testid="home-lately-row"
                  >
                    <RowTitle class="!font-medium">
                      {item.text}
                      {item.strong && <span class="font-semibold">{item.strong}</span>}
                    </RowTitle>
                    {(item.detail || item.device) && (
                      <RowNote>{[item.detail, item.device ? `on ${item.device}` : null].filter(Boolean).join(" · ")}</RowNote>
                    )}
                    <time q:slot="end" class="shrink-0 text-[14.5px] text-fg-2">{timeAgo(item.timestamp)}</time>
                  </Row>
                ))}
              </Rows>
            </Card>
          )}
        </div>
      )}
      <InvitesOnTheWay />

      {/* Behind the name: the name itself, the picture, the profile link and
          the permanent ID. One dialog at a time: the picture's cropper takes
          its place while a picture is being fitted. */}
      {profileOpen.value && !avatarImage.value && (
        <Dialog title="Your profile" wide data-testid="home-profile">
          <label q:slot="mark" class="relative h-16 w-16 shrink-0 cursor-pointer" title="Change picture">
            <input type="file" accept="image/*" class="hidden" onChange$={handleAvatarChosen} />
            {id.profile_picture ? (
              <img src={id.profile_picture} alt="Your photo" width={64} height={64} class="h-16 w-16 rounded-full object-cover" />
            ) : (
              <Picture id={id.did} size={64} label="Your picture" />
            )}
            <span class="absolute -bottom-0.5 -right-0.5 flex h-6 w-6 items-center justify-center rounded-full bg-inset text-fg">
              <svg class="h-3.5 w-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={2} aria-hidden="true">
                <path stroke-linecap="round" stroke-linejoin="round" d="M16.862 4.487l1.687-1.688a1.875 1.875 0 112.652 2.652L6.832 19.82a4.5 4.5 0 01-1.897 1.13l-2.685.8.8-2.685a4.5 4.5 0 011.13-1.897l12.682-12.682z" />
              </svg>
            </span>
          </label>
          <div class="flex flex-col gap-2">
            <div class="flex items-end gap-2.5">
              <Field
                label="Your name"
                class="min-w-0 flex-1"
                value={nameInput.value}
                placeholder="Your name"
                autocomplete="name"
                data-testid="home-name-field"
                onInput$={(v) => {
                  nameInput.value = v;
                  nameError.value = "";
                }}
              />
              <Button
                size={50}
                busy={nameBusy.value}
                disabled={nameInput.value.trim().length === 0 || nameInput.value.trim().length > 80 || nameInput.value.trim() === (id.display_name || "")}
                data-testid="home-name-save"
                onClick$={saveDisplayName}
              >
                Save
              </Button>
            </div>
            {nameError.value && <p role="alert" class="text-sm font-medium text-bad">{nameError.value}</p>}
          </div>
          {id.web_username && (
            <div class="flex flex-col gap-2">
              <SectionLabel>Your public profile</SectionLabel>
              <div class="flex flex-wrap items-center justify-between gap-3">
                <button
                  type="button"
                  class="v-focus min-w-0 rounded text-left text-[16.5px] text-link hover:text-link-hover [overflow-wrap:anywhere]"
                  title="Open your public profile"
                  onClick$={() => open(`${__WEB_URL__}/${id.web_username}`)}
                >
                  {web}/{id.web_username}
                </button>
                <div class="flex shrink-0 gap-2">
                  <Button kind="quiet" onClick$={copyProfileLink}>{copiedLink.value ? "Copied" : "Copy link"}</Button>
                  <Button
                    kind="quiet"
                    data-testid="home-username-change"
                    onClick$={() => {
                      usernameInput.value = "";
                      usernameError.value = "";
                      usernameEditing.value = true;
                      profileOpen.value = false;
                    }}
                  >
                    Change username
                  </Button>
                </div>
              </div>
            </div>
          )}
          <div class="flex flex-col gap-2">
            <SectionLabel>Permanent ID</SectionLabel>
            <div class="flex items-start gap-2">
              <code class="min-w-0 flex-1 break-all font-mono text-[12px] leading-relaxed text-fg">{id.did}</code>
              <CopyButton text={id.did} label="Copy your permanent ID" />
            </div>
            <p class="text-[14.5px] leading-normal text-fg-2">
              Your username is how people find you. Your permanent ID is how your signatures and sign-ins prove they
              came from you. It never changes, and anyone can check it without asking Flowsta.
            </p>
          </div>
          <div q:slot="actions" class="contents">
            <Button kind="primary" data-testid="home-profile-done" onClick$={() => (profileOpen.value = false)}>
              Done
            </Button>
          </div>
        </Dialog>
      )}
      {/* Avatar cropper - opens when a picture is picked */}
      {avatarImage.value && (
        <Dialog title="Change the picture">
          <ImageCropper
            imageSrc={avatarImage.value}
            cropShape="circle"
            outputSize={300}
            onCropComplete$={(c) => {
              avatarCanvas.value = c;
            }}
          />
          {avatarError.value && (
            <p class="text-xs text-bad">{avatarError.value}</p>
          )}
          <div q:slot="actions" class="contents">
            <Button
              onClick$={() => {
                avatarImage.value = null;
                avatarCanvas.value = null;
                avatarError.value = "";
              }}
            >
              Cancel
            </Button>
            <Button
              kind="primary"
              disabled={avatarBusy.value || !avatarCanvas.value}
              onClick$={saveAvatar}
            >
              {avatarBusy.value ? "Saving…" : "Save"}
            </Button>
          </div>
        </Dialog>
      )}
    </div>
  );
});

export const head: DocumentHead = {
  title: "Home - Flowsta Vault",
};
