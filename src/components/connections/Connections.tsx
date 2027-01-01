/**
 * Connections in three parts: the people this person shares an agreement or
 * a team with, the apps connected to the Vault, and the websites they sign
 * in to. A row is a name and one line; pressed, it opens in place, one at a
 * time, and what can be done is in there. What it shows is worked out in
 * ~/lib/connections; what it does is done by the page (routes/identities).
 */
import { $, component$, useSignal, useTask$, type QRL } from "@builder.io/qwik";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, SectionLabel } from "~/components/ui/Card";
import { Dialog } from "~/components/ui/Dialog";
import { Field } from "~/components/ui/Field";
import { Picture } from "~/components/ui/Picture";
import { Acts, Letter, OpenRow } from "~/components/ui/OpenRow";
import { Empty, Loading, Row, RowNote, Rows, RowTitle } from "~/components/ui/Row";
import { StateMark } from "~/components/ui/StateMark";
import { StillWorking } from "~/components/ui/StillWorking";
import { Switch } from "~/components/ui/Switch";
import { Tabs } from "~/components/ui/Tabs";
import { stateWord } from "~/lib/agreement-list";
import { appLine, disconnectWords, isFlowsta, knowsLine, programMay, programsLine, programUsed, sharedLine, siteLine, type AppRow, type ProgramRow, type SharedWith, type Site, type SiteRow } from "~/lib/connections";
import { VAULT_ROW } from "~/lib/linked-apps";
import { sanitizeImageUrl } from "~/lib/safe-url";

/** The flowsta.com account: `none` for a person whose account is this Vault, with nothing to link. */
export type Link = "none" | "linked" | "not-linked" | "linking";

interface ConnectionsProps {
  people: SharedWith[];
  /** People whose names are not known are named by their identity. */
  blocked: { did: string; name: string }[];
  apps: AppRow[];
  /** Programs, such as an AI, that use the Vault through the `flowsta` tool. */
  programs: ProgramRow[];
  sites: SiteRow[];
  now: number;
  /** The people are still being read. */
  loading: boolean;
  /** The apps and websites are. */
  linksLoading: boolean;
  /** The people could not be read. */
  peopleFailed: boolean;
  /** The list of websites Flowsta keeps could not be read. */
  sitesMissing: boolean;
  /** That list is still being asked for the first time. */
  sitesComing: boolean;
  link: Link;
  /** Said at the top of the part that is open. */
  said: { tone: "ok" | "bad" | "warn"; title: string } | null;
  /** The part and the row to open with, when another page asked for one. */
  asked?: { part: number; row: string | null } | null;
  /** The row that is being worked on. */
  busy: string | null;
  onPart$: QRL<() => void>;
  onAgreement$: QRL<(key: string) => void>;
  onTeam$: QRL<(team: string) => void>;
  onNewAgreement$: QRL<(did: string | null) => void>;
  onProfile$: QRL<(username: string) => void>;
  onUnblock$: QRL<(did: string) => void>;
  onLink$: QRL<() => void>;
  onTrust$: QRL<(origin: string, trusted: boolean) => void>;
  onStopEmail$: QRL<(client_id: string, name: string) => void>;
  onDisconnectApp$: QRL<(app: AppRow) => void>;
  onPauseProgram$: QRL<(program: ProgramRow, paused: boolean) => void>;
  onRemoveProgram$: QRL<(program: ProgramRow) => void>;
  onDisconnectSite$: QRL<(site: SiteRow) => void>;
}

const PARTS = ["People", "Apps", "Websites"];
/** With more rows than this, a field to find one is shown above them. */
const MANY = 8;

export const Connections = component$<ConnectionsProps>((props) => {
  const part = useSignal(0);
  const open = useSignal<string | null>(null);
  const find = useSignal("");
  const asking = useSignal<{ kind: "app"; app: AppRow } | { kind: "site"; site: SiteRow } | { kind: "program"; program: ProgramRow } | null>(null);
  useTask$(({ track }) => {
    const one = track(() => props.asked);
    if (one) [part.value, open.value] = [one.part, one.row];
  });
  const flip = $((key: string) => (open.value = open.value === key ? null : key));
  const wanted = find.value.trim().toLowerCase().replace(/^@/, "");
  const fits = (...words: (string | null)[]) => !wanted || words.some((word) => word?.toLowerCase().includes(wanted));
  const { people, apps, programs, sites, now, busy } = props;
  const total = [people.length, apps.length + Math.min(programs.length, 1), sites.length][part.value];
  const finding = !(part.value === 0 ? props.loading : props.linksLoading) && total > MANY;
  const shownPeople = people.filter((p) => !finding || fits(p.name, p.username, p.did, ...p.teams.map((t) => t.title), ...p.agreements.map((a) => a.title)));
  const shownApps = apps.filter((a) => !finding || fits(a.name));
  const shownVault = programs.length > 0 && (!finding || fits(VAULT_ROW, ...programs.map((p) => p.name)));
  const shownSites = sites.filter((s) => !finding || fits(s.name, s.address));
  const none = finding && [shownPeople.length, shownApps.length + (shownVault ? 1 : 0), shownSites.length][part.value] === 0;
  const linked = props.link === "none" || props.link === "linked";

  return (
    <div class="flex flex-col gap-5" data-testid="connections">
      <h1 class="m-0 text-[clamp(30px,4vw,40px)] font-bold leading-tight tracking-[-0.03em] text-fg">Connections</h1>
      <Tabs
        items={PARTS}
        active={part.value}
        label="What to show"
        data-testid="connections-parts"
        onPick$={async (i) => {
          [part.value, open.value, find.value] = [i, null, ""];
          await props.onPart$();
        }}
      />
      {props.said && <Alert tone={props.said.tone} title={props.said.title} data-testid="connections-said" />}
      <StillWorking when={busy !== null || props.link === "linking"} />
      {finding && (
        <Field
          label={`Find ${["someone", "an app", "a website"][part.value]}`}
          hideLabel
          placeholder={`Find ${["someone", "an app", "a website"][part.value]}`}
          value={find.value}
          onInput$={(value) => {
            find.value = value;
          }}
          data-testid="connections-find"
        />
      )}
      {part.value === 0 && props.peopleFailed ? (
        <Alert tone="bad" title="Your people could not be read" data-testid="connections-people-failed">
          They are still here. Your Vault keeps trying, and they show up by themselves.
        </Alert>
      ) : (part.value === 0 ? props.loading : props.linksLoading) ? (
        <Card class="!p-3">
          <Loading words="Getting your connections" rows={4} />
        </Card>
      ) : none ? (
        <Card>
          <Empty title="Nothing by that name" />
        </Card>
      ) : part.value === 0 ? (
        <>
          {people.length === 0 ? (
            <Card data-testid="connections-nobody">
              <Empty title="Nobody yet">
                <span q:slot="note">People you share an agreement or a team with show up here.</span>
                <Button q:slot="actions" kind="primary" size={50} data-testid="connections-new-agreement" onClick$={() => props.onNewAgreement$(null)}>
                  New agreement
                </Button>
              </Empty>
            </Card>
          ) : (
            <Card class="!p-3" data-testid="connections-people">
              <Rows>
                {shownPeople.map((p) => (
                  <OpenRow key={p.did} name={p.name} line={sharedLine(p)} open={open.value === p.did} onFlip$={() => flip(p.did)} data-testid="connection-person">
                    <Picture q:slot="lead" id={p.did} size={44} label="" />
                    {p.username && p.name !== `@${p.username}` && <p class="m-0 text-fg-2">@{p.username}</p>}
                    <Rows>
                      {p.agreements.map((row) => {
                        const state = row.waiting_for_me ? { mark: "wait" as const, label: "Waiting for you" } : stateWord(row, now);
                        return (
                          <Row key={row.key} wrap class="!px-0" onClick$={() => props.onAgreement$(row.key)} data-testid="connection-agreement">
                            <Icon q:slot="lead" path="M7 3h7l5 5v12a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1zM14 3v5h5M9 14l2 2 4-4" />
                            <RowTitle>{row.title || "No title yet"}</RowTitle>
                            <StateMark q:slot="end" mark={state.mark}>
                              {state.label}
                            </StateMark>
                          </Row>
                        );
                      })}
                      {p.teams.map((team) => (
                        <Row key={team.team} class="!px-0" onClick$={() => props.onTeam$(team.team)} data-testid="connection-team">
                          <Picture q:slot="lead" id={team.team} size={38} label="" />
                          <RowTitle>{team.title}</RowTitle>
                          <RowNote>A team you are both in</RowNote>
                        </Row>
                      ))}
                    </Rows>
                    <Acts>
                      <Button kind="primary" data-testid="connection-new-agreement" onClick$={() => props.onNewAgreement$(p.did)}>
                        New agreement
                      </Button>
                      {p.username && (
                        <Button data-testid="connection-profile" onClick$={() => props.onProfile$(p.username!)}>
                          See public profile
                        </Button>
                      )}
                    </Acts>
                  </OpenRow>
                ))}
              </Rows>
            </Card>
          )}
          {props.blocked.length > 0 && (
            <Card class="!gap-2 !px-3.5 !pb-3 !pt-[22px]" data-testid="connections-blocked">
              <SectionLabel class="mx-3.5">Blocked</SectionLabel>
              <Rows>
                {props.blocked.map((one) => (
                  <Row key={one.did} wrap data-testid="connection-blocked">
                    <Picture q:slot="lead" id={one.did} size={44} label="" class="opacity-50 grayscale" />
                    <RowTitle>{one.name}</RowTitle>
                    <RowNote>Nothing from them reaches you. They are not told.</RowNote>
                    <Button q:slot="end" busy={busy === one.did} disabled={busy !== null} data-testid="connection-unblock" onClick$={() => props.onUnblock$(one.did)}>
                      Unblock
                    </Button>
                  </Row>
                ))}
              </Rows>
            </Card>
          )}
        </>
      ) : part.value === 1 ? (
        apps.length + programs.length === 0 ? (
          <Card data-testid="connections-no-apps">
            <Empty title="No apps yet">
              <span q:slot="note">Apps on this device that you connect to your Vault show up here.</span>
            </Empty>
          </Card>
        ) : (
          <Card class="!p-3" data-testid="connections-apps">
            <Rows>
              {shownVault && (
                <OpenRow key={VAULT_ROW} name={VAULT_ROW} line={programsLine(programs)} open={open.value === VAULT_ROW} onFlip$={() => flip(VAULT_ROW)} data-testid="vault-programs">
                  <FlowstaMark q:slot="lead" />
                  <p class="m-0 text-fg-2">Programs that can use your Vault for you, such as an AI. They can ask. They can't approve anything.</p>
                  {programs.map((p) => (
                    <div key={p.key} class="flex flex-wrap items-center gap-x-3.5 gap-y-2.5" data-testid="program" data-name={p.name} data-paused={p.paused || undefined}>
                      <span class="flex min-w-[200px] flex-1 flex-col gap-0.5 [overflow-wrap:anywhere]">
                        <span class="text-base font-semibold text-fg">{p.name}</span>
                        <span class="text-fg-2">{programUsed(p, now)}</span>
                        {!p.paused && <span class="text-fg-2">{programMay(p)}</span>}
                        {p.runs_from && <span class="text-fg-2">Runs from {p.runs_from}</span>}
                      </span>
                      <Acts>
                        <Button busy={busy === p.key} disabled={busy !== null} label={`${p.paused ? "Resume" : "Pause"} ${p.name}`} data-testid="program-pause" onClick$={() => props.onPauseProgram$(p, !p.paused)}>
                          {p.paused ? "Resume" : "Pause"}
                        </Button>
                        <Button kind="danger" disabled={busy !== null} label={`Remove ${p.name}`} data-testid="program-remove" onClick$={() => (asking.value = { kind: "program", program: p })}>
                          Remove
                        </Button>
                      </Acts>
                    </div>
                  ))}
                </OpenRow>
              )}
              {shownApps.map((app) => (
                <OpenRow key={app.key} name={app.name} line={appLine(app, now)} open={open.value === app.key} onFlip$={() => flip(app.key)} data-testid="linked-app">
                  <Letter q:slot="lead" name={app.name} />
                  {app.email && <EmailLine busy={busy === `email:${app.client_id}`} disabled={busy !== null} onStop$={() => props.onStopEmail$(app.client_id!, app.name)} />}
                  {app.sites.filter((s) => s.has_authenticated || s.trusted).map((s) => (
                    <Trust key={s.origin} site={s} named={app.sites.length > 1} onTrust$={props.onTrust$} />
                  ))}
                  <p class="m-0 text-fg-2">
                    {knowsLine(app.scopes, app.email)}
                    {app.agent_keys.length > 1 ? " It is connected more than once, such as on another of your devices." : ""}
                  </p>
                  <Acts>
                    <Button kind="danger" busy={busy === app.key} disabled={busy !== null} data-testid="disconnect-app" onClick$={() => (asking.value = { kind: "app", app })}>
                      Disconnect
                    </Button>
                  </Acts>
                </OpenRow>
              ))}
            </Rows>
          </Card>
        )
      ) : (
        <>
          <Card class="!p-3" data-testid="connections-sites">
            <Rows>
              {shownSites.map((site) => (
                <OpenRow key={site.key} name={site.name} line={siteLine(site, now, linked)} open={open.value === site.key} onFlip$={() => flip(site.key)} data-testid="connected-site">
                  {sanitizeImageUrl(site.logo) ? (
                    <img q:slot="lead" src={sanitizeImageUrl(site.logo)!} alt="" width={44} height={44} class="h-11 w-11 shrink-0 rounded-[14px] object-cover" />
                  ) : site.kind === "flowsta" ? (
                    <FlowstaMark q:slot="lead" />
                  ) : (
                    <Letter q:slot="lead" name={site.name} />
                  )}
                  {site.kind === "flowsta" && !linked && (
                    <>
                      <p class="m-0 text-fg-2">Link the account you have at flowsta.com. It has to have the same recovery phrase as this Vault.</p>
                      <Acts>
                        <Button kind="primary" busy={props.link === "linking"} data-testid="connections-link" onClick$={props.onLink$}>
                          Link it
                        </Button>
                      </Acts>
                    </>
                  )}
                  {site.email && <EmailLine busy={busy === `email:${site.client_id}`} disabled={busy !== null} onStop$={() => props.onStopEmail$(site.client_id!, site.name)} />}
                  {site.sites.map((s) => (
                    <Trust key={s.origin} site={s} named={site.sites.length > 1} onTrust$={props.onTrust$} />
                  ))}
                  {site.kind === "flowsta" && linked && site.sites.length === 0 && <p class="m-0 text-fg-2">Your Vault signs you in there when you ask it to.</p>}
                  {site.scopes && <p class="m-0 text-fg-2">{knowsLine(site.scopes, site.email)}</p>}
                  {(site.kind === "flowsta" ? linked : site.sites.some((one) => isFlowsta(one.origin))) && <p class="m-0 text-fg-2">It knows your name, username and picture.</p>}
                  {site.kind === "password" && <p class="m-0 text-fg-2">You signed in there with your password this month, so there is no connection to end.</p>}
                  {site.kind !== "email-only" && site.kind !== "password" && !(site.kind === "flowsta" && (!linked || site.sites.length === 0)) && (
                    <Acts>
                      <Button kind="danger" busy={busy === site.key} disabled={busy !== null} data-testid="disconnect-site" onClick$={() => (asking.value = { kind: "site", site })}>
                        Disconnect
                      </Button>
                    </Acts>
                  )}
                </OpenRow>
              ))}
            </Rows>
          </Card>
          {props.sitesMissing ? (
            <Alert tone="warn" title="Some websites may be missing" data-testid="connections-sites-missing">
              The rest of the list could not be read just now. It is also at flowsta.com, under Connected Sites.
            </Alert>
          ) : props.sitesComing ? (
            <p role="status" class="m-0 text-center text-fg-2" data-testid="connections-sites-coming">
              Getting the rest of your websites. They show up here by themselves.
            </p>
          ) : (
            sites.every((s) => s.sites.some((one) => isFlowsta(one.origin)) || s.kind === "flowsta") && <p class="m-0 text-center text-fg-2">Sites you sign in to with Flowsta show up here.</p>
          )}
        </>
      )}
      {asking.value && (
        <Dialog
          title={asking.value.kind === "program" ? `Remove ${asking.value.program.name}?` : `Disconnect ${asking.value.kind === "app" ? asking.value.app.name : asking.value.site.name}?`}
          data-testid="disconnect-confirm"
        >
          <p class="m-0 text-fg-2">
            {asking.value.kind === "program"
              ? "It can't use your Vault after this. What it has already read stays with it."
              : disconnectWords(asking.value.kind, asking.value.kind === "app" ? asking.value.app.email : asking.value.site.email)}
          </p>
          <Button q:slot="actions" size={50} data-testid="disconnect-cancel" onClick$={() => (asking.value = null)}>
            Cancel
          </Button>
          <Button
            q:slot="actions"
            kind="danger-filled"
            size={50}
            data-testid="disconnect-yes"
            onClick$={async () => {
              const it = asking.value;
              if (!it) return;
              asking.value = null;
              // The row stays open while it goes, so its button shows that it is.
              if (it.kind === "program") await props.onRemoveProgram$(it.program);
              else if (it.kind === "app") await props.onDisconnectApp$(it.app);
              else await props.onDisconnectSite$(it.site);
            }}
          >
            {asking.value.kind === "program" ? "Remove" : "Disconnect"}
          </Button>
        </Dialog>
      )}
    </div>
  );
});

const Icon = component$<{ path: string }>(({ path }) => (
  <span class="flex h-[38px] w-[38px] shrink-0 items-center justify-center rounded-full bg-inset text-fg-2">
    <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
      <path d={path} />
    </svg>
  </span>
));

const FlowstaMark = component$(() => (
  <span aria-hidden="true" class="flex h-11 w-11 shrink-0 items-center justify-center rounded-[14px] bg-accent text-on-accent">
    <svg width="24" height="24" viewBox="0 0 24 24" fill="currentColor">
      <circle cx="12" cy="5" r="4" />
      <circle cx="12" cy="19" r="4" />
      <circle cx="5" cy="12" r="4" />
      <circle cx="19" cy="12" r="4" />
    </svg>
  </span>
));

const EmailLine = component$<{ busy: boolean; disabled: boolean; onStop$: QRL<() => void> }>(({ busy, disabled, onStop$ }) => (
  <div class="flex min-h-11 flex-wrap items-center gap-3.5">
    <span class="flex-1">It has your email address</span>
    <Button busy={busy} disabled={disabled} data-testid="connection-stop-email" onClick$={onStop$}>
      Stop sharing
    </Button>
  </div>
));

/** Whether the Vault asks before each sign-in from this address. `named`: more than one address, so each says which. */
const Trust = component$<{ site: Site; named: boolean; onTrust$: QRL<(origin: string, trusted: boolean) => void> }>(({ site, named, onTrust$ }) => (
  <div data-testid="app-origin">
    <Switch
      label={named ? `Sign in at ${site.origin.replace(/^https?:\/\//, "")} without asking me` : "Sign in here without asking me"}
      note={site.trusted ? "Your Vault signs you in while it is unlocked" : "Your Vault asks each time"}
      on={site.trusted}
      onFlip$={(on) => onTrust$(site.origin, on)}
      data-testid="connection-trust"
    />
  </div>
));
