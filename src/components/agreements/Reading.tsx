/**
 * One agreement, on one page for reading, signing and what comes after,
 * always in the same order: its title, state and dates with one "More"
 * menu for what is seldom needed; who is agreeing, a pill for each party;
 * a notice only when there is one; what it says, clause by clause, with
 * the Vault's own words marked apart from the author's; one card beside
 * the text for the thing to do now; then what has happened and what the
 * public can see. What cannot be undone asks once more.
 */
import {
  $,
  component$,
  useComputed$,
  useSignal,
  useVisibleTask$,
  type QRL,
} from "@builder.io/qwik";
import { StillWorking } from "~/components/ui/StillWorking";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Pick } from "~/components/ui/Pick";
import { Card, SectionLabel } from "~/components/ui/Card";
import { CopyButton } from "~/components/ui/CopyButton";
import { Dialog } from "~/components/ui/Dialog";
import { MenuItem, MenuRule, MoreMenu } from "~/components/ui/MoreMenu";
import { Field } from "~/components/ui/Field";
import { StateMark } from "~/components/ui/StateMark";
import {
  askedLine,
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
import { ClauseList, Comments, SayForm } from "./ClauseList";
import { Parties } from "./Parties";
import { asksAgain, doNow, happenedLines, restCard, subLine, writtenBy, type Asking } from "~/lib/agreement-reading";
import { TeamWords } from "~/components/teams/TeamWords";
import { ToolRow } from "~/components/teams/ToolRow";
import { endingSentences, leavingSentences, whoText } from "~/lib/teams";
import { localDay } from "~/lib/dates";

/** The states in which a new version can be suggested. */
const SUGGEST_IN = ["waiting", "partly_signed", "in_force", "ending"];

/** The states in which there is something to prove. */
const PROVE_IN = ["in_force", "ending", "ended", "replaced"];

/** A card beside the text. */
const SIDE = "!gap-3.5 !px-5 !py-5";

const short = fullDid;

/** What the public can see, as its first sentence and the rest. */
const publicParts = (says: string): { first: string; rest: string } => {
  const at = says.indexOf(". ");
  return at < 0 ? { first: "", rest: says } : { first: says.slice(0, at), rest: says.slice(at + 2) };
};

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
  // The clause a comment is being written on: 0 for the whole agreement, null for none.
  const commentOn = useSignal<number | null>(null);
  // What is asked once more before it is done.
  const asking = useSignal<Asking | null>(null);
  const commentText = useSignal("");
  const otherWays = useSignal(false);
  // The lists few people read: the AIs named and what refers to what.
  const aboutText = useSignal(false);
  // The last step of making one: what few people need, shown when asked for.
  const link = useSignal<string | null>(null);
  const saved = useSignal(false);
  const proved = useSignal(false);
  const { row, checked } = detail;
  const namedHere = detail.team?.named?.map((one) => ({ ...one, name: row.parties.find((party) => party.who === one.who)?.name }));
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
  const askName = $((whom: string, name: string) =>
    run(async () => {
      await invoke("agreement_ask_name", { key: row.key, whom, name });
      return row.key;
    }),
  );
  const comment = $(() =>
    run(async () => {
      await invoke("agreement_comment", {
        key: row.key,
        on: commentOn.value ?? 0,
        text: commentText.value,
      });
      commentOn.value = null;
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

  // A failure is said beside the card: brought into view, wherever the press was.
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(({ track }) => {
    if (track(() => failed.value))
      document.querySelector('[data-testid="agreement-failed"]')?.scrollIntoView({ block: "nearest" });
  });

  const deleteDraft = $(() =>
    run(async () => {
      await invoke("agreement_delete_draft", { key: row.key });
      return null;
    }),
  );

  const kind = doNow(row, places.value);
  const myDraft = row.state === "draft" && row.made_by_me;
  const written = writtenBy(detail);
  const lines = happenedLines(detail.happened ?? [], detail.promises ?? [], row.parties, now, short);
  const outside = summary ? (summary.in_order ? outsideClauses(summary) : summary.enforced) : [];
  const rest = restCard(row, short);
  const hasPromises = (detail.promises?.length ?? 0) > 0 || (summary?.promised?.length ?? 0) > 0;
  const hasMenu = row.state === "draft" || !row.request;
  const namedAis = summary && !summary.in_order ? summary.ais : [];
  const referred = row.state === "draft" ? (summary?.references ?? []) : [];
  const aboutLabel =
    namedAis.length && referred.length ? "AIs and references" : namedAis.length ? "AIs named in it" : referred.length ? "References between clauses" : "";
  const print = $(() => invoke("agreement_print").catch((e) => (failed.value = String(e))));
  const question = asking.value
    ? asksAgain(
        asking.value,
        // Blocking is about whoever sent it; the rest name everyone else in it.
        asking.value === "block" ? [detail.maker_name ?? ""] : row.parties.filter((p) => !p.is_me).map((p) => p.signed_as || p.name || ""),
      )
    : null;

  // The attached files, each with "Check my copy": in the signing card
  // while they hold back Sign, under the text otherwise.
  const attached = () =>
    (summary?.attachments ?? []).map((a) => (
      <div key={a.name} class="flex flex-col gap-1.5" data-testid="agreement-attachment" title={a.sha256}>
        <div class="flex items-center justify-between gap-3">
          <div class="flex min-w-0 flex-col">
            <span class="text-base font-semibold text-fg [overflow-wrap:anywhere]">{a.name}</span>
            <span class="text-[14.5px] text-fg-2">{seen.value.includes(a.sha256) ? "Your copy matches" : kind === "sign" ? "Check your copy before you sign" : "Check that your copy is the same file"}</span>
          </div>
          {seen.value.includes(a.sha256) ? (
            <span class="flex-none text-ok" data-testid="agreement-attachment-matches">
              <svg aria-hidden="true" width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round">
                <path d="M5 12l5 5 9-10" />
              </svg>
            </span>
          ) : (
            <Button onClick$={() => checkCopy(a.name, a.sha256)} data-testid="agreement-attachment-check">
              Check
            </Button>
          )}
        </div>
        {notTheFile.value === a.name && (
          <span class="text-[14px] text-fg" data-testid="agreement-attachment-differs">
            {copySays.value}
          </span>
        )}
      </div>
    ));

  // No signature left this month: what to do about it, and what holds them.
  const outOf = (first: string) =>
    out && (
      <Alert tone="warn" title={out.title} data-testid="agreement-out">
        {first}
        {out.says}{" "}
        <a href="/plan/" class="font-bold text-link underline hover:text-link-hover">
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
    );

  return (
    <>
      <PrintSheet detail={detail} now={now} />
      <div class="flex flex-col gap-5 print:hidden" data-testid="agreement-reading">
        <div class="flex flex-col gap-3.5">
          <button
              type="button"
              onClick$={onBack$}
              data-testid="agreement-back"
              class="v-focus -ml-2 flex min-h-11 items-center gap-1 self-start rounded-full px-2 text-[15.5px] font-medium text-fg-2 hover:text-fg"
            >
              <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                <path d="M15 5l-7 7 7 7" />
              </svg>
              Agreements
          </button>
          <div class="flex flex-wrap items-start justify-between gap-3.5">
            <div class="min-w-0 flex-[1_1_300px]">
              <h1 class="m-0 text-[clamp(28px,3.6vw,38px)] font-bold leading-tight tracking-[-0.03em] text-fg [overflow-wrap:anywhere]">
                {row.title}
              </h1>
              <p class="mt-2 flex flex-wrap items-center gap-x-3.5 gap-y-1 text-[15.5px] text-fg-2">
                <StateMark mark={state.mark}>{state.label}</StateMark>
                <span>{subLine(row)}</span>
              </p>
              {/* Its maker knows who titled it: the line is for everyone else. */}
              {written !== "Titled by you." && <p class="mt-1 text-[14px] text-fg-2">{written}</p>}
            </div>
            <div class="flex flex-wrap items-center gap-2.5">
              {kind !== "rest" && kind !== "invited" && (
                <Button
                  size={50}
                  class="v-read-jump"
                  data-testid="agreement-jump"
                  onClick$={() => document.getElementById("agreement-do")?.scrollIntoView({ behavior: "smooth", block: "start" })}
                >
                  {kind === "sign" ? "Go to signing" : "Go to sending"}
                </Button>
              )}
              {hasMenu && (
                <MoreMenu data-testid="agreement-more">
                  {row.state === "draft" ? (
                    <>
                      {kind === "send" && !heldOpen && !out && (
                        <MenuItem disabled={busy.value || !checked.ok} onClick$={() => makeFinal(false)} data-testid="agreement-send-unsigned">
                          Send without signing yet
                        </MenuItem>
                      )}
                      {aboutLabel && (
                        <MenuItem onClick$={() => (aboutText.value = true)} data-testid="agreement-about-text">
                          {aboutLabel}
                        </MenuItem>
                      )}
                      <MenuItem onClick$={print} data-testid="agreement-print-draft">
                        Print or save as PDF
                      </MenuItem>
                      <MenuRule />
                      <MenuItem danger disabled={busy.value} onClick$={() => (asking.value = "delete")} data-testid="agreement-delete-draft">
                        Delete draft
                      </MenuItem>
                    </>
                  ) : (
                    <>
                      {SUGGEST_IN.includes(row.state) && !row.newer && (
                        <MenuItem disabled={busy.value} onClick$={suggest} data-testid="agreement-suggest">
                          Suggest a change
                        </MenuItem>
                      )}
                      {PROVE_IN.includes(row.state) && (
                        <MenuItem onClick$={saveProof} data-testid="agreement-prove">
                          Prove this agreement
                        </MenuItem>
                      )}
                      {aboutLabel && (
                        <MenuItem onClick$={() => (aboutText.value = true)} data-testid="agreement-about-text">
                          {aboutLabel}
                        </MenuItem>
                      )}
                      <MenuItem onClick$={print} data-testid="agreement-print">
                        Print or save as PDF
                      </MenuItem>
                      <MenuItem onClick$={() => (otherWays.value = true)} data-testid="agreement-other-ways">
                        Send it another way
                      </MenuItem>
                      {open && row.made_by_me && (
                        <>
                          <MenuRule />
                          <MenuItem danger disabled={busy.value} onClick$={() => (asking.value = "withdraw")} data-testid="agreement-withdraw">
                            Withdraw it
                          </MenuItem>
                        </>
                      )}
                      {row.state === "in_force" && me && (
                        <>
                          <MenuRule />
                          <MenuItem danger disabled={busy.value} onClick$={() => (asking.value = "end")} data-testid="agreement-end">
                            End this agreement
                          </MenuItem>
                        </>
                      )}
                    </>
                  )}
                </MoreMenu>
              )}
            </div>
          </div>
          {row.parties.length > 0 && (
            <Parties
              row={row}
              canAsk={open && !!me && !row.request}
              canBlock={row.request || row.second_use_at !== null}
              busy={busy.value}
              onAsk$={askName}
              onBlock$={() => (asking.value = "block")}
            />
          )}
          {myDraft && (
            <div data-testid="agreement-step">
              <Steps at={4} can={[2, 3]} disabled={busy.value} onGo$={(to) => onEdit$(to === 2 ? 2 : 3)} />
            </div>
          )}
        </div>

        {row.newer && (
          <Alert tone="info" title="There is a newer version of this agreement" data-testid="agreement-newer">
            {row.state === "replaced"
              ? "This version was replaced. A signature is on one exact version and never moves to another."
              : "This version stands until the newer one is signed."}
            <div class="mt-3">
              <Button kind="secondary" onClick$={() => onChanged$(row.newer)} data-testid="agreement-open-newer">
                Open the newer version
              </Button>
            </div>
          </Alert>
        )}

        {row.second_use_at !== null && (
          <Alert tone="warn" title="This invite was used a second time" data-testid="agreement-second-use">
            On {localDay(row.second_use_at)} the
            link you emailed was opened again, by someone else. It already made an agreement with the first person who opened
            it. You have signed nothing with this one.
            <div class="mt-3 flex flex-wrap justify-end gap-2.5">
              <Button kind="secondary" disabled={busy.value} data-testid="agreement-second-use-block" onClick$={() => (asking.value = "block")}>
                Block
              </Button>
              {open && row.made_by_me && (
                <Button kind="secondary" disabled={busy.value} data-testid="agreement-second-use-withdraw" onClick$={() => (asking.value = "withdraw")}>
                  Withdraw it
                </Button>
              )}
            </div>
          </Alert>
        )}

        {row.request && (
          <Alert tone="warn" title={`You have not dealt with ${detail.maker_name || "this person"} before`} data-testid="agreement-request">
            Check that you know who this is before you sign. If you block them, nothing they send reaches you again, and they
            are not told.
            <div class="mt-3">
              <Button kind="secondary" disabled={busy.value} data-testid="agreement-block" onClick$={() => (asking.value = "block")}>
                Block
              </Button>
            </div>
          </Alert>
        )}

        {row.replaces && (
          <Alert
            tone="info"
            title={
              changes === null
                ? "A new version of an earlier agreement"
                : changes.length === 0
                  ? "Nothing changed in what it says"
                  : changes.length === 1
                    ? "1 change since the version before"
                    : `${changes.length} changes since the version before`
            }
            data-testid="agreement-changes"
          >
            {detail.before_passed_over && (
              <p class="mb-2 font-semibold" data-testid="agreement-before-passed-over">
                This is compared with an older version. The version it says it replaces was already replaced by another one
                that is in force. What is marked here is what differs from that older version, not from the one in force now.
                Read every clause before you sign.
              </p>
            )}
            {changes === null ? (
              "The version before it is not in this Vault, so what changed cannot be shown."
            ) : changes.length === 0 ? (
              "It was sent again as a new version."
            ) : (
              <ul class="flex list-disc flex-col gap-1 pl-5">
                {changes.map((line) => (
                  <li key={line}>{line}</li>
                ))}
              </ul>
            )}
            {changes !== null && changes.length > 0 && !inPlace && (
              <p class="mt-2" data-testid="agreement-changes-not-marked">
                The changes cannot be marked in the clauses here. Read every clause.
              </p>
            )}
            {inPlace && (
              <p class="mt-2" data-testid="agreement-changes-in-place">
                {!marked.value.any
                  ? "No words in the clauses changed from the version before."
                  : showChanges.value
                    ? "The changes are marked in the text: new words are underlined, words taken out are struck through."
                    : "The text shows this version as it reads, without the marks."}
              </p>
            )}
            {changes !== null && (
              <div class="mt-3 flex flex-wrap gap-2.5">
                {inPlace && marked.value.any && (
                  <Button kind="secondary" onClick$={() => (showChanges.value = !showChanges.value)} data-testid="agreement-changes-toggle">
                    {showChanges.value ? "Hide the changes" : "Show the changes"}
                  </Button>
                )}
                <Button kind="secondary" onClick$={() => onChanged$(row.replaces)} data-testid="agreement-open-before">
                  See the version before
                </Button>
              </div>
            )}
          </Alert>
        )}

        {!checked.ok && (
          <Alert tone="warn" title="This draft is not a valid agreement yet" data-testid="agreement-problems">
            <ul class="flex list-disc flex-col gap-1 pl-5">
              {checked.problems.map((p) => (
                <li key={p.at + p.says}>
                  {p.at ? <span class="font-mono text-[13px]">{p.at}</span> : null} {p.says}
                </li>
              ))}
            </ul>
            <div class="mt-3">
              <CopyButton text={checked.to_give_back} label="Copy this to give back to whoever wrote it" />
            </div>
          </Alert>
        )}

        <div class="v-read">
          {summary && (
            <section
              aria-label="What it says"
              class="v-card flex min-w-0 flex-col gap-5 rounded-3xl px-[clamp(18px,3vw,34px)] py-7"
              data-testid={summary.in_order ? "agreement-in-order" : "agreement-written"}
            >
              {summary.which_wins.length > 0 && (
                <p class="text-[14px] text-fg-2" data-testid="agreement-which-wins">
                  <span class="font-semibold text-fg">{summary.which_wins[0]}</span> {summary.which_wins.slice(1).join(" ")}
                </p>
              )}
              {summary.in_order && summary.in_order.length > 0 && (
                <>
                  <ClauseList
                    sections={inPlace && showChanges.value ? inPlace : summary.in_order}
                    terms={summary.terms}
                    tagged
                    team={detail.team}
                    comments={row.comments}
                    news={row.news}
                    say={row.can_comment ? { on: commentOn, text: commentText, busy: busy.value, onSend$: comment } : undefined}
                  />
                  <Comments
                    news={row.news}
                    said={(row.comments ?? []).filter((one) => one.on === 0 || !summary.in_order!.some((s) => s.number === one.on))}
                  />
                  {row.can_comment &&
                    (commentOn.value === 0 ? (
                      <SayForm label="Your comment on the whole agreement" say={{ on: commentOn, text: commentText, busy: busy.value, onSend$: comment }} />
                    ) : (
                      <div>
                        <Button
                          kind="quiet"
                          class="-ml-3"
                          disabled={busy.value}
                          data-testid="agreement-comment"
                          onClick$={() => {
                            commentText.value = "";
                            commentOn.value = 0;
                          }}
                        >
                          Comment on the whole agreement
                        </Button>
                      </div>
                    ))}
                </>
              )}
              {!summary.in_order &&
                summary.written.map((w, i) => (
                  <div key={i} class="flex flex-col gap-1">
                    {w.heading && <span class="text-[15px] font-bold text-fg">{w.heading}</span>}
                    <p class="whitespace-pre-wrap break-words text-[15px] text-fg">{w.text}</p>
                  </div>
                ))}
              {outside.length > 0 && (
                <div class="flex flex-col gap-1.5" data-testid="agreement-enforced">
                  <span class="text-[13px] font-semibold text-fg-2">The Vault also holds to</span>
                  <ul class="flex list-disc flex-col gap-1 pl-5 text-[14px] text-fg-2">
                    {outside.map((line) => (
                      <li key={line}>{line}</li>
                    ))}
                  </ul>
                </div>
              )}
            </section>
          )}

          <div class="v-read-side flex min-w-0 flex-col gap-4" id="agreement-do">
            <StillWorking when={busy.value} />
            {failed.value && (
              <Alert tone="warn" title="That did not work" data-testid="agreement-failed">
                {failed.value}
              </Alert>
            )}
            {proved.value && (
              <Alert tone="info" title="Saved" data-testid="agreement-proved">
                Whoever you hand it to can check it with no account. It holds the whole agreement, so hand it only to someone
                who may read it.
              </Alert>
            )}
            {missing.value.length > 0 && (
              <Alert tone="warn" title="Not ready yet" data-testid="agreement-missing">
                <ul class="flex list-disc flex-col gap-1 pl-5">
                  {missing.value.map((p) => (
                    <li key={p.at + p.says}>
                      {p.at} {p.says}
                    </li>
                  ))}
                </ul>
              </Alert>
            )}

            {kind === "invited" && (
              <Card class={SIDE} data-testid="agreement-invited">
                <SectionLabel>Waiting for {invited.map((p) => p.email).join(", ")} to open the invite</SectionLabel>
                <p class="text-[14.5px] text-fg-2">Then it goes to them to sign, and you sign too.</p>
                {invited.every((p) => p.without_waiting) ? (
                  <p class="text-[14.5px] text-fg-2" data-testid="agreement-no-wait">
                    They can open it without waiting for your Vault.
                  </p>
                ) : (
                  <p class="text-[14.5px] text-fg-2" data-testid="agreement-keep-running">
                    Keep Flowsta Vault running and it reaches them the moment they open it. Locked is fine.
                  </p>
                )}
                <Button wide size={50} disabled={busy.value} onClick$={() => emailWork("agreement_email_take_back")} data-testid="agreement-take-back-invite">
                  Take back to edit
                </Button>
              </Card>
            )}

            {kind === "invite" && (
              <Card class={SIDE} data-testid="agreement-to-invite">
                <SectionLabel>Send the invite</SectionLabel>
                <p class="text-[14.5px] text-fg-2">
                  {noted.map((p) => p.email).join(", ")} will get an email invite. Once opened, it goes to them to sign, and
                  you sign too.
                </p>
                {noted.length === 1 && (
                  <label class="flex items-center gap-2 text-[14.5px] text-fg">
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
                  <p class="text-[14.5px] text-fg-2" data-testid="agreement-without-waiting-says">
                    Your Vault can be closed. The email holds the key, so anyone who can read that email could read this,
                    Flowsta's mail service included.
                  </p>
                )}
                <Button kind="primary" wide size={50} disabled={busy.value || !checked.ok} onClick$={() => emailWork("agreement_email_send")} data-testid="agreement-send-invite">
                  Send invite
                </Button>
                <Button wide size={50} disabled={busy.value} onClick$={() => onEdit$(3)} data-testid="agreement-edit-draft">
                  Back
                </Button>
              </Card>
            )}

            {kind === "send" && (
              <Card class={SIDE} data-testid="agreement-draft-actions">
                <SectionLabel>Send</SectionLabel>
                {canCover.value && (
                  <Pick
                    label="Who pays for the signatures"
                    value={coverAll.value ? "me" : "each"}
                    disabled={busy.value}
                    choices={[
                      ["each", "Each person their own. Yours covers anyone who has run out"],
                      ["me", "I pay for everyone"],
                    ]}
                    testid="agreement-cover"
                    onPick$={(value) => setCover(value === "me")}
                  />
                )}
                {heldOpen && (
                  <p class="text-[14.5px] text-fg-2">
                    A party is not named yet. You can send it now; nobody's signature counts until they are named and you have
                    approved that version.
                  </p>
                )}
                {outOf("You can send it without signing yet. ")}
                {checked.ok && !heldOpen && !out && (
                  <Field
                    label="Your name as you sign it"
                    value={statedName.value}
                    onInput$={(v) => (statedName.value = v)}
                    autocomplete="name"
                    data-testid="agreement-stated-name"
                  />
                )}
                <div class="mt-1 flex gap-2.5 [&>*]:flex-auto [&>*]:whitespace-nowrap [&>*]:px-3.5">
                  <Button size={50} disabled={busy.value} onClick$={() => onEdit$(3)} data-testid="agreement-edit-draft">
                    Back
                  </Button>
                  {heldOpen || out ? (
                    <Button kind="primary" size={50} disabled={busy.value || !checked.ok} onClick$={() => makeFinal(false)} data-testid="agreement-send-unsigned">
                      Send without signing yet
                    </Button>
                  ) : (
                    <Button kind="primary" size={50} disabled={busy.value || !checked.ok} onClick$={() => makeFinal(true)} data-testid="agreement-sign-and-send">
                      Sign and send
                    </Button>
                  )}
                </div>
                {cost && !heldOpen && (
                  <p class="text-[13.5px] text-fg-2" data-testid="agreement-cost">
                    {cost}
                  </p>
                )}
              </Card>
            )}

            {kind === "sign" && me && (
              <Card class={SIDE} data-testid="agreement-sign-actions">
                <SectionLabel>Sign</SectionLabel>
                {(summary?.attachments.length ?? 0) > 0 && <div class="flex flex-col gap-3">{attached()}</div>}
                <Field
                  label="Your name as you sign it"
                  value={statedName.value}
                  onInput$={(v) => (statedName.value = v)}
                  autocomplete="name"
                  data-testid="agreement-stated-name"
                />
                {signsForWords(me) && (
                  <span class="text-[14px] text-fg-2 [overflow-wrap:anywhere]" data-testid="agreement-sign-for">
                    This agreement says you sign for {signsForWords(me)}. The signature is your own.
                  </span>
                )}
                {(me.asked ?? [])
                  .filter((ask) => ask.name !== statedName.value)
                  .map((ask) => (
                    <div key={ask.by} class="flex flex-col items-start gap-1.5" data-testid="agreement-name-asked">
                      <span class="text-[14px] text-fg-2 [overflow-wrap:anywhere]">{askedLine(ask, true)}</span>
                      <Button disabled={busy.value} onClick$={() => (statedName.value = ask.name)} data-testid="agreement-use-asked-name">
                        Use this name
                      </Button>
                    </div>
                  ))}
                {heldOpen && <p class="text-[14.5px] text-fg-2">A party is not named yet. You can sign once they are.</p>}
                {outOf("")}
                <div class="mt-1 flex gap-2.5 [&>*]:flex-auto [&>*]:whitespace-nowrap [&>*]:px-3.5">
                  <Button size={50} disabled={busy.value} onClick$={() => (asking.value = "decline")} data-testid="agreement-decline">
                    Decline
                  </Button>
                  {out ? (
                    <a
                      href="/plan/"
                      class="v-btn v-focus inline-flex min-h-[50px] items-center justify-center rounded-full text-base font-semibold"
                      data-testid="agreement-upgrade"
                    >
                      Upgrade
                    </a>
                  ) : (
                    <Button kind="primary" size={50} disabled={busy.value || heldOpen || toCheck.length > 0} onClick$={() => act("sign")} data-testid="agreement-sign">
                      Sign
                    </Button>
                  )}
                </div>
                {cost && !out && (
                  <p class="text-[13.5px] text-fg-2" data-testid="agreement-cost">
                    {cost}
                  </p>
                )}
              </Card>
            )}

            {kind === "rest" && !detail.review?.waits_for_me && !(hasPromises && row.state === "in_force") && (
              <Card class={SIDE} data-testid="agreement-rest">
                <SectionLabel>{rest.title}</SectionLabel>
                <p class="text-[14.5px] text-fg-2">{rest.says}</p>
                {open && row.made_by_me && !row.request && (
                  <Button wide size={50} onClick$={() => (otherWays.value = true)}>
                    Send it another way
                  </Button>
                )}
                {row.state === "in_force" && (
                  <Button wide size={50} onClick$={print} data-testid="agreement-print-card">
                    Print or save as PDF
                  </Button>
                )}
              </Card>
            )}
            {detail.review?.waits_for_me && (
              <Card class={SIDE} data-testid="agreement-review-due">
                <SectionLabel>Time to look at this again</SectionLabel>
                <p class="text-[14.5px] text-fg-2">{reviewLine(detail.review)} It stays in force either way.</p>
                <Button kind="primary" wide size={50} disabled={busy.value} onClick$={() => act("review")} data-testid="agreement-review">
                  I have looked at it again
                </Button>
              </Card>
            )}

            {(detail.promises?.length ?? 0) > 0 ? (
              <Promises agreement={row.key} promises={detail.promises ?? []} sentences={summary?.promised ?? []} parties={row.parties} />
            ) : (
              (summary?.promised?.length ?? 0) > 0 && (
                <Card class={SIDE} data-testid="agreement-promised">
                  <SectionLabel>What is promised</SectionLabel>
                  <ul class="flex list-disc flex-col gap-1.5 pl-5 text-[14.5px] text-fg">
                    {(summary?.promised ?? []).map((line) => (
                      <li key={line}>{line}</li>
                    ))}
                  </ul>
                </Card>
              )
            )}

          </div>

          <div class="flex min-w-0 flex-col gap-5">
            {lines.length > 0 && (
              <Card class="!gap-1" data-testid="agreement-happened">
                <SectionLabel class="mb-1.5">What has happened</SectionLabel>
                {lines.map((line, i) => (
                  <div key={i} class={`flex items-baseline gap-3.5 py-2.5 ${i > 0 ? "border-t border-line" : ""}`}>
                    <span class="min-w-[62px] flex-none text-[14px] text-fg-2">{line.when}</span>
                    <span class="min-w-0 text-[15.5px] text-fg [overflow-wrap:anywhere]">{line.says}</span>
                  </div>
                ))}
                {detail.before && row.replaces && (
                  <div class="flex items-center justify-between gap-3.5 border-t border-line py-1.5" data-testid="agreement-before">
                    <span class="min-w-0 text-[15.5px] text-fg">It replaced an earlier version</span>
                    <Button kind="quiet" onClick$={() => onChanged$(row.replaces)} data-testid="agreement-see-before">
                      See it
                    </Button>
                  </div>
                )}
              </Card>
            )}

            {kind !== "sign" && (summary?.attachments.length ?? 0) > 0 && (
              <Card data-testid="agreement-attached">
                <SectionLabel>Attached files</SectionLabel>
                {attached()}
              </Card>
            )}

            {summary && (
              <Card data-testid="agreement-public">
                <SectionLabel>What the public can see</SectionLabel>
                <div class="flex items-start gap-3.5">
                  <svg aria-hidden="true" width="26" height="26" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" class="mt-0.5 flex-none text-fg-2">
                    <path d="M12 3l7 3v6c0 4.5-3 7.5-7 9-4-1.500-7-4.500-7-9V6z" />
                  </svg>
                  <p class="text-[15.5px] text-fg-2">
                    {publicParts(summary.public).first && <b class="block font-semibold text-fg">{publicParts(summary.public).first}</b>}
                    {publicParts(summary.public).rest}
                  </p>
                </div>
                {sealOf(seal.value) && (
                  <div class="flex flex-wrap items-center gap-3">
                    <p class="text-[14px] text-fg-2" data-testid="agreement-seal">
                      {sealWaits.value
                        ? "The public record could not be reached just now. Your seal goes on it as soon as it can."
                        : sealOf(seal.value)}
                    </p>
                    {seal.value?.state === "waiting" && !sealWaits.value && (
                      <Button disabled={busy.value} onClick$={sealNow} data-testid="agreement-seal-now">
                        Seal now
                      </Button>
                    )}
                  </div>
                )}
              </Card>
            )}

            {detail.team && (
              <Card data-testid="agreement-team">
                <SectionLabel>How this team works</SectionLabel>
                {detail.team.not_signed && (
                  <Alert tone="warn" title="This cannot be signed here" data-testid="agreement-team-not-signed">
                    {detail.team.not_signed}
                  </Alert>
                )}
                <TeamWords about={detail.team.about} named={namedHere} />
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
                    <summary class="v-focus cursor-pointer list-none rounded-xl text-[14px] font-semibold text-fg-2">What changes later</summary>
                    <div class="mt-2 flex flex-col gap-2">
                      {detail.team.later.map((later) => (
                        <span key={later.id} class="text-[14px] text-fg-2">
                          {later.says}
                        </span>
                      ))}
                    </div>
                  </details>
                )}
                <details>
                  <summary class="v-focus cursor-pointer list-none rounded-xl text-[14px] font-semibold text-fg-2">If you leave or are removed</summary>
                  <div class="mt-2 flex flex-col gap-2">
                    {[...leavingSentences(detail.team.keeping, "you"), ...endingSentences(detail.team.keeping)].map((sentence) => (
                      <span key={sentence} class="text-[14px] text-fg-2">
                        {sentence}
                      </span>
                    ))}
                  </div>
                </details>
              </Card>
            )}

            {summary && shownNotes(summary.notes).length > 0 && (
              <Alert tone="info" title="About this document" data-testid="agreement-notes">
                {shownNotes(summary.notes).join(" ")}
              </Alert>
            )}

            {detail.review && !detail.review.waits_for_me && (
              <p class="text-[14px] text-fg-2" data-testid="agreement-review-line">
                {reviewLine(detail.review)}
              </p>
            )}
          </div>
        </div>
      </div>

      {question && (
        <Dialog title={question.title} data-testid="agreement-confirm">
          <p class="text-[15.5px] text-fg-2">{question.says}</p>
          <Button q:slot="actions" onClick$={() => (asking.value = null)} data-testid="agreement-confirm-no">
            {question.no}
          </Button>
          <Button
            q:slot="actions"
            kind="danger-filled"
            data-testid="agreement-confirm-yes"
            onClick$={async () => {
              const what = asking.value;
              asking.value = null;
              if (what === "block") await block();
              else if (what === "delete") await deleteDraft();
              else if (what) await act(what);
            }}
          >
            {question.yes}
          </Button>
        </Dialog>
      )}

      {aboutText.value && (
        <Dialog title={aboutLabel} wide data-testid="agreement-about-text-open">
          <div class="flex flex-col gap-4">
            {namedAis.length > 0 && (
              <div class="flex flex-col gap-1.5">
                {referred.length > 0 && <span class="text-[13px] font-semibold text-fg-2">AIs named in it</span>}
                <ul class="flex list-disc flex-col gap-1 pl-5 text-[14.5px] text-fg-2" data-testid="agreement-ais">
                  {namedAis.map((line) => (
                    <li key={line}>{line}</li>
                  ))}
                </ul>
              </div>
            )}
            {referred.length > 0 && (
              <div class="flex flex-col gap-1.5">
                {namedAis.length > 0 && <span class="text-[13px] font-semibold text-fg-2">References between clauses</span>}
                <ul class="flex list-disc flex-col gap-1 pl-5 text-[14.5px] text-fg-2" data-testid="agreement-references">
                  {referred.map((r, i) => (
                    <li key={i} class="break-words">
                      {referredLine(r)}
                    </li>
                  ))}
                </ul>
              </div>
            )}
          </div>
          <Button q:slot="actions" kind="primary" onClick$={() => (aboutText.value = false)} data-testid="agreement-about-text-done">
            Done
          </Button>
        </Dialog>
      )}

      {otherWays.value && (
        <Dialog title="Send it another way" wide data-testid="agreement-other-ways-open">
          <div class="flex flex-col gap-4">
            <div class="flex flex-wrap items-center justify-between gap-3">
              <span class="min-w-0 flex-[1_1_220px] text-[14.5px] text-fg-2">
                A link, for someone without Flowsta Vault. Anyone who holds the link can read this agreement. It works for 30
                days.
              </span>
              {link.value ? (
                <CopyButton text={link.value} label="Copy the link" />
              ) : (
                <Button disabled={busy.value} onClick$={makeLink} data-testid="agreement-make-link">
                  Make a link
                </Button>
              )}
            </div>
            <div class="flex flex-wrap items-center justify-between gap-3 border-t border-line pt-4">
              <span class="min-w-0 flex-[1_1_220px] text-[14.5px] text-fg-2">
                {saved.value
                  ? "Saved. Send the file yourself; the other person opens it in their Vault."
                  : "A file you send yourself. No server takes part."}
              </span>
              <Button onClick$={saveFile} data-testid="agreement-save-file">
                Save as a file
              </Button>
            </div>
            {failed.value && <p class="text-[14.5px] text-bad">{failed.value}</p>}
          </div>
          <Button q:slot="actions" kind="primary" onClick$={() => (otherWays.value = false)} data-testid="agreement-other-ways-done">
            Done
          </Button>
        </Dialog>
      )}
    </>
  );
});
