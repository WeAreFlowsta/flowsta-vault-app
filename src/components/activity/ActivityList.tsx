/**
 * Activity: one list of what happened on all the person's devices, newest
 * first, in parts by day and month. Four choices and a field to find
 * something; a line leads to what it is about. What each line says is
 * worked out in ~/lib/activity.
 */
import { component$, useSignal, type QRL } from "@builder.io/qwik";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, SectionLabel } from "~/components/ui/Card";
import { Field } from "~/components/ui/Field";
import { LineIcon, type LINES } from "~/components/ui/LineIcon";
import { Empty, Loading, Row, RowNote, Rows, RowTitle } from "~/components/ui/Row";
import { Tabs } from "~/components/ui/Tabs";
import { groups, pick, type FeedIcon, type FeedItem, type Goes, type Kind } from "~/lib/activity";

const ICON: Record<FeedIcon, keyof typeof LINES> = { creation: "creation", agreement: "agreement", signin: "signin", device: "device", key: "key", email: "email", person: "person", app: "link", saved: "saved" };
const CHOICES: { label: string; kind: Kind | null }[] = [
  { label: "All", kind: null },
  { label: "Signed", kind: "signed" },
  { label: "Sign-ins and devices", kind: "in" },
  { label: "Apps", kind: "apps" },
];
/** Shown at first, and with each press on "Show older". */
const STEP = 40;
/** With no more lines than this there is nothing to choose between. */
const FEW = 5;

export const ActivityList = component$<{
  items: FeedItem[];
  loading: boolean;
  /** A part of the list could not be read: agreements, or signatures. */
  missing: boolean;
  /** All of it has been read: only then can it say that there is nothing. */
  settled: boolean;
  now: number;
  onGo$: QRL<(goes: Goes) => void>;
}>(({ items, loading, missing, settled, now, onGo$ }) => {
  const choice = useSignal(0);
  const words = useSignal("");
  const upTo = useSignal(STEP);
  const found = pick(items, CHOICES[choice.value].kind, words.value);
  return (
    <div class="flex flex-col gap-5" data-testid="activity">
      <div>
        <h1 class="m-0 text-[clamp(30px,4vw,40px)] font-bold leading-tight tracking-[-0.03em] text-fg">Activity</h1>
        <p class="m-0 mt-2 text-fg-2">What happened on all your devices. Only you can see it.</p>
      </div>
      {items.length > FEW && (
        <div class="flex flex-wrap items-center justify-between gap-3">
          <Tabs
            items={CHOICES.map((c) => c.label)}
            active={choice.value}
            label="What to show"
            data-testid="activity-choices"
            onPick$={(i) => {
              [choice.value, upTo.value] = [i, STEP];
            }}
          />
          <Field
            label="Find in your activity"
            hideLabel
            placeholder="Find"
            value={words.value}
            class="w-[260px] max-[600px]:w-full"
            onInput$={(value) => {
              [words.value, upTo.value] = [value, STEP];
            }}
            data-testid="activity-find"
          />
        </div>
      )}
      {missing && (
        <Alert tone="info" title="Some of it is still being read" data-testid="activity-missing">
          Your agreements and signatures show up here once your Vault has them.
        </Alert>
      )}
      {loading || (!settled && choice.value < 2 && found.length === 0) ? (
        <Card class="!p-3">
          <Loading words="Getting your activity" rows={5} />
        </Card>
      ) : found.length === 0 ? (
        <Card data-testid="activity-none">
          <Empty title={items.length === 0 ? "Nothing yet" : "Nothing found"}>
            <span q:slot="note">
              {items.length === 0 ? "Sign in somewhere, sign something or connect an app, and it shows up here." : words.value.trim() ? "Try another word." : "Nothing of this kind yet."}
            </span>
          </Empty>
        </Card>
      ) : (
        groups(found.slice(0, upTo.value), now).map((part) => (
          <Card key={part.title} class="!gap-2 !px-3.5 !pb-3 !pt-[22px]" data-testid="activity-part">
            <SectionLabel class="mx-3.5 !text-[15.5px] !text-fg-2">{part.title}</SectionLabel>
            <Rows>
              {part.items.map((item) => {
                const inside = [
                  <LineIcon key="i" q:slot="lead" of={ICON[item.icon]} />,
                  <RowTitle key="s">{item.says}</RowTitle>,
                  item.detail && <RowNote key="d">{item.detail}</RowNote>,
                  <time key="w" q:slot="end" class="shrink-0 whitespace-nowrap text-[14.5px] text-fg-2">
                    {item.when}
                  </time>,
                ];
                const goes = item.goes;
                return goes ? (
                  <Row key={item.key} onClick$={() => onGo$(goes)} class="max-[600px]:!gap-3" data-testid="activity-row">
                    {inside}
                  </Row>
                ) : (
                  <Row key={item.key} class="max-[600px]:!gap-3" data-testid="activity-row">
                    {inside}
                  </Row>
                );
              })}
            </Rows>
          </Card>
        ))
      )}
      {found.length > upTo.value && !loading && (
        <Button size={50} class="self-center" data-testid="activity-older" onClick$={() => (upTo.value += STEP)}>
          Show older
        </Button>
      )}
    </div>
  );
});
