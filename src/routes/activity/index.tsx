import { component$, useContext, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { signaturesContext } from "~/lib/context";
import { dedupeLinkedApps } from "~/lib/linked-apps";
import { ActivityRow } from "~/components/vault/ActivityRow";
import { Card, SectionLabel } from "~/components/ui/Card";
import { buildFeed, dayLabel, timeOfDay, type ActivityLogEntry, type BackupStatsLike, type LinkedAppLike } from "~/lib/activity";

/**
 * Everything that happened in this Vault, newest first, grouped by day:
 * sign-ins and what they shared, email grants, remembered sites, app
 * links, signatures, backups, the email and password changes. All of it
 * is read from this device - nothing here is fetched from Flowsta.
 */
export default component$(() => {
  const sigStore = useContext(signaturesContext);
  const log = useSignal<ActivityLogEntry[]>([]);
  const stats = useSignal<BackupStatsLike | null>(null);
  const linkedApps = useSignal<LinkedAppLike[]>([]);
  const loading = useSignal(true);

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ cleanup }) => {
    const load = async () => {
      const [entries, s, apps] = await Promise.all([
        invoke<ActivityLogEntry[]>("get_activity", { limit: 500 }).catch(() => []),
        invoke<BackupStatsLike>("get_backup_stats").catch(() => null),
        invoke<any[]>("get_linked_third_party_apps").catch(() => []),
      ]);
      log.value = entries;
      stats.value = s;
      linkedApps.value = dedupeLinkedApps(apps as any) as any;
      loading.value = false;
    };
    await load();
    const unlisten = await listen("activity-recorded", load);
    const unlistenLinked = await listen("linked-app-revoked", load);
    cleanup(() => {
      unlisten();
      unlistenLinked();
    });
  });

  const feed = buildFeed({
    log: log.value,
    sigs: sigStore.signatures.value.filter((s: any) => !(s as any).superseded_by),
    sigsLoaded: sigStore.loaded.value,
    stats: stats.value,
    linkedApps: linkedApps.value,
  });
  const groups: { day: string; items: typeof feed }[] = [];
  for (const item of feed) {
    const day = dayLabel(item.timestamp);
    const last = groups[groups.length - 1];
    if (last && last.day === day) last.items.push(item);
    else groups.push({ day, items: [item] });
  }

  return (
    <div class="flex flex-col gap-5">
      <div class="flex flex-col gap-1.5">
        <h1 class="text-[32px] font-extrabold leading-tight text-fg">Activity</h1>
        <p class="text-[15px] text-fg-2">
          What has happened in your Vault on any of your devices: sign-ins, what you shared, signatures, backups and changes. Kept on your devices only.
        </p>
      </div>

      {loading.value ? (
        <Card>
          <span class="text-sm text-fg-2">Loading…</span>
        </Card>
      ) : feed.length === 0 ? (
        <Card>
          <span class="text-center text-sm text-fg-2">
            Nothing yet - sign in to an app, sign a file or connect an app and it shows up here.
          </span>
        </Card>
      ) : (
        groups.map((g) => (
          <Card key={g.day}>
            <SectionLabel>{g.day}</SectionLabel>
            <div class="flex flex-col gap-3.5">
              {g.items.map((item) => (
                <ActivityRow key={item.key} item={item} when={timeOfDay(item.timestamp)} />
              ))}
            </div>
          </Card>
        ))
      )}
    </div>
  );
});

export const head: DocumentHead = {
  title: "Activity - Flowsta Vault",
};
