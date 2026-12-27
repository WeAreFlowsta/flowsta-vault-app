/**
 * Home's parts, with example words: the band in each of its states, the two
 * large cards, "Waiting for you" and "Lately". Development build only.
 * ?theme=light for the light look, ?state=new|confirm|change|photo for the band.
 */
import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { WaitingList } from "~/components/home/Waiting";
import { Band } from "~/components/ui/Band";
import { Card, SectionLabel } from "~/components/ui/Card";
import { RichCard } from "~/components/ui/RichCard";
import { Row, RowNote, Rows, RowTitle } from "~/components/ui/Row";
import type { WaitingRow } from "~/lib/home";

const SHOWN = import.meta.env.DEV || import.meta.env.VITE_STYLE_GUIDE === "1";
const ME = "did:flowsta:uhCAkExfGdNq8BKJ07due4XwN7yKmQXKnkALCiB2kXdzOWvYHA2tC";

const WAITING: WaitingRow[] = [
  { key: "r", title: "ProofPoll", line: "Wants to sign you in", button: "Answer", to: { kind: "request" }, picture: null },
  { key: "a", title: "Logo design", line: "@ada-moreau sent you an agreement", button: "Sign", to: { kind: "agreement", key: "a" }, picture: "did:flowsta:ada-moreau-13" },
  { key: "i", title: "Seed Library", line: "@kim-osei invited you to this team", button: "Answer", to: { kind: "teams" }, picture: "did:flowsta:seed-library" },
  { key: "t", title: "Tool Co", line: "@noor-haddad suggests a change", button: "Look", to: { kind: "teams" }, picture: "did:flowsta:tool-co-2-0" },
];
const LATELY = [
  ["Harbor at dusk.jpg", "You signed it", "Dec 20"],
  ["Shared tools", "In force with the school", "Dec 14"],
  ["Loan to Kim", "Kim signed", "Dec 11"],
];

export default component$(() => {
  const state = useSignal("has");
  const nothing = $(() => {});
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    const params = new URLSearchParams(location.search);
    document.documentElement.dataset.theme = params.get("theme") === "light" ? "light" : "dark";
    state.value = params.get("state") ?? "has";
  });
  if (!SHOWN) {
    return <p class="p-8 text-fg">This page is part of the development build only.</p>;
  }
  const s = state.value;
  return (
    <div class="v-page min-h-screen">
      <div class="mx-auto flex max-w-[1120px] flex-col gap-5 p-[clamp(16px,3vw,44px)]">
        <Band id={ME}>
          <div class="flex items-center gap-4">
            {s === "photo" && <span class="v-band-photo bg-inset" />}
            <div class="min-w-0">
              <h1>Sam Rivera</h1>
              {(s === "has" || s === "photo") && (
                <p class="v-band-line">
                  <button type="button" class="v-band-link">@samrivera</button>
                </p>
              )}
            </div>
          </div>
          {(s === "has" || s === "photo") && (
            <p class="v-band-ok">
              <button type="button">2 devices in sync</button>
            </p>
          )}
          {(s === "email" || s === "email-has") && (
            <div class="v-band-ask">
              <p>
                {s === "email-has"
                  ? "Add the email you registered with."
                  : "Add your email to pick a username. People use it to send you agreements and invite you to teams."}
              </p>
              <form class="v-band-field" preventdefault:submit>
                <input type="email" placeholder="you@example.com" aria-label="Your email" />
                <button type="submit" class="v-band-go">Add</button>
              </form>
              <p class="v-band-say">
                <span>A wrong address is simply refused</span>
              </p>
            </div>
          )}
          {s === "confirm" && (
            <div class="v-band-ask">
              <p>Confirm your email, then pick your username. Open the link we sent to:</p>
              <form class="v-band-field" preventdefault:submit>
                <input type="email" value="sam@example.com" aria-label="Your email" readOnly />
                <button type="submit" class="v-band-go">Send again</button>
              </form>
              <p class="v-band-say">
                <span>Opened it? <button type="button">Check again</button></span>
                <span>Wrong address? <button type="button">Change it</button></span>
              </p>
            </div>
          )}
          {(s === "new" || s === "change" || s === "short") && (
            <div class="v-band-ask">
              {s === "change" ? (
                <div class="v-band-lose">
                  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                    <path d="M12 4l9 15.5H3zM12 10v4.5M12 17v.5" />
                  </svg>
                  <span>
                    <b>@samrivera stops working right away</b>
                    People need your new username to find you, and your profile address changes. Your agreements and
                    teams stay as they are. We hold the old one for you for 90 days.
                  </span>
                </div>
              ) : (
                <p>Pick your username. People use it to send you agreements and invite you to teams.</p>
              )}
              <form class="v-band-field" preventdefault:submit>
                <span aria-hidden="true">@</span>
                <input type="text" aria-label="Username" value={s === "short" ? "samriv" : "sam-rivera"} />
                {s === "change" && <button type="button" class="v-band-cancel">Cancel</button>}
                <button type="submit" class="v-band-go" disabled={s === "short"}>{s === "change" ? "Change" : "Save"}</button>
              </form>
              <p class="v-band-say">
                {s === "short" ? (
                  <>
                    <span>6 characters come with Premium</span>
                    <button type="button">See plans</button>
                  </>
                ) : (
                  <>
                    <b data-tone="good">Available</b>
                    <span>Your public profile: flowsta.com/sam-rivera</span>
                  </>
                )}
              </p>
            </div>
          )}
        </Band>
        <div class="grid gap-5 sm:grid-cols-2">
          <RichCard color="cyan" art="creations" id={ME} title="Sign your creations" note="Drop files here or click" onClick$={nothing} />
          <RichCard color="violet" art="agreements" id={ME} title="Create and sign agreements" note="From a template, or your own" onClick$={nothing} />
        </div>
        {s !== "new" && (
          <div class="grid items-start gap-5 lg:grid-cols-[1.5fr_1fr]">
            <WaitingList rows={WAITING} />
            <Card class="!gap-2 !px-3.5 !pb-3 !pt-[22px]">
              <SectionLabel class="mx-3.5">Lately</SectionLabel>
              <Rows>
                {LATELY.map(([title, note, when]) => (
                  <Row key={title}>
                    <RowTitle>{title}</RowTitle>
                    <RowNote>{note}</RowNote>
                    <time q:slot="end" class="shrink-0 text-[14.5px] text-fg-2">{when}</time>
                  </Row>
                ))}
              </Rows>
            </Card>
          </div>
        )}
      </div>
    </div>
  );
});
