import { component$, useComputed$, useSignal, useVisibleTask$, $ } from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { CopyButton } from "~/components/ui/CopyButton";
import { GlassButton } from "~/components/common/GlassButton";
import { dedupeLinkedApps } from "~/lib/linked-apps";
import { sanitizeImageUrl } from "~/lib/safe-url";
import { ScopeChips } from "~/components/vault/ScopeChips";
import { Alert } from "~/components/ui/Alert";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { StateMark } from "~/components/ui/StateMark";

declare const __API_URL__: string;

interface ConnectedSite {
  origin: string;
  first_seen: number;
  last_request: number;
  request_count: number;
  last_action: string;
  has_authenticated: boolean;
  trusted: boolean;
  /** The app this origin belongs to, once a link or link-status call named it. */
  client_id?: string | null;
}

function isInternalOrigin(origin: string): boolean {
  try {
    const host = new URL(origin).hostname;
    return host === "localhost" || host === "127.0.0.1" || host === "[::1]"
      || host.endsWith("flowsta.com");
  } catch {
    return false;
  }
}

function timeAgo(unixSecs: number): string {
  const now = Math.floor(Date.now() / 1000);
  const diff = now - unixSecs;
  if (diff < 60) return "just now";
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h ago`;
  return `${Math.floor(diff / 86400)}d ago`;
}

export default component$(() => {
  // Hosting model drives the account card: device-hosted vaults ARE the
  // account (nothing to link); sync-mode vaults companion a web account.
  const deviceHosted = useSignal(false);
  // Web account link state
  const linkStatus = useSignal<"idle" | "linking" | "success" | "error">("idle");
  const linkMessage = useSignal("");
  const linkedWebKey = useSignal<string | null>(null);

  // Linked third-party apps
  const linkedApps = useSignal<
    { app_name: string; app_agent_pub_key: string; linked_at: number; client_id: string | null }[]
  >([]);
  // One row per distinct app - collapses multiple installs/agents of the same
  // app (e.g. a reinstalled ProofPoll) into a single entry. Display-only; the
  // raw per-agent list above still backs scopes + per-agent revocation.
  const dedupedApps = useComputed$(() => dedupeLinkedApps(linkedApps.value));
  // Granted scopes per app, keyed by client_id
  const appScopes = useSignal<Record<string, string[]>>({});

  // Connected sites (IPC origins). A row here is TRAFFIC, not consent -
  // only origins the user granted auto-approve to (trusted) appear in the
  // grants list; the rest live in the collapsed Bridge Activity log.
  const connectedSites = useSignal<ConnectedSite[]>([]);
  // An app's origins (its sign-in trust and its traffic) show inside the
  // app's own row; only trusted origins with no app of their own get a row.
  const appClientIds = useComputed$(() => new Set(linkedApps.value.map((a) => a.client_id).filter(Boolean) as string[]));
  const sitesOfApp = useComputed$(() => {
    const by: Record<string, ConnectedSite[]> = {};
    for (const s of connectedSites.value) {
      if (s.client_id && appClientIds.value.has(s.client_id)) (by[s.client_id] ||= []).push(s);
    }
    return by;
  });
  const trustedSites = useComputed$(() => connectedSites.value.filter((s) => s.trusted && !(s.client_id && appClientIds.value.has(s.client_id))));

  // Web sign-ins (OAuth grants) - server-authoritative, fetched with a
  // vault-grant session so this page shows the COMPLETE picture. The web
  // dashboard keeps a thin editor for these rows; app connections live
  // only here.
  const webSites = useSignal<any[]>([]);
  const webSitesState = useSignal<"loading" | "ok" | "unavailable">("loading");
  const webToken = useSignal<string | null>(null);
  const revokingWebId = useSignal("");

  // Email grants made in this Vault's dialogs (client_id → grant). Local
  // first; `synced` says whether Flowsta has the same grant on file.
  const emailGrants = useSignal<{ client_id: string; app_name: string; granted_at: number; synced: boolean }[]>([]);
  const revokingGrant = useSignal("");
  const loadEmailGrants = $(async () => {
    try {
      const map = await invoke<Record<string, { app_name: string; granted_at: number; synced: boolean }>>("get_email_grants");
      emailGrants.value = Object.entries(map)
        .map(([client_id, g]) => ({ client_id, ...g }))
        .sort((a, b) => b.granted_at - a.granted_at);
    } catch {
      /* locked */
    }
  });
  const handleRevokeEmailGrant = $(async (clientId: string) => {
    revokingGrant.value = clientId;
    try {
      await invoke("revoke_email_grant_command", { clientId });
      await loadEmailGrants();
    } catch (e) {
      console.error("Failed to stop sharing the email:", e);
    } finally {
      revokingGrant.value = "";
    }
  });
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ cleanup }) => {
    await loadEmailGrants();
    const unlisten = await listen<{ kind: string }>("activity-recorded", (e) => {
      if (e.payload?.kind === "email_shared" || e.payload?.kind === "email_unshared") loadEmailGrants();
    });
    cleanup(() => unlisten());
  });

  const loadWebSites = $(async () => {
    try {
      const grant = await invoke<{ token: string }>("vault_grant_login", {
        apiUrl: __API_URL__,
      });
      webToken.value = grant.token;
      const resp = await fetch(`${__API_URL__}/auth/sites`, {
        headers: { authorization: `Bearer ${grant.token}` },
      });
      if (!resp.ok) throw new Error(`${resp.status}`);
      const data = await resp.json();
      webSites.value = data.sites || [];
      webSitesState.value = "ok";
    } catch {
      // Offline, or a custodial-linked vault (no vault-grant) - the web
      // dashboard remains the place to manage these.
      webSitesState.value = "unavailable";
    }
  });

  const disconnectWebSite = $(async (siteId: string, appName: string) => {
    if (!webToken.value || revokingWebId.value) return;
    void appName;
    confirmingDisconnect.value = null;
    revokingWebId.value = siteId;
    try {
      const resp = await fetch(`${__API_URL__}/auth/sites/${siteId}`, {
        method: "DELETE",
        headers: { authorization: `Bearer ${webToken.value}` },
      });
      if (!resp.ok) throw new Error(`${resp.status}`);
      webSites.value = webSites.value.filter((x) => x.id !== siteId);
    } catch (e) {
      console.error("Failed to disconnect web site:", e);
    } finally {
      revokingWebId.value = "";
    }
  });

  const loading = useSignal(true);

  // Load all data on mount
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    try {
      const [identity, apps, sites, scopes] = await Promise.all([
        invoke<{
          agent_pub_key: string;
          did: string;
          installed_app_ids: string[];
          created_at: number;
          web_agent_pub_key: string | null;
          hosting_model: string | null;
        }>("get_identity"),
        invoke<{ app_name: string; app_agent_pub_key: string; linked_at: number; client_id: string | null }[]>(
          "get_linked_third_party_apps"
        ),
        invoke<ConnectedSite[]>("get_connected_sites"),
        invoke<Record<string, string[]>>("get_all_linked_app_scopes"),
      ]);

      deviceHosted.value = identity.hosting_model === "device-hosted";
      if (identity.web_agent_pub_key) {
        linkedWebKey.value = identity.web_agent_pub_key;
        linkStatus.value = "success";
      }

      linkedApps.value = apps;
      appScopes.value = scopes;
      connectedSites.value = sites.filter((s) => !isInternalOrigin(s.origin));
      loadWebSites();
    } catch {
      // Vault might be locked
    } finally {
      loading.value = false;
    }
  });

  // Poll connected sites every 5s
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    const id = setInterval(async () => {
      try {
        const sites = await invoke<ConnectedSite[]>("get_connected_sites");
        connectedSites.value = sites.filter((s) => !isInternalOrigin(s.origin));
      } catch { /* ignore */ }
    }, 5_000);
    cleanup(() => clearInterval(id));
  });

  // Listen for real-time linked app changes
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    const unlistenAdd = await listen("linked-app-added", async () => {
      // Re-fetch the full list so we get client_id and fresh scopes
      try {
        const [apps, scopes] = await Promise.all([
          invoke<{ app_name: string; app_agent_pub_key: string; linked_at: number; client_id: string | null }[]>(
            "get_linked_third_party_apps"
          ),
          invoke<Record<string, string[]>>("get_all_linked_app_scopes"),
        ]);
        linkedApps.value = apps;
        appScopes.value = scopes;
      } catch { /* ignore */ }
    });

    const unlistenRevoke = await listen<{
      app_agent_pub_key: string;
    }>("linked-app-revoked", (event) => {
      linkedApps.value = linkedApps.value.filter(
        (a) => a.app_agent_pub_key !== event.payload.app_agent_pub_key,
      );
    });

    return () => {
      unlistenAdd();
      unlistenRevoke();
    };
  });

  const handleLinkWebAccount = $(async () => {
    linkStatus.value = "linking";
    linkMessage.value = "";

    try {
      const result = await invoke<{
        success: boolean;
        web_agent_key: string | null;
        message: string;
      }>("link_web_account", { apiUrl: __API_URL__ });

      if (result.success) {
        linkStatus.value = "success";
        linkMessage.value = result.message;
        linkedWebKey.value = result.web_agent_key;
      } else {
        linkStatus.value = "error";
        linkMessage.value = result.message || "Linking failed";
      }
    } catch (err) {
      linkStatus.value = "error";
      linkMessage.value =
        typeof err === "string" ? err : err instanceof Error ? err.message : "An unexpected error occurred";
    }
  });

  // Revoke every agent linked for one app (the deduped row may cover several
  // installs/devices - revoking the app should unlink all of them).
  const handleRevokeLinkedApp = $(async (appAgentPubKeys: string[]) => {
    try {
      for (const appAgentPubKey of appAgentPubKeys) {
        await invoke("revoke_linked_third_party_app", { appAgentPubKey });
      }
      linkedApps.value = linkedApps.value.filter(
        (a) => !appAgentPubKeys.includes(a.app_agent_pub_key),
      );
    } catch (err) {
      console.error("Failed to revoke linked app:", err);
    }
  });

  // Disconnect asks once, in place: the row shows what happens and two
  // buttons, never a browser confirm(). Keyed by the app's first agent key
  // (apps) or the site id (web sign-ins).
  const confirmingDisconnect = useSignal<string | null>(null);

  const handleDisconnectApp = $(async (appAgentPubKeys: string[], clientId: string | null) => {
    confirmingDisconnect.value = null;
    await handleRevokeLinkedApp(appAgentPubKeys);
    if (!clientId) return;
    for (const site of connectedSites.value.filter((s) => s.client_id === clientId)) {
      try {
        await invoke("revoke_site", { origin: site.origin });
      } catch (e) {
        console.error("Failed to forget the app's origin:", e);
      }
    }
    connectedSites.value = connectedSites.value.filter((s) => s.client_id !== clientId);
  });

  const handleRevokeSite = $(async (origin: string) => {
    try {
      await invoke("revoke_site", { origin });
      connectedSites.value = connectedSites.value.filter(
        (s) => s.origin !== origin,
      );
    } catch (e) {
      console.error("Failed to revoke site:", e);
    }
  });

  const handleToggleTrust = $(async (origin: string, trusted: boolean) => {
    try {
      await invoke("toggle_site_trust", { origin, trusted });
      connectedSites.value = connectedSites.value.map((s) =>
        s.origin === origin ? { ...s, trusted } : s,
      );
    } catch (e) {
      console.error("Failed to toggle site trust:", e);
    }
  });

  if (loading.value) {
    return (
      <div class="flex flex-col gap-5">
        <div class="h-9 w-48 animate-pulse rounded-full bg-track" />
        {[1, 2].map((i) => (
          <Card key={i} class="animate-pulse">
            <div class="h-4 w-32 rounded-full bg-track" />
            <div class="h-4 w-full rounded-full bg-track" />
          </Card>
        ))}
      </div>
    );
  }

  const connectedCount = dedupedApps.value.length + trustedSites.value.length + webSites.value.length;

  return (
    <div class="flex flex-col gap-5">
      <div class="flex flex-col gap-1.5">
        <h1 class="text-[32px] font-extrabold leading-tight text-fg">Connections</h1>
        <p class="text-[15px] text-fg-2">
          Apps and sites that can use your identity. Disconnect anything you no
          longer use.
        </p>
      </div>

      {/* Sync-mode vaults companion a web account and need the link flow;
          for everyone else the page needs no preamble - the list IS the page. */}
      {!deviceHosted.value && (
        <Card>
          <SectionLabel>Flowsta Web Account</SectionLabel>

          {linkStatus.value === "success" && linkedWebKey.value ? (
            <Inset class="flex flex-col gap-2.5">
              <StateMark>Linked</StateMark>
              <div class="flex flex-col gap-1">
                <span class="text-xs font-bold uppercase tracking-[0.12em] text-label">Web Agent Key</span>
                <div class="flex flex-wrap items-start gap-2">
                  <code class="min-w-0 flex-1 break-all rounded-xl bg-field px-3 py-2 font-mono text-xs text-fg-2">
                    {linkedWebKey.value}
                  </code>
                  <CopyButton text={linkedWebKey.value} label="Copy" />
                </div>
              </div>
            </Inset>
          ) : linkStatus.value === "linking" ? (
            <Inset class="flex items-center gap-3">
              <div class="h-5 w-5 shrink-0 animate-spin rounded-full border-2 border-track border-t-accent" />
              <div class="flex flex-col gap-0.5">
                <p class="text-[15px] text-fg">Linking with web account...</p>
                <p class="text-[13px] text-fg-2">Signing key pair and submitting to DHT</p>
              </div>
            </Inset>
          ) : (
            <>
              {linkStatus.value === "error" && linkMessage.value && <Alert tone="bad" title={linkMessage.value} />}
              <Inset class="flex flex-wrap items-center gap-3.5">
                <div class="flex min-w-0 flex-1 basis-60 flex-col gap-0.5">
                  <p class="text-[17px] font-extrabold text-fg">Not linked yet</p>
                  <p class="text-[13px] text-fg-2">
                    Requires a Flowsta web account with the same recovery phrase
                  </p>
                </div>
                <GlassButton class="shrink-0" onClick$={handleLinkWebAccount}>
                  Link Now
                </GlassButton>
              </Inset>
            </>
          )}
        </Card>
      )}

      {/* Apps & Sites list */}
      <Card>
        <div class="flex items-baseline justify-between gap-3">
          <SectionLabel>Apps & Sites</SectionLabel>
          <span class="text-[13px] text-fg-2">{connectedCount} connected</span>
        </div>

        {linkedApps.value.length === 0 && trustedSites.value.length === 0 && webSites.value.length === 0 ? (
          <Inset class="flex flex-col items-center gap-1 py-8 text-center">
            <svg aria-hidden="true" class="mb-2 h-8 w-8 text-label" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={1.5}>
              <path stroke-linecap="round" stroke-linejoin="round" d="M13.828 10.172a4 4 0 00-5.656 0l-4 4a4 4 0 105.656 5.656l1.102-1.101m-.758-4.899a4 4 0 005.656 0l4-4a4 4 0 00-5.656-5.656l-1.1 1.1" />
            </svg>
            <p class="text-[15px] text-fg">No apps or sites connected yet.</p>
            <p class="text-[13px] text-fg-2">
              Apps using the Flowsta SDK will appear here when they connect.
            </p>
          </Inset>
        ) : (
          <>
            {/* Identity-linked apps first (one row per app, installs collapsed) */}
            {dedupedApps.value.map((app) => {
              const scopes = (app.client_id ? appScopes.value[app.client_id] : null) ?? [];
              const deviceCount = app.agent_keys.length;
              const grant = app.client_id ? emailGrants.value.find((g) => g.client_id === app.client_id) : undefined;
              const asking = confirmingDisconnect.value === app.agent_keys[0];
              return (
                // A plain element with the Inset look: it carries the app's
                // name as an attribute, which Inset does not pass on.
                <div
                  key={`app-${app.client_id ?? app.app_name}`}
                  class="flex flex-col gap-3 rounded-[18px] border border-inset-line bg-inset px-4 py-3.5"
                  data-testid="linked-app"
                  data-app-name={app.app_name}
                >
                  <div class="flex flex-wrap items-center gap-3.5">
                    <div aria-hidden="true" class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-accent text-[15px] font-extrabold text-on-accent">
                      {app.app_name.charAt(0).toUpperCase()}
                    </div>
                    <div class="flex min-w-0 flex-1 basis-60 flex-col gap-0.5">
                      <span class="text-[17px] font-extrabold text-fg [overflow-wrap:anywhere]">{app.app_name}</span>
                      <div class="flex flex-wrap items-center gap-x-1.5 text-[13px] text-fg-2">
                        <span>App</span>
                        <span aria-hidden="true">·</span>
                        <span>Linked {new Date(app.linked_at * 1000).toLocaleDateString()}</span>
                        <span aria-hidden="true">·</span>
                        {deviceCount > 1 ? (
                          <span>{deviceCount} devices</span>
                        ) : (
                          <code class="truncate font-mono text-xs">
                            {app.agent_keys[0].substring(0, 8)}...{app.agent_keys[0].substring(app.agent_keys[0].length - 6)}
                          </code>
                        )}
                      </div>
                    </div>
                    {!asking && (
                      <GlassButton
                        variant="secondary"
                        testId="disconnect-app"
                        onClick$={() => { confirmingDisconnect.value = app.agent_keys[0]; }}
                      >
                        Disconnect
                      </GlassButton>
                    )}
                  </div>
                  <ScopeChips
                    scopes={scopes}
                    emailShared={!!grant}
                    stopping={!!grant && revokingGrant.value === grant.client_id}
                    onStopSharing$={grant ? $(() => handleRevokeEmailGrant(grant.client_id)) : undefined}
                  />
                  {(app.client_id ? sitesOfApp.value[app.client_id] : undefined)?.map((site) => (
                    <div key={site.origin} class="flex flex-wrap items-center gap-x-3 gap-y-1.5 text-[13px] text-fg-2" data-testid="app-origin">
                      <span class="font-mono text-xs text-fg [overflow-wrap:anywhere]">{site.origin.replace(/^https?:\/\//, "")}</span>
                      {site.has_authenticated && (
                        <button
                          type="button"
                          class={[
                            "v-focus min-h-8 rounded-full border px-3 text-xs font-medium transition-colors hover:border-accent",
                            site.trusted ? "border-ok-line bg-ok-soft text-ok" : "border-control-line bg-transparent text-fg",
                          ].join(" ")}
                          title={site.trusted ? "Ask before each sign-in" : "Sign in without asking"}
                          onClick$={() => handleToggleTrust(site.origin, !site.trusted)}
                        >
                          {site.trusted ? "Signs you in without asking" : "Asks before each sign-in"}
                        </button>
                      )}
                      <span>{site.request_count} request{site.request_count !== 1 ? "s" : ""} · last {timeAgo(site.last_request)}</span>
                    </div>
                  ))}
                  {asking && (
                    <div class="flex flex-wrap items-center justify-end gap-2.5" data-testid="disconnect-confirm">
                      <p class="min-w-0 flex-1 basis-64 text-[15px] text-fg">
                        <span class="font-extrabold">Disconnect {app.app_name}?</span> It is signed out on every device. What is already in the app stays there.
                      </p>
                      <GlassButton variant="secondary" testId="disconnect-app-cancel" onClick$={() => { confirmingDisconnect.value = null; }}>
                        Cancel
                      </GlassButton>
                      <GlassButton
                        testId="disconnect-app-confirm"
                        onClick$={() => handleDisconnectApp(app.agent_keys, app.client_id ?? null)}
                      >
                        Disconnect
                      </GlassButton>
                    </div>
                  )}
                </div>
              );
            })}

            {/* Remembered sites - the origins the user chose to trust for
                sign-ins. Sites that merely contacted the Vault are traffic,
                listed in the collapsed card at the bottom. */}
            {trustedSites.value.map((site) => (
              <Inset key={`site-${site.origin}`} class="flex flex-wrap items-center gap-3.5">
                <div aria-hidden="true" class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-accent text-[15px] font-extrabold text-on-accent">
                  {(() => {
                    try {
                      return new URL(site.origin).hostname.charAt(0).toUpperCase();
                    } catch {
                      return "?";
                    }
                  })()}
                </div>
                <div class="flex min-w-0 flex-1 basis-60 flex-col gap-0.5">
                  <span class="text-[17px] font-extrabold text-fg [overflow-wrap:anywhere]">{site.origin}</span>
                  <div class="flex flex-wrap items-center gap-x-1.5 text-[13px] text-fg-2">
                    <span>{site.request_count} request{site.request_count !== 1 ? "s" : ""}</span>
                    <span aria-hidden="true">·</span>
                    <span>Last: {timeAgo(site.last_request)}</span>
                    <span aria-hidden="true">·</span>
                    <span>{site.last_action}</span>
                  </div>
                </div>
                {site.trusted && <StateMark>Trusted</StateMark>}
                {site.has_authenticated && (
                  <button
                    type="button"
                    title={site.trusted ? "Revoke auto-approve" : "Auto-approve authentication"}
                    aria-label={site.trusted ? "Revoke auto-approve" : "Auto-approve authentication"}
                    aria-pressed={site.trusted}
                    class={[
                      "v-focus flex h-11 w-11 shrink-0 items-center justify-center rounded-full border transition-colors hover:border-accent",
                      site.trusted ? "border-ok-line bg-ok-soft text-ok" : "border-control-line bg-transparent text-fg-2",
                    ].join(" ")}
                    onClick$={() => handleToggleTrust(site.origin, !site.trusted)}
                  >
                    <svg aria-hidden="true" class="h-5 w-5" fill={site.trusted ? "currentColor" : "none"} viewBox="0 0 24 24" stroke="currentColor" stroke-width={site.trusted ? 0 : 2}>
                      <path stroke-linecap="round" stroke-linejoin="round" d="M9 12l2 2 4-4m5.618-4.016A11.955 11.955 0 0112 2.944a11.955 11.955 0 01-8.618 3.04A12.02 12.02 0 003 9c0 5.591 3.824 10.29 9 11.622 5.176-1.332 9-6.03 9-11.622 0-1.042-.133-2.052-.382-3.016z" />
                    </svg>
                  </button>
                )}
                <GlassButton variant="secondary" onClick$={() => handleRevokeSite(site.origin)}>
                  Disconnect
                </GlassButton>
              </Inset>
            ))}

            {/* Web sign-ins (OAuth grants) - server-authoritative */}
            {webSites.value.map((site: any) => {
              const grant = site.clientId ? emailGrants.value.find((g) => g.client_id === site.clientId) : undefined;
              const asking = confirmingDisconnect.value === site.id;
              return (
                <Inset key={`web-${site.id}`} class="flex flex-col gap-3">
                  <div class="flex flex-wrap items-center gap-3.5">
                    {sanitizeImageUrl(site.logoUrl) ? (
                      <img src={sanitizeImageUrl(site.logoUrl)!} alt="" width={44} height={44} class="h-11 w-11 shrink-0 rounded-full object-cover" />
                    ) : (
                      <div aria-hidden="true" class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-accent text-[15px] font-extrabold text-on-accent">
                        {(site.appName || site.clientId || "?").charAt(0).toUpperCase()}
                      </div>
                    )}
                    <div class="flex min-w-0 flex-1 basis-60 flex-col gap-0.5">
                      <span class="text-[17px] font-extrabold text-fg [overflow-wrap:anywhere]">
                        {site.appName || site.clientId || "Web sign-in"}
                      </span>
                      <div class="flex flex-wrap items-center gap-x-1.5 text-[13px] text-fg-2">
                        <span>Web</span>
                        {site.firstConnectedAt && (
                          <>
                            <span aria-hidden="true">·</span>
                            <span>Connected {new Date(site.firstConnectedAt).toLocaleDateString()}</span>
                          </>
                        )}
                      </div>
                    </div>
                    {!asking && (
                      <GlassButton
                        variant="secondary"
                        disabled={revokingWebId.value === site.id}
                        onClick$={() => { confirmingDisconnect.value = site.id; }}
                      >
                        {revokingWebId.value === site.id ? "…" : "Disconnect"}
                      </GlassButton>
                    )}
                  </div>
                  <ScopeChips
                    scopes={Array.isArray(site.permissions) ? site.permissions : []}
                    emailShared={!!grant}
                    stopping={!!grant && revokingGrant.value === grant.client_id}
                    onStopSharing$={grant ? $(() => handleRevokeEmailGrant(grant.client_id)) : undefined}
                  />
                  {asking && (
                    <div class="flex flex-wrap items-center justify-end gap-2.5" data-testid="disconnect-confirm">
                      <p class="min-w-0 flex-1 basis-64 text-[15px] text-fg">
                        <span class="font-extrabold">Disconnect {site.appName || "this site"}?</span> It signs you out there. What it already has stays with it.
                      </p>
                      <GlassButton variant="secondary" onClick$={() => { confirmingDisconnect.value = null; }}>
                        Cancel
                      </GlassButton>
                      <GlassButton
                        disabled={revokingWebId.value === site.id}
                        onClick$={() => disconnectWebSite(site.id, site.appName || "this site")}
                      >
                        {revokingWebId.value === site.id ? "…" : "Disconnect"}
                      </GlassButton>
                    </div>
                  )}
                </Inset>
              );
            })}
          </>
        )}

        {webSitesState.value === "unavailable" && (
          <p class="text-[13px] text-fg-2">
            Web sign-ins couldn't be loaded right now - manage them anytime at
            flowsta.com under Connected Sites.
          </p>
        )}
      </Card>

      {/* Email grants whose app has no row above (asked through the Vault,
          never linked or signed in on the web) */}
      {(() => {
        const listed = new Set<string>([
          ...dedupedApps.value.map((a) => a.client_id).filter(Boolean) as string[],
          ...webSites.value.map((w: any) => w.clientId).filter(Boolean),
        ]);
        const orphans = emailGrants.value.filter((g) => !listed.has(g.client_id));
        if (orphans.length === 0) return null;
        return (
          <Card>
            <div class="flex flex-col gap-1">
              <SectionLabel>Also shared your email with</SectionLabel>
              <p class="text-[13px] text-fg-2">Apps that asked through the Vault but are not connected here.</p>
            </div>
            {orphans.map((g) => (
              <Inset key={`grant-${g.client_id}`} class="flex flex-wrap items-center gap-3.5">
                <div class="flex min-w-0 flex-1 basis-60 flex-col gap-0.5">
                  <span class="text-[17px] font-extrabold text-fg [overflow-wrap:anywhere]">{g.app_name}</span>
                  <span class="text-[13px] text-fg-2">Since {new Date(g.granted_at * 1000).toLocaleDateString()}</span>
                </div>
                <GlassButton variant="secondary" disabled={revokingGrant.value === g.client_id} onClick$={() => handleRevokeEmailGrant(g.client_id)}>
                  {revokingGrant.value === g.client_id ? "Stopping…" : "Stop sharing"}
                </GlassButton>
              </Inset>
            ))}
          </Card>
        );
      })()}
    </div>
  );
});

export const head: DocumentHead = {
  title: "Connections - Flowsta Vault",
};
