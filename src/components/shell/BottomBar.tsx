/**
 * The bar along the bottom of a window under 800 wide, in place of the side
 * menu: the first four pages and "More". More opens the rest of the menu
 * (`SideMenu`, drawn as a sheet): the other pages, "Approve a sign-in",
 * "Lock Vault", the status and the version. This is the layout phones will
 * use later; in Vault 2.0 it is for a window made small.
 */
import { component$, type Signal } from "@builder.io/qwik";
import { Link, useLocation } from "@builder.io/qwik-city";
import { isHere } from "~/lib/here";
import { IN_BAR, MenuIcon, navItems } from "~/components/shell/SideMenu";

const ITEM =
  "v-focus flex min-h-[56px] min-w-0 flex-1 flex-col items-center justify-center gap-0.5 rounded-2xl text-[13px]";

export const BottomBar = component$<{ moreOpen: Signal<boolean> }>(({ moreOpen }) => {
  const loc = useLocation();
  const inBar = navItems.slice(0, IN_BAR);
  const here = (href: string) => isHere(loc.url.pathname, href);
  // A page from the sheet is open: More is where the person is.
  const elsewhere = !inBar.some((item) => here(item.href));
  return (
    <>
      {/* A press outside the sheet closes it. */}
      {moreOpen.value && (
        <div
          class="fixed inset-0 z-30 bg-scrim min-[800px]:hidden"
          onClick$={() => (moreOpen.value = false)}
        />
      )}
      <nav
        aria-label="Main"
        data-noprint
        data-testid="bottom-bar"
        class="v-bottom-bar fixed inset-x-0 bottom-0 z-40 flex items-stretch bg-page px-1 pb-1.5 pt-1.5 min-[800px]:hidden"
      >
        {inBar.map((item) => {
          const open = here(item.href);
          const on = open && !moreOpen.value;
          const href = item.href;
          return (
            <Link
              key={item.href}
              href={item.href}
              aria-current={on ? "page" : undefined}
              data-testid={`bar-${item.label.toLowerCase()}`}
              onClick$={() => {
                moreOpen.value = false;
                if (open)
                  window.dispatchEvent(new CustomEvent("vault-menu-home", { detail: href }));
              }}
              class={`${ITEM} ${on ? "font-semibold text-fg" : "font-medium text-fg-2 hover:text-fg"}`}
            >
              <MenuIcon name={item.icon} size={22} />
              <span class="max-w-full truncate">{item.label}</span>
            </Link>
          );
        })}
        <button
          type="button"
          aria-expanded={moreOpen.value}
          aria-controls="side-menu"
          data-testid="bar-more"
          onClick$={() => (moreOpen.value = !moreOpen.value)}
          class={`${ITEM} ${moreOpen.value || elsewhere ? "font-semibold text-fg" : "font-medium text-fg-2 hover:text-fg"}`}
        >
          <svg aria-hidden="true" width="22" height="22" viewBox="0 0 24 24" fill="currentColor" class="shrink-0">
            <circle cx="5" cy="12" r="1.9" />
            <circle cx="12" cy="12" r="1.9" />
            <circle cx="19" cy="12" r="1.9" />
          </svg>
          <span>More</span>
        </button>
      </nav>
    </>
  );
});
