import {
  component$,
  useContext,
  useSignal,
  useStore,
  $,
  useVisibleTask$,
} from "@builder.io/qwik";
import { useNavigate } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open as pickFiles } from "@tauri-apps/plugin-dialog";
import { open } from "@tauri-apps/plugin-shell";
import { recentlyRestored, type ActivityLogEntry } from "~/lib/activity";
import EditThumbnailModal from "~/components/sign-it/EditThumbnailModal";
import { pendingSignPathsContext, signaturesContext } from "~/lib/context";
import { persistSignaturesCache } from "~/lib/signatures-cache";
import { Alert, ToneIcon } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card } from "~/components/ui/Card";
import { RichCard } from "~/components/ui/RichCard";
import { Empty, Skeleton } from "~/components/ui/Row";
import { Creation, type Signer } from "~/components/sign-it/Creation";
import { Gallery } from "~/components/sign-it/Gallery";
import { SayFields } from "~/components/sign-it/SayFields";
import { checkLine, nameOf, NOTHING_SAID, OPEN_CREATION, pictureOf, sayOf, shown, sizeOf, standing, usesLine, type Creation as Sig } from "~/lib/creations";

// Build-time API URL - vite's `define` injects this as a compile-time
// global (see vite.config.ts). It is NOT a property on `window`, so any
// `(window as any).__API_URL__` read is always undefined.
declare const __API_URL__: string;
declare const __WEB_URL__: string;

function formatBytes(bytes: number): string {
  if (bytes === 0) return "0 B";
  const k = 1024;
  const sizes = ["B", "KB", "MB", "GB"];
  const i = Math.min(Math.floor(Math.log(bytes) / Math.log(k)), sizes.length - 1);
  return `${(bytes / Math.pow(k, i)).toFixed(i > 0 ? 1 : 0)} ${sizes[i]}`;
}

// File size tiers. Hashing is streaming so it's effectively unbounded; the
// caps are about UX (progress UI, integrity-analysis memory).
const PROGRESS_THRESHOLD = 50 * 1024 * 1024;             // 50 MB
const ANALYSIS_LIMIT = 500 * 1024 * 1024;                // 500 MB
const SIGN_LIMIT = 10 * 1024 * 1024 * 1024;              // 10 GB

interface IntegrityIssue {
  check_type: string;
  severity: string;
  description: string;
}

interface IntegrityReport {
  checks_performed: string[];
  issues_found: IntegrityIssue[];
  checked_at: number;
}

interface SignResult {
  success: boolean;
  file_hash: string;
  signature: string;
  agent_pub_key: string;
  signed_at: number;
  action_hash: string | null;
  // e.g. "flowsta_signing_v1_4" - needed so per-signature actions like
  // Edit Thumbnail (gated on v1.3+) appear on freshly-signed entries.
  signing_app_id: string;
}

interface FileEntry {
  path: string;
  name: string;
  hash: string;
  integrityReport: IntegrityReport | null;
  perceptualHash: any | null;
  thumbnail: string | null;
}

/**
 * Keep only Warning/Critical concerns from an integrity report. Pure
 * helper kept at module scope so it's never captured into a Qwik closure
 * (a component-scoped function would fail serialization).
 */
function filterReport(report: IntegrityReport | null) {
  if (!report) return null;
  const concerns = report.issues_found.filter(
    (i) => i.severity === "Warning" || i.severity === "Critical"
  );
  return {
    checks_performed: report.checks_performed,
    issues_found: concerns,
    checked_at: report.checked_at,
  };
}

/** The month's signatures as the Vault counts them. An unlimited plan has no number for its limit. */
interface SignQuotaState {
  tier: string;
  used: number;
  limit: number;
  period_end: string | null;
  source: "online" | "cache";
}

type SigningStep = "idle" | "selected" | "analyzing" | "ready" | "signing" | "done";

export default component$(() => {
  const step = useSignal<SigningStep>("idle");
  const selectedFile = useSignal<string | null>(null);
  const fileName = useSignal("");
  const fileSize = useSignal(0);
  const fileHash = useSignal("");
  const integrityReport = useSignal<IntegrityReport | null>(null);
  const perceptualHash = useSignal<any | null>(null);
  const signResult = useSignal<SignResult | null>(null);
  const error = useSignal("");
  const isDragOver = useSignal(false);
  // Hash progress state - driven by `hash-progress` Tauri events. Only
  // surfaces in the UI for files large enough to warrant a progress bar.
  const hashing = useSignal(false);
  const hashProgress = useSignal(0); // 0..1
  // Shared signatures store from layout - same fetch backs Overview, Sign It
  // index, and View All so navigation between them is instant.
  const sigStore = useContext(signaturesContext);
  const recentSignatures = sigStore.signatures;
  const signaturesLoaded = sigStore.loaded;
  const existingSignatures = useSignal<any[]>([]);
  // Which creation's page is open, the one whose words are being changed,
  // who is signing, and what to say on the list after signing.
  const openHash = useSignal<string | null>(null);
  const amending = useSignal<Sig | null>(null);
  const me = useSignal<Signer | null>(null);
  const signedNote = useSignal<{ ok: number; total: number; failed: string[]; waiting?: boolean } | null>(null);
  const nav = useNavigate();

  // Thumbnail state (auto-generated for images)
  const thumbnailData = useSignal<string | null>(null);

  // Multi-file state
  const fileEntries = useSignal<FileEntry[]>([]);
  const hashingProgress = useSignal("");
  const signingProgress = useSignal(0);
  const signResults = useSignal<any[]>([]);
  const isBatch = useSignal(false);

  // Modal targets. Internal state (form values, in-flight flags, errors)
  // lives inside each shared modal component below.
  const editThumbTarget = useSignal<any | null>(null);

  // The signature allowance. Rust owns it: it refreshes from the server,
  // falls back to the kept copy offline, answers whether a number of
  // signatures fit, and counts each published signature itself.
  const quota = useSignal<SignQuotaState | null>(null);
  const quotaLoading = useSignal(true);

  const refreshQuota = $(async (wanted = 0) => {
    let answer: (SignQuotaState & { enough: boolean; refusal: string | null }) | null = null;
    try {
      answer = await invoke("sign_allowance", { wanted, apiUrl: __API_URL__ });
      if (answer) quota.value = answer;
    } catch { /* nothing known yet: signing is still allowed */ }
    quotaLoading.value = false;
    return answer;
  });

  // Signals to receive file paths from Tauri drag-drop (bridges native event → Qwik reactivity)
  const droppedFilePath = useSignal<string | null>(null);
  const droppedFilePaths = useSignal<string[] | null>(null);

  // Files queued by the OS "Sign with Flowsta Vault" right-click integration
  // (Linux .desktop, Windows registry, macOS Service). The layout drains
  // the Rust queue into this signal; we route them into the same drag-drop
  // signals so they reuse the existing analyse/batch flow.
  const pendingSignPaths = useContext(pendingSignPathsContext);
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track }) => {
    const queued = track(() => pendingSignPaths.value);
    if (queued.length === 0) return;
    if (step.value !== "idle" || amending.value) return; // don't interrupt an in-progress flow
    if (queued.length === 1) {
      droppedFilePath.value = queued[0];
    } else {
      droppedFilePaths.value = queued;
    }
    pendingSignPaths.value = []; // mark consumed
  });

  // Listen for Tauri native drag-and-drop
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    const unlistenPromise = getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === "enter" || event.payload.type === "over") {
        isDragOver.value = true;
      } else if (event.payload.type === "drop") {
        isDragOver.value = false;
        // An agreement dropped here opens in Agreements (the layout takes it).
        const paths = ((event.payload as any).paths as string[]).filter(
          (p) => !p.toLowerCase().endsWith(".flowsta-agreement"),
        );
        if (paths?.length > 0 && step.value === "idle" && !amending.value) {
          if (paths.length === 1) {
            droppedFilePath.value = paths[0];
          } else {
            // Multi-file drop - use batch flow
            droppedFilePaths.value = paths;
          }
        }
      } else {
        isDragOver.value = false;
      }
    });

    cleanup(() => {
      unlistenPromise.then((fn) => fn());
    });
  });

  // A vault restored from its phrase in the last half hour: its signatures
  // are still coming back from the network, so an empty list is "syncing",
  // not "none yet".
  const restoredRecently = useSignal(false);
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    // Another page asked for one creation: it opens as soon as it is in the list.
    const wanted = sessionStorage.getItem(OPEN_CREATION);
    if (wanted) {
      sessionStorage.removeItem(OPEN_CREATION);
      openHash.value = wanted;
    }
    try {
      const id = await invoke<{ did: string; display_name: string | null; web_username: string | null }>("get_identity");
      me.value = { did: id.did, name: id.display_name, username: id.web_username };
    } catch {
      /* locked: the page is not shown */
    }
    try {
      const log = await invoke<ActivityLogEntry[]>("get_activity", { limit: 20 });
      restoredRecently.value = recentlyRestored(log);
    } catch {
      restoredRecently.value = false;
    }
  });

  // React to dropped file path - inline the processFile logic
  // (QRL functions like processFile aren't available in useVisibleTask$)
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ track }) => {
    const filePath = track(() => droppedFilePath.value);
    if (!filePath) return;
    droppedFilePath.value = null;
    openHash.value = null;
    signedNote.value = null;

    error.value = "";
    selectedFile.value = filePath;
    const parts = filePath.replace(/\\/g, "/").split("/");
    fileName.value = parts[parts.length - 1];
    step.value = "analyzing";

    try {
      const { invoke: inv } = await import("@tauri-apps/api/core");

      let size: number;
      try {
        size = await inv<number>("get_file_size", { path: filePath });
      } catch (e) {
        error.value = `Could not read file: ${e}`;
        step.value = "idle";
        return;
      }
      fileSize.value = size;
      if (size > SIGN_LIMIT) {
        error.value = `File is too large to sign (${formatBytes(size)}). Maximum is ${formatBytes(SIGN_LIMIT)}.`;
        step.value = "idle";
        return;
      }
      const analysisSkipped = size > ANALYSIS_LIMIT;

      hashing.value = true;
      hashProgress.value = 0;
      let hash: string;
      try {
        hash = await inv<string>("hash_file", { path: filePath });
      } catch (e) {
        error.value = typeof e === "string" ? e : `Hashing failed: ${e}`;
        step.value = "idle";
        return;
      } finally {
        hashing.value = false;
        hashProgress.value = 0;
      }
      fileHash.value = hash;

      if (analysisSkipped) {
        integrityReport.value = null;
        perceptualHash.value = null;
        thumbnailData.value = null;
      } else {
        try {
          integrityReport.value = await inv<IntegrityReport>("analyze_file", { path: filePath });
        } catch { integrityReport.value = null; }
        try {
          perceptualHash.value = await inv<any>("generate_perceptual_hash", { path: filePath });
        } catch { perceptualHash.value = null; }
        try {
          thumbnailData.value = await inv<string | null>("generate_thumbnail", { path: filePath });
        } catch { thumbnailData.value = null; }
      }

      // Check existing signatures (API first, local conductor fallback)
      existingSignatures.value = [];
      try {
        const apiUrl = __API_URL__;
        const resp = await fetch(`${apiUrl}/api/v1/sign-it/verify?hash=${hash}`);
        if (resp.ok) {
          const data = await resp.json();
          if (data.signatures?.length > 0) existingSignatures.value = data.signatures;
        }
      } catch {
        try {
          const localSigs = await inv<any[]>("get_signatures_for_hash", { fileHash: hash });
          if (Array.isArray(localSigs) && localSigs.length > 0) existingSignatures.value = localSigs;
        } catch { /* offline, no check available */ }
      }

      step.value = "ready";
    } catch (e: any) {
      error.value = `Analysis failed: ${e}`;
      step.value = "idle";
    }
  });

  // React to multi-file drop - batch hash and analyze
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ track }) => {
    const paths = track(() => droppedFilePaths.value);
    if (!paths || paths.length === 0) return;
    droppedFilePaths.value = null;
    openHash.value = null;
    signedNote.value = null;

    error.value = "";
    isBatch.value = true;
    step.value = "analyzing";
    hashingProgress.value = `0 of ${paths.length}`;

    try {
      const { invoke: inv } = await import("@tauri-apps/api/core");
      const entries: FileEntry[] = [];

      for (let i = 0; i < paths.length; i++) {
        const filePath = paths[i];
        const parts = filePath.replace(/\\/g, "/").split("/");
        const name = parts[parts.length - 1];
        hashingProgress.value = `${i + 1} of ${paths.length}`;

        let size: number;
        try {
          size = await inv<number>("get_file_size", { path: filePath });
        } catch (e) {
          throw new Error(`${name}: could not read file (${e})`);
        }
        if (size > SIGN_LIMIT) {
          throw new Error(`${name} is too large to sign (${formatBytes(size)}). Maximum is ${formatBytes(SIGN_LIMIT)}.`);
        }
        const analysisSkipped = size > ANALYSIS_LIMIT;

        // Track in-flight progress for the current file. Cancel applies to
        // whatever's currently hashing; the for-loop catch handles abort.
        fileSize.value = size;
        fileName.value = name;
        hashing.value = true;
        hashProgress.value = 0;
        let hash: string;
        try {
          hash = await inv<string>("hash_file", { path: filePath });
        } finally {
          hashing.value = false;
          hashProgress.value = 0;
        }

        let report: IntegrityReport | null = null;
        let phash = null;
        let thumb: string | null = null;
        if (!analysisSkipped) {
          try { report = await inv<IntegrityReport>("analyze_file", { path: filePath }); } catch { /* best effort: the file is signed without it */ }
          try { phash = await inv<any>("generate_perceptual_hash", { path: filePath }); } catch { /* best effort: the file is signed without it */ }
          try { thumb = await inv<string | null>("generate_thumbnail", { path: filePath }); } catch { /* best effort: the file is signed without it */ }
        }

        entries.push({ path: filePath, name, hash, integrityReport: report, perceptualHash: phash, thumbnail: thumb });
      }

      fileEntries.value = entries;
      step.value = "ready";
    } catch (e: any) {
      error.value = `Analysis failed: ${e}`;
      step.value = "idle";
    }
  });

  // A file's name is not in its public record. It is kept in the person's
  // private data, so each of their devices shows it: names this device
  // knows and the others do not are kept there, and names the others kept
  // are shown here. The first name kept for a file stays.
  const namesBusy = useSignal(false);
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ track }) => {
    const loaded = track(() => signaturesLoaded.value);
    const count = track(() => recentSignatures.value.length);
    if (!loaded || count === 0 || namesBusy.value) return;
    namesBusy.value = true;
    try {
      const kept = await invoke<Record<string, string>>("creation_names");
      const mine = (recentSignatures.value as Sig[])
        .filter((s) => s.file_hash && s.fileName && !kept[s.file_hash])
        .map((s) => [s.file_hash!, s.fileName!] as [string, string]);
      if (mine.length > 0) await invoke("creation_names_keep", { names: mine });
      if ((recentSignatures.value as Sig[]).some((s) => s.file_hash && !s.fileName && kept[s.file_hash])) {
        recentSignatures.value = recentSignatures.value.map((s: any) => (s.file_hash && !s.fileName && kept[s.file_hash] ? { ...s, fileName: kept[s.file_hash] } : s));
        persistSignaturesCache(recentSignatures.value);
      }
    } catch {
      /* the private data is not ready: names kept on this device still show */
    } finally {
      namesBusy.value = false;
    }
  });

  // Listen for hash-progress events emitted by the Rust hasher. Only one
  // hash runs at a time (single-flight guaranteed by the UI), so the global
  // signal is fine here.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ cleanup }) => {
    const { listen } = await import("@tauri-apps/api/event");
    const unlisten = await listen<{ hashed: number; total: number }>(
      "hash-progress",
      (event) => {
        const { hashed, total } = event.payload;
        if (total > 0) hashProgress.value = hashed / total;
      },
    );
    cleanup(() => { unlisten(); });
  });

  // Phase 8: refresh quota when the Vault window regains focus.
  // Covers the case where a user signs on Website → switches to Vault:
  // the meter updates to reflect the server-side change.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    const onFocus = () => { refreshQuota(); };
    const onVisibility = () => {
      if (document.visibilityState === "visible") refreshQuota();
    };
    window.addEventListener("focus", onFocus);
    document.addEventListener("visibilitychange", onVisibility);
    cleanup(() => {
      window.removeEventListener("focus", onFocus);
      document.removeEventListener("visibilitychange", onVisibility);
    });
  });

  // Quota loads independently - needs to fire on page mount even if the
  // signatures store is already populated from cache.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    refreshQuota();
  });

  // Metadata form - all empty by default (opt-in declarations)
  const metadata = useStore({ intent: "authorship", ...NOTHING_SAID });

  // Tier-aware helper: reads size, validates limits, hashes (with progress),
  // and runs integrity analysis only for files small enough to fit in RAM.
  // Returns either { ok: true, ... } or { ok: false, error }.
  const analyzeOneFile = $(async (filePath: string): Promise<
    | { ok: true; size: number; hash: string; report: IntegrityReport | null; analysisSkipped: boolean }
    | { ok: false; error: string }
  > => {
    const { invoke: inv } = await import("@tauri-apps/api/core");

    let size: number;
    try {
      size = await inv<number>("get_file_size", { path: filePath });
    } catch (e: any) {
      return { ok: false, error: `Could not read file: ${e}` };
    }
    fileSize.value = size;

    if (size > SIGN_LIMIT) {
      return {
        ok: false,
        error: `File is too large to sign (${formatBytes(size)}). Maximum is ${formatBytes(SIGN_LIMIT)}.`,
      };
    }

    const analysisSkipped = size > ANALYSIS_LIMIT;

    hashing.value = true;
    hashProgress.value = 0;
    let hash: string;
    try {
      hash = await inv<string>("hash_file", { path: filePath });
    } catch (e: any) {
      return { ok: false, error: typeof e === "string" ? e : `Hashing failed: ${e}` };
    } finally {
      hashing.value = false;
      hashProgress.value = 0;
    }

    let report: IntegrityReport | null = null;
    if (!analysisSkipped) {
      try {
        report = await inv<IntegrityReport>("analyze_file", { path: filePath });
      } catch (e) {
        // Non-fatal - proceed without integrity report
        console.warn("analyze_file failed:", e);
      }
    }

    return { ok: true, size, hash, report, analysisSkipped };
  });

  const processFile = $(async (filePath: string) => {
    error.value = "";
    openHash.value = null;
    signedNote.value = null;
    selectedFile.value = filePath;

    // Extract filename from path
    const parts = filePath.replace(/\\/g, "/").split("/");
    fileName.value = parts[parts.length - 1];

    step.value = "analyzing";

    try {
      const result = await analyzeOneFile(filePath);
      if (!result.ok) {
        error.value = result.error;
        step.value = "idle";
        return;
      }
      fileHash.value = result.hash;
      integrityReport.value = result.report;

      // Generate perceptual hash (for fuzzy matching) - skip for huge files,
      // it'd OOM the same way analyze_file would.
      if (!result.analysisSkipped) {
        try {
          const phash = await invoke<any>("generate_perceptual_hash", { path: filePath });
          perceptualHash.value = phash;
        } catch {
          perceptualHash.value = null;
        }

        // Generate thumbnail (images only) - also a full-file read
        try {
          const thumb = await invoke<string | null>("generate_thumbnail", { path: filePath });
          thumbnailData.value = thumb;
        } catch {
          thumbnailData.value = null;
        }
      } else {
        perceptualHash.value = null;
        thumbnailData.value = null;
      }

      // Check for existing signatures (API first, fall back to local conductor)
      existingSignatures.value = [];
      try {
        const apiUrl = __API_URL__;
        const resp = await fetch(`${apiUrl}/api/v1/sign-it/verify?hash=${result.hash}`);
        if (resp.ok) {
          const data = await resp.json();
          if (data.signatures?.length > 0) {
            existingSignatures.value = data.signatures;
          }
        }
      } catch {
        // Offline or API unavailable - try local conductor
        try {
          const localSigs = await invoke<any[]>("get_signatures_for_hash", { fileHash: result.hash });
          if (Array.isArray(localSigs) && localSigs.length > 0) {
            existingSignatures.value = localSigs;
          }
        } catch {
          // No existing signatures check available - continue anyway
        }
      }

      step.value = "ready";
    } catch (e) {
      error.value = `Analysis failed: ${e}`;
      step.value = "idle";
    }
  });

  const handleFilePick = $(async () => {
    const selected = await pickFiles({
      multiple: true,
      title: "Select files to sign",
    });
    if (selected) {
      if (Array.isArray(selected)) {
        if (selected.length === 1) {
          await processFile(selected[0]);
        } else if (selected.length > 1) {
          droppedFilePaths.value = selected;
        }
      } else {
        await processFile(selected as string);
      }
    }
  });

  const buildContentRights = $(() => {
    const cr: Record<string, string> = {};
    if (metadata.license) cr.license = metadata.license;
    if (metadata.commercialLicensing) cr.commercial_licensing = metadata.commercialLicensing;
    if (metadata.aiTraining) cr.ai_training = metadata.aiTraining;
    if (metadata.contactPreference) cr.contact_preference = metadata.contactPreference;
    return Object.keys(cr).length > 0 ? cr : null;
  });


  const handleSign = $(async () => {
    // A change to what a signature says: a new signature that takes the
    // earlier one's place. Both stay on record; it uses one signature.
    if (amending.value) {
      const target = amending.value;
      if (!target.action_hash || !target.file_hash || step.value === "signing") return;
      const room = await refreshQuota(1);
      if (room && !room.enough) {
        error.value = room.refusal || "";
        return;
      }
      step.value = "signing";
      error.value = "";
      try {
        const rights = await buildContentRights();
        const result = await invoke<SignResult>("sign_file", {
          fileHash: target.file_hash,
          intent: target.intent || "authorship",
          aiGeneration: metadata.aiGeneration || null,
          contentRights: rights,
          integrityReport: null,
          perceptualHash: target.perceptual_hash || null,
          comment: metadata.comment.trim() || null,
          supersedes: target.action_hash,
          apiUrl: __API_URL__,
        });
        const counted = (result as any).allowance;
        if (counted) quota.value = counted;
        // The picture is kept by the record it belongs to: it goes across.
        if (target.thumbnail && result.action_hash) {
          await invoke("set_thumbnail", { actionHashHex: result.action_hash, thumbnail: target.thumbnail }).catch(() => { /* the change itself is saved */ });
        }
        await sigStore.refresh().catch(() => { /* the list is put right below */ });
        if (result.action_hash) {
          const head = result.action_hash;
          const there = recentSignatures.value.some((s: any) => s.action_hash === head);
          recentSignatures.value = there
            ? recentSignatures.value.map((s: any) => (s.action_hash === head ? { ...s, fileName: s.fileName || target.fileName, thumbnail: s.thumbnail || target.thumbnail } : s))
            : [
                { ...target, action_hash: head, signed_at: result.signed_at, supersedes: target.action_hash, superseded_by: null, ai_generation: metadata.aiGeneration || null, content_rights: rights, comment: metadata.comment.trim() || null },
                ...recentSignatures.value.map((s: any) => (s.action_hash === target.action_hash ? { ...s, superseded_by: head } : s)),
              ];
          persistSignaturesCache(recentSignatures.value);
          openHash.value = head;
        }
        Object.assign(metadata, NOTHING_SAID);
        amending.value = null;
        step.value = "idle";
        window.scrollTo(0, 0);
      } catch (e) {
        error.value = typeof e === "string" ? e : "The change could not be saved. Try again.";
        step.value = "idle";
      }
      return;
    }

    // Ask Rust whether these signatures fit before starting. It checks
    // again for each one as it signs.
    const requested = isBatch.value ? fileEntries.value.length : 1;
    const allowance = await refreshQuota(requested);
    if (allowance && !allowance.enough) {
      error.value = allowance.refusal || "";
      step.value = "ready";
      return;
    }

    step.value = "signing";
    error.value = "";

    const contentRights = await buildContentRights();

    if (isBatch.value && fileEntries.value.length > 0) {
      // Batch signing
      signingProgress.value = 0;
      const results: any[] = [];

      for (let i = 0; i < fileEntries.value.length; i++) {
        const entry = fileEntries.value[i];
        signingProgress.value = i + 1;
        try {
          const result = await invoke<SignResult>("sign_file", {
            fileHash: entry.hash,
            intent: metadata.intent,
            aiGeneration: metadata.aiGeneration || null,
            contentRights: contentRights,
            integrityReport: filterReport(entry.integrityReport),
            perceptualHash: entry.perceptualHash || null,
            comment: metadata.comment.trim() || null,
            supersedes: null,
            apiUrl: __API_URL__,
          });
          results.push({ ...result, fileName: entry.name, thumbnail: entry.thumbnail, success: true });
          const counted = (result as any).allowance;
          if (counted) quota.value = counted;
        } catch (e) {
          results.push({ fileName: entry.name, file_hash: entry.hash, success: false, error: `${e}` });
        }
      }

      signResults.value = results;
      // Optimistic prepend into the app-wide store - ADD, never truncate.
      // This signal is shared by every view (the old slice-to-10 here was
      // silently shrinking the whole list until the next refresh).
      const successful = results.filter(r => r.success);
      const newHashes = new Set(successful.map((r: any) => r.action_hash).filter(Boolean));
      recentSignatures.value = [
        ...successful,
        ...recentSignatures.value.filter((s: any) => !newHashes.has(s.action_hash)),
      ];
      persistSignaturesCache(recentSignatures.value);
      // Back to the list, which says how it went.
      signedNote.value = { ok: successful.length, total: results.length, failed: results.filter((r) => !r.success).map((r) => r.fileName) };
      step.value = "idle";
      fileEntries.value = [];
      signResults.value = [];
      isBatch.value = false;
      signingProgress.value = 0;
      metadata.comment = "";
      window.scrollTo(0, 0);

      // Store thumbnails on DHT (non-blocking, best-effort). Sequential,
      // not parallel - concurrent commits race on the source chain head.
      const withThumbs = successful.filter((r: any) => r.thumbnail && r.action_hash);
      (async () => {
        for (const r of withThumbs) {
          await invoke("set_thumbnail", {
            actionHashHex: r.action_hash,
            thumbnail: r.thumbnail,
          }).catch(() => { /* non-blocking - thumbnail is cosmetic */ });
        }
      })();
    } else if (fileHash.value) {
      // Single file signing
      try {
        const result = await invoke<SignResult>("sign_file", {
          fileHash: fileHash.value,
          intent: metadata.intent,
          aiGeneration: metadata.aiGeneration || null,
          contentRights: contentRights,
          integrityReport: filterReport(integrityReport.value),
          perceptualHash: perceptualHash.value || null,
          comment: metadata.comment.trim() || null,
          supersedes: null,
          apiUrl: __API_URL__,
        });

        signResult.value = result;
        const counted = (result as any).allowance;
        if (counted) quota.value = counted;
        const enrichedResult = { ...result, fileName: fileName.value, thumbnail: thumbnailData.value, perceptual_hash: perceptualHash.value || null };
        // ADD to the shared store, never truncate it (views slice for display).
        recentSignatures.value = [
          enrichedResult,
          ...recentSignatures.value.filter(
            (s: any) => s.action_hash !== (enrichedResult as any).action_hash,
          ),
        ];
        persistSignaturesCache(recentSignatures.value);

        // Store thumbnail on DHT (non-blocking, best-effort)
        if (thumbnailData.value && result.action_hash) {
          invoke("set_thumbnail", {
            actionHashHex: result.action_hash,
            thumbnail: thumbnailData.value,
          }).catch(() => { /* non-blocking - thumbnail is cosmetic */ });
        }
        // On to the new creation's own page; one not on the network yet is said on the list.
        if (result.action_hash) openHash.value = result.action_hash;
        else signedNote.value = { ok: 1, total: 1, failed: [], waiting: true };
        step.value = "idle";
        selectedFile.value = null;
        fileHash.value = "";
        integrityReport.value = null;
        perceptualHash.value = null;
        existingSignatures.value = [];
        thumbnailData.value = null;
        metadata.comment = "";
        window.scrollTo(0, 0);
      } catch (e) {
        error.value = `Signing failed: ${e}`;
        step.value = "ready";
      }
    }
  });

  const resetForm = $(() => {
    step.value = "idle";
    selectedFile.value = null;
    fileName.value = "";
    fileSize.value = 0;
    fileHash.value = "";
    integrityReport.value = null;
    perceptualHash.value = null;
    signResult.value = null;
    existingSignatures.value = [];
    error.value = "";
    thumbnailData.value = null;
    // Comment is file-specific; clear it between signings (other metadata
    // stays sticky for the session - most users sign with the same license
    // repeatedly).
    metadata.comment = "";
    // Batch state
    fileEntries.value = [];
    signResults.value = [];
    isBatch.value = false;
    signingProgress.value = 0;
    hashingProgress.value = "";
  });

  // Withdrawn: it stays in the list, gray, and says so.
  const onRevoked = $((actionHash: string, reason: string | null) => {
    recentSignatures.value = recentSignatures.value.map((s: any) =>
      s.action_hash === actionHash ? { ...s, revoked: true, revoked_at: Date.now(), revocation_reason: reason } : s,
    );
    persistSignaturesCache(recentSignatures.value);
  });

  const startChange = $((sig: Sig) => {
    Object.assign(metadata, sayOf(sig));
    error.value = "";
    amending.value = sig;
    window.scrollTo(0, 0);
  });
  const cancelChange = $(() => {
    Object.assign(metadata, NOTHING_SAID);
    error.value = "";
    amending.value = null;
  });

  const onThumbnailSaved = $((actionHash: string, thumbnail: string) => {
    recentSignatures.value = recentSignatures.value.map((s: any) =>
      s.action_hash === actionHash ? { ...s, thumbnail } : s
    );
    persistSignaturesCache(recentSignatures.value);
  });

  const wanted = amending.value ? 1 : isBatch.value ? fileEntries.value.length : 1;
  const left = quota.value && Number.isFinite(quota.value.limit) && quota.value.limit > 0 ? Math.max(0, quota.value.limit - quota.value.used) : null;
  const out = left !== null && wanted > left;
  const list = shown(recentSignatures.value as Sig[]);
  const opened = openHash.value ? ((recentSignatures.value as Sig[]).find((s) => s.action_hash === openHash.value) ?? null) : null;
  const signing = step.value === "ready" || step.value === "signing";
  const view = amending.value ? "change" : signing ? "sign" : step.value === "analyzing" ? "reading" : opened ? "creation" : "list";
  const files: { name: string; picture: string; line: { warn: boolean; line: string } }[] = isBatch.value
    ? fileEntries.value.map((entry) => ({
        name: entry.name,
        picture: pictureOf({ fileName: entry.name, thumbnail: entry.thumbnail, perceptual_hash: entry.perceptualHash }),
        line: checkLine(entry.integrityReport, 0, ANALYSIS_LIMIT).warn
          ? checkLine(entry.integrityReport, 0, ANALYSIS_LIMIT)
          : { warn: false, line: entry.integrityReport ? "Nothing hidden found in it" : "Not checked" },
      }))
    : [
        {
          name: fileName.value,
          picture: pictureOf({ fileName: fileName.value, thumbnail: thumbnailData.value, perceptual_hash: perceptualHash.value }),
          line: checkLine(integrityReport.value, fileSize.value, ANALYSIS_LIMIT),
        },
      ];
  const inside = integrityReport.value?.issues_found.filter((i) => i.severity === "Info") ?? [];
  const others = existingSignatures.value.length;

  return (
    <div class="flex flex-col gap-6" data-testid="creations-page" data-view={view}>
      {view === "list" && (
        <>
          <div class="flex flex-wrap items-center justify-between gap-3.5">
            <div class="flex flex-col gap-1">
              <h1 class="m-0 text-[clamp(30px,4vw,40px)] font-bold leading-tight tracking-[-0.03em] text-fg">Creations</h1>
              {/* How many stand: one replaced by a change or withdrawn is not counted. */}
              <p class="text-[15px] text-fg-2">
                <span data-testid="signatures-count" data-loaded={signaturesLoaded.value ? "1" : "0"}>
                  {signaturesLoaded.value ? standing(recentSignatures.value as Sig[]) : ""}
                </span>
                {signaturesLoaded.value ? " signed" : "Looking for what you signed"}
              </p>
            </div>
            {me.value?.username && (
              <Button size={48} onClick$={() => open(`${__WEB_URL__}/${me.value!.username}`)} data-testid="creations-profile">
                Your public profile
              </Button>
            )}
          </div>

          <RichCard
            color="cyan"
            art="creations"
            id={me.value?.did ?? ""}
            title="Drop files here to sign them"
            note="or click to choose files"
            over={isDragOver.value}
            data-testid="creations-drop"
            onClick$={handleFilePick}
          />

          {error.value && (
            <Alert tone="bad" title="That did not work" data-testid="creations-failed">
              {error.value}
            </Alert>
          )}
          {signedNote.value && (
            <Alert
              tone={signedNote.value.failed.length > 0 ? "warn" : "ok"}
              title={
                signedNote.value.total === 1
                  ? "Signed"
                  : `${signedNote.value.ok} of ${signedNote.value.total} files signed`
              }
              data-testid="creations-signed"
            >
              {signedNote.value.waiting
                ? "It was signed on this device and is not on the network yet. It shows here once it is."
                : signedNote.value.failed.length > 0
                  ? `Not signed: ${signedNote.value.failed.join(", ")}. Drop ${signedNote.value.failed.length === 1 ? "it" : "them"} again to try once more.`
                  : ""}
            </Alert>
          )}

          {!signaturesLoaded.value ? (
            <Card data-testid="creations-loading">
              <Skeleton lines={3} />
            </Card>
          ) : list.length === 0 ? (
            <Card>
              <Empty title={restoredRecently.value ? "Coming back from the network" : "Nothing signed yet"} data-testid="creations-empty">
                <span q:slot="note">
                  {restoredRecently.value
                    ? "What you signed returns in a few minutes."
                    : "What you sign shows up here, with proof that it was you. The files stay with you."}
                </span>
              </Empty>
            </Card>
          ) : (
            <Gallery
              list={list}
              onOpen$={(hash) => {
                signedNote.value = null;
                error.value = "";
                openHash.value = hash;
                window.scrollTo(0, 0);
              }}
            />
          )}
        </>
      )}

      {view === "reading" && (
        <Card data-testid="creations-reading">
          <div class="flex flex-col items-center gap-4 py-8">
            {hashing.value && fileSize.value > PROGRESS_THRESHOLD ? (
              <div class="flex w-full max-w-md flex-col gap-2.5">
                <div class="flex items-center justify-between gap-3 text-[15.5px]">
                  <span class="truncate text-fg">
                    Reading <span class="font-semibold">{fileName.value}</span>
                    {isBatch.value ? ` (${hashingProgress.value})` : ""}
                  </span>
                  <span class="flex-none tabular-nums text-fg-2">{Math.round(hashProgress.value * 100)}%</span>
                </div>
                <div class="h-2 w-full overflow-hidden rounded-full bg-track">
                  <div class="v-bar h-full transition-[width] duration-100 ease-linear" style={`width: ${(hashProgress.value * 100).toFixed(1)}%`} />
                </div>
                <div class="flex items-center justify-between text-[14px] text-fg-2">
                  <span>{sizeOf(fileSize.value)}</span>
                  <Button
                    kind="quiet"
                    onClick$={async () => {
                      await invoke("cancel_hash");
                    }}
                    data-testid="creations-reading-cancel"
                  >
                    Cancel
                  </Button>
                </div>
              </div>
            ) : (
              <>
                <div class="h-8 w-8 animate-spin rounded-full border-2 border-accent border-t-transparent" />
                <p class="text-[15.5px] text-fg-2" role="status">
                  {isBatch.value ? (
                    <>
                      Reading the files <span class="font-semibold text-fg">{hashingProgress.value}</span>
                    </>
                  ) : (
                    <>
                      Reading <span class="font-semibold text-fg">{fileName.value}</span>
                    </>
                  )}
                </p>
              </>
            )}
          </div>
        </Card>
      )}

      {(view === "sign" || view === "change") && (
        <>
          <div class="flex flex-col gap-2">
            <button
              type="button"
              onClick$={amending.value ? cancelChange : resetForm}
              data-testid="sign-back"
              class="v-focus -ml-2 flex min-h-11 max-w-full items-center gap-1 self-start rounded-full px-2 text-[15.5px] font-medium text-fg-2 hover:text-fg"
            >
              <svg aria-hidden="true" class="flex-none" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                <path d="M15 5l-7 7 7 7" />
              </svg>
              <span class="truncate">{amending.value ? nameOf(amending.value) : "Creations"}</span>
            </button>
            <h1 class="m-0 text-[clamp(28px,4vw,40px)] font-bold leading-tight tracking-[-0.03em] text-fg" data-testid="sign-title">
              {amending.value ? "Change what you say" : isBatch.value ? `Sign ${fileEntries.value.length} files` : "Sign this file"}
            </h1>
          </div>
          <div class="v-read">
            <div class="flex min-w-0 flex-col gap-5">
              {!amending.value && (
                <section class="v-card flex flex-col rounded-3xl px-6 py-2" data-testid="sign-files">
                  {files.map((file, i) => (
                    <div key={i} class={["flex flex-wrap items-center gap-x-4 gap-y-3 py-4", i > 0 && "border-t border-line"]} data-testid="sign-file">
                      <span class="block aspect-[4/3] w-24 flex-none overflow-hidden rounded-[14px] bg-inset">
                        <img src={file.picture} alt="" width={96} height={72} class="h-full w-full object-cover" />
                      </span>
                      <div class="flex min-w-0 flex-[1_1_200px] flex-col gap-1">
                        <span class="text-[16.5px] font-semibold text-fg [overflow-wrap:anywhere]">{file.name}</span>
                        <span class="flex items-start gap-2 text-[14.5px] text-fg-2" data-testid="sign-file-check" data-warn={file.line.warn ? "1" : undefined}>
                          {file.line.warn && <ToneIcon tone="warn" size={18} />}
                          <span>{file.line.line}</span>
                        </span>
                        {!isBatch.value && inside.length > 0 && (
                          <details class="text-[14.5px] text-fg-2">
                            <summary class="v-focus cursor-pointer rounded-lg text-link hover:text-link-hover">What is in this file</summary>
                            <ul class="mt-1.5 flex list-disc flex-col gap-1 pl-5">
                              {inside.map((item, n) => (
                                <li key={n}>{item.description}</li>
                              ))}
                            </ul>
                          </details>
                        )}
                      </div>
                      {!isBatch.value && (
                        <Button disabled={step.value === "signing"} onClick$={handleFilePick} data-testid="sign-file-change">
                          Change
                        </Button>
                      )}
                    </div>
                  ))}
                </section>
              )}
              {!amending.value && others > 0 && (
                <Alert tone="info" title={others === 1 ? "Someone else signed this file too" : `${others} other people signed this file too`} data-testid="sign-others">
                  {others === 1 ? "You can both sign it." : "You can all sign it."}
                </Alert>
              )}
              <SayFields say={metadata} many={isBatch.value && !amending.value} testid="rights" />
            </div>

            <div class="v-read-side flex min-w-0 flex-col gap-4">
              <Card data-testid="sign-do">
                <h2 class="font-display text-[20px] font-bold tracking-[-0.02em] text-fg">
                  {amending.value ? "Save the change" : isBatch.value ? `Sign ${fileEntries.value.length} files` : "Sign"}
                </h2>
                {out ? (
                  <Alert tone="warn" title={left === 0 ? "You have no signatures left this month" : `You have ${left} ${left === 1 ? "signature" : "signatures"} left this month`} data-testid="sign-out">
                    {amending.value ? "A change uses one signature." : wanted > 1 ? (left > 0 ? `Upgrade to sign all ${wanted} now, or sign ${left === 1 ? "one" : left}.` : `Upgrade to sign all ${wanted} now.`) : "Upgrade to sign it now."}
                  </Alert>
                ) : (
                  <p class="text-[15.5px] text-fg">
                    {amending.value
                      ? "People see the new answers. The earlier ones stay in its history."
                      : `Anyone can check that you signed ${isBatch.value ? "them" : "it"}, and when. This stays for good. The ${isBatch.value ? "files stay" : "file stays"} with you.`}
                  </p>
                )}
                {error.value && (
                  <p role="alert" class="text-[15px] text-bad" data-testid="sign-failed">
                    {error.value}
                  </p>
                )}
                <div class="grid grid-cols-2 gap-2.5">
                  <Button wide size={50} disabled={step.value === "signing"} onClick$={amending.value ? cancelChange : resetForm} data-testid="sign-cancel">
                    Cancel
                  </Button>
                  {out ? (
                    <Button wide kind="primary" size={50} onClick$={() => nav("/plan/")} data-testid="sign-upgrade">
                      Upgrade
                    </Button>
                  ) : (
                    <Button wide kind="primary" size={50} busy={step.value === "signing"} onClick$={handleSign} data-testid="sign-go">
                      {step.value === "signing"
                        ? isBatch.value && !amending.value
                          ? `Signing ${signingProgress.value} of ${fileEntries.value.length}`
                          : amending.value
                            ? "Saving"
                            : "Signing"
                        : amending.value
                          ? "Save"
                          : "Sign"}
                    </Button>
                  )}
                </div>
                {!out && <p class="text-[14px] text-fg-2 empty:hidden">{usesLine(wanted, quota.value)}</p>}
              </Card>
            </div>
          </div>
        </>
      )}

      {view === "creation" && opened && (
        <Creation
          sig={opened}
          all={recentSignatures.value as Sig[]}
          me={me.value}
          link={`${__WEB_URL__}/sign-it/verify/${opened.file_hash ?? ""}/`}
          onBack$={() => {
            openHash.value = null;
          }}
          onChange$={() => startChange(opened)}
          onPicture$={() => {
            editThumbTarget.value = opened;
          }}
          onWithdrawn$={onRevoked}
        />
      )}

      <EditThumbnailModal target={editThumbTarget} onSaved$={onThumbnailSaved} />
    </div>
  );
});
