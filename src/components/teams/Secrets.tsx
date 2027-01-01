import {
  $,
  component$,
  useSignal,
  useTask$,
  useVisibleTask$,
  type QRL,
} from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { Row, RowNote, RowTitle } from "~/components/ui/Row";
import { Dialog } from "~/components/ui/Dialog";
import { Field } from "~/components/ui/Field";
import { StillWorking } from "~/components/ui/StillWorking";
import { ChangedLines } from "~/components/teams/ChangeTeam";
import { Pick } from "~/components/teams/Pick";
import { type KnownPerson } from "~/lib/agreements";
import {
  nameOf,
  secretLine,
  secretName,
  secretNoLonger,
  secretUseLine,
  standingLine,
  thoseWith,
  type AppPreview,
  type SecretStanding,
  type SecretUse,
  type TeamSecret,
} from "~/lib/teams";

/**
 * A team's secrets: values a program is run with and nobody reads. The
 * agreement names each one and says who can use it; those who run the
 * team set its value. Nothing shows while there is none and this person
 * cannot name one.
 */
export const TeamSecrets = component$<{
  team: string;
  me: string;
  known: KnownPerson[];
  canName: boolean;
  onChanged$: QRL<(title: string, line: string) => void>;
}>(({ team, me, known, canName, onChanged$ }) => {
  const secrets = useSignal<TeamSecret[]>([]);
  const standing = useSignal<SecretStanding[]>([]);
  const uses = useSignal<SecretUse[] | null>(null);
  const setting = useSignal<string | null>(null);
  const typed = useSignal("");
  /** Another secret has the value given: what the Vault says of it, and the file it came from, if one did. */
  const same = useSignal<{ says: string; file?: string } | null>(null);
  const naming = useSignal(false);
  const newName = useSignal("");
  const newWho = useSignal("run");
  const run = useSignal<string[]>([]);
  const change = useSignal<AppPreview | null>(null);
  const problem = useSignal<string | null>(null);
  const busy = useSignal(false);
  const failed = useSignal<string | null>(null);

  const load = $(async () => {
    if (import.meta.env.DEV && location.pathname.startsWith("/style/")) {
      const sample = await import("~/lib/team-sample");
      secrets.value = sample.SAMPLE_SECRETS;
      standing.value = sample.SAMPLE_STANDING;
      return;
    }
    secrets.value = await invoke<TeamSecret[]>("team_secrets_list", {
      team,
    }).catch(() => []);
    standing.value = await invoke<SecretStanding[]>("team_secret_standing", {
      team,
    }).catch(() => []);
  });
  const stop = $(async (id: string) => {
    await invoke("team_secret_standing_stop", { id }).catch(() => {});
    await load();
  });

  const act = $(async (what: () => Promise<void>) => {
    if (busy.value) return;
    busy.value = true;
    failed.value = null;
    try {
      await what();
      void invoke("agreements_deliver_now").catch(() => {});
      await load();
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });

  // What naming it would change, before anything is signed.
  useTask$(({ track, cleanup }) => {
    const [open, typedName, who] = track(() => [naming.value, newName.value, newWho.value] as const);
    [change.value, problem.value] = [null, null];
    const name = secretName(typedName);
    if (!open || !name) return;
    let gone = false;
    const wait = setTimeout(async () => {
      try {
        const next = await invoke<AppPreview>("team_secret_preview", { team, name, who });
        if (!gone) change.value = next;
      } catch (e) {
        if (gone) return;
        const why = String(e);
        problem.value = why === "Nothing is changed yet." ? "The agreement already says this." : why;
      }
    }, 300);
    cleanup(() => {
      gone = true;
      clearTimeout(wait);
    });
  });
  const openNaming = $(async () => {
    naming.value = true;
    run.value = await invoke<string[]>("team_who_runs", { team }).catch(() => []);
  });

  // Kept, unless another secret has this value: that is said first.
  const keep = $(async (name: string, file?: string) => {
    const given = file ? { file } : { value: typed.value };
    const says = await invoke<string | null>("team_secret_set", { team, name, ...given, anyway: same.value !== null });
    same.value = says ? { says, file } : null;
    if (says) return;
    typed.value = "";
    setting.value = null;
  });
  const save = $((name: string) =>
    act(async () => {
      const file = same.value?.file;
      if (!typed.value && !file) throw "Type the value, or pick a file that holds it.";
      await keep(name, file);
    }),
  );
  const fromFile = $(async (name: string) => {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const path = await open({ multiple: false });
    if (!path || typeof path !== "string") return;
    typed.value = "";
    same.value = null;
    await act(() => keep(name, path));
  });
  const takeAway = $((name: string) =>
    act(async () => {
      await invoke("team_secret_set", { team, name });
      same.value = null;
      typed.value = "";
      setting.value = null;
    }),
  );
  const add = $(() =>
    act(async () => {
      const name = secretName(newName.value);
      if (!name || !change.value) throw "Give the secret a name.";
      const placed = await invoke<boolean>("team_secret_name", {
        team,
        name,
        who: newWho.value,
        seen: change.value.seen,
      });
      naming.value = false;
      newName.value = "";
      await onChanged$(
        placed ? "Secret added" : "Signed",
        placed
          ? "Set its value when you are ready."
          : "It is in the agreement once enough of those who run the team have signed.",
      );
    }),
  );
  const showUses = $(async () => {
    if (uses.value) {
      uses.value = null;
      return;
    }
    uses.value = await invoke<SecretUse[]>("team_secret_uses", { team }).catch(
      () => [],
    );
  });

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    await load();
  });

  return (
    <div data-testid="team-secrets-wrap" window:onFocus$={load}>
      {(secrets.value.length > 0 || canName) && (
        <Card class="!gap-2 !px-3.5 !pb-3 !pt-[18px]" data-testid="team-secrets">
          <div class="mx-3.5 flex min-h-11 flex-wrap items-center justify-between gap-4">
            <SectionLabel>Secrets</SectionLabel>
            <div class="flex flex-wrap items-center gap-2.5">
              {secrets.value.some((secret) => secret.set) && (
                <Button kind="quiet" data-testid="team-secret-uses" onClick$={showUses}>
                  {uses.value ? "Hide the uses" : "Uses"}
                </Button>
              )}
              {canName && (
                <Button data-testid="team-secret-name-open" onClick$={openNaming}>
                  Add a secret
                </Button>
              )}
            </div>
          </div>
          {failed.value && !naming.value && !setting.value && (
            <div class="mx-3.5 mb-2">
              <Alert tone="warn" title="Not done" data-testid="team-secret-failed">
                {failed.value}
              </Alert>
            </div>
          )}
          {secrets.value.length === 0 && (
            <span class="mx-3.5 mb-2 text-[15px] text-fg-2">
              No secrets yet. A secret is a value an app is run with and nobody reads.
            </span>
          )}
          {secrets.value.length > 0 && (
            <div class="v-rows flex flex-col">
              {secrets.value.map((secret) => {
                const noLonger = secretNoLonger(secret, me, known);
                const stands = standing.value.filter((one) => one.secret === secret.name);
                const open = setting.value === secret.name;
                return (
                  <div key={secret.name} class="v-row relative flex flex-col" data-testid="team-secret">
                    <Row wrap>
                      <span q:slot="lead" class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-inset text-fg-2">
                        <svg aria-hidden="true" width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                          <circle cx="8" cy="15" r="4" />
                          <path d="M11 12l8-8M16 7l3 3M14 9l2 2" />
                        </svg>
                      </span>
                      <RowTitle class="font-mono">{secret.name}</RowTitle>
                      <RowNote>
                        <span data-testid="team-secret-line">{secretLine(secret, me, known)}</span>
                      </RowNote>
                      {secret.i_can_set && !open && (
                        <div q:slot="end">
                          <Button
                            kind="secondary"
                            disabled={busy.value}
                            data-testid="team-secret-open"
                            onClick$={() => {
                              typed.value = "";
                              same.value = null;
                              failed.value = null;
                              setting.value = secret.name;
                            }}
                          >
                            {secret.set ? "Change the value" : "Set the value"}
                          </Button>
                        </div>
                      )}
                    </Row>
                    {(stands.length > 0 || noLonger || open) && (
                      <div class="flex flex-col gap-3 px-3.5 pb-3.5 pl-[73px] max-[640px]:pl-3.5">
                        {stands.map((one) => (
                          <div key={one.id} class="flex flex-wrap items-center justify-between gap-4" data-testid="team-secret-standing">
                            <div class="flex min-w-0 flex-[1_1_220px] flex-col gap-0.5">
                              <span class="text-[14.5px] text-fg-2">{standingLine(one)}</span>
                              <span class="break-all font-mono text-[13px] text-fg-2">{one.command}</span>
                            </div>
                            <Button kind="quiet" data-testid="team-secret-standing-stop" onClick$={() => stop(one.id)}>
                              Ask each time
                            </Button>
                          </div>
                        ))}
                        {noLonger && (
                          <Alert tone="warn" title="Change this value" data-testid="team-secret-no-longer">
                            {noLonger}
                          </Alert>
                        )}
                        {open && (
                          <Dialog title={secret.set ? `Change the value of ${secret.name}` : `Set the value of ${secret.name}`} data-testid="team-secret-set">
                            <Field
                              label="The value"
                              type="password"
                              autocomplete="off"
                              value={typed.value}
                              onInput$={(v) => {
                                typed.value = v;
                                same.value = null;
                              }}
                              data-testid="team-secret-value"
                            />
                            <div class="flex flex-wrap gap-2.5">
                              <Button kind="quiet" disabled={busy.value} data-testid="team-secret-file" onClick$={() => fromFile(secret.name)}>
                                From a file
                              </Button>
                              {secret.set && (
                                <Button kind="quiet" disabled={busy.value} data-testid="team-secret-remove" onClick$={() => takeAway(secret.name)}>
                                  Take the value away
                                </Button>
                              )}
                            </div>
                            {failed.value && (
                              <Alert tone="warn" title="Not done">
                                {failed.value}
                              </Alert>
                            )}
                            {same.value && (
                              <Alert tone="warn" title="Before you save" data-testid="team-secret-same">
                                {same.value.says}
                              </Alert>
                            )}
                            <StillWorking when={busy.value} />
                            <Button
                              q:slot="actions"
                              disabled={busy.value}
                              data-testid="team-secret-cancel"
                              onClick$={() => {
                                typed.value = "";
                                same.value = null;
                                setting.value = null;
                                failed.value = null;
                              }}
                            >
                              Cancel
                            </Button>
                            <Button q:slot="actions" kind="primary" disabled={busy.value} data-testid="team-secret-save" onClick$={() => save(secret.name)}>
                              {busy.value ? "Saving…" : same.value ? "Save anyway" : "Save"}
                            </Button>
                          </Dialog>
                        )}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
          {uses.value && (
            <div class="mx-3.5 mb-2 mt-2 flex flex-col gap-2.5">
              <span class="text-[14.5px] font-semibold text-fg">Uses</span>
              {uses.value.length === 0 ? (
                <span class="text-[14.5px] text-fg-2" data-testid="team-secret-uses-none">
                  No secret has been used yet.
                </span>
              ) : (
                uses.value.map((use) => (
                  <div key={`${use.by}:${use.at}:${use.name}`} class="flex flex-col gap-0.5" data-testid="team-secret-use">
                    <span class="text-[15px] text-fg">{secretUseLine(use, me, known)}</span>
                    <span class="break-all font-mono text-[13px] text-fg-2">{use.command}</span>
                  </div>
                ))
              )}
            </div>
          )}
          {naming.value && (
            <Dialog title="Add a secret" data-testid="team-secret-add">
              <Field
                label="Its name"
                mono
                value={newName.value}
                placeholder="deploy_key"
                onInput$={(v) => (newName.value = v)}
                data-testid="team-secret-name"
              />
              <Pick
                label="Who can use it?"
                value={newWho.value}
                choices={[
                  ["run", thoseWith(run.value)],
                  ["everyone", "Everyone in the team"],
                ]}
                testid="team-secret-who"
                onPick$={(v) => (newWho.value = v)}
              />
              <span class="text-[15px] text-fg-2">You set its value once the team has it.</span>
              {problem.value && (
                <span class="text-[15px] text-fg-2" data-testid="team-secret-problem">
                  {problem.value}
                </span>
              )}
              {change.value && (
                <Inset data-testid="team-secret-preview">
                  <ChangedLines changed={change.value} tense="would" takesOver={change.value.takes_over ? nameOf(change.value.takes_over, me, known) : null} />
                </Inset>
              )}
              {failed.value && (
                <Alert tone="warn" title="Not done">
                  {failed.value}
                </Alert>
              )}
              <StillWorking when={busy.value} />
              <Button
                q:slot="actions"
                disabled={busy.value}
                data-testid="team-secret-name-cancel"
                onClick$={() => {
                  naming.value = false;
                  failed.value = null;
                }}
              >
                Cancel
              </Button>
              <Button q:slot="actions" kind="primary" disabled={busy.value || !change.value || change.value.unreadable} data-testid="team-secret-name-send" onClick$={add}>
                {busy.value ? "Signing…" : "Sign the change"}
              </Button>
            </Dialog>
          )}
        </Card>
      )}
    </div>
  );
});
