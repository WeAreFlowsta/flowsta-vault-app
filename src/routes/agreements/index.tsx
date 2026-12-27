import {
  $,
  component$,
  useSignal,
  useVisibleTask$,
  type QRL,
} from "@builder.io/qwik";
import type { DocumentHead } from "@builder.io/qwik-city";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { CopyButton } from "~/components/ui/CopyButton";
import { StateMark } from "~/components/ui/StateMark";
import { Builder, type BuilderHeld } from "~/components/agreements/Builder";
import { NewAgreement } from "~/components/agreements/NewAgreement";
import { Reading } from "~/components/agreements/Reading";
import {
  detailOf,
  stateOf,
  newsLine,
  type AgreementRow,
  type Brought,
  isAgreementFile,
  proofTitle,
  type Detail,
  failureToShow,
  READ_AGAIN_MS,
  OPEN_AGREEMENT,
  NEW_AGREEMENT,
  PROOF_LOOK_AGAIN_MS,
  PROOF_LOOK_FOR_MS,
} from "~/lib/agreements";

/**
 * Every agreement this identity holds: what is waiting for the person
 * first, then the rest, newest first. Kept in the person's private data, so
 * the list is the same on each of their devices.
 */
declare const __API_URL__: string;

export default component$(() => {
  const rows = useSignal<AgreementRow[]>([]);
  const loading = useSignal(true);
  const failed = useSignal<string | null>(null);
  const brought = useSignal<Brought | null>(null);
  // A proof whose seal is not settled yet is checked again by itself for a
  // few minutes: its text, and when the page stops looking.
  const proofText = useSignal<string | null>(null);
  const lookUntil = useSignal(0);
  const looking = useSignal(false);
  const now = useSignal(0);
  const reading = useSignal<Detail | null>(null);
  const making = useSignal(false);
  const editing = useSignal(false);
  // A draft "New agreement" just made, until it is first saved: leaving it
  // before then leaves nothing behind.
  const fresh = useSignal<string | null>(null);
  // The builder opens at "what is agreed": coming back from "Check and send".
  const atWhat = useSignal(false);
  // The start a new draft was made from, so its steps open with that
  // start's blocks.
  const startedFrom = useSignal<{ key: string; template: string } | null>(null);
  // What was on the builder's steps when it was last saved, kept while
  // "Check and send" is open, so going back finds it as it was left.
  const held = useSignal<{ key: string; state: BuilderHeld } | null>(null);

  // How many reads in a row have failed. While it is not zero the list is
  // read again every few seconds: the Vault restarts its own Holochain
  // now and then and is back within half a minute.
  const failures = useSignal(0);
  const load = $(async () => {
    try {
      rows.value = await invoke<AgreementRow[]>("agreements_list");
      failures.value = 0;
      failed.value = null;
      loading.value = false;
    } catch (e) {
      failures.value += 1;
      failed.value = failureToShow(failures.value, String(e));
      // Still "loading" until a read works or the failure is told.
      if (failed.value) loading.value = false;
    }
    now.value = Date.now();
  });

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async ({ cleanup }) => {
    await load();
    // Another page (the Signatures lists) asked for one agreement.
    const asked = sessionStorage.getItem(OPEN_AGREEMENT);
    if (asked) {
      sessionStorage.removeItem(OPEN_AGREEMENT);
      reading.value = await invoke<Detail | null>("agreement_open", {
        key: asked,
        seen: true,
      }).catch(() => null);
    }
    // Home's "Create and sign agreements" starts a new one.
    if (sessionStorage.getItem(NEW_AGREEMENT)) {
      sessionStorage.removeItem(NEW_AGREEMENT);
      if (!asked) making.value = true;
    }
    // "Upgrade" opens the browser. When the person comes back to the Vault
    // with an agreement open that they had no signature for, the allowance
    // is read again and the same agreement shows what it costs now.
    let readAt = 0;
    const back = async () => {
      const key = reading.value?.row.key;
      if (!key || reading.value?.cost?.kind !== "out") return;
      if (document.visibilityState !== "visible" || Date.now() - readAt < 5000)
        return;
      readAt = Date.now();
      await invoke("sign_allowance", { wanted: 0, apiUrl: __API_URL__ }).catch(
        () => null,
      );
      const fresh = await invoke<Detail | null>("agreement_open", {
        key,
        seen: true,
      }).catch(() => null);
      if (fresh && reading.value?.row.key === key) {
        if (!fresh.row.news?.length) fresh.row.news = reading.value.row.news;
        reading.value = fresh;
      }
    };
    window.addEventListener("focus", back);
    document.addEventListener("visibilitychange", back);
    cleanup(() => {
      window.removeEventListener("focus", back);
      document.removeEventListener("visibilitychange", back);
    });
    // Something was delivered, collected or signed by someone else: the
    // list, and the agreement being read, show it without being reopened.
    const unlisten = await listen("agreements-changed", async () => {
      await load();
      const key = reading.value?.row.key;
      if (key) {
        // Seen only when a person is looking: a reload behind a hidden
        // window leaves what is new marked, in here and in the tray.
        const fresh = await invoke<Detail | null>("agreement_open", {
          key,
          seen: document.visibilityState === "visible" && document.hasFocus(),
        }).catch(() => null);
        if (reading.value?.row.key === key) {
          // What was marked new stays marked while it is being read.
          if (fresh && !fresh.row.news?.length)
            fresh.row.news = reading.value.row.news;
          reading.value = fresh;
        }
      }
    });
    cleanup(unlisten);
    // The menu's Agreements, pressed while in here: back to the list.
    const home = () => {
      if (fresh.value) {
        // Gone from the list at once: it is not shown and then taken away.
        const unsaved = fresh.value;
        rows.value = rows.value.filter((row) => row.key !== unsaved);
        void invoke("agreement_delete_draft", { key: unsaved })
          .catch(() => {})
          .then(() => load());
        fresh.value = null;
      }
      making.value = false;
      editing.value = false;
      reading.value = null;
      brought.value = null;
    };
    window.addEventListener("vault-menu-home", home);
    cleanup(() => window.removeEventListener("vault-menu-home", home));
    const again = setInterval(() => {
      if (failures.value > 0) void load();
    }, READ_AGAIN_MS);
    cleanup(() => clearInterval(again));
    void invoke("agreements_deliver_now").catch(() => {});
  });

  const openFile = $(async (_: Event, input: HTMLInputElement) => {
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    failed.value = null;
    // Picked from "New agreement": that screen has done its part.
    making.value = false;
    // The blank draft it was opened over is not wanted any more.
    if (fresh.value) {
      await invoke("agreement_delete_draft", { key: fresh.value }).catch(
        () => {},
      );
      fresh.value = null;
    }
    try {
      if (isAgreementFile(file.name)) {
        const text = await file.text();
        brought.value = await invoke<Brought>("agreement_bring_in", { text });
        proofText.value = brought.value.proof ? text : null;
        lookUntil.value = Date.now() + PROOF_LOOK_FOR_MS;
      } else if (file.size > 20 * 1024 * 1024) {
        failed.value =
          "This document is too large to bring in (20 MB at most).";
      } else {
        // A document written elsewhere: its words become a draft, opened
        // in the builder to be read and corrected.
        const key = await invoke<string>("agreement_bring_in_document", {
          name: file.name,
          bytes: Array.from(new Uint8Array(await file.arrayBuffer())),
        });
        brought.value = null;
        making.value = false;
        reading.value = await invoke<Detail | null>("agreement_open", { key });
        editing.value = true;
      }
    } catch (e) {
      failed.value = String(e);
    }
    await load();
  });

  // Files opened from outside or dropped on the window: each is brought
  // in; one valid file opens straight to its reading page.
  const takeFiles = $(async () => {
    const files = await invoke<{ name: string; text: string | null }[]>(
      "take_pending_agreement_files",
    ).catch(() => []);
    if (files.length === 0) return;
    let last: Brought | null = null;
    let lastText: string | null = null;
    for (const file of files) {
      if (file.text === null) {
        failed.value = `${file.name} could not be read, or is too large to be an agreement.`;
        continue;
      }
      try {
        last = await invoke<Brought>("agreement_bring_in", { text: file.text });
        lastText = file.text;
      } catch (e) {
        failed.value = String(e);
      }
    }
    making.value = false;
    editing.value = false;
    if (files.length === 1 && last?.key) {
      brought.value = null;
      reading.value = await invoke<Detail | null>("agreement_open", {
        key: last.key,
        seen: true,
      }).catch(() => null);
    } else {
      reading.value = null;
      brought.value = last;
      proofText.value = last?.proof ? lastText : null;
      lookUntil.value = Date.now() + PROOF_LOOK_FOR_MS;
    }
    await load();
  });

  // The public record reaches each device in its own time, so a seal made
  // a moment ago can be missing on the first look. The same file is
  // checked again until the seal is settled or the time is up.
  useVisibleTask$(({ track, cleanup }) => {
    const proof = track(() => brought.value?.proof);
    const text = proofText.value;
    if (!proof?.look_again || !text || Date.now() >= lookUntil.value) {
      looking.value = false;
      return;
    }
    looking.value = true;
    const again = setTimeout(async () => {
      const next = await invoke<Brought>("agreement_bring_in", { text }).catch(
        () => null,
      );
      if (proofText.value !== text || !brought.value?.proof) return;
      // A check that failed keeps what is shown and is tried once more.
      brought.value = next?.proof ? next : { ...brought.value };
    }, PROOF_LOOK_AGAIN_MS);
    cleanup(() => clearTimeout(again));
  });

  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ cleanup }) => {
    void takeFiles();
    const unlisten = listen("agreement-files-requested", () => {
      void takeFiles();
    });
    cleanup(() => void unlisten.then((u) => u()));
  });

  const open = $(async (key: string | null) => {
    if (held.value?.key !== key) held.value = null;
    making.value = false;
    editing.value = false;
    brought.value = null;
    try {
      reading.value = key
        ? await invoke<Detail | null>("agreement_open", { key, seen: true })
        : null;
    } catch (e) {
      failed.value = String(e);
      reading.value = null;
    }
    await load();
  });

  // Leaving the draft being made, without saving: back to the list.
  const leave = $(async () => {
    const unsaved = fresh.value;
    fresh.value = null;
    if (unsaved) {
      // Gone from the list at once, as from the menu.
      rows.value = rows.value.filter((row) => row.key !== unsaved);
      await invoke("agreement_delete_draft", { key: unsaved }).catch(() => {});
    }
    await open(null);
  });

  if (making.value)
    return (
      <NewAgreement
        onCancel$={() => (making.value = false)}
        onMade$={async (key, template) => {
          await open(key);
          fresh.value = key;
          startedFrom.value = { key, template };
          atWhat.value = false;
          editing.value = reading.value?.row.state === "draft";
        }}
        onFile$={openFile}
      />
    );
  if (reading.value && editing.value && reading.value.row.state === "draft")
    return (
      <Builder
        key={reading.value.row.key + reading.value.row.updated_at}
        detail={reading.value}
        template={
          startedFrom.value?.key === reading.value.row.key
            ? startedFrom.value.template
            : undefined
        }
        onCancel$={leave}
        atWhat={atWhat.value}
        held={
          held.value?.key === reading.value.row.key
            ? held.value.state
            : undefined
        }
        onStart$={
          fresh.value === reading.value.row.key
            ? $(async () => {
                // Back to "how do you want to start": the draft made from
                // that answer goes, and the answer is given again.
                await leave();
                making.value = true;
              })
            : undefined
        }
        onSaved$={async (key, state) => {
          fresh.value = null;
          await open(key);
          held.value = { key, state };
        }}
      />
    );
  if (reading.value)
    return (
      <Reading
        key={
          reading.value.row.key +
          reading.value.row.state +
          reading.value.row.updated_at
        }
        detail={reading.value}
        now={now.value}
        onBack$={() => open(null)}
        onChanged$={open}
        onEdit$={(at) => {
          // Back from "Check and send" is back to what is agreed, unless
          // the step bar asked for who is agreeing.
          atWhat.value = at !== 2;
          editing.value = true;
        }}
        onSuggested$={async (key: string) => {
          await open(key);
          editing.value = true;
        }}
      />
    );

  const requests = rows.value.filter((r) => r.request);
  const waiting = rows.value.filter((r) => r.waiting_for_me && !r.request);
  const rest = rows.value.filter((r) => !r.waiting_for_me && !r.request);

  return (
    <div class="flex flex-col gap-5" data-testid="agreements-page">
      <div class="flex flex-wrap items-start justify-between gap-4">
        <div class="flex flex-col gap-1.5">
          <h1 class="text-[32px] font-extrabold leading-tight text-fg">
            Agreements
          </h1>
          <p class="text-[15px] text-fg-2">
            What you have agreed with other people. What an agreement says stays
            private to its parties.
          </p>
        </div>
        <div class="shrink-0">
          <Button
            kind="primary"
            data-testid="agreement-new-open"
            onClick$={() => (making.value = true)}
          >
            New agreement
          </Button>
        </div>
      </div>

      {failed.value && (
        <Alert tone="warn" title="The agreements could not be read">
          {failed.value}
        </Alert>
      )}

      {brought.value && !brought.value.checked.ok && (
        <Alert
          tone="warn"
          title="That file is not a valid agreement yet"
          data-testid="agreement-not-valid"
        >
          <ul class="flex list-disc flex-col gap-1 pl-5">
            {brought.value.checked.problems.map((p) => (
              <li key={p.at + p.says}>
                {p.at ? (
                  <span class="font-mono text-[13px]">{p.at}</span>
                ) : null}{" "}
                {p.says}
              </li>
            ))}
          </ul>
          <div class="mt-3">
            <CopyButton
              text={brought.value.checked.to_give_back}
              label="Copy this to give back to whoever wrote it"
            />
          </div>
        </Alert>
      )}
      {brought.value?.proof && (
        <Alert
          tone={
            brought.value.proof.proves &&
            (looking.value || !brought.value.proof.look_again)
              ? "info"
              : "warn"
          }
          title={proofTitle(brought.value.proof, looking.value)}
          data-testid="agreement-proof-checked"
          data-looking={looking.value ? "yes" : "no"}
        >
          <p class="font-medium">{brought.value.proof.title}</p>
          <ul class="mt-1 flex list-disc flex-col gap-1 pl-5">
            {brought.value.proof.says.map((line) => (
              <li key={line}>{line}</li>
            ))}
          </ul>
          {brought.value.proof.refused > 0 && (
            <p class="mt-2">
              {brought.value.proof.refused === 1
                ? "One record in the file does not hold and was left out."
                : `${brought.value.proof.refused} records in the file do not hold and were left out.`}
            </p>
          )}
          {brought.value.proof.look_again && !looking.value && (
            <p class="mt-2">
              Open the file again in a while to look once more.
            </p>
          )}
          <p class="mt-2 text-[13px] text-fg-2">
            Checked on this device. Nothing from the file was kept.
          </p>
        </Alert>
      )}
      {brought.value && brought.value.checked.ok && !brought.value.proof && (
        <Alert
          tone="info"
          title={brought.value.draft ? "Opened as a draft" : "Agreement added"}
          data-testid="agreement-brought-in"
        >
          {brought.value.draft
            ? "It was written outside the Vault. Read the Vault's own summary before you send it."
            : "It is in the list below, with the signatures the file carried."}
        </Alert>
      )}

      {loading.value ? (
        <Card>
          <span class="text-sm text-fg-2">Loading…</span>
        </Card>
      ) : rows.value.length === 0 ? (
        <Card data-testid="agreements-empty">
          <span class="text-center text-sm text-fg-2">
            No agreements yet. One that someone sends you shows up here, and so
            does a file you open.
          </span>
        </Card>
      ) : (
        <>
          {waiting.length > 0 && (
            <Card data-testid="agreements-waiting">
              <SectionLabel>Waiting for you</SectionLabel>
              <div class="flex flex-col gap-2.5">
                {waiting.map((row) => (
                  <Row
                    key={row.key}
                    row={row}
                    now={now.value}
                    onOpen$={() => open(row.key)}
                  />
                ))}
              </div>
            </Card>
          )}
          {rest.length > 0 && (
            <Card data-testid="agreements-all">
              {(waiting.length > 0 || requests.length > 0) && (
                <SectionLabel>Everything else</SectionLabel>
              )}
              <div class="flex flex-col gap-2.5">
                {rest.map((row) => (
                  <Row
                    key={row.key}
                    row={row}
                    now={now.value}
                    onOpen$={() => open(row.key)}
                  />
                ))}
              </div>
            </Card>
          )}
          {requests.length > 0 && (
            <Card data-testid="agreements-requests">
              <SectionLabel>Requests</SectionLabel>
              <span class="text-[13px] text-fg-2">
                From people you have not dealt with before.
              </span>
              <div class="flex flex-col gap-2.5">
                {requests.map((row) => (
                  <Row
                    key={row.key}
                    row={row}
                    now={now.value}
                    onOpen$={() => open(row.key)}
                  />
                ))}
              </div>
            </Card>
          )}
        </>
      )}
    </div>
  );
});

const Row = component$<{
  row: AgreementRow;
  now: number;
  onOpen$: QRL<() => void>;
}>(({ row, now, onOpen$ }) => {
  const state = stateOf(row, now);
  const news = newsLine(row.news);
  return (
    <button
      type="button"
      class="v-focus rounded-[18px] text-left"
      onClick$={onOpen$}
      data-testid="agreement-row"
    >
      <Inset>
        <div class="flex items-center justify-between gap-4">
          <div class="flex min-w-0 flex-col gap-0.5">
            <span class="truncate text-[15px] font-bold text-fg">
              {row.title}
            </span>
            <span class="truncate text-[13px] text-fg-2">
              {detailOf(row, now)}
              {row.drafted_by
                ? ` · drafted by ${row.drafted_by}`
                : row.written_by_program
                  ? " · written by a program"
                  : ""}
              {row.second_use_at !== null
                ? " · a second use of an invite you emailed"
                : ""}
            </span>
            {news && (
              <span
                class="truncate text-[13px] font-bold text-fg"
                data-testid="agreement-row-news"
              >
                {news}
              </span>
            )}
          </div>
          <StateMark mark={state.mark}>{state.label}</StateMark>
        </div>
      </Inset>
    </button>
  );
});

export const head: DocumentHead = {
  title: "Agreements - Flowsta Vault",
};
