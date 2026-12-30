/**
 * Activity with example lines. Development build only.
 * ?state=empty|new|loading|missing, ?theme=light for the light look.
 */
import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { ActivityList } from "~/components/activity/ActivityList";
import { buildFeed, type ActivityLogEntry, type AgreementActivity } from "~/lib/activity";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";
const NOW = new Date(2026, 11, 30, 14).getTime();
const at = (month: number, day: number, hour: number, minute: number) => new Date(2026, month, day, hour, minute).getTime() / 1000;
const log = (when: number, kind: string, label: string, over: Partial<ActivityLogEntry> = {}): ActivityLogEntry => ({ at: when, kind, label, ...over });
const LOG = [
  log(at(11, 30, 9, 41), "sign_in", "Signed in to Openboard", { detail: "Your email was shared", origin: "https://openboard.example" }),
  log(at(11, 29, 18, 12), "sign_in", "Signed in to dev.flowsta.com", { detail: "Remembered site - no dialog", origin: "https://dev.flowsta.com" }),
  log(at(11, 29, 16, 30), "relay_approved", "", { app_name: "Openboard" }),
  log(at(11, 29, 11, 5), "device_added", "Added Office desktop as one of your devices"),
  log(at(11, 22, 9, 0), "password_changed", "", { device: "Office desktop" }),
  log(at(11, 20, 9, 0), "email_unshared", "", { app_name: "Recipe Box" }),
  log(at(10, 30, 9, 0), "exported", ""),
  log(at(10, 3, 9, 0), "identity_created", ""),
];
const agreed = (title: string, kind: string, when: number, over: Partial<AgreementActivity> = {}): AgreementActivity => ({ key: title, title, kind, who: "me", who_name: null, mine: true, at: when * 1000, in_force: false, ...over });
const AGREED = [
  agreed("Shared tools", "sign", at(11, 14, 8, 5), { mine: false, who: "h", who_name: "Hill School", in_force: true }),
  agreed("Shared tools", "sign", at(11, 13, 13, 31)),
  agreed("Loan to Kim", "decline", at(11, 22, 15, 18)),
];

export default component$(() => {
  const state = useSignal<string | null>(null);
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    const params = new URLSearchParams(location.search);
    document.documentElement.dataset.theme = params.get("theme") === "light" ? "light" : "dark";
    state.value = params.get("state") ?? "has";
  });
  if (!SHOWN) return <p class="p-8 text-fg">This page is part of the development build only.</p>;
  if (!state.value) return null;
  const items =
    state.value === "empty"
      ? []
      : state.value === "new"
        ? buildFeed({ log: [log(at(11, 30, 8, 28), "identity_created", "")], sigs: [], sigsLoaded: true, stats: null, linkedApps: [] })
        : buildFeed({
            log: LOG,
            sigs: [{ signed_at: at(11, 20, 19, 44) * 1000, fileName: "Harbor at dusk.jpg", action_hash: "h" }],
            sigsLoaded: true,
            stats: { apps: [{ client_id: "p", app_name: "ProofPoll", last_backup_at: at(11, 30, 9, 40), latest_summary: { counts_by_entry_type: { poll: 12, vote: 38 }, total_records: 50 } }] },
            linkedApps: [{ app_name: "Your Own AI", linked_at: at(11, 16, 10, 20) }],
            agreements: AGREED,
          });
  return (
    <div class="v-page min-h-screen">
      <div class="mx-auto max-w-[1120px] p-[clamp(16px,3vw,44px)]">
        <ActivityList items={items} loading={state.value === "loading"} missing={state.value === "missing"} settled now={NOW} onGo$={$(() => {})} />
      </div>
    </div>
  );
});
