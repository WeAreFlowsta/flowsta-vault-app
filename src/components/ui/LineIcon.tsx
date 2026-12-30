/** A line drawing in a quiet round ground: what a row that has no picture of its own is about. */
import { component$ } from "@builder.io/qwik";

export const LINES = {
  person: "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM5 20a7 7 0 0 1 14 0",
  email: "M4 6h16v12H4zM4 7l8 6 8-6",
  agreement: "M7 3h7l5 5v12a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM14 3v5h5M9 14l2 2 4-4",
  creation: "M4 20h4l10-10-4-4L4 16zM13 7l4 4",
  team: "M9 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM3 19a6 6 0 0 1 12 0M16 5.500a3 3 0 0 1 0 5.500M17.500 14a6 6 0 0 1 3.500 5",
  link: "M10 14a4 4 0 0 0 5.700 0l3-3a4 4 0 0 0-5.700-5.700l-1 1M14 10a4 4 0 0 0-5.700 0l-3 3a4 4 0 0 0 5.700 5.700l1-1",
  activity: "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 8v4l3 2",
  signin: "M10 4H6a1 1 0 0 0-1 1v14a1 1 0 0 0 1 1h4M10 12h10M16 8l4 4-4 4",
  device: "M4 5h16v10H4zM9 19h6M12 15v4",
  key: "M14 10a4 4 0 1 0-3.500 4L13 16.500h2v2h2v2h3v-3L14 11.500zM9 9h.01",
  saved: "M12 4v11M7.500 10.500L12 15l4.500-4.500M5 19h14",
} as const;

export const LineIcon = component$<{ of: keyof typeof LINES; size?: 38 | 44 }>(({ of, size = 44 }) => (
  <span aria-hidden="true" class={`flex shrink-0 items-center justify-center rounded-full bg-inset text-fg ${size === 44 ? "h-11 w-11" : "h-[38px] w-[38px]"}`}>
    <svg width="21" height="21" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
      <path d={LINES[of]} />
    </svg>
  </span>
));
