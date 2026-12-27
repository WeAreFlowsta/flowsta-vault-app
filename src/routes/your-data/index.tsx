import { component$, useSignal, useVisibleTask$, $ } from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-shell";
import { CopyButton } from "~/components/ui/CopyButton";
import { GlassButton } from "~/components/common/GlassButton";
import { dedupeLinkedApps } from "~/lib/linked-apps";
import Callout from "~/components/dashboard/Callout";
import { PillButton } from "~/components/ui/PillButton";
import { Card, Inset } from "~/components/ui/Card";

interface BackupAppSummary {
  client_id: string;
  app_name: string;
  backup_count: number;
  total_size: number;
  last_backup_at: number;
  /** App stores per-object backups indexed by a manifest - present as one
   *  summarized backup, not a pile of snapshots. */
  has_manifest?: boolean;
  /** Distinct conversations among the per-object backups. */
  conversation_count?: number;
  latest_summary?: BackupRecordSummary | null;
  /** Set on a copy kept of backups made on another of the person's devices (its install id). */
  from_device?: string;
}

interface BackupStats {
  app_count: number;
  total_backups: number;
  total_size: number;
  apps: BackupAppSummary[];
}

interface BackupRecordSummary {
  counts_by_entry_type: Record<string, number>;
  total_records: number;
}

interface BackupMeta {
  client_id: string;
  app_name: string;
  label: string | null;
  created_at: number;
  data_size: number;
  content_type: string;
  summary?: BackupRecordSummary | null;
}

/**
 * Format a BackupRecordSummary as "12 polls, 38 votes". Pluralises
 * lowercase entry-type names; returns null when nothing to show.
 */
function formatSummary(s: BackupRecordSummary | null | undefined): string | null {
  if (!s || s.total_records === 0) return null;
  const parts = Object.entries(s.counts_by_entry_type)
    .filter(([, n]) => n > 0)
    .map(([t, n]) => {
      const lower = t.toLowerCase();
      const plural = n === 1 ? lower : `${lower}s`;
      return `${n} ${plural}`;
    });
  return parts.length > 0 ? parts.join(", ") : null;
}

/**
 * Progress line for long Your Data operations: spinner + stage label, with
 * a determinate bar when the stage has counts and a pulsing one when it
 * doesn't (e.g. waiting on a network fetch). The label matters more than
 * the bar - it says WHAT the wait is.
 */
function OperationProgress({
  progress,
  fallback,
}: {
  progress: ProgressPayload | null;
  fallback: string;
}) {
  const stage = progress?.stage ?? fallback;
  const hasCounts =
    progress?.current != null && progress?.total != null && progress.total > 0;
  const pct = hasCounts
    ? Math.round((progress!.current! / progress!.total!) * 100)
    : null;
  return (
    <div>
      <div class="mb-2 flex items-center gap-2 text-[13px] text-fg-2">
        <div class="h-3 w-3 shrink-0 animate-spin rounded-full border border-line border-t-accent"></div>
        <span>
          {stage}
          {hasCounts ? ` (${progress!.current}/${progress!.total})` : ""}
        </span>
      </div>
      <div class="h-2.5 overflow-hidden rounded-full bg-track">
        {pct !== null ? (
          <div
            class="v-bar h-full rounded-full transition-all"
            style={{ width: `${pct}%` }}
          ></div>
        ) : (
          <div class="v-bar h-full w-full animate-pulse rounded-full opacity-40"></div>
        )}
      </div>
    </div>
  );
}

interface VaultIdentity {
  agent_pub_key: string;
  did: string;
  created_at: number;
  display_name: string | null;
  web_email: string | null;
  web_username: string | null;
  web_agent_pub_key: string | null;
}

interface SealedListItem {
  action_hash: string;
  entry_type: string;
  created_at: number;
  body: unknown;
  refs: string[];
}

/** `your-data-progress` Tauri event payload (see commands.rs). */
interface ProgressPayload {
  op: "export" | "import";
  stage: string;
  current: number | null;
  total: number | null;
  /** The user may cut this stage short (the signature wait). */
  can_skip: boolean;
}

interface ExportToFileResult {
  bytes: number;
  signatures_included: boolean;
  sealed_records: number;
}

declare const __API_URL__: string;

interface ImportResult {
  sealed_restored: number;
  sealed_skipped: number;
  backups_restored: number;
  backups_skipped: number;
  backups_failed: number;
  backups_unsupported: number;
  first_failure: string | null;
  /** What happened to the account email the export carried (1.4.0+). */
  email_status?: "absent" | "already_set" | "restored" | "mismatch" | "unreachable";
}

/** One sentence on the export's email, or nothing when there is nothing to say. */
export function importEmailLine(status: ImportResult["email_status"]): string {
  switch (status) {
    case "restored":
      return " Your email is back on this device.";
    case "mismatch":
      return " The email in that export no longer matches your account - add your current one from Home.";
    case "unreachable":
      return " Couldn't reach Flowsta to confirm your email - add it from Home when you're online.";
    default:
      return "";
  }
}

/** "profile" -> "Profile", "app_record" -> "App record",
 *  "oauth_activity" -> "OAuth activity" (acronym casing). */
function formatEntryType(t: string): string {
  const words = t.replace(/[_-]/g, " ").trim().replace(/\boauth\b/gi, "OAuth");
  return words.charAt(0).toUpperCase() + words.slice(1);
}

function formatBytes(bytes: number): string {
  if (bytes === 0) return "0 B";
  const k = 1024;
  const sizes = ["B", "KB", "MB", "GB"];
  const i = Math.floor(Math.log(bytes) / Math.log(k));
  return `${(bytes / Math.pow(k, i)).toFixed(i > 0 ? 1 : 0)} ${sizes[i]}`;
}

function formatDate(unixSecs: number): string {
  return new Date(unixSecs * 1000).toLocaleDateString(undefined, {
    year: "numeric",
    month: "short",
    day: "numeric",
  });
}

function formatDateTime(unixSecs: number): string {
  return new Date(unixSecs * 1000).toLocaleString(undefined, {
    year: "numeric",
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function timeAgo(unixSecs: number): string {
  const now = Math.floor(Date.now() / 1000);
  const diff = now - unixSecs;
  if (diff < 60) return "just now";
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  return `${Math.floor(diff / 86400)}d ago`;
}

export default component$(() => {
  const identity = useSignal<VaultIdentity | null>(null);
  // Copies this device keeps of the app backups made on the person's other devices.
  const keptFromDevices = useSignal<{ name: string; backups: number; bytes: number }[]>([]);
  // install id -> name, for the rows that are copies from another device.
  const deviceNames = useSignal<Record<string, string>>({});
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    const load = async () => {
      try {
        const kept = await invoke<{ install_id: string; backups: number; bytes: number }[]>("backups_kept_from_devices");
        const devices = kept.length
          ? await invoke<{ install_id: string; name: string }[]>("devices_list").catch(() => [])
          : [];
        deviceNames.value = Object.fromEntries(devices.map((d) => [d.install_id, d.name]));
        keptFromDevices.value = kept.map((k) => ({
          name: devices.find((d) => d.install_id === k.install_id)?.name || "another device",
          backups: k.backups,
          bytes: k.bytes,
        }));
      } catch { /* locked */ }
    };
    load();
    const id = setInterval(load, 30_000);
    cleanup(() => clearInterval(id));
  });
  const backupStats = useSignal<BackupStats>({
    app_count: 0,
    total_backups: 0,
    total_size: 0,
    apps: [],
  });
  const linkedAppsCount = useSignal(0);
  const loading = useSignal(true);
  const exporting = useSignal(false);
  const exportSuccess = useSignal(false);
  const exportResult = useSignal<ExportToFileResult | null>(null);
  const exportError = useSignal<string | null>(null);
  const exportProgress = useSignal<ProgressPayload | null>(null);
  const importProgress = useSignal<ProgressPayload | null>(null);

  // Sealed private records, aggregated to counts by entry type.
  // Status matters: "couldn't reach the conductor" must never render as
  // "you have no private records".
  const sealedCounts = useSignal<Record<string, number>>({});
  const sealedTotal = useSignal(0);
  const sealedStatus = useSignal<"loading" | "ready" | "error">("loading");

  // Import state
  const importing = useSignal(false);
  const importResult = useSignal<ImportResult | null>(null);
  const importError = useSignal<string | null>(null);
  const importOverwrite = useSignal(false);

  // Expanded app -> its individual backups
  const expandedApp = useSignal<string | null>(null);
  /** Conversations shown in an expanded per-object app (batched list). */
  const convVisible = useSignal(25);
  const appBackups = useSignal<BackupMeta[]>([]);
  const loadingBackups = useSignal(false);

  // Delete state
  const deleteConfirm = useSignal<string | null>(null);
  const deleting = useSignal(false);
  const deleteSingleConfirm = useSignal<string | null>(null);
  const deletingSingle = useSignal(false);

  // Single backup export
  const exportingLabel = useSignal<string | null>(null);

  // Retries while the conductor finishes starting - right after unlock the
  // app websocket can lag the UI by many seconds.
  const loadSealed = $(async () => {
    sealedStatus.value = "loading";
    const attempts = 8;
    for (let i = 0; i < attempts; i++) {
      try {
        // Each device keeps an entry about itself among these records, and
        // connections and remembered sites travel as records too; those are
        // shown under Settings and Connections, not counted here. The
        // names of signed files are shown with the creations.
        const records = (await invoke<SealedListItem[]>("sealed_list")).filter(
          (r) => !["device", "device_removed", "connection", "remembered_site", "backup_slot", "activity", "creation_name"].includes(r.entry_type),
        );
        const counts: Record<string, number> = {};
        for (const r of records) {
          counts[r.entry_type] = (counts[r.entry_type] || 0) + 1;
        }
        sealedCounts.value = counts;
        sealedTotal.value = records.length;
        sealedStatus.value = "ready";
        return;
      } catch (e) {
        if (i === attempts - 1) {
          console.error("Failed to load private records:", e);
          sealedStatus.value = "error";
        } else {
          await new Promise((r) => setTimeout(r, 2500));
        }
      }
    }
  });

  // Load data on mount
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    try {
      const [id, stats, apps] = await Promise.all([
        invoke<VaultIdentity>("get_identity"),
        invoke<BackupStats>("get_backup_stats"),
        invoke<{ app_name: string; app_agent_pub_key: string; linked_at: number; client_id: string | null }[]>(
          "get_linked_third_party_apps",
        ),
      ]);
      identity.value = id;
      backupStats.value = stats;
      // Count distinct apps, not per-install agent links.
      linkedAppsCount.value = dedupeLinkedApps(apps).length;
    } catch (e) {
      console.error("Failed to load your data:", e);
    } finally {
      // Arriving via "Import my export" on the overview: bring the restore
      // card into view once the page has its data. Hash, not query param -
      // the static adapter strips query params inside Tauri.
      if (window.location.hash === "#restore") {
        setTimeout(
          () =>
            document
              .getElementById("restore")
              ?.scrollIntoView({ behavior: "smooth", block: "start" }),
          100,
        );
      }
      loading.value = false;
    }

    // Private records load separately - needs the conductor, and a failure
    // here shouldn't blank the rest of the page.
    await loadSealed();
  });

  const refreshAfterImport = $(async () => {
    try {
      backupStats.value = await invoke<BackupStats>("get_backup_stats");
    } catch (e) {
      console.error("Refresh after import failed:", e);
    }
    await loadSealed();
  });

  const handleImport = $(async () => {
    importError.value = null;
    importResult.value = null;
    const { open } = await import("@tauri-apps/plugin-dialog");
    const path = await open({
      multiple: false,
      filters: [{ name: "Flowsta export", extensions: ["json"] }],
    });
    if (!path || typeof path !== "string") return;
    importing.value = true;
    importProgress.value = null;
    const { listen } = await import("@tauri-apps/api/event");
    const unlisten = await listen<ProgressPayload>("your-data-progress", (event) => {
      if (event.payload.op === "import") importProgress.value = event.payload;
    });
    try {
      const result = await invoke<ImportResult>("import_vault_export", {
        path,
        overwrite: importOverwrite.value,
        apiUrl: __API_URL__,
      });
      importResult.value = result;
      await refreshAfterImport();
    } catch (e) {
      importError.value = String(e);
    } finally {
      unlisten();
      importing.value = false;
      importProgress.value = null;
    }
  });

  const toggleExpand = $(async (clientId: string) => {
    if (expandedApp.value === clientId) {
      expandedApp.value = null;
      appBackups.value = [];
      return;
    }
    expandedApp.value = clientId;
    convVisible.value = 25;
    loadingBackups.value = true;
    try {
      const metas = await invoke<BackupMeta[]>("list_app_backup_details", { clientId });
      appBackups.value = metas;
    } catch (e) {
      console.error("Failed to load backups:", e);
      appBackups.value = [];
    } finally {
      loadingBackups.value = false;
    }
  });

  // Dialog first: the row's metadata already names the file, so the user
  // gets the save dialog instantly; the decrypt + write then happen
  // entirely on the Rust side (the payload never crosses IPC).
  const handleExportSingle = $(async (backup: BackupMeta) => {
    const appName = (backup.app_name || "app").toLowerCase().replace(/\s+/g, "-");
    const labelStr = (backup.label || "latest").replace(/\s+/g, "-");
    const date = new Date(backup.created_at * 1000).toISOString().split("T")[0];
    const defaultName = `${appName}-${labelStr}-${date}.json`;

    const { save } = await import("@tauri-apps/plugin-dialog");
    const path = await save({
      defaultPath: defaultName,
      filters: [{ name: "JSON", extensions: ["json"] }],
    });
    if (!path) return;

    const key = `${backup.client_id}:${backup.label || "latest"}`;
    exportingLabel.value = key;
    try {
      await invoke("export_single_backup_to_file", {
        clientId: backup.client_id,
        label: backup.label,
        path,
      });
    } catch (e) {
      console.error("Export failed:", e);
      exportError.value = String(e);
    } finally {
      exportingLabel.value = null;
    }
  });

  const handleDeleteSingle = $(async (clientId: string, label: string | null) => {
    deletingSingle.value = true;
    try {
      await invoke("delete_single_backup", { clientId, label });
      // Refresh the expanded list and stats
      const [metas, stats] = await Promise.all([
        invoke<BackupMeta[]>("list_app_backup_details", { clientId }),
        invoke<BackupStats>("get_backup_stats"),
      ]);
      appBackups.value = metas;
      backupStats.value = stats;
      deleteSingleConfirm.value = null;
      // If no backups left, collapse
      if (metas.length === 0) {
        expandedApp.value = null;
      }
    } catch (e) {
      console.error("Delete failed:", e);
    } finally {
      deletingSingle.value = false;
    }
  });

  // Dialog first, then the whole gather + write runs on the Rust side,
  // narrating progress over `your-data-progress` events. The old flow did
  // all the slow work BEFORE the dialog with only a label swap for
  // feedback - a long export looked broken.
  const handleExport = $(async () => {
    const now = new Date();
    const date = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")}`;
    const defaultName = `flowsta-vault-export-${date}.json`;

    const { save } = await import("@tauri-apps/plugin-dialog");
    const path = await save({
      defaultPath: defaultName,
      filters: [{ name: "JSON", extensions: ["json"] }],
    });
    if (!path) return;

    exporting.value = true;
    exportSuccess.value = false;
    exportResult.value = null;
    exportError.value = null;
    exportProgress.value = null;

    const { listen } = await import("@tauri-apps/api/event");
    const unlisten = await listen<ProgressPayload>("your-data-progress", (event) => {
      if (event.payload.op === "export") exportProgress.value = event.payload;
    });
    try {
      const result = await invoke<ExportToFileResult>("export_all_data_to_file", { path });
      exportResult.value = result;
      exportSuccess.value = true;
      setTimeout(() => {
        exportSuccess.value = false;
      }, 10000);
    } catch (e) {
      console.error("Export failed:", e);
      exportError.value = String(e);
    } finally {
      unlisten();
      exporting.value = false;
      exportProgress.value = null;
    }
  });

  const handleDeleteAllBackups = $(async (clientId: string) => {
    deleting.value = true;
    try {
      await invoke("delete_app_backup", { clientId });
      backupStats.value = await invoke<BackupStats>("get_backup_stats");
      deleteConfirm.value = null;
      if (expandedApp.value === clientId) {
        expandedApp.value = null;
        appBackups.value = [];
      }
    } catch (e) {
      console.error("Delete failed:", e);
    } finally {
      deleting.value = false;
    }
  });

  if (loading.value) {
    return (
      <div class="flex items-center justify-center py-12">
        <div class="h-8 w-8 animate-spin rounded-full border-2 border-line border-t-accent"></div>
      </div>
    );
  }

  const id = identity.value;

  return (
    <div class="flex flex-col gap-5">
      <div class="flex flex-col gap-1.5">
        <h1 class="text-[32px] font-extrabold leading-tight text-fg">Your Data</h1>
        <p class="text-[15px] text-fg-2">What this Vault holds for you, and how to take a copy with you.</p>
      </div>

      {/* Identity Summary */}
      <Card>
        <h2 class="text-xl font-extrabold text-fg">Identity</h2>
        {id && (
          <div class="flex flex-col gap-3 text-[15px]">
            {id.display_name && (
              <div class="flex items-center justify-between">
                <span class="text-fg-2">Name</span>
                <span class="text-fg">{id.display_name}</span>
              </div>
            )}
            {id.web_email && (
              <div class="flex items-center justify-between">
                <span class="text-fg-2">Email</span>
                <span class="text-fg">{id.web_email}</span>
              </div>
            )}
            {id.web_username && (
              <div class="flex items-center justify-between gap-4">
                <span class="shrink-0 text-fg-2">Username</span>
                <div class="flex items-center gap-2 min-w-0">
                  <span class="truncate text-fg">@{id.web_username}</span>
                  <CopyButton text={id.web_username} />
                </div>
              </div>
            )}
            <div class="flex items-center justify-between gap-4">
              <span class="shrink-0 text-fg-2">Permanent ID (DID)</span>
              <div class="flex items-center gap-2 min-w-0">
                <span class="truncate font-mono text-[13px] text-fg">
                  {id.did}
                </span>
                <CopyButton text={id.did} />
                <PillButton accent="sky" title="Open the machine-readable DID document" onClick$={() => open(`${__API_URL__}/did/${id.agent_pub_key}`)}>
                  Document
                </PillButton>
              </div>
            </div>
            <p class="rounded-[18px] border border-inset-line bg-inset px-4 py-3 text-[13px] leading-relaxed text-fg-2">
              Your username is how people find you. Your permanent ID is how your signatures and sign-ins prove they came from you. It never changes, and anyone can check it without asking Flowsta.
            </p>
            <div class="flex items-center justify-between">
              <span class="text-fg-2">Vault Created</span>
              <span class="text-fg">{formatDate(id.created_at)}</span>
            </div>
            <div class="flex items-center justify-between">
              <span class="text-fg-2">Linked Apps</span>
              <span class="text-fg">{linkedAppsCount.value}</span>
            </div>
          </div>
        )}
      </Card>

      {/* Private Records */}
      <Card>
        <div class="flex flex-wrap items-center justify-between gap-2">
          <h2 class="text-xl font-extrabold text-fg">Private Records</h2>
          {sealedTotal.value > 0 && (
            <span class="text-sm text-fg-2">
              {sealedTotal.value} record{sealedTotal.value !== 1 ? "s" : ""}
            </span>
          )}
        </div>
        <p class="text-[15px] leading-relaxed text-fg-2">
          Your profile, activity and app records, encrypted and kept only on
          this device - never on a server. Your export file is what keeps them
          safe if this device is lost.
        </p>
        {sealedStatus.value === "loading" ? (
          <div class="flex items-center gap-3 rounded-[18px] border border-inset-line bg-inset px-4 py-3.5">
            <div class="h-4 w-4 animate-spin rounded-full border-2 border-line border-t-accent"></div>
            <p class="text-sm text-fg-2">
              Reading your records from this device...
            </p>
          </div>
        ) : sealedStatus.value === "error" ? (
          <div class="flex flex-wrap items-center justify-between gap-3 rounded-[18px] border border-inset-line bg-inset px-4 py-3.5">
            <p class="text-sm text-fg-2">
              Couldn't reach your local node to read them - it may still be
              starting.
            </p>
            <PillButton accent="amber" onClick$={loadSealed}>
              Retry
            </PillButton>
          </div>
        ) : sealedTotal.value === 0 ? (
          <Inset>
            <p class="text-sm text-fg-2">No private records yet.</p>
          </Inset>
        ) : (
          <div class="flex flex-col gap-2 text-[15px]">
            {Object.entries(sealedCounts.value)
              .filter(([, count]) => count > 0)
              .map(([type, count]) => (
                <div key={type} class="flex items-center justify-between">
                  <span class="text-fg-2">{formatEntryType(type)}</span>
                  <span class="text-fg">{count}</span>
                </div>
              ))}
          </div>
        )}
      </Card>

      {/* App Backups */}
      <Card>
        <div class="flex flex-wrap items-center justify-between gap-2">
          <h2 class="text-xl font-extrabold text-fg">App Backups</h2>
          {backupStats.value.app_count > 0 && (
            <span class="text-sm text-fg-2">
              {backupStats.value.app_count} app
              {backupStats.value.app_count !== 1 ? "s" : ""} &middot;{" "}
              {formatBytes(backupStats.value.total_size)}
            </span>
          )}
        </div>

        {backupStats.value.apps.length === 0 ? (
          <div class="rounded-[18px] border border-inset-line bg-inset p-8 text-center">
            <div class="mb-2 text-3xl text-label">
              <svg
                class="mx-auto h-10 w-10"
                fill="none"
                stroke="currentColor"
                viewBox="0 0 24 24"
              >
                <path
                  stroke-linecap="round"
                  stroke-linejoin="round"
                  stroke-width="1.5"
                  d="M20 13V6a2 2 0 00-2-2H6a2 2 0 00-2 2v7m16 0v5a2 2 0 01-2 2H6a2 2 0 01-2-2v-5m16 0h-2.586a1 1 0 00-.707.293l-2.414 2.414a1 1 0 01-.707.293h-3.172a1 1 0 01-.707-.293l-2.414-2.414A1 1 0 006.586 13H4"
                />
              </svg>
            </div>
            <p class="text-sm text-fg-2">
              No app backups yet. Connected Holochain apps can store data
              backups in your vault for safekeeping.
            </p>
          </div>
        ) : (
          <div class="flex flex-col gap-3">
            {backupStats.value.apps.map((app) => {
              // A copy kept of backups made on another device: one row,
              // named for that device, in every export, not opened or
              // deleted here (it is re-fetched; delete where it was made).
              const fromDevice = app.from_device ? (deviceNames.value[app.from_device] || "another device") : null;
              const isExpanded = !fromDevice && expandedApp.value === app.client_id;
              // The vault's own migration snapshot lives in the same store
              // as third-party app backups - present it as what it is, not
              // as an app that stopped backing up.
              const isMigrationSnapshot = app.client_id === "flowsta";

              return (
                <div
                  key={`${app.client_id}:${app.from_device ?? "here"}`}
                  class="overflow-hidden rounded-[18px] border border-inset-line bg-inset"
                >
                  {/* App header row */}
                  <div class="flex flex-wrap items-center justify-between gap-3 px-4 py-3.5">
                    <button
                      type="button"
                      class="v-focus flex min-h-11 min-w-0 flex-1 items-center gap-3 rounded-xl text-left"
                      disabled={!!fromDevice}
                      onClick$={() => { if (!fromDevice) toggleExpand(app.client_id); }}
                    >
                      <span
                        class={`text-fg-2 text-xs transition-transform duration-200 ${isExpanded ? "rotate-90" : ""} ${fromDevice ? "invisible" : ""}`}
                      >
                        {"\u25B6"}
                      </span>
                      <div class="min-w-0">
                        <p class="text-[17px] font-extrabold text-fg">
                          {isMigrationSnapshot
                            ? "Flowsta Account - migration snapshot"
                            : app.app_name}
                        </p>
                        <p class="mt-0.5 text-[13px] text-fg-2">
                          {isMigrationSnapshot ? (
                            <>
                              Your account exactly as it arrived on this
                              device &middot; {formatDate(app.last_backup_at)}{" "}
                              &middot; doesn't update - your live data is in
                              Private Records above
                            </>
                          ) : app.has_manifest ? (
                            <>
                              {app.conversation_count} conversation
                              {app.conversation_count !== 1 ? "s" : ""} &middot;{" "}
                              {formatBytes(app.total_size)} &middot; backed up
                              individually as they grow &middot; Last{" "}
                              {timeAgo(app.last_backup_at)}
                            </>
                          ) : (
                            <>
                              {app.backup_count} backup
                              {app.backup_count !== 1 ? "s" : ""} &middot;{" "}
                              {formatBytes(app.total_size)} &middot; Last{" "}
                              {timeAgo(app.last_backup_at)}
                            </>
                          )}
                          {fromDevice && <> &middot; made on {fromDevice}, kept here and in your exports</>}
                        </p>
                      </div>
                    </button>

                    {fromDevice ? null : deleteConfirm.value === app.client_id ? (
                      <div class="flex items-center gap-2 shrink-0">
                        <span class="text-[13px] text-bad">Delete all?</span>
                        <PillButton variant="danger" disabled={deleting.value}
                          onClick$={() => handleDeleteAllBackups(app.client_id)}
                        >
                          {deleting.value ? "..." : "Yes"}
                        </PillButton>
                        <PillButton
                          onClick$={() => {
                            deleteConfirm.value = null;
                          }}
                        >
                          No
                        </PillButton>
                      </div>
                    ) : (
                      <PillButton accent="red" class="shrink-0"
                        onClick$={() => {
                          deleteConfirm.value = app.client_id;
                        }}
                      >
                        Delete all
                      </PillButton>
                    )}
                  </div>

                  {/* Expanded: individual backups */}
                  {isExpanded && (
                    <div class="border-t border-inset-line">
                      {loadingBackups.value ? (
                        <div class="flex items-center justify-center py-4">
                          <div class="h-5 w-5 animate-spin rounded-full border-2 border-line border-t-accent"></div>
                        </div>
                      ) : appBackups.value.length === 0 ? (
                        <p class="px-4 py-3 text-[13px] text-fg-2">No backups found.</p>
                      ) : (
                        (() => {
                          // Per-object apps: state objects (manifest, keys)
                          // list first; the conversation pile renders as its
                          // own batched section instead of an endless scroll.
                          const isConv = (b: BackupMeta) =>
                            !!b.label?.startsWith("conv-");
                          const convs = appBackups.value
                            .filter(isConv)
                            .sort((a, b) => b.created_at - a.created_at);
                          const others = appBackups.value.filter(
                            (b) => !isConv(b),
                          );
                          const renderRow = (backup: BackupMeta) => {
                            const labelKey = `${backup.client_id}:${backup.label || "latest"}`;
                            const isExporting = exportingLabel.value === labelKey;
                            const isDeleteConfirm = deleteSingleConfirm.value === labelKey;
                            const summaryLabel = formatSummary(backup.summary);
                            const convMatch = backup.label?.match(
                              /^conv-([0-9a-f]+?)(?:\.p(\d+))?$/,
                            );
                            const rowTitle = backup.label?.startsWith("account-migration-")
                              ? "Migration snapshot"
                              : backup.label === "manifest"
                                ? "Backup index (keys, AI configs, memory)"
                                : convMatch
                                  ? `Conversation ${convMatch[1].slice(0, 8)}${convMatch[2] !== undefined ? ` - part ${Number(convMatch[2]) + 1}` : ""}`
                                  : backup.label || "latest";

                            return (
                              <div
                                key={labelKey}
                                class="flex flex-wrap items-center justify-between gap-3 px-4 py-3 pl-11"
                              >
                                <div class="min-w-0">
                                  <p class="text-[15px] text-fg">{rowTitle}</p>
                                  <p class="text-[13px] text-fg-2">
                                    {formatDateTime(backup.created_at)} &middot;{" "}
                                    {formatBytes(backup.data_size)}
                                    {summaryLabel && (
                                      <>
                                        {" "}&middot;{" "}
                                        <span class="text-fg-2">{summaryLabel}</span>
                                      </>
                                    )}
                                  </p>
                                </div>

                                <div class="flex items-center gap-2 shrink-0">
                                  {isDeleteConfirm ? (
                                    <>
                                      <span class="text-[13px] text-bad">Delete?</span>
                                      <PillButton variant="danger" disabled={deletingSingle.value}
                                        onClick$={() => handleDeleteSingle(backup.client_id, backup.label)}
                                      >
                                        {deletingSingle.value ? "..." : "Yes"}
                                      </PillButton>
                                      <PillButton
                                        onClick$={() => {
                                          deleteSingleConfirm.value = null;
                                        }}
                                      >
                                        No
                                      </PillButton>
                                    </>
                                  ) : (
                                    <>
                                      <PillButton accent="amber" disabled={isExporting}
                                        onClick$={() => handleExportSingle(backup)}
                                      >
                                        {isExporting ? "..." : "Export"}
                                      </PillButton>
                                      <PillButton accent="red"
                                        onClick$={() => {
                                          deleteSingleConfirm.value = labelKey;
                                        }}
                                      >
                                        Delete
                                      </PillButton>
                                    </>
                                  )}
                                </div>
                              </div>
                            );
                          };

                          return (
                            <div class="divide-y divide-inset-line">
                              {others.map(renderRow)}
                              {convs.length > 0 && (
                                <p class="px-4 py-2 pl-11 text-xs font-bold uppercase tracking-[0.12em] text-label">
                                  Conversations ({convs.length}) &middot; newest
                                  first &middot; each backed up as it grows
                                </p>
                              )}
                              {convs.slice(0, convVisible.value).map(renderRow)}
                              {convs.length > convVisible.value && (
                                <button
                                  type="button"
                                  class="v-focus min-h-11 w-full px-4 py-3 pl-11 text-left text-[13px] font-bold text-link hover:text-link-hover"
                                  onClick$={() => {
                                    convVisible.value += 100;
                                  }}
                                >
                                  Show more ({convs.length - convVisible.value}{" "}
                                  remaining)
                                </button>
                              )}
                            </div>
                          );
                        })()
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </Card>

      {/* Export */}
      <Card>
        <h2 class="text-xl font-extrabold text-fg">Export Data</h2>
        <p class="text-[15px] leading-relaxed text-fg-2">
          Download a complete copy of your Vault: identity keys, private
          records, connected apps and app backups, as readable JSON you own.
          Your recovery phrase restores your identity; this file restores
          your data.
        </p>

        <div>
          <Callout intent="warning" title="This file contains your private keys">
            <p>
              Anyone with it can sign as you. Store it somewhere safe and never
              share it.
            </p>
          </Callout>
        </div>

        {exportSuccess.value && (
          <div>
            <Callout intent="success">
              <p>
                Export saved
                {exportResult.value ? ` (${formatBytes(exportResult.value.bytes)})` : ""}.
                Keep it somewhere safe.
                {exportResult.value && !exportResult.value.signatures_included && (
                  <>
                    {" "}Your signature history wasn't included this time - it
                    stays safe on the network; export again later to include it.
                  </>
                )}
              </p>
            </Callout>
          </div>
        )}

        {exportError.value && (
          <div>
            <Callout intent="warning" title="Export didn't complete">
              <p>{exportError.value}</p>
            </Callout>
          </div>
        )}

        <div class="flex justify-end">
          <GlassButton onClick$={handleExport} disabled={exporting.value}>
            {exporting.value ? "Exporting..." : "Export"}
          </GlassButton>
        </div>
        {exporting.value && (
          <>
            <OperationProgress
              progress={exportProgress.value}
              fallback="Preparing your export..."
            />
            {exportProgress.value?.can_skip && (
              <button
                type="button"
                class="v-focus self-start rounded text-[13px] font-bold text-link underline hover:text-link-hover"
                onClick$={() => invoke("export_skip_signatures")}
              >
                Finish without signatures (they stay safe on the network)
              </button>
            )}
          </>
        )}
      </Card>

      {/* Restore from export */}
      <div id="restore">
      <Card>
        <h2 class="text-xl font-extrabold text-fg">Import Data</h2>
        <p class="text-[15px] leading-relaxed text-fg-2">
          Bring your private records and app backups back from an export
          file - after a reset, or on a new device once your recovery phrase
          has restored your identity. Only your own exports work, and records
          already here are never duplicated.
        </p>

        {importError.value && (
          <div>
            <Callout intent="warning" title="Import didn't complete">
              <p>{importError.value}</p>
            </Callout>
          </div>
        )}

        {importResult.value &&
          (() => {
            const r = importResult.value;
            const restored = r.sealed_restored + r.backups_restored;
            const skipped = r.sealed_skipped + r.backups_skipped;
            // Three honest outcomes. 0 restored with skips is a legitimate
            // idempotent re-run; 0 restored with NOTHING skipped means the
            // import found nothing it could bring home - success copy there
            // would report total failure as a green checkmark.
            const failedLine =
              r.backups_failed > 0
                ? `${r.backups_failed} snapshot${r.backups_failed !== 1 ? "s" : ""} could not be restored${
                    r.first_failure ? ` (first error: ${r.first_failure})` : ""
                  }.`
                : "";
            const unsupportedLine =
              r.backups_unsupported > 0
                ? ` ${r.backups_unsupported} snapshot${
                    r.backups_unsupported !== 1 ? "s are" : " is"
                  } from an older export without restore data (still readable in the file).`
                : "";
            const emailLine = importEmailLine(r.email_status);
            if (r.backups_failed > 0) {
              return (
                <div>
                  <Callout intent="warning" title="Import was incomplete">
                    <p>
                      {failedLine} Restored {restored}
                      {skipped > 0 ? `, ${skipped} already here.` : "."}
                      {unsupportedLine}
                      {emailLine}
                    </p>
                  </Callout>
                </div>
              );
            }
            if (restored === 0 && skipped === 0) {
              const emailBack = r.email_status === "restored";
              return (
                <div>
                  <Callout
                    intent={emailBack ? "success" : "info"}
                    title={emailBack ? "Your email is back" : "Nothing to bring back"}
                  >
                    <p>
                      That export holds no private records or app backups
                      {emailBack ? ", and your email is back on this device." : "."}
                      {unsupportedLine}
                      {emailBack ? "" : emailLine}
                    </p>
                  </Callout>
                </div>
              );
            }
            if (restored === 0) {
              // Everything collided with existing copies. Usually that means
              // the user was already safe - but if the copies HERE are the
              // problem (the wrong-order recovery case), a green "all done"
              // would mask it. State what happened and point at the recourse.
              return (
                <div>
                  <Callout intent="info" title="Nothing was changed">
                    <p>
                      Every backup in that export already exists in this
                      Vault, so nothing was added.
                      {unsupportedLine} If an app is still missing data, the
                      copy already here may be the problem - import again
                      with "Also replace backups I already have" checked.
                      {emailLine}
                    </p>
                  </Callout>
                </div>
              );
            }
            return (
              <div>
                <Callout intent="success">
                  <p>
                    {`Restored ${r.sealed_restored} private record${
                      r.sealed_restored !== 1 ? "s" : ""
                    } and ${r.backups_restored} app backup${
                      r.backups_restored !== 1 ? "s" : ""
                    }${skipped > 0 ? ` (${skipped} already here)` : ""}.`}
                    {unsupportedLine}
                    {emailLine}
                  </p>
                </Callout>
              </div>
            );
          })()}

        <div class="flex flex-wrap items-start justify-between gap-4">
          <label class="flex min-w-0 flex-1 basis-72 cursor-pointer items-start gap-2.5 text-[13px] leading-relaxed text-fg-2">
            <input
              type="checkbox"
              class="v-focus mt-0.5 h-5 w-5 shrink-0 rounded accent-accent"
              checked={importOverwrite.value}
              onChange$={(_, el) => (importOverwrite.value = el.checked)}
            />
            <span>
              <span class="font-bold text-fg">
                Also replace backups I already have.
              </span>{" "}
              An import normally only adds what's missing. Check this when a
              backup here is wrong and the file holds the good copy.
            </span>
          </label>
          <GlassButton onClick$={handleImport} disabled={importing.value}>
            {importing.value ? "Importing..." : "Import"}
          </GlassButton>
        </div>
        {importing.value && (
          <OperationProgress
            progress={importProgress.value}
            fallback="Reading the export file..."
          />
        )}
      </Card>
      </div>
    </div>
  );
});

export const head: DocumentHead = {
  title: "Your Data - Flowsta Vault",
};
