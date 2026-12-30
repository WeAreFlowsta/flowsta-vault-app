/**
 * The unlock screen with example identities. Development build only.
 * ?state=two|many|bad|wait|gone|busy|syncing|old, ?ask=forgot|erase|all, ?theme=light.
 */
import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { Unlock, type UnlockAsking } from "~/components/door/Unlock";
import type { IdentityEntry } from "~/lib/identities";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";
const one = (display_name: string, username: string | null, i: number): IdentityEntry => ({
  key: `k${i}`,
  root: "",
  active: i === 0,
  label: { agent_pub_key: `uhCAk${display_name.replace(/\W/g, "")}`, display_name, username, profile_picture: null, email: null },
  display_email: null,
});
const LIST = [["Sam Rivera", "samrivera"], ["Kim Osei", "kim-osei"], ["Rivera Prints", "rivera-prints"], ["Night Garden", "night-garden"], ["Harbor Studio", "harbor-studio"], ["Sam at Tool Co", "sam-toolco"], ["Little Bakery", "little-bakery"], ["S. R. Writes", "srwrites"], ["Field Tests", null]].map(([name, username], i) => one(name!, username, i));
const none = $(() => {});

export default component$(() => {
  const params = useSignal<Record<string, string> | null>(null);
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    const given = Object.fromEntries(new URLSearchParams(location.search));
    document.documentElement.dataset.theme = given.theme === "light" ? "light" : "dark";
    params.value = given;
  });
  if (!SHOWN) return <p class="p-8 text-fg">This page is part of the development build only.</p>;
  if (!params.value) return null;
  const { state, ask } = params.value;
  const list = state === "many" || ask === "all" ? LIST : state === "two" ? LIST.slice(0, 2) : state === "old" ? [{ ...LIST[0], label: null, display_email: "sam.rivera.with.a.long.address@example.com" }] : LIST.slice(0, 1);
  return (
    <Unlock
      now={list[0]}
      others={list.slice(1)}
      notice={state === "wait" ? { title: "Openboard is waiting", body: "Unlock to answer its sign-in." } : null}
      removed={state === "gone"}
      syncing={state === "syncing" || state === "many"}
      onStop$={none}
      busy={state === "busy"}
      opening={state === "busy"}
      problem={state === "bad" ? "That is not the password. Try again." : ""}
      onTyped$={none}
      onUnlock$={$(() => Promise.resolve(false))}
      onPick$={none}
      onAdd$={none}
      asking={(ask as UnlockAsking) ?? null}
      onAsk$={none}
      onReset$={none}
    />
  );
});
