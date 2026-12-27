/**
 * One team's page with an example team: the Teams page itself, fed from
 * ~/lib/team-sample. Development build only. ?part=team|agreement|apps|history,
 * ?theme=light for the light look.
 */
import { component$, useVisibleTask$ } from "@builder.io/qwik";
import Teams from "~/routes/teams/index";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";

export default component$(() => {
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    document.documentElement.dataset.theme = new URLSearchParams(location.search).get("theme") === "light" ? "light" : "dark";
  });
  if (!SHOWN) {
    return <p class="p-8 text-fg">This page is part of the development build only.</p>;
  }
  return (
    <div class="v-page min-h-screen">
      <div class="mx-auto max-w-[1120px] p-[clamp(16px,3vw,44px)]">
        <Teams />
      </div>
    </div>
  );
});
