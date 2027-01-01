import {
  $,
  component$,
  useSignal,
  useTask$,
  useVisibleTask$,
  type QRL,
} from "@builder.io/qwik";
import { StillWorking } from "~/components/ui/StillWorking";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Inset } from "~/components/ui/Card";
import { StateMark } from "~/components/ui/StateMark";
import { type KnownPerson } from "~/lib/agreements";
import {
  appBy,
  listed,
  nameOf,
  thoseWith,
  withWho,
  type AppPreview,
  type AppsOffered,
  type AppSetup,
} from "~/lib/teams";
import { roleTitle } from "~/lib/team-words";
import { ChangedLines } from "./ChangeTeam";
import { Pick } from "./Pick";

/**
 * Add an app to a team: what the app says it lets people do there, each
 * line filled in with who the app suggests, and, before anything is
 * signed, what the agreement would say. Signing proposes a new version of
 * the agreement: it holds once everyone the agreement asks has signed.
 */
export const AddApp = component$<{
  team: string;
  me: string;
  known: KnownPerson[];
  /** The rules have the team's data come off a device when someone leaves or the team ends. */
  takesOff?: boolean;
  onDone$: QRL<(signed: boolean, inForce: boolean) => void>;
}>(({ team, me, known, takesOff = false, onDone$ }) => {
  const offered = useSignal<AppsOffered | null | undefined>(undefined);
  const app = useSignal<AppSetup | null>(null);
  const changed = useSignal<AppPreview | null>(null);
  const problem = useSignal<string | null>(null);
  const failed = useSignal<string | null>(null);
  const busy = useSignal(false);
  const asked = useSignal(0);

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    try {
      const list = await invoke<AppsOffered>("team_apps_offered", { team });
      offered.value = list;
      if (list.apps.length === 1) app.value = list.apps[0].setup;
    } catch (e) {
      offered.value = null;
      failed.value = String(e);
    }
  });

  // What adding it would change, in the agreement's own sentences.
  useTask$(async ({ track }) => {
    const picked = track(() => app.value);
    const mine = ++asked.value;
    [changed.value, problem.value] = [null, null];
    if (!picked) return;
    try {
      const next = await invoke<AppPreview>("team_app_preview", {
        team,
        app: picked,
      });
      if (mine !== asked.value) return;
      changed.value = next;
    } catch (e) {
      if (mine !== asked.value) return;
      const why = String(e);
      problem.value =
        why === "Nothing is changed yet."
          ? "The agreement already says this."
          : why;
    }
  });

  const sign = $(async () => {
    if (busy.value || !app.value || !changed.value) return;
    busy.value = true;
    failed.value = null;
    try {
      const inForce = await invoke<boolean>("team_app_add", {
        team,
        app: app.value,
        seen: changed.value.seen,
      });
      busy.value = false;
      await onDone$(true, inForce);
      return;
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });

  const list = offered.value;
  if (list === undefined) return <span class="text-sm text-fg-2">…</span>;
  const close = (
    <Button
      kind="secondary"
      disabled={busy.value}
      data-testid="team-app-cancel"
      onClick$={() => onDone$(false, false)}
    >
      {list && list.apps.length > 0 ? "Cancel" : "Close"}
    </Button>
  );
  if (!list || list.apps.length === 0) {
    return (
      <div class="flex flex-col gap-3" data-testid="team-app-none">
        <span class="text-sm text-fg">
          {failed.value ??
            "None of the apps connected to this Vault has anything for teams yet."}
        </span>
        <div class="flex justify-end">{close}</div>
      </div>
    );
  }
  const picked = app.value;
  const offer = list.apps.find((one) => one.setup.app === picked?.app);
  // Held by some role of its own now: that can stay so.
  const asItIs = (power: string) => offer?.setup.powers.some((one) => one.power === power && one.who === "as_it_is");
  return (
    <div class="flex flex-col gap-3" data-testid="team-app">
      <StillWorking when={busy.value} />
      {failed.value && (
        <Alert tone="warn" title="Not yet" data-testid="team-app-failed">
          {failed.value}
        </Alert>
      )}
      {list.apps.length > 1 && (
        <Pick
          label="Which app"
          value={picked?.app ?? ""}
          testid="team-app-which"
          choices={[
            ...(picked ? [] : ([["", "Choose an app"]] as [string, string][])),
            ...list.apps.map(
              (one) => [one.setup.app, one.name] as [string, string],
            ),
          ]}
          onPick$={(id) =>
            (app.value =
              list.apps.find((one) => one.setup.app === id)?.setup ?? null)
          }
        />
      )}
      {picked && offer && (
        <>
          <span class="text-[13px] text-fg-2" data-testid="team-app-by">
            {appBy(offer)}
          </span>
          {takesOff && offer.removes === false && (
            <StateMark mark="warn" class="!whitespace-normal !font-medium" data-testid="team-app-cannot-remove">
              {`${offer.name} can’t take data off devices. What someone has of this team in it stays there when they leave, whatever your rules say.`}
            </StateMark>
          )}
          <div class="flex flex-col gap-2.5">
            {picked.powers.map((one) =>
              list.everyone_runs ? (
                <span key={one.power} class="text-sm text-fg">
                  {one.says}
                </span>
              ) : (
                <Pick
                  key={one.power}
                  label={one.says}
                  value={one.who}
                  testid="team-app-who"
                  choices={[
                    ["run", thoseWith(list.run ?? [])],
                    ["everyone", "Everyone in the team"],
                    ...(asItIs(one.power) ? ([["as_it_is", `${listed((list.held?.[one.power] ?? []).map(roleTitle)) || "The same roles"}, as now`]] as [string, string][]) : []),
                  ]}
                  onPick$={(who) =>
                    (app.value = withWho(picked, one.power, who))
                  }
                />
              ),
            )}
          </div>
        </>
      )}
      {problem.value && (
        <span class="text-[13px] text-fg-2" data-testid="team-app-problem">
          {problem.value}
        </span>
      )}
      {changed.value && (
        <Inset data-testid="team-app-preview">
          <ChangedLines
            changed={changed.value}
            tense="would"
            takesOver={
              changed.value.takes_over
                ? nameOf(changed.value.takes_over, me, known)
                : null
            }
          />
        </Inset>
      )}
      <div class="flex flex-wrap justify-end gap-2.5">
        {close}
        <Button
          kind="primary"
          disabled={busy.value || !changed.value || changed.value.unreadable}
          data-testid="team-app-sign"
          onClick$={sign}
        >
          {busy.value ? "Signing…" : "Sign the change"}
        </Button>
      </div>
    </div>
  );
});
