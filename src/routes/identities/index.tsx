import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { useNavigate, type DocumentHead } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open as openLink } from "@tauri-apps/plugin-shell";
import { blockedName, Connections, type Link } from "~/components/connections/Connections";
import { NEW_AGREEMENT, OPEN_AGREEMENT, type AgreementRow, type KnownPerson } from "~/lib/agreements";
import { appRows, peopleShared, siteRows, type AppRow, type EmailGrant, type Site, type SiteRow, type WebSite } from "~/lib/connections";
import { dedupeLinkedApps, type RawLinkedApp } from "~/lib/linked-apps";
import { OPEN_TEAM, type Team } from "~/lib/teams";

declare const __API_URL__: string;
declare const __WEB_URL__: string;

/**
 * Connections: who this person deals with, and what may use their identity.
 * The page reads the lists and does what is pressed; what is shown is in
 * ~/components/connections and the rules behind it in ~/lib/connections.
 */
export default component$(() => {
  const nav = useNavigate();
  const loading = useSignal(true);
  const now = useSignal(0);
  const rows = useSignal<AgreementRow[]>([]);
  const teams = useSignal<Team[]>([]);
  const known = useSignal<KnownPerson[]>([]);
  const blocked = useSignal<string[]>([]);
  const linkedApps = useSignal<RawLinkedApp[]>([]);
  const scopes = useSignal<Record<string, string[]>>({});
  // Every address that asked this Vault something: traffic, not consent.
  // The rules decide which of them are shown.
  const sites = useSignal<Site[]>([]);
  // Sign-ins to websites, as Flowsta has them on file.
  const web = useSignal<WebSite[]>([]);
  const webMissing = useSignal(false);
  const token = useSignal<string | null>(null);
  const grants = useSignal<EmailGrant[]>([]);
  const link = useSignal<Link>("none");
  const busy = useSignal<string | null>(null);
  const said = useSignal<{ tone: "ok" | "bad" | "warn"; title: string } | null>(null);

  const loadPeople = $(async () => {
    const [list, inTeams, names, not] = await Promise.all([
      invoke<AgreementRow[]>("agreements_list").catch(() => null),
      invoke<Team[]>("teams_list").catch(() => null),
      invoke<KnownPerson[]>("people_known").catch(() => null),
      invoke<{ did: string }[]>("blocked_identities").catch(() => null),
    ]);
    // What cannot be read just now stays as it was.
    if (list) rows.value = list;
    if (inTeams) teams.value = inTeams;
    if (names) known.value = names;
    if (not) blocked.value = not.map((one) => one.did);
    now.value = Date.now();
  });
  const loadApps = $(async () => {
    const [apps, allowed] = await Promise.all([
      invoke<RawLinkedApp[]>("get_linked_third_party_apps").catch(() => null),
      invoke<Record<string, string[]>>("get_all_linked_app_scopes").catch(() => null),
    ]);
    if (apps) linkedApps.value = apps;
    if (allowed) scopes.value = allowed;
  });
  const loadSites = $(async () => {
    const list = await invoke<Site[]>("get_connected_sites").catch(() => null);
    if (list) sites.value = list;
  });
  const loadGrants = $(async () => {
    const map = await invoke<Record<string, { app_name: string; granted_at: number }>>("get_email_grants").catch(() => null);
    if (map) grants.value = Object.entries(map).map(([client_id, g]) => ({ client_id, ...g })).sort((a, b) => b.granted_at - a.granted_at);
  });
  const loadWeb = $(async () => {
    try {
      token.value = (await invoke<{ token: string }>("vault_grant_login", { apiUrl: __API_URL__ })).token;
      const answer = await fetch(`${__API_URL__}/auth/sites`, { headers: { authorization: `Bearer ${token.value}` } });
      if (!answer.ok) throw new Error(`${answer.status}`);
      web.value = (await answer.json()).sites || [];
      webMissing.value = false;
    } catch {
      // Offline, or an account this Vault cannot sign in to by itself.
      webMissing.value = true;
    }
  });

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ cleanup }) => {
    const stop: (() => void)[] = [];
    let gone = false;
    cleanup(() => {
      gone = true;
      stop.forEach((end) => end());
    });
    const on = async (event: string, run: () => unknown) => {
      const end = await listen(event, run);
      if (gone) end();
      else stop.push(end);
    };
    now.value = Date.now();
    const identity = await invoke<{ web_agent_pub_key: string | null; hosting_model: string | null }>("get_identity").catch(() => null);
    if (identity) link.value = identity.hosting_model === "device-hosted" ? "none" : identity.web_agent_pub_key ? "linked" : "not-linked";
    await Promise.all([loadPeople(), loadApps(), loadSites(), loadGrants()]);
    loading.value = false;
    void loadWeb();
    await on("agreements-changed", loadPeople);
    await on("linked-app-added", loadApps);
    await on("linked-app-revoked", loadApps);
    await on("activity-recorded", loadGrants);
    const again = setInterval(loadSites, 5000);
    if (gone) clearInterval(again);
    else stop.push(() => clearInterval(again));
  });

  /** One thing at a time; what went wrong is said in place of what was done. */
  const act = $(async (key: string, done: string, failed: string, run: () => Promise<void>) => {
    if (busy.value) return;
    busy.value = key;
    said.value = null;
    try {
      await run();
      said.value = { tone: "ok", title: done };
    } catch (e) {
      console.error(failed, e);
      said.value = { tone: "bad", title: failed };
    } finally {
      busy.value = null;
    }
  });
  /** Whoever is disconnected no longer gets the email address either. */
  const stopEmail = $(async (client_id: string | null) => {
    if (!client_id || !grants.value.some((g) => g.client_id === client_id)) return;
    await invoke("revoke_email_grant_command", { clientId: client_id });
    await loadGrants();
  });
  const forget = $(async (of: Site[]) => {
    for (const site of of) await invoke("revoke_site", { origin: site.origin });
    await loadSites();
  });

  const people = peopleShared(rows.value, teams.value, known.value, blocked.value);
  const apps = appRows(dedupeLinkedApps(linkedApps.value), scopes.value, sites.value, grants.value);

  return (
    <Connections
      people={people}
      blocked={blocked.value.map((did) => ({ did, name: blockedName(did, known.value.find((k) => k.did === did)?.username) }))}
      apps={apps}
      sites={siteRows(web.value, sites.value, apps, grants.value)}
      now={now.value}
      loading={loading.value}
      sitesMissing={webMissing.value}
      link={link.value}
      said={said.value}
      busy={busy.value}
      onPart$={() => {
        said.value = null;
      }}
      onAgreement$={async (key) => {
        try { sessionStorage.setItem(OPEN_AGREEMENT, key); } catch { /* no storage: the list opens */ }
        await nav("/agreements/");
      }}
      onTeam$={async (team) => {
        try { sessionStorage.setItem(OPEN_TEAM, team); } catch { /* no storage: the list opens */ }
        await nav("/teams/");
      }}
      onNewAgreement$={async (did) => {
        try { sessionStorage.setItem(NEW_AGREEMENT, did ?? "1"); } catch { /* no storage: the list opens */ }
        await nav("/agreements/");
      }}
      onProfile$={(username) => openLink(`${__WEB_URL__}/${username}`)}
      onUnblock$={(did) =>
        act(did, "Unblocked. What they send reaches you again.", "They could not be unblocked. Try again in a moment.", $(async () => {
          await invoke("unblock_identity", { did });
          await loadPeople();
        }))
      }
      onLink$={async () => {
        link.value = "linking";
        said.value = null;
        try {
          const answer = await invoke<{ success: boolean; message: string }>("link_web_account", { apiUrl: __API_URL__ });
          link.value = answer.success ? "linked" : "not-linked";
          said.value = answer.success ? { tone: "ok", title: "Your flowsta.com account is linked." } : { tone: "bad", title: answer.message || "It could not be linked." };
          if (answer.success) void loadWeb();
        } catch (e) {
          link.value = "not-linked";
          said.value = { tone: "bad", title: typeof e === "string" ? e : "It could not be linked. Try again in a moment." };
        }
      }}
      onTrust$={async (origin, trusted) => {
        try {
          await invoke("toggle_site_trust", { origin, trusted });
          sites.value = sites.value.map((s) => (s.origin === origin ? { ...s, trusted } : s));
        } catch (e) {
          console.error("Failed to change how a site signs in:", e);
          said.value = { tone: "bad", title: "That could not be changed. Try again in a moment." };
        }
      }}
      onStopEmail$={(client_id, name) =>
        act(`email:${client_id}`, `${name} no longer gets your email address. The copy it already has stays with it.`, `Your Vault could not stop sharing your email with ${name}. Try again in a moment.`, $(() => stopEmail(client_id)))
      }
      onDisconnectApp$={(app: AppRow) =>
        act(app.key, `${app.name} is disconnected.`, `${app.name} could not be disconnected. Try again in a moment.`, $(async () => {
          // Every device or reinstall it was connected from goes with it.
          for (const appAgentPubKey of app.agent_keys) await invoke("revoke_linked_third_party_app", { appAgentPubKey });
          await stopEmail(app.client_id);
          await forget(app.sites);
          await loadApps();
        }))
      }
      onDisconnectSite$={(site: SiteRow) =>
        act(site.key, `${site.name} is disconnected.`, `${site.name} could not be disconnected. Try again in a moment.`, $(async () => {
          if (site.web_id) {
            const answer = await fetch(`${__API_URL__}/auth/sites/${site.web_id}`, { method: "DELETE", headers: { authorization: `Bearer ${token.value}` } });
            if (!answer.ok) throw new Error(`${answer.status}`);
            web.value = web.value.filter((one) => one.id !== site.web_id);
          }
          await stopEmail(site.client_id);
          await forget(site.sites);
        }))
      }
    />
  );
});

export const head: DocumentHead = {
  title: "Connections - Flowsta Vault",
};
