/**
 * Your Data, three questions in this order: is it safe (where it is kept,
 * and taking it out or in), who can see it, and what the apps saved here.
 * What it says is worked out in ~/lib/your-data; what it does is done by
 * the page (routes/your-data).
 */
import { $, component$, useSignal, type QRL } from "@builder.io/qwik";
import { Alert, ToneIcon } from "~/components/ui/Alert";
import { DevicesPicture } from "~/components/ui/Band";
import { Button } from "~/components/ui/Button";
import { Card, SectionLabel } from "~/components/ui/Card";
import { CopyButton } from "~/components/ui/CopyButton";
import { Dialog } from "~/components/ui/Dialog";
import { LineIcon, type LINES } from "~/components/ui/LineIcon";
import { MenuItem, MoreMenu } from "~/components/ui/MoreMenu";
import { Acts, Letter, OpenRow } from "~/components/ui/OpenRow";
import { Loading, Row, RowNote, Rows, RowTitle } from "~/components/ui/Row";
import { StillWorking } from "~/components/ui/StillWorking";
import { Switch } from "~/components/ui/Switch";
import { howFar, keptWords, type AllHaveIt, lastExported, namesInLine, savesInOrder, saveWords, MOVED, type AppRow, type BackupMeta, type Progress, type Said } from "~/lib/your-data";

/** How many of each there are; null while it is not known. */
export interface Counts {
  agreements: number | null;
  creations: number | null;
  teams: number | null;
}

export type Place = "home" | "websites" | "agreements" | "creations" | "teams" | "connections" | "activity" | "devices";

interface YourDataProps {
  did: string;
  /** How many devices hold all of it, this one among them; null while it is not known. */
  devices: number | null;
  /** Whether every one of them has the newest, or this one is still being filled; null while it is not known. */
  all: AllHaveIt | null;
  /** Unix seconds; null for never. */
  exportedAt: number | null;
  now: number;
  /** Set while it exports or imports. */
  working: "export" | "import" | null;
  progress: Progress | null;
  said: Said | null;
  hasEmail: boolean;
  /** The apps and websites the email address was shared with. */
  emailWith: string[];
  counts: Counts;
  /** What this person holds could not be read. */
  unread: boolean;
  apps: AppRow[] | null;
  /** The app that is open, and what it saved; null while that is read. */
  open: string | null;
  saves: BackupMeta[] | null;
  /** What the open app saved could not be read. */
  savesUnread: boolean;
  busy: boolean;
  /** Which question is open: asked here, or by the page that sent the person here. */
  asking: Asking;
  onAsk$: QRL<(what: Asking) => void>;
  onExport$: QRL<() => void>;
  onImport$: QRL<(replace: boolean) => void>;
  onSkip$: QRL<() => void>;
  onAgain$: QRL<() => void>;
  onGo$: QRL<(to: Place) => void>;
  onOpen$: QRL<(app: AppRow) => void>;
  onExportOne$: QRL<(save: BackupMeta) => void>;
  onDeleteOne$: QRL<(save: BackupMeta) => void>;
  onDeleteAll$: QRL<(app: AppRow) => void>;
  onDocument$: QRL<() => void>;
}

export type Asking = null | { what: "export" } | { what: "import" } | { what: "all"; app: AppRow } | { what: "one"; save: BackupMeta } | { what: "file"; save: BackupMeta };

const IN_THE_FILE = ["Your keys", "Your private data, agreements and teams", "Your signatures", "Your connections, and what your apps saved"];
/** The most saves shown at first; an app that keeps each conversation has hundreds. */
const FIRST = 20;

const KeysInFile = component$(() => (
  <Alert tone="warn" title="The file holds your keys">
    Anyone who has it can sign as you. Keep it somewhere safe.
  </Alert>
));

export const YourData = component$<YourDataProps>((props) => {
  const replace = useSignal(false);
  const shown = useSignal(FIRST);
  const { now, working, progress, asking } = props;
  const kept = keptWords(props.devices, props.all);
  const far = howFar(progress);
  const seen: { icon: keyof typeof LINES; name: string; who: string; to: Place; count?: number | null }[] = [
    { icon: "person", name: "Your name, username and picture", who: "Anyone who opens your public profile, and the apps you connect", to: "home" },
    {
      icon: "email",
      name: "Your email address",
      who: !props.hasEmail ? "You have not added one" : props.emailWith.length ? `${namesInLine(props.emailWith)}, because you shared it` : "Only you",
      to: props.emailWith.length ? "websites" : "home",
    },
    { icon: "agreement", name: "Agreements", who: "The people in each one. Anyone else can only check that it was signed", to: "agreements", count: props.counts.agreements },
    { icon: "creation", name: "Creations", who: "Anyone can see that you signed them. The files stay with you", to: "creations", count: props.counts.creations },
    { icon: "team", name: "Teams", who: "The people in each team", to: "teams", count: props.counts.teams },
    { icon: "link", name: "Connections", who: "Only you", to: "connections" },
    { icon: "activity", name: "Activity", who: "Only you", to: "activity" },
  ];
  const saves = props.saves ? savesInOrder(props.saves) : null;

  return (
    <div class="flex flex-col gap-5" data-testid="your-data">
      <h1 class="m-0 text-[clamp(30px,4vw,40px)] font-bold leading-tight tracking-[-0.03em] text-fg">Your Data</h1>

      <section class="v-band v-kept" data-testid="your-data-band">
        <DevicesPicture id={props.did} devices={props.devices ?? 1} />
        <div class="v-kept-words">
          {working ? (
            <>
              <h2 role="status">{working === "import" ? "Importing" : "Exporting"}</h2>
              <p data-testid="your-data-stage">
                {progress?.stage ?? (working === "import" ? "Reading the file" : "Getting it ready")}
              </p>
              <div class="v-kept-bar" role="progressbar" aria-label={working === "import" ? "Importing" : "Exporting"} aria-valuenow={far ?? undefined}>
                <i class={far === null ? "w-full opacity-40 motion-safe:animate-pulse" : "motion-safe:transition-[width]"} style={far === null ? undefined : { width: `${far}%` }} />
              </div>
              <p>You can leave this page. It carries on.</p>
              {progress?.can_skip && (
                <button type="button" class="v-focus v-kept-skip" data-testid="your-data-skip" onClick$={props.onSkip$}>
                  Finish without signatures. They stay safe on the network
                </button>
              )}
            </>
          ) : (
            <>
              <h2 data-testid="your-data-kept">{kept.title}</h2>
              <p>{kept.says}</p>
              <div class="v-kept-buttons mt-2 flex flex-wrap gap-2.5">
                <button type="button" class="v-focus v-kept-main" data-testid="your-data-export" onClick$={() => props.onAsk$({ what: "export" })}>
                  Export
                </button>
                <button
                  type="button"
                  class="v-focus"
                  data-testid="your-data-import"
                  onClick$={async () => {
                    replace.value = false;
                    await props.onAsk$({ what: "import" });
                  }}
                >
                  Import
                </button>
                <button type="button" class="v-focus" data-testid="your-data-add-device" onClick$={() => props.onGo$("devices")}>
                  Add a device
                </button>
              </div>
              <span class="v-kept-last" data-testid="your-data-last">
                {lastExported(props.exportedAt, now)}
              </span>
            </>
          )}
        </div>
      </section>

      <StillWorking when={props.busy} />
      {props.said && (
        <Alert tone={props.said.tone} title={props.said.title} data-testid="your-data-said">
          {props.said.more}
        </Alert>
      )}
      {props.unread && (
        <Alert tone="warn" title="Some of your data could not be read yet" data-testid="your-data-unread">
          It is still here. Your Vault may still be starting.
          <Button q:slot="actions" data-testid="your-data-again" onClick$={props.onAgain$}>
            Try again
          </Button>
        </Alert>
      )}

      <Card class="!gap-2 !px-3.5 !pb-3 !pt-[22px]" data-testid="your-data-who">
        <SectionLabel class="mx-3.5">What is here, and who can see it</SectionLabel>
        <Rows>
          {seen.map((row) => (
            <Row key={row.name} onClick$={() => props.onGo$(row.to)} data-testid="your-data-row">
              <LineIcon q:slot="lead" of={row.icon} />
              <RowTitle>{row.name}</RowTitle>
              <RowNote>{row.who}</RowNote>
              {typeof row.count === "number" && (
                <span q:slot="end" class="shrink-0 font-semibold text-fg-2 max-[600px]:hidden">
                  {row.count ? row.count.toLocaleString() : "None yet"}
                </span>
              )}
              <svg q:slot="end" aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="shrink-0 text-fg-2">
                <path d="M9 5l7 7-7 7" />
              </svg>
            </Row>
          ))}
        </Rows>
      </Card>

      <Card class="!gap-2 !px-3.5 !pb-3 !pt-[22px]" data-testid="your-data-saved">
        <SectionLabel class="mx-3.5">Saved here by your apps</SectionLabel>
        {props.apps === null ? (
          <Loading words="Getting what your apps saved" rows={2} />
        ) : props.apps.length === 0 ? (
          <p class="m-0 px-3.5 pb-4 pt-1 text-fg-2">Nothing yet. Apps you connect can keep a copy of their data here.</p>
        ) : (
          <Rows>
            {props.apps.map((app) => (
              <OpenRow
                key={app.key}
                name={app.name}
                line={app.line}
                open={props.open === app.key}
                onFlip$={async () => {
                  shown.value = FIRST;
                  await props.onOpen$(app);
                }}
                data-testid="saved-app"
              >
                <Letter q:slot="lead" name={app.moved ? "Flowsta" : app.name} />
                {app.from ? (
                  <p class="m-0 text-fg-2">
                    This is a copy of what {app.name} saved on {app.from}. It follows the one there, so that is where to delete it. An export made here has it too.
                  </p>
                ) : props.savesUnread ? (
                  <p class="m-0 text-fg-2">What it saved could not be read just now. Close this and open it again in a moment.</p>
                ) : saves === null ? (
                  <Loading words="Getting what it saved" rows={2} />
                ) : (
                  <>
                    {app.moved && <p class="m-0 text-fg-2">This is how your account was when it moved into your Vault. It does not change.</p>}
                    <div class="flex flex-col divide-y divide-inset-line">
                      {saves.slice(0, shown.value).map((save) => {
                        const said = saveWords(save, now);
                        return (
                          <div key={`${save.label ?? "latest"}:${save.created_at}`} class="flex min-h-[58px] items-center gap-2.5 py-2" data-testid="saved-one">
                            <span class="flex min-w-0 flex-1 flex-col">
                              <span class="[overflow-wrap:anywhere]">{said.title}</span>
                              <span class="text-[14.5px] text-fg-2">{said.line}</span>
                            </span>
                            <MoreMenu dots label="More about this save" data-testid="saved-more">
                              <MenuItem data-testid="saved-export" onClick$={() => props.onAsk$({ what: "file", save })}>
                                Export
                              </MenuItem>
                              <MenuItem danger data-testid="saved-delete" onClick$={() => props.onAsk$({ what: "one", save })}>
                                Delete
                              </MenuItem>
                            </MoreMenu>
                          </div>
                        );
                      })}
                    </div>
                    {saves.length > shown.value && (
                      <Button kind="quiet" class="self-start !px-0" data-testid="saved-show-more" onClick$={() => (shown.value += 100)}>
                        Show {Math.min(100, saves.length - shown.value)} more
                      </Button>
                    )}
                    <Acts>
                      <Button kind="danger" disabled={props.busy} data-testid="saved-delete-all" onClick$={() => props.onAsk$({ what: "all", app })}>
                        {saves.length === 1 ? "Delete" : "Delete all"}
                      </Button>
                    </Acts>
                  </>
                )}
              </OpenRow>
            ))}
          </Rows>
        )}
      </Card>

      <Card data-testid="your-data-id">
        <SectionLabel>Your permanent ID</SectionLabel>
        <div class="flex flex-wrap items-center gap-3 rounded-[22px] bg-inset py-2 pl-5 pr-2">
          <code class="min-w-0 flex-1 basis-[220px] font-mono text-[14px] text-fg [overflow-wrap:anywhere]">{props.did}</code>
          <CopyButton text={props.did} big class="shadow-[inset_0_0_0_1px_var(--v-control-line)]" />
        </div>
        <p class="m-0 text-fg-2">It proves your signatures and sign-ins came from you. It never changes, and anyone can check it without asking Flowsta.</p>
        <div class="flex">
          <Button data-testid="your-data-document" onClick$={props.onDocument$}>
            Open DID document
          </Button>
        </div>
      </Card>

      {asking && (
        <Dialog
          title={asking.what === "export" ? "Export everything" : asking.what === "import" ? "Import" : asking.what === "file" ? "Export this save" : asking.what === "one" ? "Delete this save?" : asking.app.moved ? "Delete this copy of your account?" : `Delete everything ${asking.app.name} saved here?`}
          data-testid="your-data-ask"
        >
          {asking.what === "export" ? (
            <>
              <p class="m-0 text-fg-2">One file you can read, and take anywhere.</p>
              <ul class="m-0 grid list-none gap-2.5 p-0">
                {IN_THE_FILE.map((line) => (
                  <li key={line} class="flex items-center gap-3 text-fg">
                    <ToneIcon tone="ok" size={20} />
                    {line}
                  </li>
                ))}
              </ul>
              <KeysInFile />
            </>
          ) : asking.what === "file" ? (
            <KeysInFile />
          ) : asking.what === "import" ? (
            <>
              <p class="m-0 text-fg-2">
                Choose a file you exported from this identity, or from one of its apps. What is missing here is added.{replace.value ? "" : " Nothing here changes."}
              </p>
              <Switch
                label="Replace what your apps saved here"
                note="For when the one here is wrong and the file has the good one"
                on={replace.value}
                onFlip$={$((on: boolean) => {
                  replace.value = on;
                })}
                data-testid="your-data-replace"
              />
            </>
          ) : asking.what === "one" && asking.save.client_id !== MOVED ? (
            <p class="m-0 text-fg-2">
              {asking.save.app_name} keeps its own data.{(saves?.length ?? 0) > 1 ? " The other saves stay." : ""}
            </p>
          ) : asking.what === "one" || asking.app.moved ? (
            <p class="m-0 text-fg-2">Your account stays as it is. Only this copy of how it arrived goes.</p>
          ) : (
            <p class="m-0 text-fg-2">{asking.app.name} keeps its own data. Only the copies in your Vault go.</p>
          )}
          <Button q:slot="actions" size={50} data-testid="your-data-cancel" onClick$={() => props.onAsk$(null)}>
            Cancel
          </Button>
          <Button
            q:slot="actions"
            size={50}
            kind={asking.what === "one" || asking.what === "all" ? "danger-filled" : "primary"}
            data-testid="your-data-yes"
            onClick$={async () => {
              const it = asking;
              await props.onAsk$(null);
              if (it.what === "export") await props.onExport$();
              else if (it.what === "import") await props.onImport$(replace.value);
              else if (it.what === "file") await props.onExportOne$(it.save);
              else if (it.what === "one") await props.onDeleteOne$(it.save);
              else await props.onDeleteAll$(it.app);
            }}
          >
            {asking.what === "export" || asking.what === "file" ? "Export" : asking.what === "import" ? "Choose file" : "Delete"}
          </Button>
        </Dialog>
      )}
    </div>
  );
});
