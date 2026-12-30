import { component$, useContext, useSignal, useVisibleTask$, $ } from "@builder.io/qwik";
import { useNavigate, type DocumentHead } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ActivityList } from "~/components/activity/ActivityList";
import { buildFeed, goTo, type ActivityLogEntry, type AgreementActivity, type BackupStatsLike, type LinkedAppLike } from "~/lib/activity";
import { signaturesContext } from "~/lib/context";
import { dedupeLinkedApps, type RawLinkedApp } from "~/lib/linked-apps";

/**
 * Everything that happened, on all the person's devices, newest first. All
 * of it is read from this device; nothing here is fetched from Flowsta.
 */
export default component$(() => {
  const nav = useNavigate();
  const sigs = useContext(signaturesContext);
  const log = useSignal<ActivityLogEntry[]>([]);
  const stats = useSignal<BackupStatsLike | null>(null);
  const apps = useSignal<LinkedAppLike[]>([]);
  const agreements = useSignal<AgreementActivity[] | null>(null);
  const loading = useSignal(true);
  const slow = useSignal(false);
  const now = useSignal(0);

  const load = $(async () => {
    const [entries, saved, linked] = await Promise.all([
      invoke<ActivityLogEntry[]>("get_activity", { limit: 1000 }).catch(() => null),
      invoke<BackupStatsLike>("get_backup_stats").catch(() => null),
      invoke<RawLinkedApp[]>("get_linked_third_party_apps").catch(() => null),
    ]);
    if (entries) log.value = entries;
    if (saved) stats.value = saved;
    if (linked) apps.value = dedupeLinkedApps(linked);
    now.value = Date.now();
    loading.value = false;
  });
  const loadAgreements = $(async () => {
    const lines = await invoke<AgreementActivity[]>("agreements_activity").catch(() => null);
    if (lines) agreements.value = lines;
  });

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ cleanup }) => {
    const stop: (() => void)[] = [];
    let gone = false;
    cleanup(() => {
      gone = true;
      stop.forEach((end) => end());
    });
    const on = async (event: string, run: () => unknown) => {
      const end = await listen(event, run);
      if (gone) end();
      else stop.push(end);
    };
    void loadAgreements();
    await load();
    await on("activity-recorded", load);
    await on("linked-app-added", load);
    await on("linked-app-revoked", load);
    await on("agreements-changed", loadAgreements);
    const again = setInterval(() => {
      // The Vault's own records can take a while right after unlocking.
      if (!agreements.value) void loadAgreements();
      slow.value = !agreements.value || !sigs.loaded.value;
    }, 5000);
    if (gone) clearInterval(again);
    else stop.push(() => clearInterval(again));
  });

  const items = buildFeed({
    log: log.value,
    sigs: sigs.signatures.value.filter((s: any) => !s.superseded_by),
    sigsLoaded: sigs.loaded.value,
    stats: stats.value,
    linkedApps: apps.value,
    agreements: agreements.value ?? [],
  });

  return (
    <ActivityList
      items={items}
      loading={loading.value}
      missing={slow.value && (agreements.value === null || !sigs.loaded.value)}
      settled={agreements.value !== null && sigs.loaded.value}
      now={now.value}
      onGo$={async (goes) => {
        await nav(goTo(goes));
      }}
    />
  );
});

export const head: DocumentHead = {
  title: "Activity - Flowsta Vault",
};
