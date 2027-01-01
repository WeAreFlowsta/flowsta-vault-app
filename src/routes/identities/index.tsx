import { $, component$, useSignal, useVisibleTask$ } from "@builder.io/qwik";
import { useNavigate, type DocumentHead } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open as openLink } from "@tauri-apps/plugin-shell";
import { Connections, type Link } from "~/components/connections/Connections";
import { FAILURES_BEFORE_TOLD, NEW_AGREEMENT, OPEN_AGREEMENT, type AgreementRow, type KnownPerson } from "~/lib/agreements";
import { appRows, asked, isFlowsta, nameFor, OPEN_CONNECTION, peopleShared, programRows, siteRows, SaidError, type AppRow, type EmailGrant, type Names, type ProgramRow, type Site, type SiteRow, type WebSite } from "~/lib/connections";
import { dedupeLinkedApps, type RawLinkedApp } from "~/lib/linked-apps";
import { OPEN_TEAM, type Team } from "~/lib/teams";

declare const __API_URL__: string;
declare const __WEB_URL__: string;

/** An answer from Flowsta that has not come by then is not coming. */
const ANSWER_MS = 20_000;

/**
 * Connections: who this person deals with, and what may use their identity.
 * The page reads the lists and does what is pressed; what is shown is in
 * ~/components/connections and the rules behind it in ~/lib/connections.
 */
export default component$(() => {
  const nav = useNavigate();
  const loading = useSignal(true);
  const linksLoading = useSignal(true);
  // How many reads of the people in a row have failed. While it is not zero
  // they are read again every few seconds: the Vault restarts its own
  // Holochain now and then and is back within half a minute.
  const failures = useSignal(0);
  const peopleFailed = useSignal(false);
  const names = useSignal<Names>({});
  // The row another page asked for, once the lists it is in are here.
  const wanted = useSignal<{ part: number; row: string | null } | null>(null);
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
  const webRead = useSignal(false);
  const webMissing = useSignal(false);
  const grants = useSignal<EmailGrant[]>([]);
  const link = useSignal<Link>("none");
  const busy = useSignal<string | null>(null);
  const said = useSignal<{ tone: "ok" | "bad" | "warn"; title: string } | null>(null);

  const loadPeople = $(async () => {
    try {
      // All four or none: without the list of who is blocked, someone
      // blocked would be shown among the rest.
      const [list, inTeams, dealt, not] = await Promise.all([
        invoke<AgreementRow[]>("agreements_list"),
        invoke<Team[]>("teams_list"),
        invoke<KnownPerson[]>("people_known"),
        invoke<{ did: string }[]>("blocked_identities"),
      ]);
      names.value = await invoke<Names>("people_names").catch(() => names.value);
      [rows.value, teams.value, known.value, blocked.value] = [list, inTeams, dealt, not.map((one) => one.did)];
      failures.value = 0;
      peopleFailed.value = false;
      loading.value = false;
    } catch (e) {
      failures.value += 1;
      console.error("The people could not be read:", e);
      // What was read before stays on the page; a first read is told once it has failed for a while.
      if (loading.value || peopleFailed.value) peopleFailed.value = failures.value >= FAILURES_BEFORE_TOLD;
    }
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
      const { token } = await invoke<{ token: string }>("vault_grant_login", { apiUrl: __API_URL__ });
      const answer = await fetch(`${__API_URL__}/auth/sites`, { headers: { authorization: `Bearer ${token}` }, signal: AbortSignal.timeout(ANSWER_MS) });
      if (!answer.ok) throw new Error(`${answer.status}`);
      web.value = (await answer.json()).sites || [];
      webMissing.value = false;
      webRead.value = true;
      return true;
    } catch {
      // Offline, or an account this Vault cannot sign in to by itself.
      webMissing.value = true;
      return false;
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
    if (!identity) console.error("The identity could not be read for its flowsta.com account");
    else link.value = identity.hosting_model === "device-hosted" ? "none" : identity.web_agent_pub_key ? "linked" : "not-linked";
    void loadPeople();
    await Promise.all([loadApps(), loadSites(), loadGrants()]);
    linksLoading.value = false;
    const word = sessionStorage.getItem(OPEN_CONNECTION);
    if (word) {
      sessionStorage.removeItem(OPEN_CONNECTION);
      const look = () => {
        const theirs = appRows(dedupeLinkedApps(linkedApps.value), scopes.value, sites.value, grants.value);
        return asked(word, theirs, siteRows(web.value, sites.value, theirs, grants.value));
      };
      wanted.value = look();
      // A website may be only in the list Flowsta keeps.
      if (!wanted.value.row)
        void loadWeb().then(() => {
          const found = look();
          if (found.row) wanted.value = found;
        });
      else void loadWeb();
    } else void loadWeb();
    await on("agreements-changed", loadPeople);
    // Another device connected or disconnected something.
    await on("connections-changed", async () => {
      await Promise.all([loadApps(), loadSites(), loadGrants()]);
    });
    await on("linked-app-added", loadApps);
    await on("linked-app-revoked", loadApps);
    await on("activity-recorded", loadGrants);
    let round = 0;
    const again = setInterval(() => {
      void loadSites();
      if (failures.value > 0) void loadPeople();
      // The list Flowsta keeps is asked for again each minute while it is missing.
      if (++round % 12 === 0 && webMissing.value) void loadWeb();
    }, 5000);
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
      said.value = { tone: "bad", title: e instanceof SaidError ? e.message : failed };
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

  const people = peopleShared(rows.value, teams.value, known.value, blocked.value, names.value);
  const apps = appRows(dedupeLinkedApps(linkedApps.value), scopes.value, sites.value, grants.value);

  return (
    <Connections
      people={people}
      blocked={blocked.value.map((did) => ({ did, name: nameFor(did, known.value.find((k) => k.did === did)?.username ?? names.value[did]?.[0], names.value[did]?.[1]) }))}
      apps={apps}
      programs={programRows(linkedApps.value)}
      sites={siteRows(web.value, sites.value, apps, grants.value)}
      now={now.value}
      loading={loading.value}
      linksLoading={linksLoading.value}
      peopleFailed={peopleFailed.value}
      sitesMissing={webMissing.value}
      sitesComing={!webRead.value && !webMissing.value}
      link={link.value}
      said={said.value}
      asked={wanted.value}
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
      onProfile$={async (username) => {
        try {
          await openLink(`${__WEB_URL__}/${username}`);
        } catch (e) {
          console.error("The browser could not be opened:", e);
          said.value = { tone: "bad", title: `Your browser could not be opened. The profile is at ${__WEB_URL__.replace(/^https?:\/\//, "")}/${username}` };
        }
      }}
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
          console.error("The flowsta.com account could not be linked:", e);
          said.value = { tone: "bad", title: "Your flowsta.com account could not be linked. Check that it has the same recovery phrase as this Vault, and try again." };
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
          try {
            for (const appAgentPubKey of app.agent_keys) await invoke("revoke_linked_third_party_app", { appAgentPubKey });
            await stopEmail(app.client_id);
            await forget(app.sites);
          } finally {
            // Whatever was done is what the list shows.
            await loadApps();
          }
        }))
      }
      onPauseProgram$={(program: ProgramRow, paused: boolean) =>
        act(program.key, paused ? `${program.name} is paused.` : `${program.name} can ask you for things again.`, "That could not be changed. Try again in a moment.", $(async () => {
          try {
            await invoke("pause_program", { key: program.key, paused });
          } finally {
            await loadApps();
          }
        }))
      }
      onRemoveProgram$={(program: ProgramRow) =>
        act(program.key, `${program.name} is removed.`, `${program.name} could not be removed. Try again in a moment.`, $(async () => {
          try {
            await invoke("revoke_linked_third_party_app", { appAgentPubKey: program.key });
          } finally {
            await loadApps();
          }
        }))
      }
      onDisconnectSite$={(site: SiteRow) =>
        act(site.key, `${site.name} is disconnected.`, `${site.name} could not be disconnected. Try again in a moment.`, $(async () => {
          let id = site.web_id;
          const theirs = !site.sites.some((one) => isFlowsta(one.origin));
          if (!id && theirs && !webRead.value) {
            // Flowsta may have a sign-in there on file. Without its list,
            // forgetting the address here would leave that one going.
            if (!(await loadWeb())) throw new SaidError(`Flowsta could not be reached, so ${site.name} is still connected. Try again when you are online.`);
            id = web.value.find((one) => !!one.clientId && one.clientId === site.client_id)?.id ?? null;
          }
          if (id) {
            const { token } = await invoke<{ token: string }>("vault_grant_login", { apiUrl: __API_URL__ });
            const answer = await fetch(`${__API_URL__}/auth/sites/${id}`, { method: "DELETE", headers: { authorization: `Bearer ${token}` }, signal: AbortSignal.timeout(ANSWER_MS) });
            // Not found: it was ended elsewhere, and only this list still had it.
            if (!answer.ok && answer.status !== 404) throw new Error(`${answer.status}`);
            web.value = web.value.filter((one) => one.id !== id);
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
