/**
 * One agreement, read on a full page. Two parts that are never mixed: what
 * the Vault enforces, in the Vault's own words (written from the document's
 * blocks by the checker), and what the author wrote. Which of the two wins
 * comes first. Below them, what this person can do with it now.
 */
import {
  $,
  component$,
  useComputed$,
  useSignal,
  useVisibleTask$,
  type QRL,
} from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { CopyButton } from "~/components/ui/CopyButton";
import { Field } from "~/components/ui/Field";
import { StateMark } from "~/components/ui/StateMark";
import {
  DELIVERY,
  askedLine,
  MAX_COMMENT,
  signsForWords,
  copyLine,
  type CopyCheck,
  referredLine,
  sealOf,
  fullDid,
  stateOf,
  type Detail,
  type Problem,
  costLine,
  reviewLine,
  outLine,
  outsideClauses,
  shownNotes,
} from "~/lib/agreements";
import { anyChange, changesInPlace, whatChanged } from "~/lib/versions";
import { Promises } from "./Promises";
import { Steps } from "./Steps";
import { PrintSheet } from "./PrintSheet";
import { ClauseList, Comments } from "./ClauseList";
import { ToolRow } from "~/components/teams/ToolRow";
import { endingSentences, leavingSentences, whoText } from "~/lib/teams";

/** The states in which a new version can be suggested. */
const SUGGEST_IN = ["waiting", "partly_signed", "in_force", "ending"];

/** The states in which there is something to prove. */
const PROVE_IN = ["in_force", "ending", "ended", "replaced"];

const PARTY_STATE = {
  waiting: "Waiting",
  signed: "Signed",
  declined: "Declined",
  held_open: "Not named yet",
} as const;
const PARTY_MARK = {
  waiting: "wait",
  signed: "ok",
  declined: "off",
  held_open: "warn",
} as const;

const short = fullDid;

export const Reading = component$<{
  detail: Detail;
  now: number;
  onBack$: QRL<() => void>;
  onChanged$: QRL<(key: string | null) => void>;
  /** Back into making it: at what is agreed, or at who is agreeing (2). */
  onEdit$: QRL<(at?: 2 | 3) => void>;
  onSuggested$: QRL<(key: string) => void>;
}>(({ detail, now, onBack$, onChanged$, onEdit$, onSuggested$ }) => {
  const busy = useSignal(false);
  const showChanges = useSignal(true);
  const failed = useSignal<string | null>(null);
  const missing = useSignal<Problem[]>([]);
  // Starts as the name this person shows; theirs to change before signing.
  const statedName = useSignal(detail.my_name ?? "");
  // Asking another person to sign with a certain name: who, and the name.
  const askingWho = useSignal<string | null>(null);
  const askingName = useSignal("");
  const commenting = useSignal(false);
  const commentOn = useSignal(0);
  const commentText = useSignal("");
  const otherWays = useSignal(false);
  // The last step of making one: what few people need, shown when asked for.
  const moreSending = useSignal(false);
  const link = useSignal<string | null>(null);
  const saved = useSignal(false);
  const proved = useSignal(false);
  const { row, checked } = detail;
  const cost = costLine(detail.cost, detail.maker_name);
  const out = outLine(detail.cost, detail.maker_name);
  const holding =
    detail.cost?.kind === "out" ? (detail.cost.holding ?? []) : [];
  const state = stateOf(row, now);
  const summary = checked.summary;
  const me = row.parties.find((p) => p.is_me);
  const open = row.state === "waiting" || row.state === "partly_signed";
  const heldOpen = row.parties.some((p) => p.state === "held_open");
  // The attached files I have checked my copy of, and the one that did not match.
  const seen = useSignal<string[]>(detail.seen);
  const notTheFile = useSignal<string | null>(null);
  // What the last copy that did not pass was: another file, or a look-alike.
  const copySays = useSignal("");
  const toCheck = (summary?.attachments ?? []).filter(
    (a) => !seen.value.includes(a.sha256),
  );
  const checkCopy = $(async (name: string, sha256: string) => {
    const { open: pick } = await import("@tauri-apps/plugin-dialog");
    const path = await pick({ multiple: false, title: `Your copy of ${name}` });
    if (typeof path !== "string") return;
    notTheFile.value = null;
    try {
      const check = await invoke<CopyCheck>("agreement_check_attachment", {
        key: row.key,
        name,
        path,
      });
      copySays.value = copyLine(check);
      if (check.same && !check.described_wrongly)
        seen.value = [...seen.value, sha256];
      else notTheFile.value = name;
    } catch (e) {
      failed.value = String(e);
    }
  });

  const seal = useSignal(detail.seal);
  const sealWaits = useSignal(false);
  const sealNow = $(async () => {
    busy.value = true;
    failed.value = null;
    try {
      seal.value = await invoke<Detail["seal"]>("agreement_seal_now", {
        key: row.key,
      });
      sealWaits.value = seal.value?.state === "waiting";
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });

  const run = $(async (work: () => Promise<string | null>) => {
    busy.value = true;
    failed.value = null;
    missing.value = [];
    try {
      await onChanged$(await work());
      // What was just made or signed goes to the others now, not at the
      // next minute; the page hears "agreements-changed" when it has.
      void invoke("agreements_deliver_now").catch(() => {});
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });

  const makeFinal = $((sign: boolean) =>
    run(async () => {
      const done = await invoke<{ Ok?: string; Err?: Problem[] }>(
        "agreement_make_final",
        { key: row.key, sign, statedName: statedName.value || null },
      );
      if (done.Err) {
        missing.value = done.Err;
        return row.key;
      }
      return done.Ok ?? row.key;
    }),
  );
  const act = $((what: "sign" | "decline" | "withdraw" | "end" | "review") =>
    run(async () => {
      await invoke("agreement_act", {
        key: row.key,
        act: what,
        statedName: what === "sign" ? statedName.value || null : null,
        note: null,
      });
      return row.key;
    }),
  );
  const askName = $(() =>
    run(async () => {
      await invoke("agreement_ask_name", {
        key: row.key,
        whom: askingWho.value,
        name: askingName.value,
      });
      askingWho.value = null;
      askingName.value = "";
      return row.key;
    }),
  );
  const comment = $(() =>
    run(async () => {
      await invoke("agreement_comment", {
        key: row.key,
        on: commentOn.value,
        text: commentText.value,
      });
      commenting.value = false;
      commentText.value = "";
      return row.key;
    }),
  );
  const suggest = $(async () => {
    busy.value = true;
    failed.value = null;
    try {
      await onSuggested$(
        await invoke<string>("agreement_suggest_change", { key: row.key }),
      );
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });
  const changes = detail.before
    ? whatChanged(detail.before, detail.document)
    : null;
  // The clauses with what changed from the version before marked in them:
  // worked out once for an agreement, not each time the screen is drawn.
  const marked = useComputed$(() => {
    // Read once more as this screen is left: the agreement is gone by
    // then, and a fault here kept the screen from being left at all.
    const held = detail as Detail | null;
    const sections =
      held?.before_in_order && held.checked?.summary?.in_order
        ? changesInPlace(held.before_in_order, held.checked.summary.in_order)
        : null;
    return { sections, any: sections ? anyChange(sections) : false };
  });
  const inPlace = marked.value.sections;
  const block = $(() =>
    run(async () => {
      await invoke("agreement_block_sender", { key: row.key });
      return null;
    }),
  );
  const makeLink = $(async () => {
    busy.value = true;
    failed.value = null;
    try {
      link.value = await invoke<string>("agreement_link", { key: row.key });
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });
  const saveFile = $(async () => {
    failed.value = null;
    saved.value = false;
    try {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const path = await save({
        defaultPath: await invoke<string>("agreement_file_name", {
          key: row.key,
        }),
        filters: [
          { name: "Flowsta agreement", extensions: ["flowsta-agreement"] },
        ],
      });
      if (!path) return;
      await invoke("agreement_save_file", { key: row.key, path });
      saved.value = true;
    } catch (e) {
      failed.value = String(e);
    }
  });
  const saveProof = $(async () => {
    failed.value = null;
    proved.value = false;
    try {
      const { save } = await import("@tauri-apps/plugin-dialog");
      const name = await invoke<string>("agreement_file_name", {
        key: row.key,
      });
      const path = await save({
        defaultPath: name.replace(/\.flowsta-agreement$/, ".flowsta-proof"),
        filters: [{ name: "Flowsta proof", extensions: ["flowsta-proof"] }],
      });
      if (!path) return;
      await invoke("agreement_save_proof", { key: row.key, path });
      proved.value = true;
    } catch (e) {
      failed.value = String(e);
    }
  });
  // Addresses on a draft: people invited by email when it is sent.
  const places = useSignal<
    { email: string; role: string; state: string; without_waiting?: boolean }[]
  >([]);
  // "They can open it without waiting": the sender's choice, off unless ticked.
  const withoutWaiting = useSignal(false);
  const loadPlaces = $(async () => {
    if (row.state !== "draft") return;
    places.value = await invoke<
      {
        email: string;
        role: string;
        state: string;
        without_waiting?: boolean;
      }[]
    >("agreement_email_places", { key: row.key }).catch(() => []);
  });
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(() => {
    loadPlaces();
  });
  const noted = places.value.filter((p) => p.state === "to_send");
  const invited = places.value.filter((p) => p.state === "sent");
  const emailWork = $(async (command: string) => {
    busy.value = true;
    failed.value = null;
    try {
      await invoke(
        command,
        command === "agreement_email_send"
          ? {
              key: row.key,
              withoutWaiting:
                withoutWaiting.value &&
                places.value.filter((p) => p.state === "to_send").length === 1,
            }
          : { key: row.key },
      );
      await loadPlaces();
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });

  // Who pays for the signatures, for the maker of a draft on a paid plan.
  const canCover = useSignal(false);
  const coverAll = useSignal(
    (detail.document as { cover?: { when?: string } } | null)?.cover?.when ===
      "always",
  );
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    if (row.state !== "draft") return;
    canCover.value = await invoke<boolean>(
      "agreement_can_cover_everyone",
    ).catch(() => false);
  });
  const setCover = $(async (everyone: boolean) => {
    busy.value = true;
    failed.value = null;
    try {
      const next = { ...(detail.document as Record<string, unknown>) };
      if (everyone)
        next.cover = {
          when: "always",
          up_to: Math.max(1, row.parties.length - 1),
        };
      else delete next.cover;
      await invoke("agreement_save_draft", { key: row.key, document: next });
      coverAll.value = everyone;
      // What it costs to sign depends on who pays: read again.
      await onChanged$(row.key);
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });

  const deleteDraft = $(() =>
    run(async () => {
      await invoke("agreement_delete_draft", { key: row.key });
      return null;
    }),
  );

  return (
    <>
      <PrintSheet detail={detail} now={now} />
      <div
        class="flex flex-col gap-5 print:hidden"
        data-testid="agreement-reading"
      >
        <div class="flex flex-col gap-2">
          {/* A draft being made is a step of making it: Back is with its buttons. */}
          {!(row.state === "draft" && row.made_by_me) && (
            <div>
              <Button
                kind="quiet"
                onClick$={onBack$}
                data-testid="agreement-back"
                class="-ml-3"
              >
                All agreements
              </Button>
            </div>
          )}
          <div class="flex flex-wrap items-start justify-between gap-4">
            <h1 class="min-w-0 break-words text-[32px] font-extrabold leading-tight text-fg">
              {row.title}
            </h1>
            <StateMark mark={state.mark} class="mt-3">
              {state.label}
            </StateMark>
          </div>
          {row.state === "draft" && row.made_by_me && (
            <div class="flex flex-col gap-2" data-testid="agreement-step">
              <Steps
                at={4}
                can={[2, 3]}
                disabled={busy.value}
                onGo$={(to) => onEdit$(to === 2 ? 2 : 3)}
              />
              <p class="text-[15px] text-fg-2">
                Check it, then send it. Nothing is sent until you do.
              </p>
            </div>
          )}
          <p class="text-[15px] text-fg-2">
            {row.made_by_me
              ? "Titled by you."
              : "Titled by its author, not by the Vault."}
            {row.drafted_by
              ? ` Drafted by ${row.drafted_by}: read the summary below.`
              : row.written_by_program
                ? " Written by a program: read the summary below."
                : detail.brought_from
                  ? ` Its words were brought in from ${detail.brought_from.name}.`
                  : ""}
          </p>
        </div>

        {failed.value && (
          <Alert
            tone="warn"
            title="That did not work"
            data-testid="agreement-failed"
          >
            {failed.value}
          </Alert>
        )}

        {row.newer && (
          <Alert
            tone="info"
            title="There is a newer version of this agreement"
            data-testid="agreement-newer"
          >
            {row.state === "replaced"
              ? "This version was replaced. A signature is on one exact version and never moves to another."
              : "This version stands until the newer one is signed."}
            <div class="mt-3">
              <Button
                kind="secondary"
                onClick$={() => onChanged$(row.newer)}
                data-testid="agreement-open-newer"
              >
                Open the newer version
              </Button>
            </div>
          </Alert>
        )}

        {row.replaces && (
          <Card data-testid="agreement-changes">
            <SectionLabel>What changed from the version before</SectionLabel>
            {detail.before_passed_over && (
              <Alert
                tone="warn"
                title="This is compared with an older version"
                data-testid="agreement-before-passed-over"
              >
                The version it says it replaces was already replaced by another
                one that is in force. What is marked here is what differs from
                that older version, not from the one in force now. Read every
                clause before you sign.
              </Alert>
            )}
            {changes === null ? (
              <p class="text-[15px] text-fg">
                This is a new version of an agreement. The version before it is
                not in this Vault, so what changed cannot be shown.
              </p>
            ) : changes.length === 0 ? (
              <p class="text-[15px] text-fg">
                Nothing in what it says. It was sent again as a new version.
              </p>
            ) : (
              <ul class="flex list-disc flex-col gap-1.5 pl-5 text-[15px] text-fg">
                {changes.map((line) => (
                  <li key={line}>{line}</li>
                ))}
              </ul>
            )}
            {changes !== null && (
              <div class="flex justify-end">
                <Button
                  kind="quiet"
                  onClick$={() => onChanged$(row.replaces)}
                  data-testid="agreement-open-before"
                >
                  See the version before
                </Button>
              </div>
            )}
          </Card>
        )}

        {row.second_use_at !== null && (
          <Alert
            tone="warn"
            title="This invite was used a second time"
            data-testid="agreement-second-use"
          >
            On{" "}
            {new Date(row.second_use_at).toLocaleDateString(undefined, {
              day: "numeric",
              month: "long",
              year: "numeric",
            })}{" "}
            the link you emailed was opened again, by someone else. It already
            made an agreement with the first person who opened it. You have
            signed nothing with this one.
            <div class="mt-3 flex flex-wrap justify-end gap-2.5">
              <Button
                kind="secondary"
                disabled={busy.value}
                data-testid="agreement-second-use-block"
                onClick$={block}
              >
                Block this identity
              </Button>
              {open && row.made_by_me && (
                <Button
                  kind="primary"
                  disabled={busy.value}
                  data-testid="agreement-second-use-withdraw"
                  onClick$={() => act("withdraw")}
                >
                  Withdraw it
                </Button>
              )}
            </div>
          </Alert>
        )}

        {row.request && (
          <Alert
            tone="info"
            title="From someone you have not dealt with before"
            data-testid="agreement-request"
          >
            This identity has not agreed anything with you before. If you do not
            know them you can block them: nothing they send reaches you again,
            and they are not told.
            <div class="mt-3">
              <Button
                kind="secondary"
                disabled={busy.value}
                data-testid="agreement-block"
                onClick$={block}
              >
                Block this identity
              </Button>
            </div>
          </Alert>
        )}

        {!checked.ok && (
          <Alert
            tone="warn"
            title="This draft is not a valid agreement yet"
            data-testid="agreement-problems"
          >
            <ul class="flex list-disc flex-col gap-1 pl-5">
              {checked.problems.map((p) => (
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
                text={checked.to_give_back}
                label="Copy this to give back to whoever wrote it"
              />
            </div>
          </Alert>
        )}

        {summary && summary.which_wins.length > 0 && (
          <Alert
            tone="info"
            title={summary.which_wins[0]}
            data-testid="agreement-which-wins"
          >
            {summary.which_wins.slice(1).join(" ")}
          </Alert>
        )}

        {row.parties.length > 0 && (
          <Card data-testid="agreement-parties">
            <SectionLabel>Who is agreeing</SectionLabel>
            <div class="flex flex-col gap-2.5">
              {row.parties.map((p) => (
                <Inset key={p.role + p.who} selected={p.is_me}>
                  <div class="flex items-center justify-between gap-4">
                    <div class="flex min-w-0 flex-col gap-0.5">
                      <span class="break-words text-[15px] font-bold text-fg">
                        {p.is_me
                          ? p.name
                            ? `You (${p.name})`
                            : "You"
                          : p.kind === "open"
                            ? p.who || "Not named yet"
                            : p.kind === "team"
                              ? `A team (${p.who.slice(0, 8)})`
                              : (p.name ?? short(p.who))}
                      </span>
                      <span class="text-[13px] text-fg-2">
                        {p.role.replace(/_/g, " ")}
                        {p.delivery ? ` · ${DELIVERY[p.delivery]}` : ""}
                      </span>
                      {p.kind === "person" && (p.name || p.is_me) && (
                        <span class="break-all text-[13px] text-fg-2">
                          {short(p.who)}
                        </span>
                      )}
                      {signsForWords(p) && (
                        <span
                          class="break-words text-[13px] text-fg-2"
                          data-testid="agreement-party-signs-for"
                        >
                          {p.is_me ? "You sign" : "Signs"} for{" "}
                          {signsForWords(p)}. The agreement says so; nothing
                          checks it.
                        </span>
                      )}
                      {p.kind === "person" &&
                        row.state !== "draft" &&
                        p.name &&
                        !p.is_me && (
                          <span
                            class="text-[13px] text-fg-2"
                            data-testid="agreement-party-name-from"
                          >
                            {p.signed_as
                              ? "The name they signed with."
                              : "The name they show now. They choose the name they sign with."}
                          </span>
                        )}
                      {(p.asked ?? []).map((ask) => (
                        <span
                          key={ask.by}
                          class="break-words text-[13px] text-fg-2"
                          data-testid="agreement-party-asked"
                        >
                          {askedLine(ask, p.is_me)}
                        </span>
                      ))}
                    </div>
                    <StateMark mark={PARTY_MARK[p.state]}>
                      {PARTY_STATE[p.state]}
                    </StateMark>
                  </div>
                  {open &&
                    me &&
                    !row.request &&
                    p.kind === "person" &&
                    !p.is_me &&
                    p.state === "waiting" &&
                    (askingWho.value === p.who ? (
                      <div
                        class="mt-2.5 flex flex-col gap-2.5"
                        data-testid="agreement-ask-name-open"
                      >
                        <Field
                          label="The name you would like them to sign with"
                          value={askingName.value}
                          onInput$={(v) => (askingName.value = v)}
                          data-testid="agreement-ask-name-field"
                        />
                        <p class="text-[13px] text-fg-2">
                          They see this when they open it to sign. The name they
                          sign with is still theirs to choose.
                        </p>
                        <div class="flex flex-wrap justify-end gap-2.5">
                          <Button
                            kind="quiet"
                            disabled={busy.value}
                            onClick$={() => (askingWho.value = null)}
                          >
                            Cancel
                          </Button>
                          <Button
                            disabled={
                              busy.value || askingName.value.trim() === ""
                            }
                            onClick$={askName}
                            data-testid="agreement-ask-name-send"
                          >
                            Ask
                          </Button>
                        </div>
                      </div>
                    ) : (
                      <div class="mt-1 flex justify-end">
                        <Button
                          kind="quiet"
                          disabled={busy.value}
                          onClick$={() => {
                            askingWho.value = p.who;
                            askingName.value = "";
                          }}
                          data-testid="agreement-ask-name"
                        >
                          Ask them to change their name
                        </Button>
                      </div>
                    ))}
                </Inset>
              ))}
            </div>
          </Card>
        )}

        {(detail.promises?.length ?? 0) === 0 &&
          (summary?.promised?.length ?? 0) > 0 && (
            <Card data-testid="agreement-promised">
              <SectionLabel>What is promised</SectionLabel>
              <ul class="flex list-disc flex-col gap-1.5 pl-5 text-[15px] text-fg">
                {(summary?.promised ?? []).map((line) => (
                  <li key={line}>{line}</li>
                ))}
              </ul>
            </Card>
          )}

        {(detail.promises?.length ?? 0) > 0 && (
          <Promises
            agreement={row.key}
            promises={detail.promises ?? []}
            sentences={summary?.promised ?? []}
            parties={row.parties}
          />
        )}

        {detail.team && (
          <Card data-testid="agreement-team">
            <SectionLabel>How this team works</SectionLabel>
            {detail.team.tools.length > 0 && (
              <div class="flex flex-col gap-2.5">
                {detail.team.tools.map((tool) => (
                  <ToolRow
                    key={tool.tool}
                    tool={tool}
                    line=""
                    who={tool.pause ? whoText(tool.pause, "", []) : ""}
                    busy={null}
                    onPause$={$(() => {})}
                  />
                ))}
              </div>
            )}
            {detail.team.later.length > 0 && (
              <details data-testid="agreement-team-later">
                <summary class="v-focus cursor-pointer list-none rounded-xl text-[13px] font-bold text-fg-2">
                  What changes later
                </summary>
                <div class="mt-2 flex flex-col gap-2">
                  {detail.team.later.map((later) => (
                    <span key={later.id} class="text-[13px] text-fg-2">
                      {later.says}
                    </span>
                  ))}
                </div>
              </details>
            )}
            <details>
              <summary class="v-focus cursor-pointer list-none rounded-xl text-[13px] font-bold text-fg-2">
                If you leave or are removed
              </summary>
              <div class="mt-2 flex flex-col gap-2">
                {[
                  ...leavingSentences(detail.team.keeping, "you"),
                  ...endingSentences(detail.team.keeping),
                ].map((sentence) => (
                  <span key={sentence} class="text-[13px] text-fg-2">
                    {sentence}
                  </span>
                ))}
              </div>
            </details>
          </Card>
        )}

        {summary?.in_order && summary.in_order.length > 0 && (
          <Card data-testid="agreement-in-order">
            <SectionLabel>What it says, clause by clause</SectionLabel>
            {row.replaces && changes !== null && !inPlace && (
              <span
                class="text-[14px] text-fg-2"
                data-testid="agreement-changes-not-marked"
              >
                The changes from the version before cannot be marked in the
                clauses here. Read every clause.
              </span>
            )}
            {inPlace && (
              <div class="flex flex-wrap items-center justify-between gap-2.5">
                <span
                  class="text-[14px] text-fg-2"
                  data-testid="agreement-changes-in-place"
                >
                  {!marked.value.any
                    ? "No words in the clauses changed from the version before."
                    : showChanges.value
                      ? "Changes from the version before are marked: new words are underlined, words taken out are struck through."
                      : "This version as it reads, without the marks."}
                </span>
                {marked.value.any && (
                  <Button
                    kind="quiet"
                    onClick$={() => (showChanges.value = !showChanges.value)}
                    data-testid="agreement-changes-toggle"
                  >
                    {showChanges.value
                      ? "Hide the changes"
                      : "Show the changes"}
                  </Button>
                )}
              </div>
            )}
            <ClauseList
              sections={
                inPlace && showChanges.value ? inPlace : summary.in_order
              }
              terms={summary.terms}
              tagged
              comments={row.comments}
              news={row.news}
            />
            <Comments
              news={row.news}
              said={(row.comments ?? []).filter(
                (one) =>
                  one.on === 0 ||
                  !summary.in_order!.some((s) => s.number === one.on),
              )}
            />
            {row.can_comment &&
              (commenting.value ? (
                <div
                  class="flex flex-col gap-2.5"
                  data-testid="agreement-comment-open"
                >
                  <label class="flex flex-col gap-1.5">
                    <span class="text-[13px] font-bold text-fg-2">
                      What it is about
                    </span>
                    <select
                      class="v-focus min-h-12 w-full rounded-full border border-control-line bg-field px-[18px] text-base text-fg"
                      data-testid="agreement-comment-on"
                      onChange$={(_, el) =>
                        (commentOn.value = Number(el.value))
                      }
                    >
                      <option value="0" selected={commentOn.value === 0}>
                        The whole agreement
                      </option>
                      {summary.in_order.map((s) => (
                        <option
                          key={s.number}
                          value={String(s.number)}
                          selected={commentOn.value === s.number}
                        >
                          {`${s.number}. ${s.heading ?? ""}`}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label class="flex flex-col gap-1.5">
                    <span class="text-[13px] font-bold text-fg-2">
                      Your comment
                    </span>
                    <textarea
                      rows={3}
                      maxLength={MAX_COMMENT}
                      value={commentText.value}
                      class="v-focus w-full rounded-[18px] border border-control-line bg-field px-[18px] py-3 text-base text-fg"
                      data-testid="agreement-comment-field"
                      onInput$={(_, el) => (commentText.value = el.value)}
                    />
                  </label>
                  <p class="text-[13px] text-fg-2">
                    Everyone in this agreement sees it. It is not part of what
                    anyone signs.
                  </p>
                  <div class="flex flex-wrap justify-end gap-2.5">
                    <Button
                      kind="quiet"
                      disabled={busy.value}
                      onClick$={() => (commenting.value = false)}
                    >
                      Cancel
                    </Button>
                    <Button
                      disabled={busy.value || commentText.value.trim() === ""}
                      onClick$={comment}
                      data-testid="agreement-comment-send"
                    >
                      Send
                    </Button>
                  </div>
                </div>
              ) : (
                <div class="flex justify-end">
                  <Button
                    kind="quiet"
                    disabled={busy.value}
                    onClick$={() => {
                      commentOn.value = 0;
                      commentText.value = "";
                      commenting.value = true;
                    }}
                    data-testid="agreement-comment"
                  >
                    Comment
                  </Button>
                </div>
              ))}
          </Card>
        )}

        {summary && (
          <Card data-testid="agreement-enforced">
            {(summary.in_order ? outsideClauses(summary) : summary.enforced)
              .length > 0 && (
              <>
                <SectionLabel>What the Vault enforces</SectionLabel>
                <ul class="flex list-disc flex-col gap-1.5 pl-5 text-[15px] text-fg">
                  {(summary.in_order
                    ? outsideClauses(summary)
                    : summary.enforced
                  ).map((line) => (
                    <li key={line}>{line}</li>
                  ))}
                </ul>
              </>
            )}
            {!summary.in_order && summary.ais.length > 0 && (
              <>
                <SectionLabel>AIs named in it</SectionLabel>
                <ul class="flex list-disc flex-col gap-1.5 pl-5 text-[15px] text-fg">
                  {summary.ais.map((line) => (
                    <li key={line}>{line}</li>
                  ))}
                </ul>
              </>
            )}
            <SectionLabel>How public it is</SectionLabel>
            <p class="text-[15px] text-fg">{summary.public}</p>
            {sealOf(seal.value) && (
              <div class="flex flex-wrap items-center gap-3">
                <p class="text-[13px] text-fg-2" data-testid="agreement-seal">
                  {sealWaits.value
                    ? "The public record could not be reached just now. Your seal goes on it as soon as it can."
                    : sealOf(seal.value)}
                </p>
                {seal.value?.state === "waiting" && !sealWaits.value && (
                  <Button
                    disabled={busy.value}
                    onClick$={sealNow}
                    data-testid="agreement-seal-now"
                  >
                    Seal now
                  </Button>
                )}
              </div>
            )}
          </Card>
        )}

        {summary &&
          (summary.in_order
            ? summary.attachments.length > 0 ||
              (row.state === "draft" && (summary.references?.length ?? 0) > 0)
            : summary.written.length > 0 || summary.attachments.length > 0) && (
            <Card data-testid="agreement-written">
              {!summary.in_order && (
                <SectionLabel>What the author wrote</SectionLabel>
              )}
              {summary.in_order
                ? null
                : summary.written.map((w, i) => (
                    <div key={i} class="flex flex-col gap-1">
                      {w.heading && (
                        <span class="text-[15px] font-bold text-fg">
                          {w.heading}
                        </span>
                      )}
                      <p class="whitespace-pre-wrap break-words text-[15px] text-fg">
                        {w.text}
                      </p>
                    </div>
                  ))}
              {row.state === "draft" &&
                (summary.references?.length ?? 0) > 0 && (
                  <>
                    <SectionLabel>References between clauses</SectionLabel>
                    <ul
                      class="flex list-disc flex-col gap-1.5 pl-5 text-[14px] text-fg-2"
                      data-testid="agreement-references"
                    >
                      {(summary.references ?? []).map((r, i) => (
                        <li key={i} class="break-words">
                          {referredLine(r)}
                        </li>
                      ))}
                    </ul>
                  </>
                )}
              {summary.attachments.length > 0 && (
                <>
                  <SectionLabel>Attached files</SectionLabel>
                  {summary.attachments.map((a) => (
                    <div
                      key={a.name}
                      class="flex flex-wrap items-center justify-between gap-2.5"
                    >
                      <div class="flex min-w-0 flex-col">
                        <span class="text-[15px] font-bold text-fg">
                          {a.name}
                        </span>
                        <span class="break-all font-mono text-[12px] text-fg-2">
                          {a.sha256}
                        </span>
                        {notTheFile.value === a.name && (
                          <span
                            class="text-[13px] text-fg"
                            data-testid="agreement-attachment-differs"
                          >
                            {copySays.value}
                          </span>
                        )}
                      </div>
                      {seen.value.includes(a.sha256) ? (
                        <StateMark mark="ok">Your copy matches</StateMark>
                      ) : (
                        <Button
                          onClick$={() => checkCopy(a.name, a.sha256)}
                          data-testid="agreement-attachment-check"
                        >
                          Check my copy
                        </Button>
                      )}
                    </div>
                  ))}
                </>
              )}
            </Card>
          )}

        {summary && shownNotes(summary.notes).length > 0 && (
          <Alert
            tone="info"
            title="About this document"
            data-testid="agreement-notes"
          >
            {shownNotes(summary.notes).join(" ")}
          </Alert>
        )}

        {missing.value.length > 0 && (
          <Alert
            tone="warn"
            title="Not ready yet"
            data-testid="agreement-missing"
          >
            <ul class="flex list-disc flex-col gap-1 pl-5">
              {missing.value.map((p) => (
                <li key={p.at + p.says}>
                  {p.at} {p.says}
                </li>
              ))}
            </ul>
          </Alert>
        )}

        {row.state === "draft" && invited.length > 0 && (
          <Card data-testid="agreement-invited">
            <p class="text-[15px] font-bold text-fg">
              Waiting for {invited.map((p) => p.email).join(", ")} to open the
              invite
            </p>
            <p class="text-sm text-fg-2">
              Then it goes to them to sign, and you sign too.
            </p>
            {invited.every((p) => p.without_waiting) ? (
              <p class="text-sm text-fg-2" data-testid="agreement-no-wait">
                They can open it without waiting for your Vault.
              </p>
            ) : (
              <p class="text-sm text-fg-2" data-testid="agreement-keep-running">
                Keep Flowsta Vault running and it reaches them the moment they
                open it. Locked is fine.
              </p>
            )}
            <div class="flex flex-wrap justify-end gap-2.5">
              <Button
                kind="quiet"
                disabled={busy.value}
                onClick$={deleteDraft}
                data-testid="agreement-delete-draft"
              >
                Delete draft
              </Button>
              <Button
                disabled={busy.value}
                onClick$={() => emailWork("agreement_email_take_back")}
                data-testid="agreement-take-back-invite"
              >
                Take back to edit
              </Button>
            </div>
          </Card>
        )}

        {row.state === "draft" && invited.length === 0 && noted.length > 0 && (
          <Card data-testid="agreement-to-invite">
            <p class="text-sm text-fg-2">
              {noted.map((p) => p.email).join(", ")} will get an email invite.
              Once opened, it goes to them to sign, and you sign too.
            </p>
            {noted.length === 1 && (
              <label class="flex items-center gap-2 text-sm text-fg">
                <input
                  type="checkbox"
                  checked={withoutWaiting.value}
                  onChange$={(_, el) => (withoutWaiting.value = el.checked)}
                  data-testid="agreement-without-waiting"
                />
                They can open it without waiting
              </label>
            )}
            {noted.length === 1 && withoutWaiting.value && (
              <p
                class="text-sm text-fg-2"
                data-testid="agreement-without-waiting-says"
              >
                Your Vault can be closed. The email holds the key, so anyone who
                can read that email could read this, Flowsta's mail service
                included.
              </p>
            )}
            <div class="flex flex-wrap justify-end gap-2.5">
              <Button
                kind="quiet"
                disabled={busy.value}
                onClick$={deleteDraft}
                data-testid="agreement-delete-draft"
              >
                Delete draft
              </Button>
              <Button
                disabled={busy.value}
                onClick$={() => onEdit$(3)}
                data-testid="agreement-edit-draft"
              >
                Back
              </Button>
              <Button
                kind="primary"
                disabled={busy.value || !checked.ok}
                onClick$={() => emailWork("agreement_email_send")}
                data-testid="agreement-send-invite"
              >
                Send invite
              </Button>
            </div>
          </Card>
        )}

        {row.state === "draft" &&
          invited.length === 0 &&
          noted.length === 0 && (
            <Card data-testid="agreement-draft-actions">
              {canCover.value && (
                <label class="flex flex-col gap-1.5">
                  <span class="text-[13px] font-bold text-fg-2">
                    Who pays for the signatures
                  </span>
                  <select
                    class="v-focus min-h-12 w-full rounded-full border border-control-line bg-field px-[18px] text-base text-fg"
                    value={coverAll.value ? "me" : "each"}
                    disabled={busy.value}
                    onChange$={(_, el) => setCover(el.value === "me")}
                    data-testid="agreement-cover"
                  >
                    <option value="each" selected={!coverAll.value}>
                      Each person their own; yours covers anyone who has run out
                    </option>
                    <option value="me" selected={coverAll.value}>
                      I cover everyone's signatures on this agreement
                    </option>
                  </select>
                </label>
              )}
              {heldOpen && (
                <p class="text-sm text-fg-2">
                  A party is not named yet. You can send it now; nobody's
                  signature counts until they are named and you have approved
                  that version.
                </p>
              )}
              {out && (
                <Alert
                  tone="warn"
                  title={out.title}
                  data-testid="agreement-out"
                >
                  You can send it without signing yet. {out.says}{" "}
                  <a
                    href="https://flowsta.com/dashboard/premium"
                    target="_blank"
                    rel="noopener"
                    class="font-bold text-link underline hover:text-link-hover"
                  >
                    Upgrade
                  </a>
                  {holding.length > 0 && (
                    <p class="mt-2" data-testid="agreement-held-for">
                      Held for:{" "}
                      {holding.map((held, i) => (
                        <span key={held.key}>
                          {i > 0 && ", "}
                          <button
                            type="button"
                            class="v-focus font-bold text-link underline hover:text-link-hover"
                            onClick$={() => onChanged$(held.key)}
                          >
                            {held.title}
                          </button>
                        </span>
                      ))}
                    </p>
                  )}
                </Alert>
              )}
              {cost && !heldOpen && (
                <p
                  class="text-right text-[13px] text-fg-2"
                  data-testid="agreement-cost"
                >
                  {cost}
                </p>
              )}
              <div class="flex flex-wrap justify-end gap-2.5">
                <Button
                  kind="quiet"
                  disabled={busy.value}
                  onClick$={() => (moreSending.value = !moreSending.value)}
                  data-testid="agreement-send-more"
                >
                  More
                </Button>
                <Button
                  disabled={busy.value}
                  onClick$={() => onEdit$(3)}
                  data-testid="agreement-edit-draft"
                >
                  Back
                </Button>
                {heldOpen || out ? (
                  <Button
                    kind="primary"
                    disabled={busy.value || !checked.ok}
                    onClick$={() => makeFinal(false)}
                    data-testid="agreement-send-unsigned"
                  >
                    Send without signing yet
                  </Button>
                ) : (
                  <Button
                    kind="primary"
                    disabled={busy.value || !checked.ok}
                    onClick$={() => makeFinal(true)}
                    data-testid="agreement-sign-and-send"
                  >
                    Sign and send
                  </Button>
                )}
              </div>
              {moreSending.value && (
                <Inset>
                  <div
                    class="flex flex-col gap-2.5"
                    data-testid="agreement-send-more-open"
                  >
                    {checked.ok && !heldOpen && !out && (
                      <Field
                        label="Your name as you sign it"
                        value={statedName.value}
                        onInput$={(v) => (statedName.value = v)}
                        autocomplete="name"
                        data-testid="agreement-stated-name"
                      />
                    )}
                    <div class="flex flex-wrap justify-end gap-2.5">
                      <Button
                        kind="quiet"
                        onClick$={() =>
                          invoke("agreement_print").catch(
                            (e) => (failed.value = String(e)),
                          )
                        }
                        data-testid="agreement-print-draft"
                      >
                        Print or save as PDF
                      </Button>
                      <Button
                        kind="quiet"
                        disabled={busy.value}
                        onClick$={deleteDraft}
                        data-testid="agreement-delete-draft"
                      >
                        Delete draft
                      </Button>
                      {!heldOpen && !out && (
                        <Button
                          disabled={busy.value || !checked.ok}
                          onClick$={() => makeFinal(false)}
                          data-testid="agreement-send-unsigned"
                        >
                          Send without signing yet
                        </Button>
                      )}
                    </div>
                  </div>
                </Inset>
              )}
            </Card>
          )}

        {open && me?.state === "waiting" && (
          <Card data-testid="agreement-sign-actions">
            <Field
              label="Your name as you sign it"
              value={statedName.value}
              onInput$={(v) => (statedName.value = v)}
              autocomplete="name"
              data-testid="agreement-stated-name"
            />
            {signsForWords(me) && (
              <span
                class="break-words text-[14px] text-fg-2"
                data-testid="agreement-sign-for"
              >
                This agreement says you sign for {signsForWords(me)}. The
                signature is your own.
              </span>
            )}
            {(me.asked ?? [])
              .filter((ask) => ask.name !== statedName.value)
              .map((ask) => (
                <div
                  key={ask.by}
                  class="flex flex-wrap items-center justify-between gap-2.5"
                  data-testid="agreement-name-asked"
                >
                  <span class="break-words text-[14px] text-fg-2">
                    {askedLine(ask, true)}
                  </span>
                  <Button
                    kind="quiet"
                    disabled={busy.value}
                    onClick$={() => (statedName.value = ask.name)}
                    data-testid="agreement-use-asked-name"
                  >
                    Use this name
                  </Button>
                </div>
              ))}
            {out && (
              <Alert tone="warn" title={out.title} data-testid="agreement-out">
                {out.says}{" "}
                <a
                  href="https://flowsta.com/dashboard/premium"
                  target="_blank"
                  rel="noopener"
                  class="font-bold text-link underline hover:text-link-hover"
                >
                  Upgrade
                </a>
                {holding.length > 0 && (
                  <p class="mt-2" data-testid="agreement-held-for">
                    Held for:{" "}
                    {holding.map((held, i) => (
                      <span key={held.key}>
                        {i > 0 && ", "}
                        <button
                          type="button"
                          class="v-focus font-bold text-link underline hover:text-link-hover"
                          onClick$={() => onChanged$(held.key)}
                        >
                          {held.title}
                        </button>
                      </span>
                    ))}
                  </p>
                )}
              </Alert>
            )}
            {toCheck.length > 0 && (
              <p
                class="text-right text-[13px] text-fg-2"
                data-testid="agreement-attachments-left"
              >
                Check your copy of each attached file before you sign.
              </p>
            )}
            {cost && (
              <p
                class="text-right text-[13px] text-fg-2"
                data-testid="agreement-cost"
              >
                {cost}
              </p>
            )}
            <div class="flex flex-wrap justify-end gap-2.5">
              <Button
                disabled={busy.value}
                onClick$={() => act("decline")}
                data-testid="agreement-decline"
              >
                Decline
              </Button>
              <Button
                kind="primary"
                disabled={busy.value || heldOpen || !!out || toCheck.length > 0}
                onClick$={() => act("sign")}
                data-testid="agreement-sign"
              >
                Sign
              </Button>
            </div>
          </Card>
        )}

        {open && row.made_by_me && (
          <div class="flex justify-end">
            <Button
              kind="quiet"
              disabled={busy.value}
              onClick$={() => act("withdraw")}
              data-testid="agreement-withdraw"
            >
              Withdraw this agreement
            </Button>
          </div>
        )}

        {row.state !== "draft" && !row.request && (
          <div class="flex flex-col items-end gap-2.5">
            <div class="flex flex-wrap justify-end gap-2.5">
              {SUGGEST_IN.includes(row.state) && !row.newer && (
                <Button
                  kind="quiet"
                  disabled={busy.value}
                  onClick$={suggest}
                  data-testid="agreement-suggest"
                >
                  Suggest a change
                </Button>
              )}
              {PROVE_IN.includes(row.state) && (
                <Button
                  kind="quiet"
                  onClick$={saveProof}
                  data-testid="agreement-prove"
                >
                  Prove this agreement
                </Button>
              )}
              <Button
                kind="quiet"
                onClick$={() =>
                  invoke("agreement_print").catch(
                    (e) => (failed.value = String(e)),
                  )
                }
                data-testid="agreement-print"
              >
                Print or save as PDF
              </Button>
              <Button
                kind="quiet"
                onClick$={() => (otherWays.value = !otherWays.value)}
                data-testid="agreement-other-ways"
              >
                Send another way
              </Button>
            </div>
            {proved.value && (
              <span
                class="text-[13px] text-fg-2"
                data-testid="agreement-proved"
              >
                Saved. Whoever you hand it to can check it with no account. It
                holds the whole agreement, so hand it only to someone who may
                read it.
              </span>
            )}
            {otherWays.value && (
              <Card data-testid="agreement-other-ways-open">
                <Inset>
                  <div class="flex flex-wrap items-center justify-between gap-4">
                    <span class="min-w-0 flex-1 text-[13px] text-fg-2">
                      A link, for someone without Flowsta Vault. Anyone who
                      holds the link can read this agreement. It works for 30
                      days.
                    </span>
                    {link.value ? (
                      <CopyButton text={link.value} label="Copy the link" />
                    ) : (
                      <Button
                        disabled={busy.value}
                        onClick$={makeLink}
                        data-testid="agreement-make-link"
                      >
                        Make a link
                      </Button>
                    )}
                  </div>
                </Inset>
                <Inset>
                  <div class="flex flex-wrap items-center justify-between gap-4">
                    <span class="min-w-0 flex-1 text-[13px] text-fg-2">
                      {saved.value
                        ? "Saved. Send the file yourself; the other person opens it in their Vault."
                        : "A file you send yourself. No server takes part."}
                    </span>
                    <Button
                      onClick$={saveFile}
                      data-testid="agreement-save-file"
                    >
                      Save as a file
                    </Button>
                  </div>
                </Inset>
              </Card>
            )}
          </div>
        )}

        {detail.review &&
          (detail.review.waits_for_me ? (
            <Alert
              tone="info"
              title="Time to look at this again"
              data-testid="agreement-review-due"
            >
              <div class="flex flex-wrap items-center justify-between gap-2.5">
                <span class="min-w-0 flex-1">
                  {reviewLine(detail.review)} It stays in force either way.
                </span>
                <Button
                  disabled={busy.value}
                  onClick$={() => act("review")}
                  data-testid="agreement-review"
                >
                  I have looked at it again
                </Button>
              </div>
            </Alert>
          ) : (
            <p
              class="text-[13px] text-fg-2"
              data-testid="agreement-review-line"
            >
              {reviewLine(detail.review)}
            </p>
          ))}

        {row.state === "in_force" && me && (
          <div class="flex justify-end">
            <Button
              kind="quiet"
              disabled={busy.value}
              onClick$={() => act("end")}
              data-testid="agreement-end"
            >
              End this agreement
            </Button>
          </div>
        )}
      </div>
    </>
  );
});
