/**
 * Your Data with example data. Development build only.
 * ?state=empty|one|export|unread, ?ask=export|import|all, ?open=<n> for a
 * row of the apps, ?theme=light for the light look.
 */
import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { YourData, type Asking } from "~/components/your-data/YourData";
import { importSaid, savedRows, type BackupMeta } from "~/lib/your-data";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";
const NOW = new Date(2026, 11, 30, 14).getTime();
const at = (day: number, hour: number, minute: number) => new Date(2026, 11, day, hour, minute).getTime() / 1000;
const APPS = savedRows(
  [
    { client_id: "polls", app_name: "ProofPoll", backup_count: 3, total_size: 3e6, last_backup_at: at(30, 9, 40), latest_summary: { counts_by_entry_type: { poll: 12, vote: 38 }, total_records: 50 } },
    { client_id: "ai", app_name: "Your Own AI", backup_count: 49, total_size: 9e6, last_backup_at: at(30, 8, 55), has_manifest: true, conversation_count: 48 },
    { client_id: "notes", app_name: "Field Notes", backup_count: 1, total_size: 9e4, last_backup_at: at(24, 8, 55), from_device: "x" },
    { client_id: "flowsta", app_name: "flowsta", backup_count: 1, total_size: 9e4, last_backup_at: at(2, 8, 55) },
  ],
  { x: "Office desktop" },
  NOW,
);
const save = (app: string, label: string | null, when: number, size: number): BackupMeta => ({ client_id: app, app_name: app, label, created_at: when, data_size: size, content_type: "" });
const SAVES: Record<string, BackupMeta[]> = {
  polls: [save("ProofPoll", "latest", at(30, 9, 40), 1.25e6), save("ProofPoll", "2", at(26, 17, 15), 1.2e6), save("ProofPoll", "3", at(21, 10, 2), 1.1e6)],
  ai: [save("Your Own AI", "manifest", at(30, 8, 55), 310 * 1024), ...Array.from({ length: 48 }, (_, i) => save("Your Own AI", `conv-0a${i.toString(16)}`, at(30, 8, 55) - i * 40000, 84 * 1024))],
};

export default component$(() => {
  const ready = useSignal(false);
  const state = useSignal("two");
  const open = useSignal<string | null>(null);
  const asking = useSignal<Asking>(null);
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    const params = new URLSearchParams(location.search);
    document.documentElement.dataset.theme = params.get("theme") === "light" ? "light" : "dark";
    state.value = params.get("state") ?? "two";
    const ask = params.get("ask");
    asking.value = ask === "all" ? { what: "all", app: APPS[0] } : ask === "export" || ask === "import" ? { what: ask } : null;
    open.value = params.get("open") ? APPS[Number(params.get("open"))].key : null;
    ready.value = true;
  });
  if (!SHOWN) return <p class="p-8 text-fg">This page is part of the development build only.</p>;
  if (!ready.value) return null;
  const none = state.value === "empty";
  return (
    <div class="v-page min-h-screen">
      <div class="mx-auto max-w-[1120px] p-[clamp(16px,3vw,44px)]">
        <YourData
          did="did:flowsta:uhCAk7mQ2vXh9TzR4cLwN8sJpEo3KdYb"
          devices={none || state.value === "one" ? 1 : state.value === "five" ? 5 : 2}
          all={state.value === "behind" ? "behind" : state.value === "arriving" ? "arriving" : "all"}
          savesUnread={false}
          exportedAt={none ? null : at(1, 9, 0)}
          now={NOW}
          working={state.value === "export" ? "export" : null}
          progress={state.value === "export" ? { op: "export", stage: "Waiting for your signatures. The network warms up for a few minutes after the Vault starts.", current: null, total: null, can_skip: true } : null}
          said={state.value === "one" ? importSaid({ sealed_restored: 3, sealed_skipped: 14, backups_restored: 0, backups_skipped: 0, backups_failed: 0, backups_unsupported: 0, first_failure: null }) : null}
          hasEmail={!none}
          emailWith={none ? [] : ["Field Notes", "Openboard", "Recipe Box", "Corner Shop"]}
          counts={state.value === "unread" ? { agreements: null, creations: null, teams: null } : none ? { agreements: 0, creations: 0, teams: 0 } : { agreements: 9, creations: 1240, teams: 3 }}
          unread={state.value === "unread"}
          apps={none ? [] : APPS}
          open={open.value}
          saves={SAVES[APPS.find((a) => a.key === open.value)?.client_id ?? ""] ?? []}
          busy={false}
          asking={asking.value}
          onAsk$={$((what: Asking) => {
            asking.value = what;
          })}
          onExport$={$(() => {})}
          onImport$={$(() => {})}
          onSkip$={$(() => {})}
          onAgain$={$(() => {})}
          onGo$={$(() => {})}
          onOpen$={$((app: { key: string }) => {
            open.value = open.value === app.key ? null : app.key;
          })}
          onExportOne$={$(() => {})}
          onDeleteOne$={$(() => {})}
          onDeleteAll$={$(() => {})}
          onDocument$={$(() => {})}
        />
      </div>
    </div>
  );
});
