/**
 * The frame of the unlocked Vault (side menu, identity row) with example
 * state, for the people building it: /style/shell/?theme=light&menu=1.
 * Development builds only, like the style guide beside it.
 */
import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { SideMenu } from "~/components/shell/SideMenu";
import { BottomBar } from "~/components/shell/BottomBar";
import { statusLine, type DevicesLight } from "~/lib/status-line";
import { TopBar } from "~/components/shell/TopBar";
import { Card, SectionLabel } from "~/components/ui/Card";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";

export default component$(() => {
  const menuOpen = useSignal(false);
  const connectionStatus = useSignal<"online" | "dht-only" | "offline">("online");
  const conductorStatus = useSignal<"stopped" | "starting" | "ready" | "error">("ready");
  const cellsReady = useSignal(true);
  const conductorMessage = useSignal("");
  const switchNotice = useSignal<string | null>(null);
  const identityCount = useSignal(2);
  const planInfo = useSignal<{ tier: string; used: number; limit: number } | null>({ tier: "free", used: 1, limit: 2 });
  const updateReady = useSignal<{ version: string; notes_url: string; changes_line: boolean; asks_password: boolean } | null>({ version: "2.0.1", notes_url: "", changes_line: false, asks_password: false });
  const updateStage = useSignal<"password" | "installing" | "restarting" | "failed" | null>(null);
  const nothing = $(() => {});
  const devicesLight = useSignal<DevicesLight>({ label: "2 devices", color: "green" });
  const moreOpen = useSignal(false);
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    const params = new URLSearchParams(location.search);
    document.documentElement.dataset.theme = params.get("theme") === "light" ? "light" : "dark";
    menuOpen.value = params.get("menu") === "1";
    // ?state=offline, starting or stopped shows the status line when something is not right; ?more=1 opens the More sheet.
    const state = params.get("state");
    if (state === "offline") connectionStatus.value = "offline";
    if (state === "starting") cellsReady.value = false;
    if (state === "stopped") {
      conductorStatus.value = "error";
      conductorMessage.value = "The conductor stopped: the port it listens on is taken by another program.";
    }
    moreOpen.value = params.get("more") === "1";
  });
  if (!SHOWN) {
    return <p class="p-8 text-fg">This page is part of the development build only.</p>;
  }
  return (
    <div class="v-page flex h-screen">
      <SideMenu
        connectionStatus={connectionStatus}
        conductorStatus={conductorStatus}
        cellsReady={cellsReady}
        conductorMessage={conductorMessage}
        switchNotice={switchNotice}
        onApproveSignIn$={nothing}
        onLock$={nothing}
        devicesLight={devicesLight}
        moreOpen={moreOpen}
      />
      <BottomBar moreOpen={moreOpen} />
      <main class="min-w-0 flex-1 overflow-y-auto max-[799px]:pb-[76px]">
        <div class="mx-auto flex max-w-[1040px] flex-col gap-5 px-4 py-3 min-[800px]:py-[18px] min-[800px]:pl-5 min-[800px]:pr-9">
          <TopBar
            displayName="Sam Rivera"
            userProfile={{ displayName: "Sam Rivera", profilePicture: "", email: "sam@example.com", username: "sam", did: "did:flowsta:uhCAkExfGdNq8BKJ07due4XwN7yKmQXKnkALCiB2kXdzOWvYHA2tC", agentKey: "" }}
            profileMenuOpen={menuOpen}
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
            refreshIdentityCount={nothing}
            refreshPlan={nothing}
            onLock$={nothing}
            onAddIdentity$={nothing}
          />
          <Card>
            <SectionLabel>A page</SectionLabel>
            <span class="text-[15px] text-fg-2">Every page of the Vault sits here, in this frame.</span>
          </Card>
        </div>
      </main>
    </div>
  );
});
