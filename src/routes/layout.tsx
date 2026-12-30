import {
  component$,
  useSignal,
  useTask$,
  useStore,
  useVisibleTask$,
  useContextProvider,
  $,
  Slot,
} from "@builder.io/qwik";
import { useLocation, useNavigate } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-shell";
import { SetupWizard } from "~/components/vault/SetupWizard";
import { noteOpened, UnlockScreen } from "~/components/vault/UnlockScreen";
import { BottomBar } from "~/components/shell/BottomBar";
import { SideMenu } from "~/components/shell/SideMenu";
import { DEVICES_UNREAD, statusLine, type DevicesLight } from "~/lib/status-line";
import { planFromKept, planKey, type PlanInfo } from "~/lib/plan";
import { TopBar } from "~/components/shell/TopBar";
import { SignInRequest } from "~/components/requests/SignInRequest";
import { CellOpRequest } from "~/components/requests/CellOpRequest";
import { DocumentSignRequest } from "~/components/requests/DocumentSignRequest";
import { LinkRequest } from "~/components/requests/LinkRequest";
import { NodeManifestRequest } from "~/components/requests/NodeManifestRequest";
import { ProfileUpdateRequest } from "~/components/requests/ProfileUpdateRequest";
import { RawSignRequest } from "~/components/requests/RawSignRequest";
import {
  TeamAccessRequest,
  type TeamAccessRequestInfo,
} from "~/components/requests/TeamAccessRequest";
import {
  SealAccessRequest,
  type SealAccessRequestInfo,
} from "~/components/requests/SealAccessRequest";
import {
  SecretUseRequest,
  type SecretUseRequestInfo,
} from "~/components/requests/SecretUseRequest";
import { SecretSetRequest } from "~/components/requests/SecretSetRequest";
import type { SecretSetRequestInfo } from "~/lib/teams";
import {
  ReleaseManifestRequest,
  type ReleaseManifestSign,
} from "~/components/requests/ReleaseManifestRequest";
import { MessageStack } from "~/components/shell/MessageStack";
import type { ConnectionStatus } from "~/components/vault/StatusIndicator";
import {
  connectionStatusContext,
  autoLockContext,
  signaturesContext,
  pendingSignPathsContext,
  devicesLightContext,
  planContext,
  dataWorkContext,
  type DataWork,
} from "~/lib/context";
import {
  dropCarriedOriginals,
  hydrateSignaturesCache,
  oneCopyPerOriginal,
  persistSignaturesCache,
  setActiveSignatureAgent,
} from "~/lib/signatures-cache";
import { Caution, Row } from "~/components/requests/Row";
import { Dialog } from "~/components/ui/Dialog";
import { Button } from "~/components/ui/Button";
import Callout from "~/components/dashboard/Callout";

/** UI tests: @wdio/tauri-service waits up to 5 s for this before every
 *  element lookup (it reads window states through it). Without it each lookup
 *  pays the full 5 s - most of a suite's run time. Inert outside the driver.
 *  Called from the layout's first task, not at the top of this file: the
 *  bundler splits a component's parts into their own files, and code at the
 *  top of this one then never runs. */
function giveTheDriverInvoke() {
  try {
    const w = window as unknown as Record<string, unknown>;
    if (!w.__wdio_original_core__) w.__wdio_original_core__ = { invoke };
  } catch {
    /* not in a webview */
  }
}

type AppScreen = "loading" | "setup" | "unlock" | "dashboard";

declare const __API_URL__: string;
declare const __WEB_URL__: string;

// Same icon set + pill styling as the Website dashboard nav.

export default component$(() => {
  const screen = useSignal<AppScreen | "add-identity">("loading");
  /** Where setup opens: at its start, or where the person goes on after an identity was taken off this device. */
  const setupStart = useSignal<"start" | "have" | "restore">("start");
  const connectionStatus = useSignal<ConnectionStatus>("offline");
  useContextProvider(connectionStatusContext, connectionStatus);
  const conductorStatus = useSignal<"stopped" | "starting" | "ready" | "error">(
    "stopped",
  );
  // The conductor is "ready" minutes before its cells answer (the DHT
  // model is rebuilt per cell at every start). Until then the row pulses
  // blue and says so; nothing read in that window is final.
  const cellsReady = useSignal(false);
  /** Set by an unlock that opened a different identity than the last one:
   *  the previous identity's name. Shown while the conductor starts. */
  const switchNotice = useSignal<string | null>(null);
  // The agent key this UI session was built for. Every route page keeps
  // its instance alive while the unlock screen or the add-identity wizard
  // is showing, so after a switch the Overview, Your Data and the rest
  // would paint the previous identity until something rebuilt them (seen
  // 2026-09-29 on the Windows beta: header new, profile card old). A
  // switch is a new UI session: fetchProfile reloads the webview when the
  // key changes, carrying the switch notice across.
  const sessionAgentKey = useSignal("");
  const SWITCH_NOTICE_KEY = "flowsta_vault_switch_notice";
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    giveTheDriverInvoke();
    try {
      const carried = sessionStorage.getItem(SWITCH_NOTICE_KEY);
      if (carried) {
        sessionStorage.removeItem(SWITCH_NOTICE_KEY);
        switchNotice.value = carried;
      }
    } catch {
      /* storage unavailable */
    }
  });
  const conductorMessage = useSignal("");

  // Set when the API's dna-versions endpoint reports this build is below
  // min_vault_version (e.g. once the network moves to a new transport and
  // old clients can no longer gossip). Holds the required version string.
  // The banner is advisory - the vault still opens so the user keeps local
  // access ("warn but allow"). Never cleared within a session: once below
  // min, still below min until a newer build is installed.
  const appUpdateRequired = useSignal<string | null>(null);
  const autoLockMinutes = useSignal(15);
  useContextProvider(autoLockContext, autoLockMinutes);

  // App-wide signatures store. Owned by the layout so navigating between
  // Overview / Sign It / View All doesn't re-trigger fetches.
  const signaturesSig = useSignal<any[]>([]);
  const signaturesLoaded = useSignal(false);
  const signaturesRefreshing = useSignal(false);
  // If refresh is requested while one is already running, mark a follow-up.
  // Important because state may change during the in-flight call (e.g.
  // auto-link caches the linked agent key mid-fetch, so the next round will
  // pick up linked-agent sigs that the current call missed).
  const pendingRefresh = useSignal(false);
  // A confident "no linked agents" answer holds for the whole app session -
  // re-checking pays a fixed ~10s DHT timeout on EVERY refresh for
  // vault-native accounts that will never have linked history.
  const linkedConfirmedNone = useSignal(false);
  const refreshSignatures = $(async () => {
    if (signaturesRefreshing.value) {
      pendingRefresh.value = true;
      return;
    }
    signaturesRefreshing.value = true;
    try {
      // Own + linked are dispatched as two independent Tauri commands so
      // the cold-DHT linked path can't block the fast local own query.
      // Own results paint IMMEDIATELY (additive merge - nothing is ever
      // evicted, so a not-yet-settled linked leg can't be misread as
      // records disappearing); the "loaded" badge still waits for linked
      // confidence, and a background interval re-fires until it arrives.

      // Own: local source-chain query, retry on Err. Returns null when all
      // attempts failed - own truth UNKNOWN (cells can take ~20s+ to enable
      // after unlock, longer than this retry span). null must never be
      // treated as "zero new records": the caller keeps the cache AND keeps
      // the background retry alive until a real read succeeds.
      const fetchOwn = async (): Promise<any[] | null> => {
        for (let i = 0; i < 3; i++) {
          try {
            const r = await invoke<any[]>("get_my_own_signatures");
            return Array.isArray(r) ? r : [];
          } catch {
            if (i < 2) await new Promise((r) => setTimeout(r, 2_000));
          }
        }
        return null;
      };

      // Linked: DHT-bound, can take minutes on cold start. Up to 3 attempts
      // per refresh; the outer background retry keeps trying across refreshes.
      // `confident = true` means we trust the result enough to display:
      //   - has_linked_agents = false → authoritative no-linked (no web account)
      //   - has_linked_agents = true AND sigs.length > 0 → got real data
      //   - all 3 attempts returned ok-but-empty → genuine zero-sig user
      // `confident = false` means at least one attempt threw (DHT timeout
      // or unreachable), so the empty result could be a cold-DHT false
      // negative - keep retrying via the background interval.
      const fetchLinked = async (): Promise<{
        sigs: any[];
        confident: boolean;
      }> => {
        if (linkedConfirmedNone.value) return { sigs: [], confident: true };
        let lastRes: { signatures: any[]; has_linked_agents: boolean } | null =
          null;
        let allAttemptsOk = true;
        for (let i = 0; i < 3; i++) {
          try {
            const r = await invoke<{
              signatures: any[];
              has_linked_agents: boolean;
            }>("get_my_linked_signatures");
            lastRes = r;
            if (!r.has_linked_agents) {
              linkedConfirmedNone.value = true;
              return { sigs: [], confident: true };
            }
            if (r.signatures.length > 0)
              return { sigs: r.signatures, confident: true };
          } catch {
            allAttemptsOk = false;
          }
          if (i < 2) await new Promise((r) => setTimeout(r, 5_000));
        }
        if (lastRes && !lastRes.has_linked_agents) {
          linkedConfirmedNone.value = true;
          return { sigs: [], confident: true };
        }
        if (allAttemptsOk) return { sigs: [], confident: true };
        return { sigs: lastRes?.signatures ?? [], confident: false };
      };

      // Merge a round of results into the displayed list - ADDITIVE only.
      // By action_hash: the new round wins for present hashes, anything
      // missing from this round is preserved from the existing signal so a
      // partial round can't clobber cached data.
      //
      // Field-level merge for sigs in both new + cache: prefer the new
      // round's data overall, but preserve cached `thumbnail` and
      // `revoked*` when the new round returned null (Rust's per-sig
      // enrichment has a 15 s budget; on cold DHT it can return null even
      // when gossip has the data - without this, thumbnails flicker).
      // `revoked` is one-way (revocations never retract) so cached `true`
      // always wins.
      const mergeRound = (round: any[]) => {
        if (round.length === 0) return;
        const cachedByHash = new Map<string, any>(
          signaturesSig.value
            .filter((s: any) => s.action_hash)
            .map((s: any) => [s.action_hash as string, s]),
        );
        const enriched = round.map((newSig: any) => {
          const old = cachedByHash.get(newSig.action_hash);
          if (!old) return newSig;
          return {
            ...newSig,
            thumbnail: newSig.thumbnail ?? old.thumbnail,
            revoked: old.revoked || newSig.revoked,
            revoked_at: newSig.revoked_at ?? old.revoked_at,
            revocation_reason:
              newSig.revocation_reason ?? old.revocation_reason,
          };
        });
        const newHashes = new Set(
          enriched.map((s: any) => s.action_hash).filter(Boolean) as string[],
        );
        // A carried copy from the 0.7 line retires the cached 0.6
        // original it names: the move changes a record's hash, not its
        // count.
        // And one row per original across the own and the linked lists:
        // every device carried the same records.
        const merged = oneCopyPerOriginal(
          dropCarriedOriginals([
            ...enriched,
            ...signaturesSig.value.filter(
              (s: any) => s.action_hash && !newHashes.has(s.action_hash),
            ),
          ]),
        );
        signaturesSig.value = merged;
        persistSignaturesCache(merged);
      };

      // The same rule on every refresh: a row signed by a key that is not
      // this identity's leaves the list and the cache.
      const dropForeign = async () => {
        const mine = await invoke<string[]>("my_signing_keys")
          .then((k) => new Set(k))
          .catch(() => null);
        if (!mine || mine.size === 0) return;
        const kept = signaturesSig.value.filter(
          (s: any) => !s.agent_pub_key || mine.has(s.agent_pub_key),
        );
        if (kept.length !== signaturesSig.value.length) {
          signaturesSig.value = kept;
          persistSignaturesCache(kept);
        }
      };
      await dropForeign();

      do {
        pendingRefresh.value = false;

        // Own is local truth - paint it the MOMENT it arrives. The linked
        // leg is DHT-bound (can sit on a 10s timeout); it merges in
        // additively when it settles. This is the product rule: anything
        // the Vault knows shows instantly, the network only ever adds.
        const linkedPromise = fetchLinked();
        const ownRes = await fetchOwn();
        const ownOk = ownRes !== null;
        if (ownRes && ownRes.length > 0) {
          mergeRound(ownRes);
        }

        const linkedRes = await linkedPromise;
        const ownHashes = new Set(
          (ownRes ?? []).map((s) => s.action_hash).filter(Boolean) as string[],
        );
        mergeRound(
          linkedRes.sigs.filter(
            (s) => s.action_hash && !ownHashes.has(s.action_hash),
          ),
        );
        // Empty rounds never overwrite the cache - keep whatever we had.

        // Promote to "loaded" only when linked is confident AND the own
        // read actually succeeded. A failed own read (cells still
        // enabling after unlock) must keep the background retry alive -
        // otherwise the view freezes on the stale cache with the user's
        // newest records missing.
        if (linkedRes.confident && ownOk) {
          signaturesLoaded.value = true;
        }
        await dropForeign();
      } while (pendingRefresh.value);
    } finally {
      signaturesRefreshing.value = false;
    }
  });
  useContextProvider(signaturesContext, {
    signatures: signaturesSig,
    loaded: signaturesLoaded,
    refreshing: signaturesRefreshing,
    refresh: refreshSignatures,
  });

  // Files queued by the OS "Sign with Flowsta Vault" integration. Populated
  // by the drain task below; consumed (and cleared) by the Sign It page.
  const pendingSignPaths = useSignal<string[]>([]);
  useContextProvider(pendingSignPathsContext, pendingSignPaths);

  const loc = useLocation();
  const nav = useNavigate();
  const userProfile = useStore({
    displayName: "",
    profilePicture: "",
    email: "",
    username: "",
    did: "",
    agentKey: "",
  });
  // Header identity dropdown + plan status (tier from the public quota
  // endpoint; upgrading is a web/Stripe flow, the Vault hands off).
  const profileMenuOpen = useSignal(false);
  // What the devices light says (written by the menu's light, read by the
  // one status line), and whether the More sheet of a narrow window is open.
  const devicesLight = useSignal<DevicesLight>(DEVICES_UNREAD);
  useContextProvider(devicesLightContext, devicesLight);
  const moreOpen = useSignal(false);
  // Lock, from the menu and from the identity menu. The signatures cache is
  // intentionally NOT cleared here: signature metadata is public by design
  // and verified on the DHT, so keeping it across a lock gives the same
  // person an instant Overview and Sign It view on the next unlock.
  const dataWork = useStore<DataWork>({ working: null, progress: null, said: null });
  useContextProvider(dataWorkContext, dataWork);
  // What one identity's export or import said is not for the next one.
  useTask$(({ track }) => {
    const [now, said] = [track(() => screen.value), track(() => dataWork.said)];
    if (now === "unlock" && said) dataWork.said = null;
  });
  const lockVault = $(async () => {
    await invoke("lock_vault");
    screen.value = "unlock";
  });
  // Identities held on this device (1.5.0 switcher): the menu offers
  // "Switch identity" when there are two or more, and "Add another" always.
  // Both lock first - one live vault at a time - and land on the unlock
  // screen (the picker) or the add-identity wizard.
  const identityCount = useSignal(1);
  const refreshIdentityCount = $(async () => {
    try {
      const list = await invoke<unknown[]>("list_identities");
      identityCount.value = Array.isArray(list) ? list.length : 1;
    } catch {
      /* keep the last count */
    }
  });
  const planInfo = useSignal<PlanInfo | null>(null);
  useContextProvider(planContext, planInfo);
  const refreshPlan = $(async () => {
    try {
      const key = userProfile.agentKey;
      if (!key) return;
      // Offline, the plan and count as they were last known.
      if (!planInfo.value) {
        try { planInfo.value = planFromKept(localStorage.getItem(planKey(key))); } catch { /* no storage */ }
      }
      // 5s abort: an untimed fetch to an unreachable API hangs for the OS
      // TCP retry cycle (fire-drill finding on the Overview's plan fetch).
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), 5000);
      const resp = await fetch(
        `${__API_URL__}/api/v1/sign-it/quota/by-agent?agent_pub_key=${encodeURIComponent(key)}`,
        { cache: "no-store", signal: controller.signal },
      );
      clearTimeout(timer);
      if (resp.ok) {
        const q = await resp.json();
        planInfo.value = {
          tier: q.tier || "free",
          used: q.used ?? 0,
          limit: q.limit ?? 0,
          resetsAt: typeof q.resets_at === "string" ? q.resets_at : null,
        };
        try { localStorage.setItem(planKey(key), JSON.stringify(planInfo.value)); } catch { /* no storage */ }
      }
    } catch {
      /* offline - plan hidden */
    }
  });

  // Auth approval dialog state
  const usedElsewhere = useSignal(false);
  const pendingAuth = useSignal<{
    id: string;
    app_name: string;
    origin: string | null;
    reason: string | null;
    client_id?: string | null;
    scopes?: string[];
    share_email?: string | null;
    email_unverified?: boolean;
  } | null>(null);
  const rememberApp = useSignal(false);

  // Link-identity approval dialog state
  const pendingLinkIdentity = useSignal<{
    id: string;
    app_name: string;
    origin: string | null;
    organization_name: string | null;
    scopes: string[];
    description: string | null;
    logo_url: string | null;
    replacing_existing: boolean;
    origin_registered?: boolean | null;
    already_linked_from?: string | null;
    client_id?: string | null;
  } | null>(null);
  // The person may already use this app on another of their devices.
  const linkUsedElsewhere = useSignal(false);

  // Document-sign approval dialog state (Sign It). `commit` means the
  // signature will be PUBLISHED to the Sign It network, not just returned.
  const pendingDocumentSign = useSignal<{
    id: string;
    app_name: string;
    file_hash: string;
    label: string | null;
    origin: string | null;
    commit?: boolean;
    amends?: boolean;
    sponsored_by?: string | null;
    sponsor_exhausted?: boolean;
    quota_remaining?: number | null;
  } | null>(null);

  // A Flowsta page's committing request is waiting for the conductor -
  // show a visible preparing state instead of dead air before the dialog.
  // Bridge-operation activity: after an approval the Vault narrates what it
  // is doing on the user's behalf - the requesting app may tell its own
  // story, or none at all (third-party callers). Card = current/latest op;
  // list = recent history for "wait, what did I just approve?".
  const opActivity = useSignal<any | null>(null);
  const opRecent = useSignal<any[]>([]);
  const opRecentOpen = useSignal(false);

  // Signature-management approval (dashboard delegating revoke/thumbnail)
  const pendingCellOp = useSignal<{
    id: string;
    op: string;
    origin: string | null;
    detail: string | null;
  } | null>(null);

  // Profile-update approval (dashboard delegating a profile write here)
  const pendingTeamAccess = useSignal<TeamAccessRequestInfo | null>(null);
  const pendingSealAccess = useSignal<SealAccessRequestInfo | null>(null);
  const pendingSecretUse = useSignal<SecretUseRequestInfo | null>(null);
  const pendingSecretSet = useSignal<SecretSetRequestInfo | null>(null);
  const pendingProfileUpdate = useSignal<{
    id: string;
    origin: string | null;
    display_name: string | null;
    picture_changed: boolean;
    picture_reset?: boolean;
  } | null>(null);

  // Generic /sign approval (linked apps signing outside the linking ceremony)
  const pendingRawSign = useSignal<{
    id: string;
    app_name: string;
    origin: string | null;
    sign_type: string;
    payload_bytes: number;
  } | null>(null);
  // /sign-node-manifest approval: what every node on a channel will run.
  const pendingManifestSign = useSignal<{
    id: string;
    app_name: string;
    origin: string | null;
    summary: {
      channel: string;
      sequence: number;
      issued_at: string;
      generations: {
        id: string;
        state: string;
        holochain: string;
        image_digest: string;
        dnas: string[];
      }[];
      agent_digest: string;
      advisories: {
        id: string;
        severity: string;
        action: string;
        text: string;
      }[];
      statement: string;
    };
  } | null>(null);
  const pendingReleaseSign = useSignal<ReleaseManifestSign | null>(null);
  // The whole of a release has been in view: its list scrolls, and the
  // rows at its end (the other downloads, the statement that is signed)
  // start below the edge. "Sign and publish" waits for the end of the list.
  const releaseRead = useSignal(false);
  useVisibleTask$(({ track, cleanup }) => {
    // By the request, not the object: the same release said again keeps
    // its place in the list.
    const pending = track(() => pendingReleaseSign.value?.id);
    releaseRead.value = false;
    if (!pending) return;
    // A list short enough to show whole needs no scrolling.
    const t = setTimeout(() => {
      const el = document.querySelector('[data-testid="release-sign-details"]');
      if (el && el.scrollHeight <= el.clientHeight + 8)
        releaseRead.value = true;
    }, 100);
    cleanup(() => clearTimeout(t));
  });
  // Transient notice when a remembered app authenticated without a dialog.
  const autoApprovedNotice = useSignal<string | null>(null);
  // The Vault's own update: downloaded and checked, waiting for a restart;
  // and, once after an update, what this copy was updated from.
  const updateReady = useSignal<{
    version: string;
    notes_url: string;
    changes_line: boolean;
    asks_password: boolean;
  } | null>(null);
  const updatedFrom = useSignal<{
    version: string;
    to: string;
    notes_url: string;
  } | null>(null);
  // "Restart to update" under way: the step it is at (set on the click,
  // then from `update-stage`), or "failed" when the install did not happen.
  const updateStage = useSignal<
    "password" | "installing" | "restarting" | "failed" | null
  >(null);

  // Relay login - approve a sign-in happening on another device.
  // The approval screen is ALWAYS shown (no remember option): cross-device
  // approval is the phishing surface, the screen is the defense.
  const pendingRelayClaim = useSignal<{
    id: string;
    app_name: string;
    ua_family: string | null;
    ip_prefix: string | null;
    expires_in: number;
    app_client_id?: string | null;
    app_scopes?: string[];
    share_email?: string | null;
    email_unverified?: boolean;
  } | null>(null);
  // Set while a Flowsta page's request (sign / profile) is waiting behind
  // the lock screen - its approval dialog appears the moment we unlock.
  const unlockAttention = useSignal<{
    reason: string;
    origin: string | null;
    label?: string | null;
    app_name?: string | null;
  } | null>(null);
  const relayCodeModal = useSignal(false);
  // The relay request came from a browser on this computer (a flowsta://
  // link), not a code typed in from another device.
  const relayFromLink = useSignal(false);
  // One request dialog at a time (VAULT_CONNECTION_UX.md fix 5): every
  // request still lands in its own signal, but only the first in this order
  // is shown; the next appears when it is answered. Stacked modals left
  // people approving the wrong thing or none.
  const activeRequest = useSignal<string | null>(null);
  // The dialog on screen stays until it is answered; only then does the
  // next pending request (in this order) take its place.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track }) => {
    const pending: [string, unknown][] = [
      ["raw-sign", track(() => pendingRawSign.value)],
      ["relay-claim", track(() => pendingRelayClaim.value)],
      ["auth", track(() => pendingAuth.value)],
      ["link", track(() => pendingLinkIdentity.value)],
      ["cell-op", track(() => pendingCellOp.value)],
      ["profile", track(() => pendingProfileUpdate.value)],
      ["team-access", track(() => pendingTeamAccess.value)],
      ["seal-access", track(() => pendingSealAccess.value)],
      ["secret-use", track(() => pendingSecretUse.value)],
      ["secret-set", track(() => pendingSecretSet.value)],
      ["document-sign", track(() => pendingDocumentSign.value)],
    ];
    const current = activeRequest.value;
    if (current && pending.some(([k, v]) => k === current && v)) return;
    activeRequest.value = pending.find(([, v]) => v)?.[0] ?? null;
  });
  const relayCodeInput = useSignal("");
  const relayBusy = useSignal(false);
  const relayError = useSignal<string | null>(null);
  const relayApprovedFlash = useSignal(false);
  // A flowsta:// code that arrived while locked - processed after unlock.
  const queuedRelayCode = useSignal<string | null>(null);

  // Declared before every task and handler that calls it: Qwik captures a
  // handler's variables where it is declared, and a later declaration left
  // the deep-link listener and the after-unlock replay without it (a relay
  // code arrived and nothing showed - Eric's Mac, 2026-10-15).
  const startRelayClaim = $(async (rawCode: string, fromLink = false) => {
    relayBusy.value = true;
    relayError.value = null;
    try {
      const claim = await invoke<{
        id: string;
        app_name: string;
        ua_family: string | null;
        ip_prefix: string | null;
        expires_in: number;
        app_client_id: string | null;
        app_scopes: string[];
        share_email: string | null;
        email_unverified: boolean;
      }>("relay_claim", { apiUrl: __API_URL__, userCode: rawCode });
      // Locked while the code was being claimed: nothing is shown, and the
      // Vault holds nothing for it either.
      if (screen.value !== "dashboard") return;
      relayFromLink.value = fromLink;
      pendingRelayClaim.value = claim;
      relayCodeModal.value = false;
      relayCodeInput.value = "";
    } catch (e: any) {
      const s = String(e);
      relayError.value = s.includes("code_not_found")
        ? "That code wasn't found - it may have expired. Get a fresh code on your other device."
        : s.includes("already_claimed")
          ? "That code was already used. If that wasn't you, deny the request on your other device and get a fresh code."
          : s.includes("invalid_code")
            ? "Codes are 8 letters, shown as XXXX-XXXX."
            : s.includes("vault_locked")
              ? "Unlock your Vault first."
              : "Couldn't check that code - are you online?";
      // Surface the error in the code modal (also for the deep-link path).
      relayCodeModal.value = true;
    } finally {
      relayBusy.value = false;
    }
  });

  // Fetch profile from unlocked vault for header display + register
  // the active identity with the signatures cache so per-agent reads
  // and writes work correctly. Called from each of the three paths
  // that establish a dashboard session (handleUnlockPassword, the
  // app-startup-already-unlocked branch, and SetupWizard onComplete).
  const fetchProfile = $(async () => {
    try {
      const identity = await invoke<{
        agent_pub_key: string;
        did: string;
        display_name: string | null;
        profile_picture: string | null;
        web_email: string | null;
        web_username: string | null;
        web_agent_pub_key: string | null;
        hosting_model: string | null;
      }>("get_identity");

      if (
        sessionAgentKey.value &&
        sessionAgentKey.value !== identity.agent_pub_key
      ) {
        try {
          if (switchNotice.value)
            sessionStorage.setItem(SWITCH_NOTICE_KEY, switchNotice.value);
        } catch {
          /* storage unavailable */
        }
        window.location.reload();
        return;
      }
      sessionAgentKey.value = identity.agent_pub_key;

      userProfile.displayName = identity.display_name ?? "";
      userProfile.profilePicture = identity.profile_picture ?? "";
      userProfile.email = identity.web_email ?? "";
      userProfile.username = identity.web_username ?? "";
      userProfile.did = identity.did ?? "";
      // Subscriptions attach to the linked web account when there is one;
      // a device-hosted identity IS the account (its migrated web key is
      // history and the quota lookup 404s on it).
      userProfile.agentKey =
        identity.hosting_model === "device-hosted"
          ? identity.agent_pub_key
          : identity.web_agent_pub_key || identity.agent_pub_key;
      refreshPlan();

      // Scope the signatures cache to this agent_pub_key. If a previous
      // identity sat in localStorage (Reset Vault → new identity, restore
      // from a different recovery phrase, multiple users on one machine)
      // this prevents the old data from being hydrated into the new
      // session - hydrate returns [] when the cache key doesn't match.
      setActiveSignatureAgent(identity.agent_pub_key);
      // Only what one of this identity's own keys signed is ever shown,
      // whatever an earlier session left in the cache.
      const mine = await invoke<string[]>("my_signing_keys")
        .then((k) => new Set(k))
        .catch(() => null);
      const cached = oneCopyPerOriginal(
        dropCarriedOriginals(
          hydrateSignaturesCache<any>().filter(
            (s: any) => !mine || !s.agent_pub_key || mine.has(s.agent_pub_key),
          ),
        ),
      );
      if (cached.length > 0 && signaturesSig.value.length === 0) {
        signaturesSig.value = cached;
        signaturesLoaded.value = true;
      }
      if (mine) persistSignaturesCache(cached);
    } catch {
      // Non-critical - header just won't show profile info
    }
  });

  // Three states: "online" = API reachable; "dht-only" = API unreachable
  // but the conductor is up (identity + signing still work via community
  // nodes); "offline" = neither. When the API comes BACK, fire one
  // account-layer reconcile attempt (no-op unless an offline restore left
  // pending_reconcile set).
  const applyConnectivity = $((online: boolean) => {
    const prev = connectionStatus.value;
    connectionStatus.value = online
      ? "online"
      : conductorStatus.value === "ready"
        ? "dht-only"
        : "offline";
    if (online && prev !== "online") {
      invoke("attempt_account_reconcile", { apiUrl: __API_URL__ }).catch(
        () => {},
      );
    }
  });

  const checkConnectivity = $(async () => {
    try {
      const online = await invoke<boolean>("check_api_connectivity", {
        apiUrl: __API_URL__,
      });
      applyConnectivity(online);
    } catch {
      applyConnectivity(false);
    }
  });

  const handleUnlockPassword = $(async (password: string) => {
    const unlocked = await invoke<{ switched_from?: string | null }>(
      "unlock_vault",
      { password },
    );
    // A different identity than last time: say so while its Vault comes up.
    switchNotice.value = unlocked?.switched_from || null;
    // Refresh profile data (username, display name, picture) from the API so that
    // changes made on the website are reflected without requiring a vault reset.
    // Awaited so the overview page sees the updated data on first load.
    await invoke("refresh_cached_profile", {
      apiUrl: __API_URL__,
      password,
    }).catch(() => {});
    await fetchProfile();
    screen.value = "dashboard";
    // An email change confirmed while the Vault was closed (or made from
    // the web) lands here. Device-hosted only; the command refuses the
    // rest before any network call. Not awaited - the dashboard is up.
    invoke<{ status: string }>("check_email_change", { apiUrl: __API_URL__ })
      .then((r) => {
        if (r.status === "applied") fetchProfile();
      })
      .catch(() => {});
    checkConnectivity();
    // Process a relay sign-in code that arrived while locked.
    if (queuedRelayCode.value) {
      const code = queuedRelayCode.value;
      queuedRelayCode.value = null;
      startRelayClaim(code, true);
    }
    try {
      autoLockMinutes.value = await invoke<number>("get_auto_lock_minutes");
    } catch {
      /* use default */
    }
  });

  // Poll connectivity every 30s while on dashboard
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track, cleanup }) => {
    const s = track(() => screen.value);
    if (s !== "dashboard") return;

    const id = setInterval(async () => {
      try {
        const online = await invoke<boolean>("check_api_connectivity", {
          apiUrl: __API_URL__,
        });
        applyConnectivity(online);
      } catch {
        applyConnectivity(false);
      }
    }, 30_000);

    cleanup(() => clearInterval(id));
  });

  // Auto-lock: lock vault after inactivity
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track, cleanup }) => {
    const s = track(() => screen.value);
    const minutes = track(() => autoLockMinutes.value);
    if (s !== "dashboard" || minutes === 0) return;

    let timer: ReturnType<typeof setTimeout>;

    const resetTimer = () => {
      clearTimeout(timer);
      timer = setTimeout(async () => {
        try {
          await invoke("lock_vault");
          screen.value = "unlock";
        } catch {
          // ignore
        }
      }, minutes * 60_000);
    };

    const events = [
      "mousemove",
      "mousedown",
      "keydown",
      "touchstart",
      "scroll",
    ];
    events.forEach((e) => document.addEventListener(e, resetTimer));
    resetTimer();

    cleanup(() => {
      clearTimeout(timer);
      events.forEach((e) => document.removeEventListener(e, resetTimer));
    });
  });

  // Cells answering: polled while the conductor is up and they are not.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track, cleanup }) => {
    const s = track(() => screen.value);
    const status = track(() => conductorStatus.value);
    cellsReady.value = false;
    if (s !== "dashboard" || status !== "ready") return;
    let stopped = false;
    const poll = () => {
      invoke<boolean>("cells_ready")
        .then((ready) => {
          if (stopped) return;
          cellsReady.value = ready;
          if (!ready) setTimeout(poll, 5_000);
        })
        .catch(() => {
          if (!stopped) setTimeout(poll, 5_000);
        });
    };
    poll();
    cleanup(() => {
      stopped = true;
    });
  });

  // Listen for auth-request events from the IPC server
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track, cleanup }) => {
    const s = track(() => screen.value);
    // Listen on every screen (an event sent during unlock used to be lost
    // and the caller timed out); the dialog itself renders only on the
    // dashboard, and a request that arrived before the dashboard mounted is
    // picked up from the backend here (VAULT_CONNECTION_UX.md fix 6).
    if (s === "dashboard" && !pendingAuth.value) {
      invoke<{
        id: string;
        app_name: string;
        origin: string | null;
        reason: string | null;
        client_id?: string | null;
        scopes?: string[];
        share_email?: string | null;
        email_unverified?: boolean;
      } | null>("get_pending_auth")
        .then((p) => {
          if (p && !pendingAuth.value) {
            pendingAuth.value = p;
            rememberApp.value = false;
          }
        })
        .catch(() => {});
    }

    const unlistenPromise = listen<{
      id: string;
      app_name: string;
      origin: string | null;
      reason: string | null;
      client_id?: string | null;
      scopes?: string[];
      share_email?: string | null;
      email_unverified?: boolean;
    }>("auth-request", (event) => {
      // The request already on screen, said again: nothing changes.
      if (pendingAuth.value?.id === event.payload.id) return;
      pendingAuth.value = event.payload;
      rememberApp.value = false;
      // The person may already use this app on another of their devices.
      usedElsewhere.value = false;
      const clientId = event.payload.client_id;
      if (clientId) {
        invoke<unknown>("connection_known_elsewhere", { clientId })
          .then((known) => {
            usedElsewhere.value = !!known;
          })
          .catch(() => {});
      }
    });

    cleanup(() => {
      unlistenPromise.then((unlisten) => unlisten());
    });
  });

  // A notice held past the Vault's own deadline ends with the unlock; the
  // next lock must start clean.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track }) => {
    if (track(() => screen.value) !== "unlock") unlockAttention.value = null;
  });

  // A sign-in on another device that was claimed and not answered does not
  // outlive the lock: the Vault dropped it (it was claimed as the identity
  // that was unlocked then), so its dialog goes too.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track }) => {
    if (track(() => screen.value) === "unlock") {
      pendingRelayClaim.value = null;
      relayCodeModal.value = false;
    }
  });

  // A link from an app to Teams (New team, or a team's "Add an app"):
  // go there once the Vault is open. The Teams page takes the link.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track, cleanup }) => {
    const s = track(() => screen.value);
    const go = async () => {
      if (screen.value !== "dashboard") return;
      const waiting = await invoke<boolean>("team_link_waiting").catch(
        () => false,
      );
      if (waiting && loc.url.pathname !== "/teams/") await nav("/teams/");
    };
    if (s === "dashboard") void go();
    const unlisten = listen("team-link-received", go);
    cleanup(() => {
      unlisten.then((stop) => stop());
    });
  });

  // Listen for link-identity-request events from the IPC server
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track, cleanup }) => {
    const s = track(() => screen.value);
    if (s === "dashboard" && !pendingTeamAccess.value) {
      invoke<TeamAccessRequestInfo | null>("get_pending_team_access")
        .then((p) => {
          if (p && !pendingTeamAccess.value) pendingTeamAccess.value = p;
        })
        .catch(() => {});
    }
    if (s === "dashboard" && !pendingSecretSet.value) {
      invoke<SecretSetRequestInfo | null>("get_pending_secret_set")
        .then((p) => {
          if (p && !pendingSecretSet.value) pendingSecretSet.value = p;
        })
        .catch(() => {});
    }
    if (s === "dashboard" && !pendingSecretUse.value) {
      invoke<SecretUseRequestInfo | null>("get_pending_secret_use")
        .then((p) => {
          if (p && !pendingSecretUse.value) pendingSecretUse.value = p;
        })
        .catch(() => {});
    }
    if (s === "dashboard" && !pendingSealAccess.value) {
      invoke<SealAccessRequestInfo | null>("get_pending_seal_access")
        .then((p) => {
          if (p && !pendingSealAccess.value) pendingSealAccess.value = p;
        })
        .catch(() => {});
    }
    if (s === "dashboard" && !pendingLinkIdentity.value) {
      invoke<Record<string, unknown> | null>("get_pending_link_identity")
        .then((p) => {
          if (p && !pendingLinkIdentity.value)
            pendingLinkIdentity.value = p as unknown as NonNullable<
              typeof pendingLinkIdentity.value
            >;
        })
        .catch(() => {});
    }

    const unlistenPromise = listen<{
      id: string;
      app_name: string;
      organization_name: string | null;
      scopes: string[];
      description: string | null;
      logo_url: string | null;
      origin: string | null;
      replacing_existing: boolean;
      origin_registered?: boolean | null;
      already_linked_from?: string | null;
      client_id?: string | null;
    }>("link-identity-request", (event) => {
      pendingLinkIdentity.value = event.payload;
      linkUsedElsewhere.value = false;
      const clientId = event.payload.client_id;
      if (clientId) {
        invoke<unknown>("connection_known_elsewhere", { clientId })
          .then((known) => {
            linkUsedElsewhere.value = !!known;
          })
          .catch(() => {});
      }
    });

    cleanup(() => {
      unlistenPromise.then((unlisten) => unlisten());
    });
  });

  // Listen for document-sign-request from IPC server (Sign It)
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track, cleanup }) => {
    // A request that was left waiting (a program asked while the person
    // was away, or the window was reloaded) comes back on screen.
    const s = track(() => screen.value);
    if (s === "dashboard" && !pendingDocumentSign.value) {
      invoke<Record<string, unknown> | null>("get_pending_document_sign")
        .then((p) => {
          if (p && !pendingDocumentSign.value)
            pendingDocumentSign.value = p as unknown as NonNullable<
              typeof pendingDocumentSign.value
            >;
        })
        .catch(() => {});
    }

    const unlistenPromise = listen<{
      id: string;
      app_name: string;
      file_hash: string;
      label: string | null;
      origin: string | null;
      commit: boolean;
      amends: boolean;
      sponsored_by?: string | null;
      sponsor_exhausted?: boolean;
      quota_remaining?: number | null;
    }>("document-sign-request", (event) => {
      pendingDocumentSign.value = event.payload;
    });
    const unlistenProfile = listen<{
      id: string;
      origin: string | null;
      display_name: string | null;
      picture_changed: boolean;
      picture_reset?: boolean;
    }>("profile-update-request", (event) => {
      pendingProfileUpdate.value = event.payload;
    });
    const unlistenTeamAccess = listen<TeamAccessRequestInfo>(
      "team-access-request",
      (event) => {
        pendingTeamAccess.value = event.payload;
      },
    );
    const unlistenSecretUse = listen<SecretUseRequestInfo>(
      "secret-use-request",
      (event) => {
        pendingSecretUse.value = event.payload;
      },
    );
    const unlistenSecretSet = listen<SecretSetRequestInfo>(
      "secret-set-request",
      (event) => {
        pendingSecretSet.value = event.payload;
      },
    );
    // A request that ran out of time or was withdrawn takes its field down
    // with it: what waits now is read again whenever the list changes.
    const unlistenSecretSetGone = listen("requests-changed", () => {
      if (!pendingSecretSet.value) return;
      invoke<SecretSetRequestInfo | null>("get_pending_secret_set")
        .then((p) => {
          if (pendingSecretSet.value && pendingSecretSet.value.id !== p?.id)
            pendingSecretSet.value = p ?? null;
        })
        .catch(() => {});
    });
    // The same for every other dialog: one whose request is no longer
    // waiting (its asker stopped, or its time ran out) closes by itself.
    const closeGone = () => {
      const shown = [
        pendingAuth,
        pendingLinkIdentity,
        pendingDocumentSign,
        pendingCellOp,
        pendingTeamAccess,
        pendingSealAccess,
        pendingSecretUse,
        pendingProfileUpdate,
        pendingRawSign,
        pendingManifestSign,
        pendingReleaseSign,
        pendingSecretSet,
      ];
      // Only a dialog already open when the list is asked for is judged
      // by it: one that opens while the answer is on its way is newer than
      // the list.
      const before = shown.map((d) => (d.value as { id?: string } | null)?.id);
      if (!before.some((id) => id)) return;
      invoke<{ id: string }[]>("get_requests")
        .then((waiting) => {
          const ids = new Set(waiting.map((r) => r.id));
          let closed = false;
          shown.forEach((d, i) => {
            const open = (d.value as { id?: string } | null)?.id;
            if (open && open === before[i] && !ids.has(open)) {
              d.value = null;
              closed = true;
            }
          });
          // What waited behind a dialog that went takes the screen.
          if (closed) void invoke("show_requests_waiting").catch(() => {});
        })
        .catch(() => {});
    };
    const unlistenRequestGone = listen("requests-changed", closeGone);
    // A program that simply goes away sends no word of it, so an open
    // dialog is also checked every few seconds.
    const requestGoneTimer = setInterval(closeGone, 3000);
    const unlistenSealAccess = listen<SealAccessRequestInfo>(
      "seal-access-request",
      (event) => {
        pendingSealAccess.value = event.payload;
      },
    );
    // A signature published through the localhost bridge (web-delegated
    // signing) - refresh the signatures view so it appears immediately.
    const unlistenPublished = listen("signature-published", () => {
      refreshSignatures();
    });
    // Another device joined, or another device's activity arrived (it may
    // have signed something): what this device believed about "no other
    // keys sign as me" is out of date, so read the signatures again.
    const unlistenDevicesChanged = listen("devices-changed", () => {
      linkedConfirmedNone.value = false;
      refreshSignatures();
    });
    const unlistenActivitySynced = listen<{ kind?: string }>(
      "activity-recorded",
      (event) => {
        if (event.payload?.kind !== "synced") return;
        linkedConfirmedNone.value = false;
        refreshSignatures();
      },
    );
    const unlistenAttention = listen<{
      reason: string;
      origin: string | null;
      label?: string | null;
      app_name?: string | null;
    }>("unlock-attention", (event) => {
      unlockAttention.value = event.payload;
    });
    const unlistenAttentionClear = listen("unlock-attention-clear", () => {
      unlockAttention.value = null;
    });
    // This device read that it was removed from the identity: the Vault
    // locked itself, and the lock screen says what comes next.
    const unlistenRemoved = listen("device-removed", () => {
      screen.value = "unlock";
    });
    // Another device changed the profile: show it without a reload.
    const unlistenProfileChanged = listen("profile-changed", () => {
      fetchProfile();
    });

    const unlistenOpPending = listen<{ op: string; origin: string | null }>(
      "op-pending",
      (event) => {
        // Pre-approval conductor wait - the first chapter of the same
        // bottom-right story the rest of the operation tells (this was a
        // separate top-of-page banner).
        opActivity.value = {
          op: event.payload.op,
          origin: event.payload.origin,
          label: null,
          stage: "working",
          title: "Getting your Vault ready…",
          preparing: true,
          at: Date.now(),
        };
      },
    );
    const unlistenOpPendingClear = listen("op-pending-clear", () => {
      // Cleared when the wait ends: the approval dialog (then op-progress)
      // takes over on success; a failure arrives as its own op-outcome.
      if (opActivity.value?.preparing) opActivity.value = null;
    });
    const unlistenCellOp = listen<{
      id: string;
      op: string;
      origin: string | null;
      detail: string | null;
    }>("cell-op-request", (event) => {
      pendingCellOp.value = event.payload;
    });

    // Bridge-op narration: progress fires the moment an approval resolves,
    // outcome closes the story (success / failure / user's own denial).
    const OP_DOING: Record<string, string> = {
      sign: "Signing…",
      amend: "Publishing the amended signature…",
      revoke: "Publishing the revocation…",
      thumbnail: "Publishing the preview…",
      profile: "Updating your profile…",
    };
    const OP_DONE: Record<string, string> = {
      sign: "Signed",
      amend: "Amended signature published",
      revoke: "Revocation published",
      thumbnail: "Preview updated",
      profile: "Profile updated",
    };
    // Pre-dialog refusals (validation, wrong origin) never showed the user
    // anything - log them to the list but don't pop a card out of nowhere.
    const QUIET_ERRORS = [
      "tier_forbidden",
      "invalid_file_hash",
      "invalid_supersedes",
      "invalid_thumbnail",
      "invalid_comment",
      "invalid_action_hash",
      "invalid_reason",
      "reserved_prefix",
      "nothing_to_update",
      "vault_locked",
      "invalid_display_name",
      "invalid_profile_picture",
    ];
    const unlistenOpProgress = listen<any>("op-progress", (event) => {
      const p = event.payload;
      const title =
        p.op === "sign" && p.publish
          ? "Signing & publishing…"
          : OP_DOING[p.op] || "Working…";
      opActivity.value = {
        op: p.op,
        publish: p.publish,
        origin: p.origin,
        label: p.label,
        stage: "working",
        title,
        at: Date.now(),
      };
    });
    const unlistenOpOutcome = listen<any>("op-outcome", (event) => {
      const p = event.payload;
      const denied = p.error === "user_denied";
      const wasPublish =
        opActivity.value?.op === p.op ? opActivity.value?.publish : undefined;
      const title = p.ok
        ? p.op === "sign" && wasPublish
          ? "Signed & published"
          : p.op === "sign" && wasPublish === false
            ? "Signed - returned to the app"
            : OP_DONE[p.op] || "Done"
        : denied
          ? "You declined - nothing was changed"
          : "Nothing was changed";
      const entry = {
        op: p.op,
        origin: p.origin,
        label: p.label,
        stage: p.ok ? "ok" : denied ? "denied" : "failed",
        title,
        description: p.ok ? null : p.description,
        at: Date.now(),
      };
      opRecent.value = [entry, ...opRecent.value].slice(0, 6);
      const quiet = !p.ok && !denied && QUIET_ERRORS.includes(p.error);
      if (!quiet || opActivity.value) {
        opActivity.value = entry;
        // Success/denied auto-dismiss; failures stay until dismissed or the
        // next operation replaces them.
        if (entry.stage !== "failed") {
          const at = entry.at;
          setTimeout(() => {
            if (opActivity.value?.at === at) opActivity.value = null;
          }, 6500);
        }
      }
    });

    cleanup(() => {
      unlistenPromise.then((unlisten) => unlisten());
      unlistenProfile.then((unlisten) => unlisten());
      unlistenTeamAccess.then((unlisten) => unlisten());
      unlistenSealAccess.then((unlisten) => unlisten());
      unlistenSecretUse.then((unlisten) => unlisten());
      unlistenSecretSet.then((unlisten) => unlisten());
      unlistenSecretSetGone.then((unlisten) => unlisten());
      unlistenRequestGone.then((unlisten) => unlisten());
      clearInterval(requestGoneTimer);
      unlistenPublished.then((unlisten) => unlisten());
      unlistenDevicesChanged.then((unlisten) => unlisten());
      unlistenActivitySynced.then((unlisten) => unlisten());
      unlistenAttention.then((unlisten) => unlisten());
      unlistenAttentionClear.then((unlisten) => unlisten());
      unlistenRemoved.then((unlisten) => unlisten());
      unlistenProfileChanged.then((unlisten) => unlisten());
      unlistenCellOp.then((unlisten) => unlisten());
      unlistenOpPending.then((unlisten) => unlisten());
      unlistenOpPendingClear.then((unlisten) => unlisten());
      unlistenOpProgress.then((unlisten) => unlisten());
      unlistenOpOutcome.then((unlisten) => unlisten());
    });
  });

  // Generic /sign approvals + auto-approved authentication notices
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    const unlistenSign = listen<{
      id: string;
      app_name: string;
      origin: string | null;
      sign_type: string;
      payload_bytes: number;
    }>("raw-sign-request", (event) => {
      pendingRawSign.value = event.payload;
    });
    invoke<{
      ready: {
        version: string;
        notes_url: string;
        changes_line: boolean;
        asks_password: boolean;
      } | null;
      updated: { version: string; to: string; notes_url: string } | null;
    }>("update_status")
      .then((st) => {
        updateReady.value = st.ready;
        updatedFrom.value = st.updated;
      })
      .catch(() => {});
    const unlistenUpdate = listen<{
      version: string;
      notes_url: string;
      changes_line: boolean;
      asks_password: boolean;
    }>("update-ready", (event) => {
      updateReady.value = event.payload;
    });
    const unlistenUpdateStage = listen<
      "password" | "installing" | "restarting"
    >("update-stage", (event) => {
      updateStage.value = event.payload;
    });
    const unlistenManifest = listen<
      NonNullable<typeof pendingManifestSign.value> | ReleaseManifestSign
    >("manifest-sign-request", (event) => {
      const p = event.payload;
      if ("kind" in p.summary && p.summary.kind === "release") {
        pendingReleaseSign.value = p as ReleaseManifestSign;
      } else {
        pendingManifestSign.value = p as NonNullable<
          typeof pendingManifestSign.value
        >;
      }
    });
    const unlistenAuto = listen<{ app_name: string; origin: string | null }>(
      "auth-auto-approved",
      (event) => {
        autoApprovedNotice.value =
          event.payload.app_name || event.payload.origin || "A linked app";
        setTimeout(() => (autoApprovedNotice.value = null), 6000);
      },
    );
    cleanup(() => {
      unlistenSign.then((u) => u());
      unlistenManifest.then((u) => u());
      unlistenUpdate.then((u) => u());
      unlistenUpdateStage.then((u) => u());
      unlistenAuto.then((u) => u());
    });
  });

  // Relay login codes arriving via flowsta://. Unlocked → claim and
  // show the approval screen; locked → queue client-side and banner the
  // unlock screen. Registered on every screen (deep links arrive any time).
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    const route = (code: string) => {
      if (screen.value === "dashboard") {
        startRelayClaim(code, true);
      } else {
        queuedRelayCode.value = code;
      }
    };

    const unlistenPromise = listen<string>("relay-code-received", (event) => {
      // The Rust side also queued it; drain that copy so a stale code isn't
      // re-processed at the next unlock.
      invoke<string | null>("take_pending_relay_code").catch(() => {});
      route(event.payload);
    });

    // Drain a code that arrived before the frontend mounted (app woken by
    // the deep link itself).
    invoke<string | null>("take_pending_relay_code")
      .then((code) => {
        if (code) route(code);
      })
      .catch(() => {});

    cleanup(() => {
      unlistenPromise.then((unlisten) => unlisten());
    });
  });

  // Listen for vault-lock-requested from system tray
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    const unlistenPromise = listen<{ stopSyncing?: boolean } | null>(
      "vault-lock-requested",
      async (event) => {
        try {
          await invoke("lock_vault", {
            stopSyncing: !!event.payload?.stopSyncing,
          });
          screen.value = "unlock";
        } catch {
          // ignore - vault may already be locked
        }
      },
    );

    cleanup(() => {
      unlistenPromise.then((unlisten) => unlisten());
    });
  });

  // Listen for conductor-status events + initial poll
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track, cleanup }) => {
    const s = track(() => screen.value);
    if (s !== "dashboard") return;

    // Poll until ready - the conductor-status event may fire before this
    // listener is registered, so keep polling while status isn't "ready".
    const pollStatus = () => {
      invoke<{ status: string; message?: string }>("get_conductor_status")
        .then((result) => {
          conductorStatus.value = result.status as typeof conductorStatus.value;
          if (result.message) conductorMessage.value = result.message;
          if (
            result.status !== "ready" &&
            result.status !== "error" &&
            result.status !== "stopped"
          ) {
            setTimeout(pollStatus, 2000);
          }
        })
        .catch(() => {});
    };
    pollStatus();

    // Listen for real-time updates from conductor startup sequence
    const unlistenPromise = listen<{ status: string; message?: string }>(
      "conductor-status",
      (event) => {
        conductorStatus.value = event.payload
          .status as typeof conductorStatus.value;
        conductorMessage.value = event.payload.message ?? "";
      },
    );

    // Listen for profile sync (profile picture/name updated from web account).
    // This event also signals that auto-link is complete, so the cached web
    // agent key is now available - refresh signatures to pick up linked-agent
    // sigs that the first fetch may have missed.
    const unlistenProfilePromise = listen("profile-synced", () => {
      fetchProfile();
      // New linked-agent info just arrived (auto-link or the offline-restore
      // reconcile) - an earlier "authoritative no-linked-agents" verdict is
      // stale now. Without this reset the fire-drill's recovered signature
      // stayed hidden until the next unlock.
      linkedConfirmedNone.value = false;
      refreshSignatures();
    });
    // In-app profile edits (Overview card) - refresh the header chip.
    const unlistenProfileEditPromise = listen("profile-updated", () => {
      fetchProfile();
    });

    cleanup(() => {
      unlistenPromise.then((unlisten) => unlisten());
      unlistenProfilePromise.then((unlisten) => unlisten());
      unlistenProfileEditPromise.then((unlisten) => unlisten());
    });
  });

  // Background retry for the signatures fetch. On a fresh install with
  // a returning agent, the cold-DHT `get_signatures_for_agent` query
  // for linked-agent sigs can take minutes to gossip in. Each refresh
  // tries up to 3 times internally; while linked hasn't returned a
  // confident result, signaturesLoaded stays false and this interval
  // re-fires the refresh every 30s. Stops as soon as linked succeeds.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track, cleanup }) => {
    const s = track(() => screen.value);
    const loaded = track(() => signaturesLoaded.value);
    if (s !== "dashboard" || loaded) return;

    const id = setInterval(() => {
      if (!signaturesLoaded.value) refreshSignatures();
    }, 30_000);
    cleanup(() => clearInterval(id));
  });

  // Once loaded, other keys may still sign as this identity (another device,
  // the web account). Their records arrive without any event here, so the
  // list re-reads every two minutes while the window is open; the read is
  // coalesced and cheap once the cells are warm.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track, cleanup }) => {
    const s = track(() => screen.value);
    if (s !== "dashboard") return;
    const id = setInterval(() => {
      if (signaturesLoaded.value && !linkedConfirmedNone.value)
        refreshSignatures();
    }, 120_000);
    cleanup(() => clearInterval(id));
  });

  // Re-fetch signatures when the Vault window regains focus. Covers the
  // case where the user signs something on flowsta.com (or another
  // device) while Vault is open in the background - without this, the
  // refresh only fires on conductor-ready / profile-synced / lock+unlock,
  // so a new linked-agent sig wouldn't appear until the next unlock
  // cycle. `refreshSignatures` is internally idempotent (coalesces via
  // pendingRefresh) so spurious focus changes are cheap.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track, cleanup }) => {
    const scr = track(() => screen.value);
    if (scr !== "dashboard") return;

    const unlistenPromise = getCurrentWindow().onFocusChanged(
      ({ payload: focused }) => {
        if (focused) refreshSignatures();
      },
    );
    cleanup(() => {
      unlistenPromise.then((unlisten) => unlisten());
    });
  });

  // Listen for the DNA-updater's verdict on this app version. When the API's
  // dna-versions endpoint reports a min_vault_version newer than this build,
  // dna_updater emits `dna-update-status` with status `app_update_required`.
  // Surface it as a persistent banner: the vault still works (warn but
  // allow), but the user is told they won't sync with the network until
  // they update. The other statuses (checking/done) are ignored - `done`
  // always fires afterwards, so clearing on it would hide the banner.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track, cleanup }) => {
    const s = track(() => screen.value);
    if (s !== "dashboard") return;

    const unlistenPromise = listen<{
      status: string;
      min_vault_version?: string;
    }>("dna-update-status", (event) => {
      if (event.payload.status === "app_update_required") {
        appUpdateRequired.value = event.payload.min_vault_version ?? "";
      }
    });

    cleanup(() => {
      unlistenPromise.then((unlisten) => unlisten());
    });
  });

  // Note: hydration from localStorage moved into fetchProfile() so it
  // runs AFTER the active identity is known. On a fresh app launch the
  // layout mounts before unlock - hydrating here unconditionally would
  // pull whatever the previous user cached. Per-agent hydration in
  // fetchProfile is the correct ordering.

  // Trigger the first fetch as soon as the conductor reports ready while we
  // are on the dashboard. Each lock/unlock cycle restarts the conductor, so
  // this fires once per unlock (ready transition).
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track }) => {
    const status = track(() => conductorStatus.value);
    const scr = track(() => screen.value);
    if (scr === "dashboard" && status === "ready") {
      refreshSignatures();
    }
  });

  // OS file-explorer "Sign with Flowsta Vault" integration. The Rust side
  // queues file paths from CLI args + Apple Events + single-instance args;
  // we drain that queue here, expose the paths via context for the Sign It
  // page to pick up, and route the user to /sign-it/.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ track, cleanup }) => {
    const scr = track(() => screen.value);
    if (scr !== "dashboard") return;

    const drain = async () => {
      try {
        const paths = await invoke<string[]>("take_pending_sign_paths");
        if (paths.length === 0) return;
        pendingSignPaths.value = paths;
        if (loc.url.pathname !== "/sign-it/") {
          await nav("/sign-it/");
        }
      } catch (e) {
        console.warn("take_pending_sign_paths failed:", e);
      }
    };

    // Drain anything queued before the listener registers (e.g. files passed
    // as CLI args at first launch, before vault unlock).
    drain();

    const unlistenPromise = listen("sign-files-requested", () => {
      drain();
    });
    cleanup(() => {
      unlistenPromise.then((u) => u());
    });
  });

  // An agreement file opened from outside (a double click in the file
  // explorer, a second start of the Vault with the file) or dropped
  // anywhere on the window: go to Agreements, which takes it.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ track, cleanup }) => {
    const scr = track(() => screen.value);
    if (scr !== "dashboard") return;
    const go = async () => {
      if (loc.url.pathname !== "/agreements/") await nav("/agreements/");
    };
    if (await invoke<boolean>("has_pending_agreement_files").catch(() => false))
      await go();
    const unlistenFiles = listen("agreement-files-requested", () => {
      void go();
    });
    const unlistenDrop = getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type !== "drop") return;
      const paths = event.payload.paths.filter((p) =>
        p.toLowerCase().endsWith(".flowsta-agreement"),
      );
      if (paths.length > 0)
        void invoke("agreement_files_dropped", { paths }).catch(() => {});
    });
    cleanup(() => {
      void unlistenFiles.then((u) => u());
      void unlistenDrop.then((u) => u());
    });
  });

  // What is on screen to answer: each dialog's request, and which kind has
  // the middle of the window. When any of it gives way to something new,
  // a yes is not taken in the moment after: a click meant for the request
  // that was there must not land on the one that took its place. A dialog
  // that appears with nothing before it is answered as soon as it is read.
  const dialogChangedAt = useSignal(0);
  const dialogGoneAt = useSignal(0);
  const dialogIdsBefore = useSignal<string[]>([]);
  useTask$(({ track }) => {
    const now = track(() =>
      [
        pendingAuth,
        pendingLinkIdentity,
        pendingDocumentSign,
        pendingCellOp,
        pendingTeamAccess,
        pendingSealAccess,
        pendingSecretUse,
        pendingProfileUpdate,
        pendingRawSign,
        pendingManifestSign,
        pendingReleaseSign,
      ]
        .map((d) => (d.value as { id?: string } | null)?.id ?? "")
        .concat(activeRequest.value ?? "", pendingRelayClaim.value?.id ?? ""),
    );
    if (typeof performance === "undefined") return;
    const before = dialogIdsBefore.value;
    const at = performance.now();
    if (before.some((id, i) => id && !now[i])) dialogGoneAt.value = at;
    const somethingNew = now.some((id, i) => id && id !== (before[i] ?? ""));
    // On screen before: the dialog in the middle of the window (the last
    // slot), or one of the two that sit outside that order.
    const somethingWasThere =
      !!(before[11] || before[9] || before[10]) ||
      at - dialogGoneAt.value < 700;
    if (somethingNew && somethingWasThere) dialogChangedAt.value = at;
    dialogIdsBefore.value = now;
  });
  const yesTooSoon = $((approved: boolean) => {
    if (!approved) return false;
    // What the signals hold and what was last drawn must be the same.
    const held = [
      pendingAuth,
      pendingLinkIdentity,
      pendingDocumentSign,
      pendingCellOp,
      pendingTeamAccess,
      pendingSealAccess,
      pendingSecretUse,
      pendingProfileUpdate,
      pendingRawSign,
      pendingManifestSign,
      pendingReleaseSign,
    ]
      .map((d) => (d.value as { id?: string } | null)?.id ?? "")
      .concat(activeRequest.value ?? "", pendingRelayClaim.value?.id ?? "");
    const drawn = dialogIdsBefore.value;
    if (held.some((id, i) => id !== (drawn[i] ?? ""))) return true;
    return performance.now() - dialogChangedAt.value < 700;
  });

  const handleAuthResponse = $(async (approved: boolean) => {
    if (await yesTooSoon(approved)) return;
    // The request this dialog showed: the answer goes to it and no other.
    const id = pendingAuth.value?.id;
    const remember = approved && rememberApp.value;
    try {
      await invoke("respond_auth_request", { approved, remember, id });
    } catch (e) {
      console.error("Failed to respond to auth request:", e);
    } finally {
      // The next sign-in waiting may already be here (its event arrives
      // while this one is answered): clear only the one just answered.
      if (pendingAuth.value?.id === id) {
        pendingAuth.value = null;
        rememberApp.value = false;
      }
    }
  });

  const handleLinkIdentityResponse = $(async (approved: boolean) => {
    if (await yesTooSoon(approved)) return;
    // The request this dialog showed: the answer goes to it and no other,
    // and the next one waiting (its event may arrive first) is left alone.
    const id = pendingLinkIdentity.value?.id;
    try {
      await invoke("respond_link_identity_request", { approved, id });
    } catch (e) {
      console.error("Failed to respond to link-identity request:", e);
    } finally {
      if (pendingLinkIdentity.value?.id === id)
        pendingLinkIdentity.value = null;
    }
  });

  const handleDocumentSignResponse = $(async (approved: boolean) => {
    if (await yesTooSoon(approved)) return;
    // The request this dialog showed: the answer goes to it and no other,
    // and the next one waiting (its event may arrive first) is left alone.
    const id = pendingDocumentSign.value?.id;
    try {
      await invoke("respond_document_sign_request", { approved, id });
    } catch (e) {
      console.error("Failed to respond to document-sign request:", e);
    } finally {
      if (pendingDocumentSign.value?.id === id)
        pendingDocumentSign.value = null;
    }
  });

  const handleTeamAccessResponse = $(async (approved: boolean) => {
    if (await yesTooSoon(approved)) return;
    const id = pendingTeamAccess.value?.id;
    try {
      await invoke("respond_team_access_request", { approved, id });
    } catch (e) {
      console.error("Failed to respond to team-access request:", e);
    } finally {
      if (pendingTeamAccess.value?.id === id) pendingTeamAccess.value = null;
    }
  });

  const handleSecretUseResponse = $(
    async (approved: boolean, again?: boolean) => {
      if (await yesTooSoon(approved)) return;
      const id = pendingSecretUse.value?.id;
      try {
        await invoke("respond_secret_use_request", {
          approved,
          id,
          again: again === true,
        });
      } catch (e) {
        console.error("Failed to respond to secret-use request:", e);
      } finally {
        if (pendingSecretUse.value?.id === id) pendingSecretUse.value = null;
      }
    },
  );

  // The value goes to the Vault with the request's id and nothing else;
  // a value that could not be kept leaves the question up, with why.
  const handleSecretSetResponse = $(
    async (
      id: string,
      value: string | null,
      file?: string,
    ): Promise<string | null> => {
      try {
        await invoke("respond_secret_set_request", {
          value,
          file: file ?? null,
          id,
        });
      } catch (e) {
        if (value !== null || file)
          return typeof e === "string"
            ? e
            : "That could not be kept. Try again.";
        console.error("Failed to respond to secret-set request:", e);
      }
      if (pendingSecretSet.value?.id === id) pendingSecretSet.value = null;
      return null;
    },
  );

  const handleSealAccessResponse = $(async (approved: boolean) => {
    if (await yesTooSoon(approved)) return;
    const id = pendingSealAccess.value?.id;
    try {
      await invoke("respond_seal_access_request", { approved, id });
    } catch (e) {
      console.error("Failed to respond to seal-access request:", e);
    } finally {
      if (pendingSealAccess.value?.id === id) pendingSealAccess.value = null;
    }
  });

  const handleProfileUpdateResponse = $(async (approved: boolean) => {
    if (await yesTooSoon(approved)) return;
    // The request this dialog showed: the answer goes to it and no other,
    // and the next one waiting (its event may arrive first) is left alone.
    const id = pendingProfileUpdate.value?.id;
    try {
      await invoke("respond_profile_update_request", { approved, id });
    } catch (e) {
      console.error("Failed to respond to profile-update request:", e);
    } finally {
      if (pendingProfileUpdate.value?.id === id)
        pendingProfileUpdate.value = null;
    }
  });

  const handleCellOpResponse = $(async (approved: boolean) => {
    if (await yesTooSoon(approved)) return;
    // The request this dialog showed: the answer goes to it and no other,
    // and the next one waiting (its event may arrive first) is left alone.
    const id = pendingCellOp.value?.id;
    try {
      await invoke("respond_cell_op_request", { approved, id });
    } catch (e) {
      console.error("Failed to respond to operation request:", e);
    } finally {
      if (pendingCellOp.value?.id === id) pendingCellOp.value = null;
    }
  });

  const handleRawSignResponse = $(async (approved: boolean) => {
    if (await yesTooSoon(approved)) return;
    // The request this dialog showed: the answer goes to it and no other,
    // and the next one waiting (its event may arrive first) is left alone.
    const id = pendingRawSign.value?.id;
    try {
      await invoke("respond_raw_sign_request", { approved, id });
    } catch (e) {
      console.error("Failed to respond to sign request:", e);
    } finally {
      if (pendingRawSign.value?.id === id) pendingRawSign.value = null;
    }
  });

  const handleManifestSignResponse = $(async (approved: boolean) => {
    if (await yesTooSoon(approved)) return;
    // One dialog shows at a time; the answer goes to the request it showed.
    const id = pendingReleaseSign.value?.id ?? pendingManifestSign.value?.id;
    try {
      await invoke("respond_manifest_sign_request", { approved, id });
    } catch (e) {
      console.error("Failed to respond to manifest signing request:", e);
    } finally {
      if (pendingManifestSign.value?.id === id)
        pendingManifestSign.value = null;
      if (pendingReleaseSign.value?.id === id) pendingReleaseSign.value = null;
    }
  });

  // Claim a relay code (typed or deep-linked) and open the approval screen.

  const handleRelayResponse = $(async (approved: boolean) => {
    // The claim this dialog showed: the answer goes to it and no other.
    const id = pendingRelayClaim.value?.id;
    if (!id) return;
    if (await yesTooSoon(approved)) return;
    if (pendingRelayClaim.value?.id !== id) return;
    const wasApproving = approved;
    pendingRelayClaim.value = null;
    // Back to the browser that asked (when a flowsta:// link raised the Vault).
    setTimeout(
      () => {
        invoke("relay_step_back").catch(() => {});
      },
      approved ? 900 : 200,
    );
    try {
      if (approved) {
        await invoke("relay_approve", { apiUrl: __API_URL__, id });
        relayApprovedFlash.value = true;
        setTimeout(() => (relayApprovedFlash.value = false), 5000);
      } else {
        await invoke("relay_deny", { apiUrl: __API_URL__, id });
      }
    } catch (e) {
      console.error("Relay response failed:", e);
      if (wasApproving && !pendingRelayClaim.value) {
        relayError.value =
          "Approval failed - the request may have expired. Get a fresh code on your other device.";
        relayCodeModal.value = true;
      }
    }
  });

  // Check vault status on mount
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    // Signal Rust backend that the frontend has loaded (shows the window)
    emit("frontend-ready");
    try {
      const status = await invoke<{
        initialized: boolean;
        unlocked: boolean;
      }>("get_vault_status");

      if (!status.initialized) {
        screen.value = "setup";
      } else if (!status.unlocked) {
        screen.value = "unlock";
      } else {
        screen.value = "dashboard";
        await fetchProfile();
        checkConnectivity();
        // Already unlocked at mount (a frontend reload): same catch-up as
        // the unlock path, so a confirmed email change is not missed.
        invoke<{ status: string }>("check_email_change", {
          apiUrl: __API_URL__,
        })
          .then((r) => {
            if (r.status === "applied") fetchProfile();
          })
          .catch(() => {});
        try {
          autoLockMinutes.value = await invoke<number>("get_auto_lock_minutes");
        } catch {
          /* use default */
        }
      }
    } catch {
      screen.value = "setup";
    }
  });

  if (screen.value === "loading") {
    return (
      <div class="v-page flex min-h-screen items-center justify-center">
        <div class="text-center">
          <div class="mb-4 inline-flex h-12 w-12 items-center justify-center">
            <svg
              class="h-8 w-8 animate-spin text-accent"
              fill="none"
              viewBox="0 0 24 24"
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
                d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"
              />
            </svg>
          </div>
          <p class="text-sm text-fg-2">Loading Flowsta Vault...</p>
        </div>
      </div>
    );
  }

  if (screen.value === "setup" || screen.value === "add-identity") {
    return (
      <SetupWizard
        mode={screen.value === "add-identity" ? "add" : undefined}
        start={setupStart.value}
        onCancel$={$(async () => {
          screen.value = "unlock";
        })}
        onComplete$={async () => {
          screen.value = "dashboard";
          void noteOpened();
          // The wizard draws over whatever page was open (Reset lives in
          // Settings), so a restored vault used to land on Settings and
          // never see the Overview's restore-or-fresh card. Always land
          // on the Overview after the wizard.
          await nav("/");
          await fetchProfile();
          checkConnectivity();
          // A brand-new identity learns its email's verified state from a
          // vault-grant; without this it would report "not verified" to
          // apps until the first relock (device-hosted only; the command
          // refuses the rest before any network call).
          invoke<{ status: string }>("check_email_change", {
            apiUrl: __API_URL__,
          })
            .then((r) => {
              if (r.status === "applied") fetchProfile();
            })
            .catch(() => {});
        }}
      />
    );
  }

  if (screen.value === "unlock") {
    return (
      <>
        <UnlockScreen
          notice={
            unlockAttention.value
              ? {
                  title:
                    unlockAttention.value.reason === "profile"
                      ? "A profile update is waiting"
                      : unlockAttention.value.reason === "sign-in"
                        ? "A sign-in is waiting"
                        : "A file is waiting to be signed",
                  body:
                    unlockAttention.value.reason === "sign-in" &&
                    unlockAttention.value.label &&
                    unlockAttention.value.app_name
                      ? `${unlockAttention.value.app_name} asked to ${unlockAttention.value.label.charAt(0).toLowerCase()}${unlockAttention.value.label.slice(1)}. Unlock your Vault to continue.`
                      : unlockAttention.value.reason === "sign-in" &&
                          unlockAttention.value.label
                        ? `${unlockAttention.value.label}, from ${unlockAttention.value.origin || "a Flowsta page"}. Unlock your Vault to carry on.`
                        : `${unlockAttention.value.origin || "A Flowsta page"} is waiting - unlock your Vault to ${unlockAttention.value.reason === "sign-in" ? "carry on" : "review and approve it"}.`,
                }
              : queuedRelayCode.value
                ? {
                    title: "A sign-in is waiting",
                    body: "A browser asked to sign in with your Flowsta identity. Unlock your Vault to review it; the request lasts about five minutes.",
                  }
                : null
          }
          onUnlock$={handleUnlockPassword}
          onAddIdentity$={$(async () => {
            setupStart.value = "start";
            screen.value = "add-identity";
          })}
          onResetVault$={async (then) => {
            // It must go from the disk (vault, key store, conductor), not only
            // from the screen: the next identity set up here would inherit
            // the old key store under another password and never connect.
            // Only the one chosen on the unlock screen goes; others stay,
            // and setup then brings this one back beside them.
            const remaining = await invoke<number>("reset_vault").catch(async (why) => {
              // Something of it stayed behind. With no identity left there
              // is nothing to unlock: setup is where the person goes on.
              const left = await invoke<unknown[]>("list_identities").catch(() => null);
              if (left?.length !== 0) throw why;
              console.error("Not everything was removed:", why);
              return 0;
            });
            setupStart.value = then;
            screen.value = remaining > 0 ? "add-identity" : "setup";
          }}
        />
      </>
    );
  }

  // Prefer the display name; fall back to @username, then a neutral label -
  // never raw hashes, and never a VANISHED chip (offline restores have no
  // account-layer fields until reconcile).
  const displayName =
    userProfile.displayName ||
    (userProfile.username ? "@" + userProfile.username : "") ||
    "Your identity";

  // Dashboard: the menu down the left, then one column: the identity row,
  // anything the whole Vault has to say, and the page.
  return (
    <div class="v-page flex h-screen">
      <SideMenu
        connectionStatus={connectionStatus}
        conductorStatus={conductorStatus}
        cellsReady={cellsReady}
        conductorMessage={conductorMessage}
        switchNotice={switchNotice}
        onApproveSignIn$={$(() => {
          relayError.value = null;
          relayCodeInput.value = "";
          relayCodeModal.value = true;
        })}
        onLock$={lockVault}
        devicesLight={devicesLight}
        moreOpen={moreOpen}
      />
      <BottomBar moreOpen={moreOpen} />

      {/* min-w-0 and overflow-y-auto: the column scrolls, the menu stays.
          In a narrow window the page ends above the bottom bar. */}
      <main class="min-w-0 flex-1 overflow-y-auto max-[799px]:pb-[76px]">
        <div class="mx-auto flex max-w-[1040px] flex-col gap-5 px-4 py-3 min-[800px]:py-[18px] min-[800px]:pl-5 min-[800px]:pr-9">
          <TopBar
            displayName={displayName}
            userProfile={userProfile}
            profileMenuOpen={profileMenuOpen}
            identityCount={identityCount}
            planInfo={planInfo}
            updateReady={updateReady}
            updateStage={updateStage}
            status={statusLine({
              connection: connectionStatus.value,
              conductor: conductorStatus.value,
              cellsReady: cellsReady.value,
              devices: devicesLight.value,
            })}
            refreshIdentityCount={refreshIdentityCount}
            refreshPlan={refreshPlan}
            onLock$={lockVault}
            onAddIdentity$={$(async () => {
              await invoke("lock_vault");
              setupStart.value = "start";
              screen.value = "add-identity";
            })}
          />

          {/* Hard update gate - the API says this build is below the DNA's
              min_vault_version. Advisory: the vault stays usable. */}
          {appUpdateRequired.value !== null && (
            <div>
              <Callout
                intent="warning"
                title={`Flowsta Vault ${appUpdateRequired.value || "update"} or newer is needed`}
                actionLabel="Get the update"
                onAction$={() => open(`${__WEB_URL__}/vault/`)}
              >
                Until you update you won't sync with the network. Your local
                data stays safe and accessible.
              </Callout>
            </div>
          )}

          <div>
            <Slot />
          </div>
        </div>
      </main>

      {/* Generic /sign approval dialog */}
      {pendingRawSign.value && activeRequest.value === "raw-sign" && (
        <RawSignRequest
          request={pendingRawSign.value}
          onAnswer$={handleRawSignResponse}
        />
      )}

      {/* Node manifest signing: every item the manifest carries, then sign */}
      {pendingManifestSign.value && (
        <NodeManifestRequest
          request={pendingManifestSign.value}
          onAnswer$={handleManifestSignResponse}
        />
      )}

      {/* Release manifest signing: the version and every file, then sign */}
      {pendingReleaseSign.value && (
        <ReleaseManifestRequest
          request={pendingReleaseSign.value}
          read={releaseRead}
          onAnswer$={handleManifestSignResponse}
        />
      )}

      {/* Relay login: enter-code modal */}
      {relayCodeModal.value && !pendingRelayClaim.value && (
        <Dialog data-testid="relay-code-modal" title="Approve a sign-in">
          <p class="text-sm leading-relaxed text-fg-2">
            Signing in on a phone or another browser? Enter the code it shows
            you.
          </p>
          <input
            type="text"
            value={relayCodeInput.value}
            placeholder="XXXX-XXXX"
            aria-label="Code"
            autoCapitalize="characters"
            autoCorrect="off"
            spellcheck={false}
            maxLength={9}
            class="v-focus w-full rounded-[14px] border border-control-line bg-field px-4 py-3 text-center font-mono text-lg tracking-widest text-fg placeholder:text-label"
            onInput$={(_, el) => {
              relayCodeInput.value = el.value;
            }}
            onKeyDown$={(e) => {
              if (
                e.key === "Enter" &&
                relayCodeInput.value.trim() &&
                !relayBusy.value
              ) {
                startRelayClaim(relayCodeInput.value);
              }
            }}
          />
          {relayError.value && (
            <p class="text-[13px] text-bad">{relayError.value}</p>
          )}
          <div q:slot="actions" class="contents">
            <Button
              onClick$={() => {
                relayCodeModal.value = false;
                relayError.value = null;
              }}
            >
              Cancel
            </Button>
            <Button
              kind="primary"
              disabled={relayBusy.value || !relayCodeInput.value.trim()}
              onClick$={() => startRelayClaim(relayCodeInput.value)}
            >
              {relayBusy.value ? "Checking…" : "Continue"}
            </Button>
          </div>
        </Dialog>
      )}

      {/* Relay login: approval dialog. Deliberately NO remember
          option - every cross-device sign-in is reviewed. */}
      {pendingRelayClaim.value && activeRequest.value === "relay-claim" && (
        <Dialog
          data-testid="relay-dialog"
          title={
            relayFromLink.value
              ? "Approve this sign-in?"
              : "Sign in on another device?"
          }
          from={
            relayFromLink.value
              ? "A browser on this device is waiting"
              : "A sign-in is waiting for your approval"
          }
        >
          <div
            q:slot="mark"
            class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-selected text-accent"
          >
            <svg
              class="h-5 w-5"
              fill="none"
              viewBox="0 0 24 24"
              stroke="currentColor"
              stroke-width={2}
            >
              <path
                stroke-linecap="round"
                stroke-linejoin="round"
                d="M12 18h.01M8 21h8a2 2 0 002-2V5a2 2 0 00-2-2H8a2 2 0 00-2 2v14a2 2 0 002 2z"
              />
            </svg>
          </div>
          <div class="flex flex-col gap-3 rounded-[18px] border border-inset-line bg-inset px-4 py-3.5">
            <Row
              label="Signs you in to"
              value={pendingRelayClaim.value.app_name}
              strong
            />
            <Row
              label="Where"
              value={`${pendingRelayClaim.value.ua_family || "A browser"}${
                pendingRelayClaim.value.ip_prefix
                  ? ` near ${pendingRelayClaim.value.ip_prefix}.x.x`
                  : ""
              }`}
            />
            {pendingRelayClaim.value.share_email && (
              <div class="flex flex-col gap-0.5">
                <Row
                  label="Email shared"
                  value={pendingRelayClaim.value.share_email}
                  strong
                />
                <p class="text-[13px] text-fg-2">
                  {pendingRelayClaim.value.app_name} receives it as text it can
                  keep and use to contact you.
                </p>
              </div>
            )}
          </div>

          <Caution>
            {relayFromLink.value
              ? "Only approve if you just started this sign-in. If you didn't, deny it."
              : "Only approve if YOU just requested this on your other device. If someone asked you to enter a code for them, deny it - that is a scam."}
          </Caution>

          <div q:slot="actions" class="contents">
            <Button
              data-testid="relay-deny"
              onClick$={() => handleRelayResponse(false)}
            >
              Deny
            </Button>
            <Button
              data-testid="relay-allow"
              kind="primary"
              onClick$={() => handleRelayResponse(true)}
            >
              Approve
            </Button>
          </div>
        </Dialog>
      )}

      <MessageStack
        updatedFrom={updatedFrom}
        updateReady={updateReady}
        updateStage={updateStage}
        autoApprovedNotice={autoApprovedNotice}
        relayApprovedFlash={relayApprovedFlash}
        opActivity={opActivity}
        opRecent={opRecent}
        opRecentOpen={opRecentOpen}
      />

      {/* Auth approval dialog overlay */}
      {pendingAuth.value && activeRequest.value === "auth" && (
        <SignInRequest
          request={pendingAuth.value}
          usedElsewhere={usedElsewhere.value}
          remember={rememberApp}
          onAnswer$={handleAuthResponse}
        />
      )}

      {/* Link-identity approval dialog overlay */}
      {pendingLinkIdentity.value && activeRequest.value === "link" && (
        <LinkRequest
          request={pendingLinkIdentity.value}
          usedElsewhere={linkUsedElsewhere.value}
          email={userProfile.email}
          onAnswer$={handleLinkIdentityResponse}
        />
      )}

      {pendingCellOp.value && activeRequest.value === "cell-op" && (
        <CellOpRequest
          request={pendingCellOp.value}
          onAnswer$={handleCellOpResponse}
        />
      )}

      {pendingTeamAccess.value && activeRequest.value === "team-access" && (
        <TeamAccessRequest
          request={pendingTeamAccess.value}
          onAnswer$={handleTeamAccessResponse}
        />
      )}

      {pendingSecretUse.value && activeRequest.value === "secret-use" && (
        <SecretUseRequest
          request={pendingSecretUse.value}
          onAnswer$={handleSecretUseResponse}
        />
      )}

      {pendingSecretSet.value && activeRequest.value === "secret-set" && (
        <SecretSetRequest
          key={pendingSecretSet.value.id}
          request={pendingSecretSet.value}
          onAnswer$={handleSecretSetResponse}
        />
      )}

      {pendingSealAccess.value && activeRequest.value === "seal-access" && (
        <SealAccessRequest
          request={pendingSealAccess.value}
          onAnswer$={handleSealAccessResponse}
        />
      )}

      {pendingProfileUpdate.value && activeRequest.value === "profile" && (
        <ProfileUpdateRequest
          request={pendingProfileUpdate.value}
          onAnswer$={handleProfileUpdateResponse}
        />
      )}

      {pendingDocumentSign.value && activeRequest.value === "document-sign" && (
        <DocumentSignRequest
          request={pendingDocumentSign.value}
          onAnswer$={handleDocumentSignResponse}
        />
      )}
    </div>
  );
});
