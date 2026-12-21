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
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Steps } from "./Steps";
import { Button } from "~/components/ui/Button";
import { Card, Inset, SectionLabel } from "~/components/ui/Card";
import { DateField } from "~/components/ui/DateField";
import { Field } from "~/components/ui/Field";
import {
  fullDid,
  broughtLine,
  type CheckedText,
  type Detail,
  type Person,
} from "~/lib/agreements";
import {
  BLOCKS,
  addDefinition,
  definitionProblem,
  unfinishedDefinitions,
  definitionsAt,
  kindName,
  syncDefinitions,
  type BlockKind,
  emptyOnes,
  fromDocument,
  identityOf as asIdentity,
  problemLine,
  templateStart,
  moved,
  movedTo,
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
const PICK =
  "v-focus min-h-12 w-full rounded-full border border-control-line bg-field px-[18px] text-base text-fg";

/** The place under the pointer a block would land: before a block, at the end (null), or nowhere. */
function dropPlace(x: number, y: number): number | null | undefined {
  for (const under of document.elementsFromPoint(x, y)) {
    const row = (under as HTMLElement).closest?.(
      "[data-drop-at]",
    ) as HTMLElement | null;
    if (row) return Number(row.dataset.dropAt);
    if ((under as HTMLElement).closest?.("[data-drop-end]")) return null;
  }
  return undefined;
}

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
    // The choices few people need, shown when asked for.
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

    // A username is looked up while it is typed, so who it names is seen
    // before going on. Kept by what was typed, without the @.
    const looked = useStore<Looked>({});
    useTask$(({ track, cleanup }) => {
      const all = track(() => typed.list.join("\n"));
      if (!isBrowser) return;
      const timer = setTimeout(() => {
        all.split("\n").forEach((value, i) => {
          // An identity typed or pasted, with or without "did:flowsta:" in
          // front, is taken as it is; its name is looked up to show.
          const did = asIdentity(value);
          if (!did) return;
          if (typed.list[i] !== did) typed.list[i] = did;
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
    });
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
                // Pressed without moving: it goes at the end.
                if (!end.moved) void add(kind);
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
                if (!end?.moved || end.over === undefined) return;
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

    return (
      <div class="flex flex-col gap-5" data-testid="agreement-builder">
        <div class="flex flex-col gap-1.5">
          <input
            value={draft.title}
            placeholder="Give it a title"
            aria-label="Title"
            onInput$={(_, el) => (draft.title = el.value)}
            class="v-focus w-full rounded-[18px] border border-transparent bg-transparent px-1 text-[32px] font-extrabold leading-tight text-fg placeholder:text-fg-2 hover:border-control-line focus:border-control-line"
            data-testid="builder-title"
          />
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
        {failed.value && (
          <Alert
            tone="warn"
            title="That did not work"
            data-testid="builder-failed"
          >
            {failed.value}
          </Alert>
        )}
        <div class={["flex flex-col gap-5", step.value === 1 && "max-w-3xl"]}>
          <div class="flex flex-col gap-5">
            {step.value === 1 && (
              <Card data-testid="builder-people">
                <SectionLabel>Who is agreeing</SectionLabel>
                {draft.people.map((row, i) => (
                  <Inset key={i}>
                    {row.kind === "other" ? (
                      <span class="text-[15px] text-fg">
                        A team, as {row.role.replace(/_/g, " ")} (kept as
                        written)
                      </span>
                    ) : mine && row.kind === "person" && row.who === mine ? (
                      <div
                        class="flex flex-wrap items-end gap-2.5"
                        data-testid="builder-person-me"
                      >
                        <div class="w-56">
                          <Field
                            label="Called in this agreement"
                            value={row.role.replace(/_/g, " ")}
                            placeholder="client"
                            onInput$={(v) =>
                              (draft.people[i].role = roleName(v))
                            }
                            data-testid="builder-person-role"
                          />
                        </div>
                        <div class="flex min-h-12 min-w-0 flex-1 flex-col justify-center px-[18px]">
                          <span class="text-base font-bold text-fg">
                            {myName ? `You (${myName})` : "You"}
                          </span>
                          <span class="break-all text-[13px] text-fg-2">
                            {fullDid(mine)}
                          </span>
                        </div>
                        <SignsFor row={row} mine />
                      </div>
                    ) : (
                      <div class="flex flex-col gap-1.5">
                        <div class="flex flex-wrap items-end gap-2.5">
                          <div class="w-56">
                            <Field
                              label="Called in this agreement"
                              value={row.role.replace(/_/g, " ")}
                              placeholder="client"
                              onInput$={(v) =>
                                (draft.people[i].role = roleName(v))
                              }
                              data-testid="builder-person-role"
                            />
                          </div>
                          {typed.list[i]?.startsWith("did:flowsta:") ? (
                            <div
                              class="flex min-h-12 min-w-0 flex-1 flex-col justify-center px-[18px]"
                              data-testid="builder-person-named"
                              title={typed.list[i]}
                            >
                              <span class="break-all text-base font-bold text-fg">
                                {names[typed.list[i]] || fullDid(typed.list[i])}
                              </span>
                              {names[typed.list[i]] && (
                                <span class="break-all text-[13px] text-fg-2">
                                  {fullDid(typed.list[i])}
                                </span>
                              )}
                              {!names[typed.list[i]] &&
                                looked[typed.list[i]] === "nobody" && (
                                  <span class="text-[13px] text-fg-2">
                                    No name is known for this identity. It can
                                    still be in the agreement.
                                  </span>
                                )}
                            </div>
                          ) : (
                            <div class="min-w-0 flex-1">
                              <Field
                                label="Their Flowsta username or DID"
                                value={typed.list[i] ?? ""}
                                placeholder="Leave empty to name them later"
                                onInput$={(v) => (typed.list[i] = v)}
                                data-testid="builder-person-who"
                              />
                            </div>
                          )}
                          {typed.list[i]?.startsWith("did:flowsta:") && (
                            <Button
                              kind="quiet"
                              onClick$={() => (typed.list[i] = "")}
                              data-testid="builder-person-change"
                            >
                              Change
                            </Button>
                          )}
                          <Button
                            kind="quiet"
                            onClick$={() => removePerson(i)}
                            data-testid="builder-person-remove"
                          >
                            Remove
                          </Button>
                        </div>
                        {foundLine(typed.list[i] ?? "", looked) && (
                          <span
                            class="text-[13px] text-fg-2 sm:pl-[14.625rem]"
                            data-testid="builder-person-found"
                          >
                            {foundLine(typed.list[i] ?? "", looked)}
                          </span>
                        )}
                        {(typed.list[i] ?? "").trim() && <SignsFor row={row} />}
                      </div>
                    )}
                  </Inset>
                ))}
                <div class="flex justify-end">
                  <Button onClick$={addPerson} data-testid="builder-person-add">
                    Add a person
                  </Button>
                </div>
              </Card>
            )}

            {step.value === 2 && (
              <div class="grid items-start gap-5 md:grid-cols-[minmax(0,16rem)_minmax(0,1fr)]">
                <Card data-testid="builder-blocks">
                  <SectionLabel>Blocks</SectionLabel>
                  <span class="text-[13px] text-fg-2">
                    Drag a block into your agreement, or press it.
                  </span>
                  <div class="flex flex-col gap-2">
                    {BLOCKS.map((block) => {
                      const there =
                        block.once &&
                        (block.kind === "definitions"
                          ? definitionsAt(draft) >= 0
                          : draft.sections.some(
                              (section) =>
                                section.kind === block.kind &&
                                !(section.kind === "words" && section.rows),
                            ));
                      return (
                        <button
                          key={block.kind}
                          type="button"
                          aria-disabled={there}
                          data-testid={`builder-add-${block.kind}`}
                          class="v-focus flex w-full touch-none select-none flex-col gap-0.5 rounded-[18px] border border-inset-line bg-inset px-4 py-2.5 text-left transition-colors hover:border-selected-line aria-disabled:opacity-50"
                          onKeyDown$={(event) => {
                            if (there) return;
                            if (event.key === "Enter" || event.key === " ")
                              void add(block.kind);
                          }}
                          data-add-block={block.kind}
                        >
                          <span class="text-[15px] font-bold text-fg">
                            {block.name}
                          </span>
                          <span class="text-[13px] text-fg-2">
                            {there ? "In the agreement already" : block.about}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                </Card>
                <Card data-testid="builder-sections">
                  <SectionLabel>Your agreement</SectionLabel>
                  <div class="flex flex-col gap-2.5" data-drop-end>
                    {draft.sections.map((section, i) => (
                      <div
                        key={i}
                        data-drop-at={i}
                        class={[
                          "flex flex-col gap-1.5",
                          drag?.moved && drag.from === i && "opacity-50",
                        ]}
                      >
                        {drag?.moved && drag.over === i && (
                          <div class="h-1 rounded-full bg-selected-line" />
                        )}
                        <Inset>
                          <div
                            class="flex flex-col gap-2.5"
                            data-testid="builder-section"
                          >
                            <div class="flex flex-wrap items-center justify-between gap-2">
                              <span
                                class="flex min-h-11 flex-1 cursor-grab touch-none select-none items-center gap-2 text-xs font-bold uppercase tracking-[0.12em] text-label"
                                title="Drag to move it"
                                tabIndex={0}
                                role="button"
                                aria-label={`Move this block: ${kindName(section)}. Arrow up or arrow down.`}
                                data-testid="builder-section-handle"
                                data-move-block={i}
                              >
                                <svg
                                  aria-hidden="true"
                                  width="12"
                                  height="16"
                                  viewBox="0 0 12 16"
                                  fill="currentColor"
                                  class="shrink-0 text-fg-2"
                                >
                                  <circle cx="3" cy="3" r="1.5" />
                                  <circle cx="9" cy="3" r="1.5" />
                                  <circle cx="3" cy="8" r="1.5" />
                                  <circle cx="9" cy="8" r="1.5" />
                                  <circle cx="3" cy="13" r="1.5" />
                                  <circle cx="9" cy="13" r="1.5" />
                                </svg>
                                {numberAt(draft, i).has !== null && (
                                  <span class="tabular-nums text-fg-2">
                                    {numberAt(draft, i).has}.
                                  </span>
                                )}
                                {section.kind === "other"
                                  ? `${SECTION_NAMES.other}: ${String(section.block.block).replace(/_/g, " ")} (kept as written)`
                                  : kindName(section)}
                              </span>
                              <div class="flex gap-1.5">
                                <Button
                                  kind="quiet"
                                  onClick$={() => {
                                    removeSection(draft, i);
                                  }}
                                  data-testid="builder-section-remove"
                                >
                                  Remove
                                </Button>
                              </div>
                            </div>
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
                                  ? section.rows.map((_, n) =>
                                      definitionProblem(draft, i, n),
                                    )
                                  : []
                              }
                              onDefine$={(words) => {
                                // Into the list of definitions, made when there is none; opened to type what it means.
                                openAt.value = addDefinition(draft, words);
                              }}
                              onForget$={(term) => {
                                draft.terms = draft.terms.filter(
                                  (t) => t.term !== term,
                                );
                              }}
                              roles={roles}
                              people={draft.people.flatMap((p) =>
                                p.kind === "person" &&
                                p.who.startsWith("did:flowsta:")
                                  ? [
                                      {
                                        did: p.who,
                                        label: `${names[p.who] || fullDid(p.who)} (${p.role.replace(/_/g, " ")})`,
                                      },
                                    ]
                                  : [],
                              )}
                            />
                          </div>
                        </Inset>
                      </div>
                    ))}
                    <div
                      class={[
                        "flex items-center justify-center rounded-[18px] border-2 border-dashed px-4 py-7 text-center text-[15px] text-fg-2",
                        draft.sections.length === 0 && "min-h-[22rem]",
                        drag?.moved && drag.over === null
                          ? "border-selected-line bg-selected"
                          : "border-inset-line",
                      ]}
                      data-testid="builder-drop-here"
                    >
                      {draft.sections.length === 0
                        ? "Your agreement is built here. Drag a block in, or press one."
                        : "Drag the next block here, or press one."}
                    </div>
                  </div>
                  {needsWins(draft) && (
                    <div class="flex flex-col gap-2.5">
                      <div class="flex justify-end">
                        <Button
                          kind="quiet"
                          onClick$={() => (more.value = !more.value)}
                          data-testid="builder-more"
                        >
                          More
                        </Button>
                      </div>
                      {more.value && (
                        <label class="flex flex-col gap-1.5">
                          <span class="text-[13px] font-bold text-fg-2">
                            If the words and the rules disagree
                          </span>
                          <select
                            class={PICK}
                            value={draft.wins}
                            onChange$={(_, el) =>
                              (draft.wins = el.value as Draft["wins"])
                            }
                            data-testid="builder-wins"
                          >
                            <option
                              value="rules"
                              selected={draft.wins === "rules"}
                            >
                              The rules win
                            </option>
                            <option
                              value="words"
                              selected={draft.wins === "words"}
                            >
                              The words win
                            </option>
                          </select>
                        </label>
                      )}
                    </div>
                  )}
                </Card>
              </div>
            )}

            {step.value === 1 ? (
              <div class="flex flex-wrap items-center justify-between gap-2.5">
                <div>
                  {onStart$ && (
                    <Button
                      disabled={busy.value}
                      onClick$={onStart$}
                      data-testid="builder-back-start"
                    >
                      Back
                    </Button>
                  )}
                </div>
                <div class="flex flex-wrap gap-2.5">
                  <Button
                    disabled={busy.value}
                    onClick$={onCancel$}
                    data-testid="builder-cancel"
                  >
                    Cancel
                  </Button>
                  <Button
                    kind="primary"
                    disabled={busy.value}
                    onClick$={next}
                    data-testid="builder-next"
                  >
                    Next
                  </Button>
                </div>
              </div>
            ) : (
              <div class="flex flex-wrap justify-end gap-2.5">
                <Button
                  disabled={busy.value}
                  onClick$={() => (step.value = 1)}
                  data-testid="builder-back"
                >
                  Back
                </Button>
                <Button
                  kind="primary"
                  disabled={busy.value}
                  onClick$={save}
                  data-testid="builder-save"
                >
                  Next
                </Button>
              </div>
            )}
          </div>

          {step.value === 2 && (
            <Card data-testid="builder-attachments">
              <SectionLabel>Attached files</SectionLabel>
              <p class="text-[14px] text-fg-2">
                For a schedule, a price list or a plan that is part of the
                agreement. The agreement names the file by its fingerprint. Send
                them the file yourself: their Vault checks their copy is the
                same file before they sign.
              </p>
              {draft.attachments.map((file, n) => (
                <div
                  key={file.sha256}
                  class="flex flex-wrap items-center justify-between gap-2.5"
                  data-testid="builder-attached"
                >
                  <div class="flex min-w-0 flex-col gap-1">
                    <span class="break-words text-[15px] font-bold text-fg">
                      {file.name}
                    </span>
                    {(file.perceptual || looks[file.sha256]) && (
                      <label class="flex items-start gap-2 text-[13px] text-fg-2">
                        <input
                          type="checkbox"
                          checked={!!file.perceptual}
                          onChange$={(_, el) => {
                            if (el.checked)
                              file.perceptual =
                                looks[file.sha256] ?? file.perceptual;
                            else {
                              if (file.perceptual)
                                looks[file.sha256] = file.perceptual;
                              delete file.perceptual;
                            }
                          }}
                          data-testid="builder-attached-look"
                        />
                        <span>
                          Tell them when their copy is this picture resized or
                          saved again. This puts a fingerprint of how the
                          picture looks into the agreement.
                        </span>
                      </label>
                    )}
                  </div>
                  <Button
                    kind="quiet"
                    disabled={busy.value}
                    onClick$={() => {
                      draft.attachments.splice(n, 1);
                    }}
                    data-testid="builder-attached-remove"
                  >
                    Remove
                  </Button>
                </div>
              ))}
              <div class="flex justify-start">
                <Button
                  disabled={busy.value}
                  onClick$={attachFile}
                  data-testid="builder-attach"
                >
                  Attach a file
                </Button>
              </div>
            </Card>
          )}

          <div class="flex flex-col gap-5" data-testid="builder-reading">
            {step.value === 2 && !checked.value.ok && (
              <Alert
                tone="warn"
                title="Not a valid agreement yet"
                data-testid="builder-problems"
              >
                <ul class="flex list-disc flex-col gap-1 pl-5">
                  {checked.value.problems.map((p) => (
                    <li key={p.at + p.says}>
                      {problemLine(p, toDocument(draft, detail.document))}
                    </li>
                  ))}
                </ul>
              </Alert>
            )}
            {step.value === 2 &&
              ((checked.value.ok && checked.value.before_sending.length > 0) ||
                emptyOnes(draft).length > 0) && (
                <Alert
                  tone="info"
                  title="Still to fill in"
                  data-testid="builder-before-sending"
                >
                  <ul class="flex list-disc flex-col gap-1 pl-5">
                    {checked.value.ok &&
                      checked.value.before_sending.map((p) => (
                        <li key={p.at + p.says}>
                          {problemLine(p, toDocument(draft, detail.document))}
                        </li>
                      ))}
                    {emptyOnes(draft).map((line, i) => (
                      <li key={i + line} data-testid="builder-empty-block">
                        {line}
                      </li>
                    ))}
                  </ul>
                  {emptyOnes(draft).length > 0 && (
                    <p class="mt-2">
                      A block left empty is left out of the agreement.
                    </p>
                  )}
                </Alert>
              )}
          </div>
        </div>
        {drag?.moved && (
          <div
            class="pointer-events-none fixed z-50 rounded-full border border-selected-line bg-selected px-4 py-2 text-sm font-bold text-fg"
            style={{ left: `${drag.x + 12}px`, top: `${drag.y + 12}px` }}
          >
            {BLOCKS.find((block) => block.kind === drag.kind)?.name}
          </div>
        )}
      </div>
    );
  },
);

/** The fields of one section. The section is a part of the builder's store, so a change here is a change there. */
const SectionFields = component$<{
  section: Section;
  roles: string[];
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
    roles,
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
                  Add a term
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
                {`"${term}" is set in quotes. Is it a term this agreement defines?`}
                <button
                  type="button"
                  class="v-focus cursor-pointer font-bold text-link hover:text-link-hover"
                  onClick$={() => onDefine$(term)}
                  data-testid="builder-term-define"
                >
                  Define it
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
            <div class="flex flex-wrap gap-2.5">
              <label class="flex flex-1 flex-col gap-1.5">
                <span class="text-[13px] font-bold text-fg-2">Who does it</span>
                <select
                  class={PICK}
                  value={section.who}
                  onChange$={(_, el) => (section.who = el.value)}
                  data-testid="builder-promise-who"
                >
                  {roles.map((role) => (
                    <option
                      key={role}
                      value={role}
                      selected={section.who === role}
                    >
                      {`The ${role.replace(/_/g, " ")}`}
                    </option>
                  ))}
                </select>
              </label>
              <label class="flex flex-1 flex-col gap-1.5">
                <span class="text-[13px] font-bold text-fg-2">For whom</span>
                <select
                  class={PICK}
                  value={section.to}
                  onChange$={(_, el) => (section.to = el.value)}
                  data-testid="builder-promise-to"
                >
                  <option value="" selected={section.to === ""}>
                    Everyone else in it
                  </option>
                  {roles
                    .filter((role) => role !== section.who)
                    .map((role) => (
                      <option
                        key={role}
                        value={role}
                        selected={section.to === role}
                      >
                        {`The ${role.replace(/_/g, " ")}`}
                      </option>
                    ))}
                </select>
              </label>
            </div>
            <Field
              label="What they are to do, in one line"
              value={section.what}
              placeholder="Deliver the logo as a vector file"
              onInput$={(v) => (section.what = v.slice(0, 200))}
              data-testid="builder-promise-what"
            />
            <DateField
              label="By when (optional)"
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
            label="Everyone looks at it again every (days)"
            value={section.everyDays}
            onInput$={(v) => (section.everyDays = v)}
            data-testid="builder-review-days"
          />
        );
      case "ending":
        return (
          <>
            <span class="text-[13px] font-bold text-fg-2">Who can end it</span>
            <div class="flex flex-wrap gap-x-5 gap-y-1.5">
              {roles.map((role) => (
                <label
                  key={role}
                  class="flex items-center gap-2 text-[15px] text-fg"
                >
                  <input
                    type="checkbox"
                    checked={section.who.includes(role)}
                    onChange$={(_, el) => {
                      section.who = el.checked
                        ? [...section.who.filter((r) => r !== role), role]
                        : section.who.filter((r) => r !== role);
                    }}
                    data-testid="builder-ending-who"
                  />
                  {role.replace(/_/g, " ")}
                </label>
              ))}
            </div>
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
            <span class="text-[13px] font-bold text-fg-2">
              Who must agree to a change
            </span>
            <div class="flex flex-wrap gap-x-5 gap-y-1.5">
              {roles.map((role) => (
                <label
                  key={role}
                  class="flex items-center gap-2 text-[15px] text-fg"
                >
                  <input
                    type="checkbox"
                    checked={section.who.includes(role)}
                    onChange$={(_, el) => {
                      section.who = el.checked
                        ? [...section.who.filter((r) => r !== role), role]
                        : section.who.filter((r) => r !== role);
                    }}
                    data-testid="builder-changing-who"
                  />
                  {role.replace(/_/g, " ")}
                </label>
              ))}
            </div>
            <label class="flex flex-col gap-1.5">
              <span class="text-[13px] font-bold text-fg-2">
                How many of them
              </span>
              <select
                class={PICK}
                value={neededPick(section.needed)}
                onChange$={(_, el) =>
                  (section.needed =
                    el.value === "all" ? undefined : Number(el.value))
                }
                data-testid="builder-changing-needed"
              >
                <option
                  value="all"
                  selected={neededPick(section.needed) === "all"}
                >
                  All of them
                </option>
                <option value="1" selected={neededPick(section.needed) === "1"}>
                  Any one of them
                </option>
                {!["all", "1"].includes(neededPick(section.needed)) && (
                  <option value={neededPick(section.needed)} selected>
                    {`${neededPick(section.needed)} of them`}
                  </option>
                )}
              </select>
            </label>
          </>
        );
      case "witnesses":
        return (
          <>
            {section.who.map((who, i) => (
              <div key={i} class="flex flex-wrap items-end gap-2.5">
                <div class="min-w-0 flex-1">
                  <Field
                    label="An observer: username or identity"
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
                <label class="flex flex-col gap-1.5">
                  <span class="text-[13px] font-bold text-fg-2">
                    Who answers for it
                  </span>
                  <select
                    class={PICK}
                    value={row.answersTo}
                    onChange$={(_, el) => (row.answersTo = el.value)}
                    data-testid="builder-ai-answers-to"
                  >
                    <option value="" selected={!row.answersTo}>
                      Pick one of the people agreeing
                    </option>
                    {people.map((p) => (
                      <option
                        key={p.did}
                        value={p.did}
                        selected={row.answersTo === p.did}
                      >
                        {p.label}
                      </option>
                    ))}
                    {row.answersTo &&
                      !people.some((p) => p.did === row.answersTo) && (
                        <option value={row.answersTo} selected>
                          {fullDid(row.answersTo)}
                        </option>
                      )}
                  </select>
                </label>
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
