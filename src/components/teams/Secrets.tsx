import {
  $,
  component$,
  useSignal,
  useVisibleTask$,
  type QRL,
} from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { Field } from "~/components/ui/Field";
import { Pick } from "~/components/teams/Pick";
import { type KnownPerson } from "~/lib/agreements";
import {
  secretLine,
  secretName,
  secretNoLonger,
  secretUseLine,
  standingLine,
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
  const naming = useSignal(false);
  const newName = useSignal("");
  const newWho = useSignal("run");
  const busy = useSignal(false);
  const failed = useSignal<string | null>(null);

  const load = $(async () => {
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

  const save = $((name: string) =>
    act(async () => {
      if (!typed.value) throw "Type the value, or pick a file that holds it.";
      await invoke("team_secret_set", { team, name, value: typed.value });
      typed.value = "";
      setting.value = null;
    }),
  );
  const fromFile = $(async (name: string) => {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const path = await open({ multiple: false });
    if (!path || typeof path !== "string") return;
    await act(async () => {
      await invoke("team_secret_set", { team, name, file: path });
      typed.value = "";
      setting.value = null;
    });
  });
  const takeAway = $((name: string) =>
    act(async () => {
      await invoke("team_secret_set", { team, name });
      typed.value = "";
      setting.value = null;
    }),
  );
  const add = $(() =>
    act(async () => {
      const name = secretName(newName.value);
      if (!name) throw "Give the secret a name.";
      const placed = await invoke<boolean>("team_secret_name", {
        team,
        name,
        who: newWho.value,
      });
      naming.value = false;
      newName.value = "";
      await onChanged$(
        placed ? "Secret named" : "Signed",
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
        <Card data-testid="team-secrets">
          <SectionLabel>Secrets</SectionLabel>
          {failed.value && (
            <Alert
              tone="warn"
              title="Not done"
              data-testid="team-secret-failed"
            >
              {failed.value}
            </Alert>
          )}
          <div class="flex flex-col gap-2.5">
            {secrets.value.map((secret) => {
              const noLonger = secretNoLonger(secret, me, known);
              return (
                <Inset key={secret.name} data-testid="team-secret">
                  <div class="flex flex-col gap-2.5">
                    <div class="flex flex-wrap items-center justify-between gap-4">
                      <div class="flex min-w-0 flex-1 flex-col gap-0.5">
                        <span class="truncate font-mono text-[15px] font-bold text-fg">
                          {secret.name}
                        </span>
                        <span
                          class="text-[13px] text-fg-2"
                          data-testid="team-secret-line"
                        >
                          {secretLine(secret, me, known)}
                        </span>
                      </div>
                      {secret.i_can_set && setting.value !== secret.name && (
                        <Button
                          kind="quiet"
                          disabled={busy.value}
                          data-testid="team-secret-open"
                          onClick$={() => {
                            typed.value = "";
                            failed.value = null;
                            setting.value = secret.name;
                          }}
                        >
                          {secret.set ? "Change the value" : "Set the value"}
                        </Button>
                      )}
                    </div>
                    {standing.value
                      .filter((one) => one.secret === secret.name)
                      .map((one) => (
                        <div
                          key={one.id}
                          class="flex flex-wrap items-center justify-between gap-4"
                          data-testid="team-secret-standing"
                        >
                          <div class="flex min-w-0 flex-1 flex-col gap-0.5">
                            <span class="text-[13px] text-fg-2">
                              {standingLine(one)}
                            </span>
                            <span class="break-all font-mono text-[13px] text-fg-2">
                              {one.command}
                            </span>
                          </div>
                          <Button
                            kind="quiet"
                            data-testid="team-secret-standing-stop"
                            onClick$={() => stop(one.id)}
                          >
                            Ask each time
                          </Button>
                        </div>
                      ))}
                    {noLonger && (
                      <Alert
                        tone="warn"
                        title="Change this value"
                        data-testid="team-secret-no-longer"
                      >
                        {noLonger}
                      </Alert>
                    )}
                    {setting.value === secret.name && (
                      <div class="flex flex-col gap-2.5">
                        <Field
                          label="The value"
                          type="password"
                          autocomplete="off"
                          value={typed.value}
                          onInput$={(v) => (typed.value = v)}
                          data-testid="team-secret-value"
                        />
                        <div class="flex flex-wrap justify-end gap-2.5">
                          {secret.set && (
                            <Button
                              kind="quiet"
                              disabled={busy.value}
                              data-testid="team-secret-remove"
                              onClick$={() => takeAway(secret.name)}
                            >
                              Take the value away
                            </Button>
                          )}
                          <Button
                            kind="quiet"
                            disabled={busy.value}
                            data-testid="team-secret-file"
                            onClick$={() => fromFile(secret.name)}
                          >
                            From a file
                          </Button>
                          <Button
                            kind="secondary"
                            disabled={busy.value}
                            data-testid="team-secret-cancel"
                            onClick$={() => {
                              typed.value = "";
                              setting.value = null;
                              failed.value = null;
                            }}
                          >
                            Cancel
                          </Button>
                          <Button
                            kind="primary"
                            disabled={busy.value}
                            data-testid="team-secret-save"
                            onClick$={() => save(secret.name)}
                          >
                            {busy.value ? "Saving…" : "Save"}
                          </Button>
                        </div>
                      </div>
                    )}
                  </div>
                </Inset>
              );
            })}
            {uses.value &&
              (uses.value.length === 0 ? (
                <span
                  class="text-[13px] text-fg-2"
                  data-testid="team-secret-uses-none"
                >
                  No secret has been used yet.
                </span>
              ) : (
                uses.value.map((use) => (
                  <Inset
                    key={`${use.by}:${use.at}:${use.name}`}
                    data-testid="team-secret-use"
                  >
                    <div class="flex flex-col gap-0.5">
                      <span class="text-sm text-fg">
                        {secretUseLine(use, me, known)}
                      </span>
                      <span class="break-all font-mono text-[13px] text-fg-2">
                        {use.command}
                      </span>
                    </div>
                  </Inset>
                ))
              ))}
            {naming.value ? (
              <div class="flex flex-col gap-2.5">
                <Field
                  label="Its name"
                  mono
                  value={newName.value}
                  placeholder="deploy_key"
                  onInput$={(v) => (newName.value = v)}
                  data-testid="team-secret-name"
                />
                <Pick
                  label="Who can use it"
                  value={newWho.value}
                  choices={[
                    ["run", "Those who run the team"],
                    ["everyone", "Everyone in the team"],
                  ]}
                  testid="team-secret-who"
                  onPick$={(v) => (newWho.value = v)}
                />
                <div class="flex flex-wrap justify-end gap-2.5">
                  <Button
                    kind="secondary"
                    disabled={busy.value}
                    data-testid="team-secret-name-cancel"
                    onClick$={() => {
                      naming.value = false;
                      failed.value = null;
                    }}
                  >
                    Cancel
                  </Button>
                  <Button
                    kind="primary"
                    disabled={busy.value}
                    data-testid="team-secret-name-send"
                    onClick$={add}
                  >
                    {busy.value ? "Adding…" : "Add to the agreement"}
                  </Button>
                </div>
              </div>
            ) : (
              <div class="flex flex-wrap justify-end gap-2.5">
                {secrets.value.some((secret) => secret.set) && (
                  <Button
                    kind="quiet"
                    data-testid="team-secret-uses"
                    onClick$={showUses}
                  >
                    {uses.value ? "Hide the uses" : "Uses"}
                  </Button>
                )}
                {canName && (
                  <Button
                    kind="quiet"
                    data-testid="team-secret-name-open"
                    onClick$={() => (naming.value = true)}
                  >
                    Name a secret
                  </Button>
                )}
              </div>
            )}
          </div>
        </Card>
      )}
    </div>
  );
});
