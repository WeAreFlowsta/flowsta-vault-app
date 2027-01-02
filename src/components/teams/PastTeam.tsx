/**
 * A team this person is no longer in, or that ended: what they have, what
 * stayed, what comes off their devices and when, and how each app stands.
 * "Remove now" and "This wasn't me" are the only two things to decide, and
 * each shows only where it changes something.
 */
import { $, component$, useSignal, type QRL } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, SectionLabel } from "~/components/ui/Card";
import { Dialog } from "~/components/ui/Dialog";
import { Row, RowNote, RowTitle } from "~/components/ui/Row";
import { StateMark } from "~/components/ui/StateMark";
import { answeredLine, appLine, appState, boxes, canKeepAll, canRemoveNow, copyFiles, keptAs, limit, notes, removeWarnings, stillHere, vaultLine, waitLines, type Box, type Left } from "~/lib/past-team";
import { nameOf } from "~/lib/teams";
import type { KnownPerson } from "~/lib/agreements";

/** The three boxes: on the page of a past team, and before someone leaves. */
export const Boxes = component$<{ all: Box[]; stacked?: boolean }>(({ all, stacked = false }) => (
  <div class={`grid gap-x-8 gap-y-5 ${stacked ? "" : all.length === 3 ? "min-[760px]:grid-cols-3" : "min-[760px]:grid-cols-2"}`} data-testid="past-boxes">
    {all.map((box) => (
      <div key={box.title} class="flex min-w-0 flex-col gap-1.5">
        <h3 class="m-0 text-[15.5px] font-semibold text-fg">{box.title}</h3>
        {box.items.length > 0 ? (
          <ul class="m-0 flex list-disc flex-col gap-1 pl-5 text-[15px] text-fg">
            {box.items.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        ) : (
          <span class="text-[15px] text-fg-2">{box.none}</span>
        )}
      </div>
    ))}
  </div>
));

export const PastTeam = component$<{
  team: string;
  title: string;
  left: Left;
  me: string;
  known: KnownPerson[];
  onChanged$: QRL<() => void>;
}>(({ team, title, left, me, known, onChanged$ }) => {
  const asking = useSignal<"now" | "keep" | null>(null);
  const busy = useSignal(false);
  const failed = useSignal<string | null>(null);
  /** The copies saved last, by their labels: another one that came since is not. */
  const saved = useSignal("");
  const name = (did: string) => nameOf(did, me, known);
  const kept = keptAs(left);
  const files = copyFiles(left, title);
  const labels = files.map((one) => one.label).join(" ");
  const lines = waitLines(left, name);
  const also = notes(left);
  const last = limit(left);
  const own = vaultLine(left);
  const [change, shown] = [left.change, left.shown];

  const run = $(async (command: string, args: Record<string, unknown>) => {
    busy.value = true;
    failed.value = null;
    try {
      await invoke(command, { team, change, ...args });
      asking.value = null;
      await onChanged$();
    } catch (e) {
      failed.value = String(e);
      asking.value = null;
    } finally {
      busy.value = false;
    }
  });

  const save = $(async () => {
    failed.value = null;
    const dialog = await import("@tauri-apps/plugin-dialog");
    // One copy: where to, and under which name. Several: the folder for all of them.
    let to: string[];
    if (files.length === 1) {
      const path = await dialog.save({ defaultPath: files[0].file, filters: [{ name: "JSON", extensions: ["json"] }] });
      if (!path) return;
      to = [path];
    } else {
      const folder = await dialog.open({ directory: true });
      if (typeof folder !== "string") return;
      const { join } = await import("@tauri-apps/api/path");
      to = await Promise.all(files.map((one) => join(folder, one.file)));
    }
    busy.value = true;
    try {
      for (const [at, one] of files.entries()) await invoke("export_single_backup_to_file", { clientId: one.client_id, label: one.label, path: to[at] });
      saved.value = labels;
    } catch (e) {
      console.error("A copy could not be saved:", e);
      failed.value = "Your copy could not be saved there. Try another place.";
    } finally {
      busy.value = false;
    }
  });

  return (
    <div class="flex flex-col gap-5" data-testid="past-team">
      {failed.value && (
        <Alert tone="warn" title="That did not work" data-testid="past-failed">
          {failed.value}
        </Alert>
      )}
      <Card class="!gap-5">
        <Boxes all={boxes(left, false, kept)} />
        {answeredLine(left) && <span class="text-[15px] text-fg-2">{answeredLine(left)}</span>}
        {stillHere(left) && <span class="text-[15px] text-fg">{stillHere(left)}</span>}
        <span class="text-[15px] text-fg-2">Your own conversations, files and identity are never touched.</span>
      </Card>

      {lines.length > 0 && (
        <Card data-testid="past-wait">
          <div class="flex flex-wrap items-center justify-between gap-4">
            <div class="flex min-w-[min(280px,100%)] flex-1 flex-col gap-1">
              {lines.map((line, at) => (
                <span key={line} class={at === 0 ? "text-[16px] font-semibold text-fg" : "text-[15px] text-fg-2"}>
                  {line}
                </span>
              ))}
            </div>
            <div class="flex flex-wrap gap-2.5 empty:hidden">
              {kept && (
                <Button disabled={busy.value} data-testid="past-keep-back" onClick$={() => run("team_keep_everything", { keep: false })}>
                  Take that back
                </Button>
              )}
              {canKeepAll(left) && (
                <Button disabled={busy.value} data-testid="past-keep" onClick$={() => (asking.value = "keep")}>
                  This wasn’t me
                </Button>
              )}
              {canRemoveNow(left) && (
                <Button disabled={busy.value} data-testid="past-now" onClick$={() => (asking.value = "now")}>
                  Remove now
                </Button>
              )}
            </div>
          </div>
        </Card>
      )}

      {(left.apps.length > 0 || also.length > 0 || own) && (
        <Card class="!gap-2 !px-3.5 !pb-4 !pt-[22px]" data-testid="past-apps">
          <SectionLabel class="mx-3.5">In each app</SectionLabel>
          <div class="v-rows flex flex-col">
            {left.apps.map((app) => {
              const state = appState(app, left);
              return (
                <Row key={app.client_id} wrap data-testid="past-app">
                  <RowTitle>{app.name ?? "An app"}</RowTitle>
                  <RowNote class="empty:hidden">{appLine(app, left)}</RowNote>
                  <span q:slot="end">{state.mark === "plain" ? <span class="text-[14.5px] text-fg-2">{state.words}</span> : <StateMark mark={state.mark}>{state.words}</StateMark>}</span>
                </Row>
              );
            })}
            {own && (
              <Row wrap data-testid="past-vault">
                <RowTitle>Flowsta Vault</RowTitle>
                <RowNote>{own}</RowNote>
                <StateMark q:slot="end">Done</StateMark>
              </Row>
            )}
          </div>
          {[...also, ...(left.apps.length > 0 && last ? [last] : [])].map((line) => (
            <span key={line} class="mx-3.5 text-[14.5px] text-fg-2">
              {line}
            </span>
          ))}
        </Card>
      )}

      {files.length > 0 && (
        <div class="flex flex-wrap items-center justify-end gap-x-4 gap-y-2.5">
          <span class="text-[14.5px] text-fg-2">{files.length === 1 ? "Your copy is a file you can read anywhere." : "Your copies are files you can read anywhere."}</span>
          <Button size={50} disabled={busy.value} data-testid="past-save" onClick$={save}>
            {saved.value === labels ? "Saved" : "Save your copy"}
          </Button>
        </div>
      )}

      {asking.value === "now" && (
        <Dialog title="Remove it now?" data-testid="past-now-ask">
          <div class="flex flex-col gap-2">
            {removeWarnings(left, name).map((line) => (
              <span key={line} class="text-[15px] text-fg">
                {line}
              </span>
            ))}
          </div>
          <Button q:slot="actions" disabled={busy.value} onClick$={() => (asking.value = null)}>
            Cancel
          </Button>
          <Button q:slot="actions" kind="danger-filled" disabled={busy.value} data-testid="past-now-yes" onClick$={() => run("team_remove_now", { shown })}>
            Remove now
          </Button>
        </Dialog>
      )}
      {asking.value === "keep" && (
        <Dialog title="Keep everything?" data-testid="past-keep-ask">
          <div class="flex flex-col gap-2">
            <span class="text-[15px] text-fg">{`Nothing${left.gone !== null || left.elsewhere || left.apps.some((app) => app.removed !== null) ? " more" : ""} of this team comes off any of your devices. You can take this back.`}</span>
            <span class="text-[15px] text-fg-2">The team still has you as someone who left. To come back, someone there has to invite you again.</span>
            <span class="text-[15px] text-fg-2">If you have lost a device, take it off your identity under Settings.</span>
          </div>
          <Button q:slot="actions" disabled={busy.value} onClick$={() => (asking.value = null)}>
            Cancel
          </Button>
          <Button q:slot="actions" kind="primary" disabled={busy.value} data-testid="past-keep-yes" onClick$={() => run("team_keep_everything", { keep: true })}>
            Keep everything
          </Button>
        </Dialog>
      )}
    </div>
  );
});
