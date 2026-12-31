import { $, component$, useContext, useSignal, useVisibleTask$, type QRL } from "@builder.io/qwik";
import { useNavigate, type DocumentHead } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open as openLink } from "@tauri-apps/plugin-shell";
import { YourData, type Asking, type Counts, type Place } from "~/components/your-data/YourData";
import type { ActivityLogEntry } from "~/lib/activity";
import type { AgreementRow } from "~/lib/agreements";
import { OPEN_CONNECTION } from "~/lib/connections";
import { dataWorkContext, signaturesContext } from "~/lib/context";
import { shown, type Creation } from "~/lib/creations";
import type { Team } from "~/lib/teams";
import { allHaveIt, exportFailed, exportSaid, holding, importFailed, importSaid, OPEN_SAVED, savedRows, type AppRow, type BackupAppSummary, type BackupMeta, type ImportResult, type Progress, type Said } from "~/lib/your-data";

declare const __API_URL__: string;

const WHERE: Record<Exclude<Place, "devices" | "websites">, string> = {
  home: "/",
  agreements: "/agreements/",
  creations: "/sign-it/",
  teams: "/teams/",
  connections: "/identities/",
  activity: "/activity/",
};

/**
 * Your Data: where everything is kept, taking it out and in, who can see
 * it, and what the apps saved here. The page reads and does; what is shown
 * is in ~/components/your-data and the rules behind it in ~/lib/your-data.
 */
export default component$(() => {
  const nav = useNavigate();
  const sigs = useContext(signaturesContext);
  const now = useSignal(0);
  const me = useSignal<{ did: string; agent_pub_key: string; web_email: string | null } | null>(null);
  const devices = useSignal<{ install_id: string; name: string; state: string }[] | null>(null);
  const exportedAt = useSignal<number | null>(null);
  const emailWith = useSignal<string[]>([]);
  const held = useSignal<Omit<Counts, "creations">>({ agreements: null, teams: null });
  // Reads in a row that failed: right after unlocking, the Vault's own
  // records can take a while. They are read again, and it is said once it
  // has lasted.
  const failures = useSignal(0);
  const stats = useSignal<BackupAppSummary[] | null>(null);
  const open = useSignal<string | null>(null);
  const saves = useSignal<BackupMeta[] | null>(null);
  const savesUnread = useSignal(false);
  const long = useContext(dataWorkContext);
  const asking = useSignal<Asking>(null);
  const busy = useSignal(false);

  const loadHeld = $(async () => {
    try {
      const [agreements, teams] = await Promise.all([invoke<AgreementRow[]>("agreements_list"), invoke<Team[]>("teams_list")]);
      held.value = { agreements: agreements.filter((row) => row.state !== "draft" && !row.request).length, teams: teams.filter((team) => team.in_team && !team.ended).length };
      failures.value = 0;
    } catch (e) {
      failures.value += 1;
      console.error("What this person holds could not be read:", e);
    }
  });
  const loadSaved = $(async () => {
    const answer = await invoke<{ apps: BackupAppSummary[] }>("get_backup_stats").catch(() => null);
    if (answer) stats.value = answer.apps;
    const list = await invoke<{ install_id: string; name: string; state: string }[]>("devices_list").catch(() => null);
    if (list) devices.value = list;
    now.value = Date.now();
  });
  const loadExported = $(async () => {
    const [here, log] = await Promise.all([invoke<number | null>("last_export").catch(() => null), invoke<ActivityLogEntry[]>("get_activity", { limit: 1000 }).catch(() => [])]);
    // Exported on another device counts too: it is the same data. One that
    // could not have all of it is of another kind and does not count.
    exportedAt.value = Math.max(here ?? 0, ...log.filter((line) => line.kind === "exported").map((line) => line.at)) || null;
  });
  const readSaves = $(async (app: { key: string; client_id: string; from?: string | null }) => {
    [saves.value, savesUnread.value] = [null, false];
    if (app.from) return;
    const list = await invoke<BackupMeta[]>("list_app_backup_details", { clientId: app.client_id }).catch(() => null);
    // Another one may have been opened meanwhile.
    if (open.value !== app.key) return;
    [saves.value, savesUnread.value] = [list, list === null];
  });
  const openApp = $(async (app: AppRow) => {
    if (open.value === app.key) {
      open.value = null;
      return;
    }
    open.value = app.key;
    await readSaves(app);
  });

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ cleanup }) => {
    const stop: (() => void)[] = [];
    let gone = false;
    cleanup(() => {
      gone = true;
      stop.forEach((end) => end());
      // Read by now; what is still going says how it ended when they come back.
      if (!long.working) long.said = null;
    });
    now.value = Date.now();
    me.value = await invoke<{ did: string; agent_pub_key: string; web_email: string | null }>("get_identity").catch(() => null);
    void loadHeld();
    void loadExported();
    void invoke<Record<string, { app_name: string }>>("get_email_grants")
      .then((grants) => (emailWith.value = Object.values(grants).map((g) => g.app_name || "An app").sort((a, b) => a.localeCompare(b))))
      .catch(() => {});
    await loadSaved();
    // Home sends the person here to bring a file in.
    if (window.location.hash === "#restore") {
      history.replaceState(history.state, "", window.location.pathname);
      asking.value = { what: "import" };
    }
    // Another page asked for what one app saved.
    const wanted = sessionStorage.getItem(OPEN_SAVED);
    if (wanted) {
      sessionStorage.removeItem(OPEN_SAVED);
      const row = savedRows(stats.value ?? [], {}, now.value).find((app) => app.client_id === wanted && !app.from);
      if (row) {
        await openApp(row);
        requestAnimationFrame(() => document.querySelector(`[data-testid="saved-app"][data-open]`)?.scrollIntoView({ block: "center" }));
      }
    }
    const end = await listen("agreements-changed", loadHeld);
    let round = 0;
    const again = setInterval(() => {
      if (failures.value > 0) void loadHeld();
      if (++round % 6 === 0) void loadSaved();
    }, 5000);
    if (gone) {
      end();
      clearInterval(again);
    } else stop.push(end, () => clearInterval(again));
  });

  /** A long piece of work, with what it says of itself on the way. */
  const work = $(async (what: "export" | "import", run: QRL<() => Promise<Said>>) => {
    if (long.working) return;
    [long.working, long.progress, long.said] = [what, null, null];
    const end = await listen<Progress>("your-data-progress", (event) => {
      if (event.payload.op === what) long.progress = event.payload;
    });
    try {
      long.said = await run();
    } catch (e) {
      console.error(`The ${what} failed:`, e);
      long.said = what === "import" ? importFailed(String(e)) : exportFailed(String(e));
    } finally {
      end();
      long.working = null;
      long.progress = null;
    }
  });
  const remove = $(async (what: QRL<() => Promise<unknown>>, done: string) => {
    busy.value = true;
    try {
      await what();
      long.said = { tone: "ok", title: done };
    } catch (e) {
      console.error("A save could not be deleted:", e);
      long.said = { tone: "bad", title: "That could not be deleted. Try again in a moment." };
    } finally {
      await loadSaved();
      busy.value = false;
    }
  });
  const saveAs = $(async (name: string): Promise<string | null> => {
    const { save } = await import("@tauri-apps/plugin-dialog");
    return save({ defaultPath: name, filters: [{ name: "JSON", extensions: ["json"] }] });
  });

  if (!me.value) return null;
  const rows = stats.value ? savedRows(stats.value, Object.fromEntries((devices.value ?? []).map((d) => [d.install_id, d.name])), now.value) : null;

  return (
    <YourData
      did={me.value.did}
      devices={devices.value ? holding(devices.value) : null}
      all={devices.value ? allHaveIt(devices.value) : null}
      exportedAt={exportedAt.value}
      now={now.value}
      working={long.working}
      progress={long.progress}
      said={long.said}
      hasEmail={!!me.value.web_email}
      emailWith={emailWith.value}
      counts={{ ...held.value, creations: sigs.loaded.value ? shown(sigs.signatures.value as Creation[]).length : null }}
      unread={failures.value >= 6}
      apps={rows}
      open={open.value}
      saves={saves.value}
      savesUnread={savesUnread.value}
      busy={busy.value}
      asking={asking.value}
      onAsk$={(what) => {
        asking.value = what;
      }}
      onExport$={async () => {
        const day = new Date();
        const path = await saveAs(`flowsta-vault-export-${day.getFullYear()}-${String(day.getMonth() + 1).padStart(2, "0")}-${String(day.getDate()).padStart(2, "0")}.json`);
        if (!path) return;
        await work(
          "export",
          $(async () => {
            const done = await invoke<{ bytes: number; signatures_included: boolean; records_included: boolean; saves_left_out: number }>("export_all_data_to_file", { path });
            await loadExported();
            now.value = Date.now();
            return exportSaid(done.bytes, done.signatures_included, done.records_included, done.saves_left_out);
          }),
        );
      }}
      onImport$={async (replace) => {
        const { open: pick } = await import("@tauri-apps/plugin-dialog");
        const path = await pick({ multiple: false, filters: [{ name: "Flowsta export", extensions: ["json"] }] });
        if (!path || typeof path !== "string") return;
        await work(
          "import",
          $(async () => {
            const done = await invoke<ImportResult>("import_vault_export", { path, overwrite: replace, apiUrl: __API_URL__ });
            open.value = null;
            // The file can bring back the email address too.
            const mine = await invoke<{ did: string; agent_pub_key: string; web_email: string | null }>("get_identity").catch(() => null);
            if (mine) me.value = mine;
            await Promise.all([loadSaved(), loadHeld()]);
            return importSaid(done);
          }),
        );
      }}
      onSkip$={() => invoke("export_skip_signatures")}
      onAgain$={loadHeld}
      onGo$={async (to) => {
        try {
          if (to === "devices") sessionStorage.setItem("settings-tab", "add-device");
          if (to === "websites") sessionStorage.setItem(OPEN_CONNECTION, "websites");
        } catch { /* no storage: the page opens at its start */ }
        await nav(to === "devices" ? "/settings/" : to === "websites" ? WHERE.connections : WHERE[to]);
      }}
      onOpen$={openApp}
      onExportOne$={async (save) => {
        const name = `${(save.app_name || "app").toLowerCase().replace(/\s+/g, "-")}-${(save.label || "latest").replace(/\s+/g, "-")}-${new Date(save.created_at * 1000).toISOString().split("T")[0]}.json`;
        const path = await saveAs(name);
        if (!path) return;
        [busy.value, long.said] = [true, null];
        try {
          await invoke("export_single_backup_to_file", { clientId: save.client_id, label: save.label, path });
          long.said = { tone: "ok", title: "Exported. Keep it somewhere safe." };
        } catch (e) {
          console.error("A save could not be exported:", e);
          long.said = exportFailed(String(e), "That could not be exported");
        } finally {
          busy.value = false;
        }
      }}
      onDeleteOne$={async (save) => {
        await remove($(() => invoke("delete_single_backup", { clientId: save.client_id, label: save.label })), "Deleted.");
        const key = `${save.client_id}:here`;
        if (open.value !== key) return;
        await readSaves({ key, client_id: save.client_id });
        if (open.value === key && saves.value?.length === 0) open.value = null;
      }}
      onDeleteAll$={async (app) => {
        open.value = null;
        await remove($(() => invoke("delete_app_backup", { clientId: app.client_id })), app.moved ? "The copy of your account is deleted." : `What ${app.name} saved here is deleted.`);
      }}
      onDocument$={async () => {
        try {
          await openLink(`${__API_URL__}/did/${me.value!.agent_pub_key}`);
        } catch (e) {
          console.error("The browser could not be opened:", e);
          long.said = { tone: "bad", title: "Your browser could not be opened. Try again in a moment." };
        }
      }}
    />
  );
});

export const head: DocumentHead = {
  title: "Your Data - Flowsta Vault",
};
