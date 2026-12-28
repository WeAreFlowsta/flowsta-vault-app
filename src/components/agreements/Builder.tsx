/**
 * The builder: a draft edited as people and sections, with the Vault's own
 * summary beside it as the other person will read it. The summary and the
 * problems come from the one checker, asked again after every change, so
 * what is shown is what the format says and not what the builder hopes.
 *
 * Sections the builder does not edit (an AI that is named, a team's
 * blocks, anything a program wrote) are listed and carried through as they
 * were written.
 */
import {
  $,
  component$,
  isBrowser,
  useSignal,
  useStore,
  useVisibleTask$,
  useTask$,
  type QRL,
} from "@builder.io/qwik";
import { StillWorking } from "~/components/ui/StillWorking";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Steps } from "./Steps";
import { Button } from "~/components/ui/Button";
import { Dialog } from "~/components/ui/Dialog";
import { MenuItem, MoreMenu } from "~/components/ui/MoreMenu";
import { Pick } from "~/components/ui/Pick";
import { Card, SectionLabel } from "~/components/ui/Card";
import { Picture } from "~/components/ui/Picture";
import { DateField } from "~/components/ui/DateField";
import { Field } from "~/components/ui/Field";
import {
  fullDid,
  broughtLine,
  type CheckedText,
  type Detail,
  type KnownPerson,
  type Person,
} from "~/lib/agreements";
import {
  BLOCKS,
  addDefinition,
  definitionProblem,
  unfinishedDefinitions,
  definitionsAt,
  syncDefinitions,
  type BlockKind,
  emptyAt,
  FIRST_KINDS,
  fromDocument,
  identityOf as asIdentity,
  problemLine,
  templateStart,
  moved,
  movedTo,
  blockLabel,
  nextRole,
  needsWins,
  neededPick,
  newAi,
  newSection,
  placed,
  rolesOf,
  roleName,
  SECTION_NAMES,
  toDocument,
  type Draft,
  type PersonRow,
  type Section,
  referTargets,
  attach,
  type Attached,
  referenceNotes,
  numberAt,
  removeSection,
  lostTerms,
  nameAt,
  refNumbers,
  termsIn,
  typedClauses,
  undefinedTerms,
} from "~/lib/builder";
import { ClauseEditor } from "./ClauseEditor";
import { foundLine, nameOfFound, usernameOf, type Looked } from "~/lib/people";

const AREA =
  "v-focus w-full rounded-[18px] border border-control-line bg-field px-[18px] py-3 text-base text-fg placeholder:text-fg-2";

/**
 * The place a block would land for a pointer at (x, y): anywhere in the
 * column counts, by the height of the pointer. Before the first block
 * whose middle is below it, at the end (null) under the last, and nowhere
 * (undefined) outside the column.
 */
function dropPlace(x: number, y: number): number | null | undefined {
  const column = document.querySelector<HTMLElement>("[data-drop-end]");
  if (!column) return undefined;
  const box = column.getBoundingClientRect();
  if (x < box.left || x > box.right || y < box.top || y > box.bottom) return undefined;
  for (const row of column.querySelectorAll<HTMLElement>("[data-drop-at]")) {
    const at = row.getBoundingClientRect();
    if (y < at.top + at.height / 2) return Number(row.dataset.dropAt);
  }
  return null;
}

/** When a block was last let go after being dragged: the click that follows opens nothing. */
const dragged = { at: 0 };

/** The card beside the page. */
const SIDE = "!gap-3.5 !px-5 !py-5";

/**
 * Follows the pointer from a press until it is let go, on the window: the
 * thing pressed never holds the pointer. `onMove` once it has moved away,
 * `onEnd` with where it was let go (and whether it ever moved), or with
 * nothing when the press was called off.
 */
function followPointer(
  start: PointerEvent,
  onMove: (x: number, y: number, over: number | null | undefined) => void,
  onEnd: (
    let_go: { moved: boolean; over: number | null | undefined } | null,
  ) => void,
) {
  const from = { x: start.clientX, y: start.clientY };
  let far = false;
  const move = (e: PointerEvent) => {
    far =
      far || Math.abs(e.clientX - from.x) + Math.abs(e.clientY - from.y) > 8;
    if (far) onMove(e.clientX, e.clientY, dropPlace(e.clientX, e.clientY));
  };
  const stop = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
    window.removeEventListener("pointercancel", cancel);
    window.removeEventListener("blur", cancel);
  };
  const cancel = () => {
    stop();
    onEnd(null);
  };
  const up = (e: PointerEvent) => {
    stop();
    onEnd({
      moved: far,
      over: far ? dropPlace(e.clientX, e.clientY) : undefined,
    });
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
  window.addEventListener("pointercancel", cancel);
  window.addEventListener("blur", cancel);
}

/** What is on the builder's steps, kept while "Check and send" is open. */
export interface BuilderHeld {
  draft: Draft;
  typed: string[];
  names: Record<string, string>;
}

/** A draft just made from a start, with that start's blocks in it. */
const started = (draft: Draft, template: string | undefined): Draft =>
  template ? { ...draft, sections: templateStart(template, draft) } : draft;

export const Builder = component$<{
  detail: Detail;
  /** The start a new draft was made from: its blocks are put in. */
  template?: string;
  onCancel$: QRL<() => void>;
  /** Back to "How do you want to start", for an agreement just begun. */
  onStart$?: QRL<() => void>;
  /** Open at what is agreed: coming back from "Check and send". */
  atWhat?: boolean;
  /** Saved: on to "Check and send". What was on the steps goes with it. */
  onSaved$: QRL<(key: string, held: BuilderHeld) => void>;
  /** What was on the steps when it was last saved, to come back to. */
  held?: BuilderHeld;
}>(
  ({
    detail: given,
    template,
    onCancel$,
    onStart$,
    atWhat,
    onSaved$,
    held,
  }) => {
    // The agreement as it was when these steps opened, read once. The page
    // can let go of it (the menu's Agreements, pressed in here) a moment
    // before these steps are taken off the screen, and nothing below may
    // then be reading it afresh.
    const opened = useSignal<Detail>(() => given);
    const detail = opened.value;
    // Coming back from "Check and send", the steps are as they were left:
    // a block or a person with nothing filled in yet is not in the saved
    // draft, and is still here. Who pays is set on that step, so it is read
    // from the draft.
    const draft = useStore<Draft>(
      held
        ? {
            ...held.draft,
            coverEveryone: fromDocument(detail.document).coverEveryone,
          }
        : started(fromDocument(detail.document), template),
      { deep: true },
    );
    // "I cover everyone" is offered on a paid plan only.
    const canCover = useSignal(false);
    // eslint-disable-next-line qwik/no-use-visible-task
    useVisibleTask$(async () => {
      canCover.value = await invoke<boolean>(
        "agreement_can_cover_everyone",
      ).catch(() => false);
    });
    // What is typed for each person: a username, an identity, or nothing.
    const typed = useStore<{ list: string[] }>({
      list: held
        ? [...held.typed]
        : fromDocument(detail.document).people.map((p) =>
            p.kind === "person" ? p.who : "",
          ),
    });
    const names = useStore<Record<string, string>>(
      held ? { ...held.names } : {},
    );
    // The list of definitions is rows; its words and its terms are written
    // from them after a row changes, never while a key is being handled.
    useTask$(({ track }) => {
      const at = track(() => definitionsAt(draft));
      track(() => {
        const list = at >= 0 ? draft.sections[at] : null;
        return list?.kind === "words" ? JSON.stringify(list.rows) : "";
      });
      if (at >= 0) syncDefinitions(draft, at);
    });
    const checked = useSignal<CheckedText>(detail.checked);
    const busy = useSignal(false);
    const failed = useSignal<string | null>(null);
    // The choice few people need, in a dialog from the More menu.
    const more = useSignal(false);
    // Which of the people is the one making it.
    const mine = detail.row.parties.find((p) => p.is_me)?.who ?? null;
    const myName = detail.row.parties.find((p) => p.is_me)?.name ?? null;

    useTask$(({ track, cleanup }) => {
      const text = track(() =>
        JSON.stringify(toDocument(draft, detail.document)),
      );
      if (!isBrowser) return;
      const timer = setTimeout(async () => {
        try {
          checked.value = await invoke<CheckedText>("agreement_check", {
            text,
          });
        } catch {
          // The last answer stays up.
        }
      }, 300);
      cleanup(() => clearTimeout(timer));
    });

    // One field adds someone: a username or a permanent ID, with the answer
    // under it. The people already dealt with are offered, one press each.
    const adding = useSignal("");
    const known = useSignal<KnownPerson[]>([]);
    // eslint-disable-next-line qwik/no-use-visible-task
    useVisibleTask$(async () => {
      known.value = await invoke<KnownPerson[]>("people_known").catch(() => []);
    });
    // A username is looked up while it is typed, so who it names is seen
    // before going on. Kept by what was typed, without the @.
    const looked = useStore<Looked>({});
    useTask$(({ track, cleanup }) => {
      // The rows, and last what is in the field that adds someone.
      const all = track(() => [...typed.list, adding.value].join("\n"));
      if (!isBrowser) return;
      const timer = setTimeout(() => {
        all.split("\n").forEach((value, i) => {
          // An identity typed or pasted, with or without "did:flowsta:" in
          // front, is taken as it is; its name is looked up to show.
          const did = asIdentity(value);
          if (!did) return;
          if (i < typed.list.length && typed.list[i] !== did) typed.list[i] = did;
          if (looked[did]) return;
          looked[did] = "looking";
          invoke<Person | null>("find_person", { who: did })
            .then((found) => {
              looked[did] = found ?? "nobody";
              if (found && nameOfFound(found)) names[did] = nameOfFound(found);
            })
            .catch(() => (looked[did] = "failed"));
        });
        for (const value of all.split("\n")) {
          const name = usernameOf(value);
          if (!name || (looked[name] && looked[name] !== "failed")) continue;
          looked[name] = "looking";
          invoke<Person | null>("find_person", { who: name })
            .then((found) => {
              looked[name] = found ?? "nobody";
              if (found) names[found.did] = nameOfFound(found);
            })
            .catch(() => (looked[name] = "failed"));
        }
      }, 500);
      cleanup(() => clearTimeout(timer));
    });

    // Each typed username becomes the identity it names. Returns false, with
    // the reason shown, when one cannot be found.
    const settle = $(async (): Promise<boolean> => {
      for (let i = 0; i < draft.people.length; i++) {
        const row = draft.people[i];
        if (row.kind === "other") continue;
        const value = (typed.list[i] ?? "").trim();
        if (!value) {
          // Nobody named yet: nothing can be said about who they sign for.
          draft.people[i] = {
            role: row.role,
            kind: "open",
            who: row.kind === "open" ? row.who : "",
          };
          continue;
        }
        const whole = asIdentity(value);
        if (whole || value.startsWith("did:flowsta:")) {
          typed.list[i] = whole ?? value;
          draft.people[i] = {
            role: row.role,
            kind: "person",
            who: whole ?? value,
            signsFor: row.signsFor,
            signsAs: row.signsAs,
          };
          continue;
        }
        try {
          const found = await invoke<Person | null>("find_person", {
            who: value,
          });
          if (!found) {
            failed.value = `Nobody has the username ${value.replace(/^@/, "")}.`;
            return false;
          }
          names[found.did] = nameOfFound(found);
          typed.list[i] = found.did;
          draft.people[i] = {
            role: row.role,
            kind: "person",
            who: found.did,
            signsFor: row.signsFor,
            signsAs: row.signsAs,
          };
        } catch (e) {
          failed.value = String(e);
          return false;
        }
      }
      // An observer or an AI typed as a username becomes the identity it names.
      const identityOf = async (value: string): Promise<string | null> => {
        const typedIn = value.trim();
        if (!typedIn || typedIn.startsWith("did:flowsta:")) return typedIn;
        if (asIdentity(typedIn)) return asIdentity(typedIn);
        const found = await invoke<Person | null>("find_person", {
          who: typedIn,
        });
        if (!found) {
          failed.value = `Nobody has the username ${typedIn.replace(/^@/, "")}.`;
          return null;
        }
        names[found.did] = nameOfFound(found);
        return found.did;
      };
      try {
        for (const section of draft.sections) {
          if (section.kind === "witnesses") {
            for (let i = 0; i < section.who.length; i++) {
              const did = await identityOf(section.who[i]);
              if (did === null) return false;
              section.who[i] = did;
            }
          } else if (section.kind === "ais") {
            for (const row of section.named) {
              const did = await identityOf(row.ai);
              if (did === null) return false;
              row.ai = did;
            }
          }
        }
      } catch (e) {
        failed.value = String(e);
        return false;
      }
      return true;
    });

    // The look of each picture attached in this sitting, by its hash.
    const looks = useStore<Record<string, string>>({});
    const attachFile = $(async () => {
      const { open: pick } = await import("@tauri-apps/plugin-dialog");
      const path = await pick({ multiple: false, title: "A file to attach" });
      if (typeof path !== "string") return;
      busy.value = true;
      failed.value = null;
      try {
        const file = await invoke<Attached>("agreement_attach", {
          key: detail.row.key,
          path,
        });
        // How a picture looks is kept aside: it goes into the agreement
        // only when its maker chooses, because it says more than a hash.
        if (file.perceptual) looks[file.sha256] = file.perceptual;
        failed.value = attach(draft, { name: file.name, sha256: file.sha256 });
      } catch (e) {
        failed.value = String(e);
      }
      busy.value = false;
    });

    // The block whose fields are open; the rest read as their sentence.
    const openAt = useSignal<number | null>(null);
    const save = $(async () => {
      // A Definitions row that cannot be written as it is: its block is
      // opened, where the line under the row says what it needs.
      const unfinished = unfinishedDefinitions(draft);
      if (unfinished !== null) {
        openAt.value = unfinished;
        return;
      }
      busy.value = true;
      failed.value = null;
      try {
        if (await settle()) {
          const key = await invoke<string>("agreement_save_draft", {
            key: detail.row.key,
            document: toDocument(draft, detail.document),
          });
          await onSaved$(
            key,
            JSON.parse(
              JSON.stringify({ draft, typed: typed.list, names }),
            ) as BuilderHeld,
          );
        }
      } catch (e) {
        failed.value = String(e);
      }
      busy.value = false;
    });

    // Two steps: who is agreeing, then what is agreed. What it comes to is
    // read on the agreement's own page, after it is saved.
    const step = useSignal<1 | 2>(atWhat ? 2 : 1);
    const next = $(async () => {
      busy.value = true;
      failed.value = null;
      try {
        if (await settle()) step.value = 2;
      } catch (e) {
        failed.value = String(e);
      }
      busy.value = false;
    });

    const addPerson = $(() => {
      // A part of its own from the start, so the blocks can name them.
      draft.people.push({
        role: nextRole(draft.people.map((p) => p.role)),
        kind: "open",
        who: "",
      });
      typed.list.push("");
    });
    const addNamed = $((did: string, name?: string) => {
      if (draft.people.some((p) => p.kind === "person" && p.who === did)) return;
      if (name) names[did] = name;
      draft.people.push({ role: nextRole(draft.people.map((p) => p.role)), kind: "person", who: did });
      typed.list.push(did);
      adding.value = "";
    });
    const addTyped = $(async () => {
      const value = adding.value.trim();
      const whole = asIdentity(value);
      if (whole) return addNamed(whole, names[whole]);
      const name = usernameOf(value);
      const found = name ? looked[name] : undefined;
      if (found && typeof found === "object" && !found.is_me) await addNamed(found.did, nameOfFound(found));
    });
    const removePerson = $((i: number) => {
      draft.people.splice(i, 1);
      typed.list.splice(i, 1);
    });
    // A block put in at a place (before the one there now) or at the end,
    // and opened to be filled in.
    const add = $((kind: BlockKind, at: number | null = null) => {
      const index =
        at === null || at > draft.sections.length ? draft.sections.length : at;
      draft.sections = placed(draft.sections, newSection(kind, draft), index);
      openAt.value = index;
      // The focus goes into the block that opened.
      setTimeout(() => {
        document
          .querySelector<HTMLElement>('[data-testid="builder-section-open"] :is(input, textarea, [contenteditable="true"])')
          ?.focus();
      }, 80);
    });
    // Pressed, not dragged: after the open block, or at the end.
    const addPressed = $((kind: BlockKind) =>
      add(kind, openAt.value === null ? null : openAt.value + 1),
    );
    const moreKinds = useSignal(false);
    // A block being dragged from the stack: which, where the pointer is, and
    // the place it would land.
    const dragging = useSignal<{
      kind: BlockKind;
      x: number;
      y: number;
      over: number | null;
      moved: boolean;
      /** A block already placed, being moved: where it was. */
      from?: number;
    } | null>(null);

    const roles = rolesOf(draft);
    // A press on a block, to add it or to move it, is heard by one listener
    // that is there from the moment the page is: a press never has to wait
    // for its handler to load, which could miss the letting go.
    // eslint-disable-next-line qwik/no-use-visible-task
    useVisibleTask$(
      ({ cleanup }) => {
        const down = (event: PointerEvent) => {
          if (event.button !== 0) return;
          const pressed = event.target as HTMLElement | null;
          const adds = pressed?.closest?.(
            "[data-add-block]",
          ) as HTMLElement | null;
          const moves = pressed?.closest?.(
            "[data-move-block]",
          ) as HTMLElement | null;
          if (adds) {
            if (adds.getAttribute("aria-disabled") === "true") return;
            const kind = adds.dataset.addBlock as BlockKind;
            dragging.value = {
              kind,
              x: event.clientX,
              y: event.clientY,
              over: null,
              moved: false,
            };
            followPointer(
              event,
              (x, y, over) => {
                dragging.value = {
                  kind,
                  x,
                  y,
                  over: over === undefined ? -1 : over,
                  moved: true,
                };
              },
              (end) => {
                dragging.value = null;
                if (!end) return;
                if (!end.moved) void addPressed(kind);
                else if (end.over !== undefined) void add(kind, end.over);
              },
            );
          } else if (moves) {
            const from = Number(moves.dataset.moveBlock);
            const section = draft.sections[from];
            if (!section) return;
            const kind = section.kind === "other" ? "words" : section.kind;
            followPointer(
              event,
              (x, y, over) => {
                dragging.value = {
                  kind,
                  from,
                  x,
                  y,
                  over: over === undefined ? -1 : over,
                  moved: true,
                };
              },
              (end) => {
                dragging.value = null;
                if (!end) return;
                // Pressed without moving: the block opens to be changed.
                if (!end.moved) {
                  openAt.value = from;
                  return;
                }
                dragged.at = Date.now();
                if (end.over === undefined) return;
                openAt.value = null;
                draft.sections = movedTo(
                  draft.sections,
                  from,
                  end.over === null ? draft.sections.length : end.over,
                );
              },
            );
          }
        };
        // With the keyboard: the arrows, on a block's name, move it.
        const key = (event: KeyboardEvent) => {
          if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
          const handle = (event.target as HTMLElement | null)?.closest?.(
            "[data-move-block]",
          );
          if (!handle) return;
          event.preventDefault();
          const from = Number(handle.getAttribute("data-move-block"));
          const by = event.key === "ArrowUp" ? -1 : 1;
          const to = from + by;
          if (to < 0 || to >= draft.sections.length) return;
          openAt.value = null;
          draft.sections = moved(draft.sections, from, by);
          setTimeout(() => {
            document
              .querySelector<HTMLElement>(`[data-move-block="${to}"]`)
              ?.focus();
          }, 60);
        };
        document.addEventListener("pointerdown", down);
        document.addEventListener("keydown", key);
        cleanup(() => {
          document.removeEventListener("pointerdown", down);
          document.removeEventListener("keydown", key);
        });
      },
      { strategy: "document-ready" },
    );

    const drag = dragging.value;
    // A new block being dragged in: the open block folds, so the places above and below it are in view.
    const folded = !!drag?.moved && drag.from === undefined;
    const inAlready = (did: string) => draft.people.some((p) => p.kind === "person" && p.who === did);
    const typedNow = adding.value.trim();
    const wholeNow = asIdentity(typedNow);
    const nameNow = usernameOf(typedNow);
    const foundNow = nameNow ? looked[nameNow] : undefined;
    const addDid = wholeNow ?? (foundNow && typeof foundNow === "object" && !foundNow.is_me ? foundNow.did : null);
    const canAdd = !!addDid && addDid !== mine && !inAlready(addDid);
    // Who the answer under the field names, and what else is known of them.
    const foundPerson = foundNow && typeof foundNow === "object" ? foundNow : null;
    const foundName = wholeNow ? names[wholeNow] : foundPerson ? nameOfFound(foundPerson) : "";
    const foundExtra = !foundPerson || wholeNow
      ? ""
      : [foundPerson.known ? "You have an agreement with them already." : "", foundPerson.has_vault ? "" : "They have no Flowsta Vault yet, so they get a link to it."].filter(Boolean).join(" ");
    const offered = known.value.filter((k) => k.did !== mine && !inAlready(k.did)).slice(0, 8);
    const clauses = checked.value.summary?.in_order ?? [];
    const empties = emptyAt(draft);
    const toSend = checked.value.ok ? checked.value.before_sending : [];
    const blockThere = (kind: BlockKind) =>
      kind === "definitions"
        ? definitionsAt(draft) >= 0
        : draft.sections.some((section) => section.kind === kind && !(section.kind === "words" && section.rows));
    const kindsShown = BLOCKS.filter(
      (block) => !(block.once && blockThere(block.kind)) && (moreKinds.value || FIRST_KINDS.includes(block.kind)),
    ).sort((x, y) => {
      const place = (kind: BlockKind) => (FIRST_KINDS.includes(kind) ? FIRST_KINDS.indexOf(kind) : FIRST_KINDS.length);
      return place(x.kind) - place(y.kind);
    });
    const kindsHidden = !moreKinds.value && BLOCKS.some((block) => !FIRST_KINDS.includes(block.kind) && !(block.once && blockThere(block.kind)));

    return (
      <div class="flex flex-col gap-5" data-testid="agreement-builder">
        <div class="flex flex-col gap-1.5">
          <button
            type="button"
            disabled={busy.value}
            onClick$={onCancel$}
            data-testid="builder-agreements"
            class="v-focus -ml-2 flex min-h-11 items-center gap-1 self-start rounded-full px-2 text-[15.5px] font-medium text-fg-2 hover:text-fg"
          >
            <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
              <path d="M15 5l-7 7 7 7" />
            </svg>
            Agreements
          </button>
          <div class="flex items-center gap-3">
          <input
            value={draft.title}
            placeholder="Give it a title"
            aria-label="Title"
            onInput$={(_, el) => (draft.title = el.value)}
            class="v-focus w-full min-w-0 flex-1 rounded-[18px] border border-transparent bg-transparent px-1 text-[clamp(28px,3.6vw,38px)] font-bold leading-tight tracking-[-0.03em] text-fg placeholder:text-fg-2 hover:border-control-line focus:border-control-line"
            data-testid="builder-title"
          />
            {step.value !== 1 && needsWins(draft) && (
              <MoreMenu data-testid="builder-more">
                <MenuItem onClick$={() => (more.value = true)} data-testid="builder-more-wins">
                  If the words and the rules disagree
                </MenuItem>
              </MoreMenu>
            )}
          </div>
          <Steps
            at={step.value === 1 ? 2 : 3}
            can={[...(onStart$ ? [1] : []), 2, 3, 4]}
            disabled={busy.value}
            onGo$={async (to) => {
              if (to === 1) await onStart$?.();
              else if (to === 2) step.value = 1;
              else if (to === 3) await next();
              else await save();
            }}
          />
        </div>
        {broughtLine(detail.brought_from) && (
          <Alert
            tone="info"
            title="Brought in from a document"
            data-testid="builder-brought-from"
          >
            {broughtLine(detail.brought_from)}
          </Alert>
        )}
        <StillWorking when={busy.value} />
        {failed.value && (
          <Alert
            tone="warn"
            title="That did not work"
            data-testid="builder-failed"
          >
            {failed.value}
          </Alert>
        )}
        {step.value === 1 && (
          <div class="flex max-w-3xl flex-col gap-5">
            <section class="v-card flex flex-col rounded-3xl px-3.5 py-1.5" aria-label="Who is agreeing" data-testid="builder-people">
              <div class="flex flex-col">
                {draft.people.map((row, i) => {
                  const who = typed.list[i] ?? "";
                  const named = row.kind !== "other" && who.startsWith("did:flowsta:");
                  const me = !!mine && row.kind === "person" && row.who === mine;
                  return (
                    <div
                      key={i}
                      class={["flex flex-col gap-2 px-3.5 py-[18px]", i > 0 && "border-t border-inset-line"]}
                      data-testid={me ? "builder-person-me" : "builder-person"}
                    >
                      {row.kind === "other" ? (
                        <span class="text-[15px] text-fg">A team, as {row.role.replace(/_/g, " ")} (kept as written)</span>
                      ) : (
                        <>
                          <div class="flex flex-wrap items-center gap-x-4 gap-y-2.5">
                            {me || named ? (
                              <Picture id={me ? mine! : who} size={48} label="" />
                            ) : (
                              <span class="flex h-12 w-12 flex-none items-center justify-center rounded-full bg-inset text-fg-2">
                                <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
                                  <path d="M12 5v14M5 12h14" />
                                </svg>
                              </span>
                            )}
                            {me ? (
                              <div class="flex min-w-0 flex-[1_1_180px] flex-col">
                                <span class="text-[17px] font-semibold text-fg [overflow-wrap:anywhere]">{myName ? `${myName} (you)` : "You"}</span>
                                <span class="break-all text-[13px] text-fg-2" data-testid="builder-person-id">{fullDid(mine!)}</span>
                              </div>
                            ) : named ? (
                              <div class="flex min-w-0 flex-[1_1_180px] flex-col" data-testid="builder-person-named" title={who}>
                                <span class="text-[17px] font-semibold text-fg [overflow-wrap:anywhere]">{names[who] || fullDid(who)}</span>
                                {names[who] ? (
                                  <span class="break-all text-[13px] text-fg-2" data-testid="builder-person-id">{fullDid(who)}</span>
                                ) : (
                                  looked[who] === "nobody" && (
                                    <span class="text-[13px] text-fg-2">No name is known for this ID. They can still be in the agreement.</span>
                                  )
                                )}
                              </div>
                            ) : who.trim() ? (
                              <div class="min-w-0 flex-[1_1_180px]">
                                <Field
                                  label="Their username or permanent ID"
                                  value={who}
                                  onInput$={(v) => (typed.list[i] = v)}
                                  help={foundLine(who, looked) || undefined}
                                  data-testid="builder-person-who"
                                />
                              </div>
                            ) : (
                              <div class="flex min-w-0 flex-[1_1_180px] flex-col">
                                <span class="text-[17px] font-semibold text-fg">Not named yet</span>
                                <span class="text-[14.5px] text-fg-2">You can send it and name them after</span>
                              </div>
                            )}
                            <div class="w-48 max-w-full">
                              <Field
                                label="Called in this agreement"
                                value={row.role.replace(/_/g, " ")}
                                placeholder="client"
                                onInput$={(v) => (draft.people[i].role = roleName(v))}
                                data-testid="builder-person-role"
                              />
                            </div>
                            {me ? (
                              <span class="h-11 w-11 flex-none max-sm:hidden" aria-hidden="true" />
                            ) : (
                              <button
                                type="button"
                                title="Take out"
                                aria-label={`Take ${named ? names[who] || "this person" : "this person"} out`}
                                onClick$={() => removePerson(i)}
                                data-testid="builder-person-remove"
                                class="v-focus flex h-11 w-11 flex-none items-center justify-center rounded-full text-fg-2 hover:bg-inset hover:text-fg"
                              >
                                <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18" /></svg>
                              </button>
                            )}
                          </div>
                          {(me || who.trim()) && <SignsFor row={row} mine={me} />}
                        </>
                      )}
                    </div>
                  );
                })}
              </div>
            </section>
            <section class="v-card flex flex-col rounded-3xl px-7 pb-[26px] pt-6 max-sm:px-[18px] max-sm:py-5" data-testid="builder-add">
              <h2 class="m-0 mb-3 text-[17px] font-semibold text-fg">{draft.people.length > 1 ? "Add another person" : "Who is it with?"}</h2>
              <div class="flex flex-col">
                <div class="max-w-[520px]">
                  <Field
                    label="Username or permanent ID"
                    hideLabel
                    value={adding.value}
                    placeholder="Username or permanent ID"
                    onInput$={(v) => (adding.value = v)}
                    data-testid="builder-person-find"
                  />
                </div>
                <div class="mt-2 flex min-h-6 flex-wrap items-center gap-[13px] text-[15px] text-fg-2" aria-live="polite" data-testid="builder-person-found">
                  {canAdd && addDid ? (
                    <>
                      <Picture id={addDid} size={48} label="" />
                      <span class="flex min-w-0 flex-[1_1_200px] flex-col">
                        <b class="font-semibold text-fg [overflow-wrap:anywhere]">{foundName || fullDid(addDid)}</b>
                        {foundName ? (
                          <span class="break-all text-[13px]">{fullDid(addDid)}</span>
                        ) : (
                          <span>No name is known for this ID. They can still be in the agreement.</span>
                        )}
                        {foundExtra && <span>{foundExtra}</span>}
                      </span>
                      <Button kind="primary" onClick$={addTyped} data-testid="builder-person-add">
                        Add
                      </Button>
                    </>
                  ) : addDid && inAlready(addDid) ? (
                    "They are in the agreement already."
                  ) : (
                    foundLine(adding.value, looked)
                  )}
                </div>
                {offered.length > 0 && (
                  <div class="mt-2 flex flex-col gap-2" data-testid="builder-people-known">
                    <div class="flex flex-wrap gap-2" role="group" aria-label="People you know">
                      {offered.map((person) => (
                        <button
                          key={person.did}
                          type="button"
                          class="v-focus flex min-h-[46px] items-center gap-2.5 rounded-full py-1 pl-[7px] pr-[18px] text-[15px] font-medium text-fg shadow-[inset_0_0_0_1px_var(--v-inset-line)] hover:shadow-[inset_0_0_0_1px_var(--v-fg-2)]"
                          data-testid="builder-person-known"
                          onClick$={() => addNamed(person.did, person.username ? `@${person.username}` : undefined)}
                        >
                          <Picture id={person.did} size={34} label="" />
                          <span class="max-w-[22ch] truncate">{person.username ? `@${person.username}` : fullDid(person.did)}</span>
                        </button>
                      ))}
                    </div>
                  </div>
                )}
                <div class="mt-3">
                  <Button kind="quiet" class="-ml-3" onClick$={addPerson} data-testid="builder-person-later">
                    Name someone later
                  </Button>
                </div>
              </div>
            </section>
            <div class="flex flex-wrap items-center justify-between gap-3 [&_button]:min-w-[150px] max-sm:[&_button]:min-w-0">
              <div>
                {onStart$ && (
                  <Button size={50} disabled={busy.value} onClick$={onStart$} data-testid="builder-back-start">
                    Back
                  </Button>
                )}
              </div>
              <div class="flex flex-wrap gap-2.5">
                <Button kind="primary" size={50} disabled={busy.value || draft.people.length < 2} onClick$={next} data-testid="builder-next">
                  Next
                </Button>
              </div>
            </div>
          </div>
        )}

        {step.value === 2 && (
          <div class="v-read">
            <div class="flex min-w-0 flex-col gap-5">
              <section
                aria-label="Your agreement"
                class="v-card flex min-w-0 flex-col rounded-3xl px-[clamp(20px,3.5vw,40px)] pb-3 pt-3.5 max-sm:px-[18px] max-sm:py-1.5"
                data-testid="builder-sections"
              >
                <div class="flex flex-col" data-drop-end>
                  {draft.sections.map((section, i) => {
                    const number = numberAt(draft, i).has;
                    const open = openAt.value === i && !folded;
                    const clause = number === null ? undefined : clauses.find((c) => c.number === number);
                    const heading =
                      section.kind === "other"
                        ? `${SECTION_NAMES.other}: ${String(section.block.block).replace(/_/g, " ")} (kept as written)`
                        : blockLabel(section, null);
                    const label =
                      section.kind === "other"
                        ? `${SECTION_NAMES.other}: ${String(section.block.block).replace(/_/g, " ")} (kept as written)`
                        : blockLabel(section, number);
                    return (
                      <div
                        key={i}
                        data-drop-at={i}
                        data-testid="builder-section"
                        class={["flex flex-col", i > 0 && !open && openAt.value !== i - 1 && "border-t border-inset-line", drag?.moved && drag.from === i && "opacity-50"]}
                      >
                        {drag?.moved && drag.over === i && <div class="my-1 h-1 rounded-full bg-accent" data-testid="builder-drop-line" />}
                        {open ? (
                          <div
                            class="-mx-[clamp(8px,1.5vw,18px)] grid grid-cols-[30px_minmax(0,1fr)_92px] gap-x-2 rounded-[22px] bg-open px-[clamp(8px,1.5vw,18px)] pb-5 pt-4 shadow-[inset_0_0_0_1px_var(--v-control-line)] max-sm:grid-cols-[22px_minmax(0,1fr)_92px] max-sm:gap-x-1.5"
                            data-testid="builder-section-open"
                          >
                            <span class="font-semibold tabular-nums leading-[44px] text-fg-2">{number ?? ""}</span>
                            <h2 class="m-0 py-[9.5px] text-[19px] font-bold leading-[1.3] text-fg [overflow-wrap:anywhere]">
                              {section.kind === "other" ? heading : SECTION_NAMES[section.kind]}
                            </h2>
                            <div class="-mr-2.5 flex justify-end">
                              <button
                                type="button"
                                title="Remove"
                                aria-label="Remove this block"
                                class={`v-focus ${ROUND}`}
                                onClick$={() => {
                                  openAt.value = null;
                                  removeSection(draft, i);
                                }}
                                data-testid="builder-section-remove"
                              >
                                <Line d={TRASH} />
                              </button>
                              <span
                                class={`v-focus cursor-grab touch-none select-none ${ROUND}`}
                                title="Drag to move"
                                tabIndex={0}
                                role="button"
                                aria-label={`Move this block: ${label}. Arrow up or arrow down.`}
                                data-testid="builder-section-handle"
                                data-move-block={i}
                              >
                                <Line d={GRIP} />
                              </span>
                            </div>
                            <div class="col-span-2 col-start-2 flex min-w-0 flex-col gap-4 max-sm:col-span-3 max-sm:col-start-1">
                            <SectionFields
                              section={section}
                              targets={referTargets(draft, i)}
                              notes={referenceNotes(draft, i)}
                              number={numberAt(draft, i).takes}
                              refs={refNumbers(draft)}
                              terms={termsIn(draft, i)}
                              lost={lostTerms(draft)}
                              typed={typedClauses(draft, i)}
                              quoted={undefinedTerms(draft)
                                .filter((found) => found.at === i)
                                .map((found) => found.term)}
                              onRefer$={(to) => nameAt(draft, to)}
                              rowProblems={
                                section.kind === "words" && section.rows
                                  ? section.rows.map((_, n) => definitionProblem(draft, i, n))
                                  : []
                              }
                              onDefine$={(words) => {
                                // Into the list of definitions, made when there is none; opened to type what it means.
                                openAt.value = addDefinition(draft, words);
                              }}
                              onForget$={(term) => {
                                draft.terms = draft.terms.filter((t) => t.term !== term);
                              }}
                              sides={roles.map((role) => {
                                const holder = draft.people.find((p) => p.role === role);
                                const did = holder && holder.kind === "person" && holder.who.startsWith("did:flowsta:") ? holder.who : null;
                                const word = role.replace(/_/g, " ");
                                return {
                                  role,
                                  did,
                                  name: did ? (did === mine ? myName || "You" : names[did] || `The ${word}`) : `The ${word}`,
                                };
                              })}
                              people={draft.people.flatMap((p) =>
                                p.kind === "person" && p.who.startsWith("did:flowsta:")
                                  ? [{ did: p.who, label: p.who === mine ? myName || "You" : names[p.who] || `The ${p.role.replace(/_/g, " ")}` }]
                                  : [],
                              )}
                            />
                              <div class="flex justify-end">
                                <Button kind="primary" class="px-6" onClick$={() => (openAt.value = null)} data-testid="builder-section-done">
                                  Done
                                </Button>
                              </div>
                            </div>
                          </div>
                        ) : (
                          <div
                            role="button"
                            tabIndex={0}
                            aria-label={`${label}. Press to change it. Arrow up or arrow down moves it.`}
                            class={[
                              "v-focus group relative isolate grid cursor-pointer touch-none select-none grid-cols-[30px_minmax(0,1fr)_92px] gap-x-2 rounded-[18px] py-4 before:absolute before:-inset-x-3.5 before:inset-y-1 before:-z-10 before:rounded-[18px] hover:before:bg-hover max-sm:grid-cols-[22px_minmax(0,1fr)_92px] max-sm:gap-x-1.5",
                              openAt.value === i && "before:shadow-[inset_0_0_0_1px_var(--v-selected-line)]",
                            ]}
                            data-testid="builder-section-closed"
                            data-move-block={i}
                            onClick$={() => {
                              // A press with the mouse is read from the pointer; this is the key and the driver's click.
                              if (Date.now() - dragged.at > 400) openAt.value = i;
                            }}
                            onKeyDown$={(event) => {
                              if (event.key === "Enter" || event.key === " ") openAt.value = i;
                            }}
                          >
                            <span class="font-semibold tabular-nums leading-[44px] text-fg-2">{number ?? ""}</span>
                            <h2 class="m-0 py-[9.5px] text-[19px] font-bold leading-[1.3] text-fg [overflow-wrap:anywhere]">{heading}</h2>
                            <span class="-mr-2.5 flex justify-end" aria-hidden="true">
                              <span class={ROUND} title="Edit">
                                <Line d={PENCIL} />
                              </span>
                              <span class={`cursor-grab ${ROUND}`} title="Drag to move">
                                <Line d={GRIP} />
                              </span>
                            </span>
                            <div class="col-span-2 col-start-2 flex min-w-0 max-w-[66ch] flex-col gap-2.5 text-[17px] leading-[1.65] max-sm:col-span-3 max-sm:col-start-1">
                              {clause ? (
                                <>
                                  {clause.lines.slice(0, folded && openAt.value === i ? 2 : undefined).map((line, n) => (
                                    <p key={n} class="flex gap-2.5 text-fg">
                                      {line.number && <span class="flex-none tabular-nums text-fg-2">{line.number}</span>}
                                      <span class="min-w-0 whitespace-pre-wrap [overflow-wrap:anywhere]">{line.text}</span>
                                    </p>
                                  ))}
                                  {clause.table && (
                                    <span class="text-[14.5px] text-fg-2">
                                      A table of {clause.table.rows.length} {clause.table.rows.length === 1 ? "row" : "rows"}
                                    </span>
                                  )}
                                </>
                              ) : (
                                <span class="text-fg-2">
                                  {section.kind === "other" ? "Kept as it was written." : "Nothing in it yet. Press to fill it in."}
                                </span>
                              )}
                            </div>
                          </div>
                        )}
                      </div>
                    );
                  })}
                  {drag?.moved && drag.over === null && draft.sections.length > 0 && (
                    <div class="my-1 h-1 rounded-full bg-accent" data-testid="builder-drop-line" />
                  )}
                  {draft.sections.length === 0 && (
                    <div
                      class={[
                        "my-5 flex flex-col items-center rounded-[22px] border-2 border-dashed px-5 py-[46px] text-center text-fg-2",
                        drag?.moved && drag.over === null ? "border-selected-line bg-selected" : "border-control-line",
                      ]}
                      data-testid="builder-drop-here"
                    >
                      <b class="text-[18px] font-semibold text-fg">Your agreement is written here</b>
                      Press a block, or drag it in.
                    </div>
                  )}
                </div>
              </section>

              <Card data-testid="builder-attachments">
                <SectionLabel>Attached files</SectionLabel>
                {draft.attachments.map((file, n) => (
                  <div key={file.sha256} class="flex flex-wrap items-center justify-between gap-2.5" data-testid="builder-attached">
                    <div class="flex min-w-0 flex-col gap-1">
                      <span class="break-words text-base font-semibold text-fg">{file.name}</span>
                      <span class="text-[14.5px] text-fg-2">Everyone checks their own copy before they sign</span>
                      {(file.perceptual || looks[file.sha256]) && (
                        <label class="flex items-start gap-2 text-[13px] text-fg-2">
                          <input
                            type="checkbox"
                            checked={!!file.perceptual}
                            onChange$={(_, el) => {
                              if (el.checked) file.perceptual = looks[file.sha256] ?? file.perceptual;
                              else {
                                if (file.perceptual) looks[file.sha256] = file.perceptual;
                                delete file.perceptual;
                              }
                            }}
                            data-testid="builder-attached-look"
                          />
                          <span>
                            Also tell them when their copy is this picture resized or saved again.
                          </span>
                        </label>
                      )}
                    </div>
                    <button
                      type="button"
                      title="Take out"
                      aria-label={`Take ${file.name} out`}
                      disabled={busy.value}
                      class={`v-focus ${ROUND}`}
                      onClick$={() => {
                        draft.attachments.splice(n, 1);
                      }}
                      data-testid="builder-attached-remove"
                    >
                      <Line d={CROSS} />
                    </button>
                  </div>
                ))}
                <div class="flex justify-start">
                  <Button disabled={busy.value} onClick$={attachFile} data-testid="builder-attach">
                    Attach a file
                  </Button>
                </div>
              </Card>
            </div>

            <div class="v-read-side flex min-w-0 flex-col gap-4">
              <Card class={SIDE} data-testid="builder-blocks">
                <SectionLabel>Add a block</SectionLabel>
                <div class="-mx-2.5 flex flex-col gap-0.5">
                  {kindsShown.map((block) => (
                    <button
                      key={block.kind}
                      type="button"
                      data-testid={`builder-add-${block.kind}`}
                      class="v-focus flex min-h-[50px] w-full touch-none select-none items-center gap-[13px] rounded-2xl px-2.5 py-1 text-left hover:bg-inset"
                      onKeyDown$={(event) => {
                        if (event.key === "Enter" || event.key === " ") void addPressed(block.kind);
                      }}
                      data-add-block={block.kind}
                    >
                      <span class="flex h-9 w-9 flex-none items-center justify-center rounded-full bg-inset text-fg">
                        <Line d={BLOCK_ICONS[block.kind] ?? BLOCK_ICONS.words} size={18} />
                      </span>
                      <span class="flex min-w-0 flex-col">
                        <span class="text-[15.5px] font-semibold leading-tight text-fg">{block.name}</span>
                        <span class="text-[13.5px] leading-snug text-fg-2">{block.about}</span>
                      </span>
                    </button>
                  ))}
                </div>
                {(kindsHidden || moreKinds.value) && (
                  <div>
                    <Button kind="quiet" class="-ml-3" onClick$={() => (moreKinds.value = !moreKinds.value)} data-testid="builder-more-kinds">
                      {moreKinds.value ? "Show fewer" : "More blocks"}
                    </Button>
                  </div>
                )}

                <div data-testid="builder-reading" class="flex flex-col gap-3 empty:hidden">
                  {!checked.value.ok && (
                    <div class="flex flex-col gap-1.5" data-testid="builder-problems">
                      <span class="text-[15px] font-semibold text-fg">Not a valid agreement yet</span>
                      <ul class="flex list-disc flex-col gap-1 pl-5 text-[14px] text-fg-2">
                        {checked.value.problems.map((p) => (
                          <li key={p.at + p.says}>{problemLine(p, toDocument(draft, detail.document))}</li>
                        ))}
                      </ul>
                    </div>
                  )}
                  {(toSend.length > 0 || empties.length > 0) && (
                    <div class="flex flex-col gap-1 border-t border-inset-line pt-3.5" role="group" aria-label="Still to fill in" data-testid="builder-before-sending">
                      <span class="text-[15px] font-semibold text-fg">Still to fill in</span>
                      {toSend.map((p) => (
                        <span key={p.at + p.says} class="flex min-h-11 items-center gap-2.5 text-[15.5px] font-medium text-fg">
                          <Warn />
                          {problemLine(p, toDocument(draft, detail.document))}
                        </span>
                      ))}
                      {empties.map((one) => (
                        <span key={one.at + one.line} class="flex" data-testid="builder-empty-block">
                          <button
                            type="button"
                            class="v-focus flex min-h-11 items-center gap-2.5 rounded-lg text-left text-[15.5px] font-medium text-fg underline-offset-4 hover:underline"
                            onClick$={() => (openAt.value = one.at)}
                          >
                            <Warn />
                            {one.line}
                          </button>
                        </span>
                      ))}
                      {empties.length > 0 && <p class="text-[13px] text-fg-2">A block left empty is left out of the agreement.</p>}
                    </div>
                  )}
                </div>

                <div class="mt-1 flex gap-2.5 [&>button]:flex-1 [&>button]:px-3.5">
                  <Button size={50} disabled={busy.value} onClick$={() => (step.value = 1)} data-testid="builder-back">
                    Back
                  </Button>
                  <Button kind="primary" size={50} disabled={busy.value} onClick$={save} data-testid="builder-save">
                    Next
                  </Button>
                </div>
              </Card>
            </div>
          </div>
        )}
        {drag?.moved && (
          <div
            class="pointer-events-none fixed z-50 rounded-full border border-selected-line bg-selected px-4 py-2 text-sm font-bold text-fg"
            style={{ left: `${drag.x + 12}px`, top: `${drag.y + 12}px` }}
          >
            {BLOCKS.find((block) => block.kind === drag.kind)?.name}
          </div>
        )}
        {more.value && (
          <Dialog title="If the words and the rules disagree" data-testid="builder-wins-open">
            <Pick
              label="Which one counts?"
              value={draft.wins}
              choices={[
                ["rules", "The rules win"],
                ["words", "The words win"],
              ]}
              testid="builder-wins"
              onPick$={(value) => {
                draft.wins = value as Draft["wins"];
              }}
            />
            <Button q:slot="actions" kind="primary" onClick$={() => (more.value = false)} data-testid="builder-wins-done">
              Done
            </Button>
          </Dialog>
        )}
      </div>
    );
  },
);

/** The six dots that say a block can be moved. */
/** The drawing of each kind of block, on its row in the card that adds one. */
const BLOCK_ICONS: Record<string, string> = {
  words: "M4 6h16M4 11h16M4 16h10",
  promise: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM8.5 12.5l2.5 2.5 4.5-5",
  dates: "M5 6h14v14H5zM5 10h14M9 3v5M15 3v5",
  ending: "M9 4H5v16h4M14 8l4 4-4 4M18 12H9",
  definitions: "M5 4h11a3 3 0 0 1 3 3v13H8a3 3 0 0 1-3-3zM9 9h6M9 13h4",
  changing: "M4 20h4l10-10-4-4L4 16zM13 7l4 4",
  table: "M4 5h16v14H4zM4 10h16M10 5v14",
  review: "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 8v4l3 2",
  witnesses: "M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
  ais: "M6 9h12v10H6zM12 9V5M9 13v2M15 13v2",
};

const Line = component$<{ d: string; size?: number }>(({ d, size = 20 }) => (
  <svg aria-hidden="true" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="shrink-0">
    <path d={d} />
  </svg>
));
const PENCIL = "M4 20h4l10-10-4-4L4 16zM13 7l4 4";
const TRASH = "M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13M10 11v5M14 11v5";
const CROSS = "M6 6l12 12M18 6L6 18";
const GRIP = "M9 6h.01M15 6h.01M9 12h.01M15 12h.01M9 18h.01M15 18h.01";
const ROUND = "flex h-11 w-11 flex-none items-center justify-center rounded-full text-fg-2 hover:bg-inset hover:text-fg";

const Warn = component$(() => (
  <svg aria-hidden="true" width="12" height="12" viewBox="0 0 12 12" fill="var(--v-warn)" class="shrink-0">
    <path d="M6 1l5 9.5H1z" />
  </svg>
));

/** One side of the agreement as a block picks it: its part, and who holds it when someone is named. */
type Side = { role: string; did: string | null; name: string };

/**
 * The people agreeing as pills, to pick one or several: a picture, the
 * name and a tick on a picked one, never color alone.
 */
const SidePills = component$<{
  label: string;
  sides: Side[];
  picked: string[];
  several?: boolean;
  /** Adds "Everyone else", picked as "". */
  everyone?: boolean;
  onPress$: QRL<(value: string) => void>;
  testid: string;
}>(({ label, sides, picked, several = false, everyone = false, onPress$, testid }) => {
  const all = [...sides.map((side) => ({ value: side.role, did: side.did, name: side.name })), ...(everyone ? [{ value: "", did: null, name: "Everyone else" }] : [])];
  return (
    <div class="flex flex-col gap-[7px]">
      <span class="text-[15px] font-semibold text-fg">{label}</span>
      <div class="flex flex-wrap gap-2" role={several ? "group" : "radiogroup"} aria-label={label} data-testid={testid}>
        {all.map((one) => {
          const on = picked.includes(one.value);
          return (
            <button
              key={one.value}
              type="button"
              role={several ? undefined : "radio"}
              aria-checked={several ? undefined : on}
              aria-pressed={several ? on : undefined}
              data-testid={`${testid}-${one.value || "everyone"}`}
              onClick$={() => onPress$(one.value)}
              class={[
                "v-focus flex min-h-[46px] items-center gap-[9px] rounded-full pr-[18px] text-[15px] text-fg",
                one.did ? "pl-2" : "pl-[18px]",
                on ? "font-semibold shadow-[inset_0_0_0_2px_var(--v-fg)]" : "font-medium shadow-[inset_0_0_0_1px_var(--v-control-line)]",
              ]}
            >
              {one.did && <Picture id={one.did} size={32} label="" />}
              <span class="max-w-[24ch] truncate">{one.name}</span>
              {on && <Line d="M5 12l5 5 9-10" size={18} />}
            </button>
          );
        })}
      </div>
    </div>
  );
});

/** The fields of one section. The section is a part of the builder's store, so a change here is a change there. */
const SectionFields = component$<{
  section: Section;
  /** The sides of the agreement, to pick from by name. */
  sides: Side[];
  people: { did: string; label: string }[];
  /** The other blocks this one's words can refer to. */
  targets: { at: number; label: string }[];
  /** How each reference in its words reads now. */
  notes: { written: string; reads: string | null }[];
  /** This block's number, and the number each name refers to. */
  number: number;
  refs: Record<string, number>;
  /** The terms this block defines, the terms whose words are gone, and words in quotes that are not terms yet. */
  terms: string[];
  lost: string[];
  quoted: string[];
  /** Clause numbers typed as words that the agreement does not have. */
  typed: string[];
  onRefer$: QRL<(to: number) => string | null>;
  /** What is wrong with each row of a Definitions block. */
  rowProblems: (string | null)[];
  /** Puts words in the list of definitions. */
  onDefine$: QRL<(words: string) => void>;
  onForget$: QRL<(term: string) => void>;
}>(
  ({
    section,
    sides,
    people,
    targets,
    notes,
    number,
    refs,
    terms,
    lost,
    quoted,
    typed,
    onRefer$,
    rowProblems,
    onDefine$,
    onForget$,
  }) => {
    const termLines = (
      <>
        {terms.map((term) => (
          <span
            key={term}
            class={`flex flex-wrap items-center gap-2 text-[13px] ${lost.includes(term) ? "text-warn" : "text-fg-2"}`}
            data-testid="builder-term"
          >
            {lost.includes(term)
              ? `"${term}" is a defined term, and it is no longer written here.`
              : `"${term}" is a defined term: what is written here is its meaning. Wherever "${term}" appears in the agreement, a reader can point at it and read this.`}
            <button
              type="button"
              class="v-focus cursor-pointer font-bold text-link hover:text-link-hover"
              onClick$={() => onForget$(term)}
              data-testid="builder-term-remove"
            >
              Remove
            </button>
          </span>
        ))}
      </>
    );
    switch (section.kind) {
      case "words":
        if (section.rows) {
          const rows = section.rows;
          return (
            <>
              <span class="text-[13px] text-fg-2">
                Wherever one of these is written in the agreement, a reader can
                point at it and see what it means.
              </span>
              {rows.map((row, n) => (
                <div
                  key={n}
                  class="flex flex-col gap-1.5"
                  data-testid="builder-definition"
                >
                  <div class="flex items-end justify-between gap-2.5">
                    <div class="min-w-0 flex-1 sm:max-w-xs">
                      <Field
                        label="Word or phrase"
                        value={row.term}
                        placeholder="Fee"
                        onInput$={(v) => (row.term = v)}
                        data-testid="builder-definition-term"
                      />
                    </div>
                    <Button
                      kind="quiet"
                      onClick$={() => {
                        rows.splice(n, 1);
                      }}
                      data-testid="builder-definition-remove"
                    >
                      Remove
                    </Button>
                  </div>
                  <Field
                    label="What it means"
                    value={row.means}
                    placeholder="the amount the client pays the designer"
                    onInput$={(v) => (row.means = v)}
                    data-testid="builder-definition-means"
                  />
                  {rowProblems[n] && (
                    <span
                      class="text-[13px] text-warn"
                      data-testid="builder-definition-problem"
                    >
                      {rowProblems[n]}
                    </span>
                  )}
                </div>
              ))}
              <div class="flex justify-start">
                <Button
                  onClick$={() => {
                    rows.push({ term: "", means: "" });
                  }}
                  data-testid="builder-definition-add"
                >
                  Add another word
                </Button>
              </div>
            </>
          );
        }
        return (
          <>
            <Field
              label="Heading (optional)"
              value={section.heading}
              onInput$={(v) => (section.heading = v)}
              data-testid="builder-words-heading"
            />
            <ClauseEditor
              text={section.text}
              number={number}
              refs={refs}
              targets={targets}
              onText$={(text) => {
                section.text = text;
              }}
              onRefer$={onRefer$}
            />
            {notes
              .filter((note) => !note.reads)
              .map((note, n) => (
                <span
                  key={`${note.written}${n}`}
                  class="text-[13px] text-warn"
                  data-testid="builder-words-reference"
                >
                  {`${note.written} points at nothing in this agreement.`}
                </span>
              ))}
            {typed.map((n) => (
              <span
                key={n}
                class="text-[13px] text-warn"
                data-testid="builder-words-typed-clause"
              >
                {`"clause ${n}" is typed here, and this agreement has no clause ${n}. Use "Refer to a clause" so the number follows the clause.`}
              </span>
            ))}
            {termLines}
            {quoted.map((term) => (
              <span
                key={term}
                class="flex flex-wrap items-center gap-2 text-[13px] text-fg-2"
                data-testid="builder-term-quoted"
              >
                <button
                  type="button"
                  class="v-focus min-h-11 cursor-pointer text-[15px] font-semibold text-link underline underline-offset-4 hover:text-link-hover"
                  onClick$={() => onDefine$(term)}
                  data-testid="builder-term-define"
                >
                  {`Say what "${term}" means`}
                </button>
              </span>
            ))}
          </>
        );
      case "table":
        return (
          <>
            <Field
              label="Heading (optional)"
              value={section.heading}
              onInput$={(v) => (section.heading = v)}
              data-testid="builder-table-heading"
            />
            <div class="flex flex-col gap-1.5" data-testid="builder-table">
              {section.rows.map((row, r) => (
                <div key={r} class="flex items-center gap-1.5">
                  {row.map((cell, c) => (
                    <input
                      key={c}
                      type="text"
                      value={cell}
                      maxLength={500}
                      aria-label={`Row ${r + 1}, column ${c + 1}`}
                      onInput$={(_, el) => {
                        // A cell holds no "|": what is shown is what is kept.
                        if (el.value.includes("|"))
                          el.value = el.value.replace(/\|/g, "/");
                        section.rows[r][c] = el.value;
                      }}
                      class={`v-focus min-h-11 min-w-0 flex-1 rounded-[12px] border border-control-line bg-field px-3 text-[15px] text-fg ${section.header && r === 0 ? "font-bold" : ""}`}
                      data-testid="builder-table-cell"
                    />
                  ))}
                  <button
                    type="button"
                    class="v-focus min-h-11 min-w-11 cursor-pointer rounded-full text-fg-2 hover:text-fg disabled:opacity-40"
                    title="Remove this row"
                    aria-label={`Remove row ${r + 1}`}
                    disabled={section.rows.length <= 1}
                    onClick$={() => {
                      section.rows = section.rows.filter((_, n) => n !== r);
                    }}
                    data-testid="builder-table-row-remove"
                  >
                    ✕
                  </button>
                </div>
              ))}
            </div>
            <div class="flex flex-wrap items-center gap-1.5">
              <Button
                kind="quiet"
                disabled={section.rows.length >= 100}
                onClick$={() => {
                  section.rows = [
                    ...section.rows,
                    Array.from(
                      { length: section.rows[0]?.length ?? 1 },
                      () => "",
                    ),
                  ];
                }}
                data-testid="builder-table-row-add"
              >
                Add a row
              </Button>
              <Button
                kind="quiet"
                disabled={(section.rows[0]?.length ?? 0) >= 8}
                onClick$={() => {
                  section.rows = section.rows.map((row) => [...row, ""]);
                }}
                data-testid="builder-table-column-add"
              >
                Add a column
              </Button>
              <Button
                kind="quiet"
                disabled={(section.rows[0]?.length ?? 0) <= 1}
                onClick$={() => {
                  section.rows = section.rows.map((row) => row.slice(0, -1));
                }}
                data-testid="builder-table-column-remove"
              >
                Remove the last column
              </Button>
            </div>
            <label class="flex min-h-11 items-center gap-2.5 text-[15px] text-fg">
              <input
                type="checkbox"
                checked={section.header}
                onChange$={(_, el) => (section.header = el.checked)}
                data-testid="builder-table-header"
              />
              The first row names the columns
            </label>
            {termLines}
          </>
        );
      case "promise":
        return (
          <>
            <SidePills
              label="Who promises it?"
              sides={sides}
              picked={[section.who]}
              testid="builder-promise-who"
              onPress$={(value) => {
                section.who = value;
                if (section.to === value) section.to = "";
              }}
            />
            <Field
              label="What will they do?"
              value={section.what}
              placeholder="Deliver the logo as a vector file"
              onInput$={(v) => (section.what = v.slice(0, 200))}
              data-testid="builder-promise-what"
            />
            {sides.length > 2 && (
              <SidePills
                label="Who is it promised to?"
                sides={sides.filter((side) => side.role !== section.who)}
                picked={[section.to]}
                everyone
                testid="builder-promise-to"
                onPress$={(value) => {
                  section.to = value;
                }}
              />
            )}
            <DateField
              label="By when? (optional)"
              value={section.by.date}
              onPick$={(v) => (section.by.date = v)}
              data-testid="builder-promise-by"
            />
            <span class="text-[13px] text-fg-2">
              The Vault records this, and who said it was done and received.
            </span>
          </>
        );
      case "dates":
        return (
          <div class="flex flex-wrap gap-2.5">
            <DateField
              label="Starts"
              value={section.from.date}
              onPick$={(v) => (section.from.date = v)}
              data-testid="builder-dates-from"
            />
            <DateField
              label="Ends"
              value={section.until.date}
              onPick$={(v) => (section.until.date = v)}
              data-testid="builder-dates-until"
            />
          </div>
        );
      case "review":
        return (
          <Field
            label="Look at it again every (days)"
            value={section.everyDays}
            onInput$={(v) => (section.everyDays = v)}
            data-testid="builder-review-days"
          />
        );
      case "ending":
        return (
          <>
            <SidePills
              label="Who can end it?"
              sides={sides}
              picked={section.who}
              several
              testid="builder-ending-who"
              onPress$={(role) => {
                section.who = section.who.includes(role) ? section.who.filter((r) => r !== role) : [...section.who, role];
              }}
            />
            <Field
              label="Days of notice"
              value={section.noticeDays}
              onInput$={(v) => (section.noticeDays = v)}
              data-testid="builder-ending-notice"
            />
          </>
        );
      case "changing":
        return (
          <>
            <SidePills
              label="Who must sign a change?"
              sides={sides}
              picked={section.who}
              several
              testid="builder-changing-who"
              onPress$={(role) => {
                section.who = section.who.includes(role) ? section.who.filter((r) => r !== role) : [...section.who, role];
              }}
            />
            <Pick
              label="How many of them"
              value={neededPick(section.needed)}
              choices={[
                ["all", "All of them"],
                ["1", "Any one of them"],
                ...(["all", "1"].includes(neededPick(section.needed))
                  ? []
                  : [[neededPick(section.needed), `${neededPick(section.needed)} of them`] as [string, string]]),
              ]}
              testid="builder-changing-needed"
              onPick$={(value) => {
                section.needed = value === "all" ? undefined : Number(value);
              }}
            />
          </>
        );
      case "witnesses":
        return (
          <>
            {section.who.map((who, i) => (
              <div key={i} class="flex flex-wrap items-end gap-2.5">
                <div class="min-w-0 flex-1">
                  <Field
                    label="Username or permanent ID"
                    value={who.startsWith("did:flowsta:") ? fullDid(who) : who}
                    onInput$={(v) => (section.who[i] = v)}
                    data-testid="builder-witness-who"
                  />
                </div>
                <Button
                  kind="quiet"
                  onClick$={() => section.who.splice(i, 1)}
                  data-testid="builder-witness-remove"
                >
                  Remove
                </Button>
              </div>
            ))}
            <div class="flex justify-end">
              <Button
                onClick$={() => section.who.push("")}
                data-testid="builder-witness-add"
              >
                Add an observer
              </Button>
            </div>
          </>
        );
      case "ais":
        return (
          <>
            {section.named.map((row, i) => (
              <div key={i} class="flex flex-col gap-2.5">
                <div class="flex flex-wrap items-end gap-2.5">
                  <div class="min-w-0 flex-1">
                    <Field
                      label="The AI's name"
                      value={row.name}
                      onInput$={(v) => (row.name = v)}
                      data-testid="builder-ai-name"
                    />
                  </div>
                  <Button
                    kind="quiet"
                    onClick$={() => section.named.splice(i, 1)}
                    data-testid="builder-ai-remove"
                  >
                    Remove
                  </Button>
                </div>
                <SidePills
                  label="Who answers for it?"
                  sides={[
                    ...people.map((p) => ({ role: p.did, did: p.did, name: p.label })),
                    ...(row.answersTo && !people.some((p) => p.did === row.answersTo)
                      ? [{ role: row.answersTo, did: row.answersTo, name: fullDid(row.answersTo) }]
                      : []),
                  ]}
                  picked={[row.answersTo]}
                  testid="builder-ai-answers-to"
                  onPress$={(value) => {
                    row.answersTo = value;
                  }}
                />
                <span class="text-[13px] font-bold text-fg-2">
                  What it may do
                </span>
                <textarea
                  rows={3}
                  value={row.may}
                  onInput$={(_, el) => (row.may = el.value)}
                  class={AREA}
                  data-testid="builder-ai-may"
                />
                <div class="flex flex-wrap gap-2.5">
                  <DateField
                    label="Until (needed)"
                    value={row.until.date}
                    onPick$={(v) => (row.until.date = v)}
                    data-testid="builder-ai-until"
                  />
                  <div class="min-w-0 flex-1">
                    <Field
                      label="Its own identity (optional)"
                      value={
                        row.ai.startsWith("did:flowsta:")
                          ? fullDid(row.ai)
                          : row.ai
                      }
                      onInput$={(v) => (row.ai = v)}
                      data-testid="builder-ai-identity"
                    />
                  </div>
                </div>
              </div>
            ))}
            <div class="flex justify-end">
              <Button
                onClick$={() => section.named.push(newAi())}
                data-testid="builder-ai-add"
              >
                Name another AI
              </Button>
            </div>
          </>
        );
      case "other":
        return (
          <p class="whitespace-pre-wrap break-words text-[13px] text-fg-2">
            {typeof section.block.text === "string"
              ? section.block.text
              : "The builder does not edit this kind of section yet."}
          </p>
        );
    }
  },
);

/**
 * Who a person signs for: a company, or another person. It is what the
 * agreement says and nothing more, so it is two plain fields, shown only
 * when asked for.
 */
const SignsFor = component$<{ row: PersonRow; mine?: boolean }>(
  ({ row, mine }) => {
    if (row.kind === "other") return null;
    if (row.signsFor === undefined)
      return (
        <div class="flex w-full justify-start">
          <Button
            kind="quiet"
            onClick$={() => (row.signsFor = "")}
            data-testid="builder-person-for-open"
          >
            {mine ? "I sign for a company" : "They sign for a company"}
          </Button>
        </div>
      );
    return (
      <div class="flex w-full flex-col gap-1.5">
        <div class="flex flex-wrap items-end gap-2.5">
          <div class="min-w-0 flex-1">
            <Field
              label="Signing for"
              value={row.signsFor}
              placeholder="Acme Pty Ltd"
              onInput$={(v) => (row.signsFor = v)}
              data-testid="builder-person-for"
            />
          </div>
          <div class="w-56">
            <Field
              label="As (optional)"
              value={row.signsAs ?? ""}
              placeholder="Director"
              onInput$={(v) => (row.signsAs = v)}
              data-testid="builder-person-as"
            />
          </div>
          <Button
            kind="quiet"
            onClick$={() => {
              row.signsFor = undefined;
              row.signsAs = undefined;
            }}
            data-testid="builder-person-for-clear"
          >
            Remove
          </Button>
        </div>
        <span class="text-[13px] text-fg-2">
          The agreement will say this. Nothing checks it: the signature is{" "}
          {mine ? "your own" : "the person's own"}.
        </span>
      </div>
    );
  },
);
