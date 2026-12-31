/** A picture that comes with a request, as it will be seen by everyone. */
import { component$ } from "@builder.io/qwik";
import { shownPicture } from "~/lib/asks";

export const Shown = component$<{ picture: string | null | undefined; label: string }>(({ picture, label }) => {
  const src = shownPicture(picture);
  return src ? <img src={src} alt={label} width={96} height={96} class="h-24 w-24 self-start rounded-[18px] bg-inset object-cover" data-testid="ask-picture" /> : null;
});
