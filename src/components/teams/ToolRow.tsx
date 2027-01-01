/**
 * One tool of a team as its agreement states it: each part in the
 * agreement's words, how each role holds it, and Pause or Resume for
 * whoever may. The whole rule for a part is one step away.
 */
import { component$, useSignal, type QRL } from "@builder.io/qwik";
import { Button } from "~/components/ui/Button";
import { Dialog } from "~/components/ui/Dialog";
import { Row, RowNote, RowTitle } from "~/components/ui/Row";
import { Field } from "~/components/ui/Field";
import { StateMark } from "~/components/ui/StateMark";
import {
  heldSentences,
  heldShort,
  MAX_WHY,
  toolName,
  type Tool,
  roleSays,
} from "~/lib/teams";

/**
 * For someone who may not pause it: ask the people who may. The one line
 * of why is a step away and can be left empty.
 */
export const AskPause = component$<{
  id: string;
  show: boolean;
  busy: string | null;
  onAsk$?: QRL<(why: string) => void>;
}>(({ id, show, busy, onAsk$ }) => {
  const open = useSignal(false);
  const why = useSignal("");
  if (!show || !onAsk$) return null;
  return (
    <>
      <Button
        kind="secondary"
        data-testid="team-ask-pause"
        onClick$={() => {
          open.value = true;
        }}
      >
        Ask them to pause
      </Button>
      {open.value && (
        <Dialog title="Ask them to pause?" data-testid="team-ask-dialog">
          <span class="text-[15.5px] text-fg-2">Those who can pause it see your ask.</span>
          <Field
            label="Why, in a line (optional)"
            value={why.value}
            onInput$={(v) => {
              why.value = v.slice(0, MAX_WHY);
            }}
            data-testid="team-ask-why"
          />
          <Button q:slot="actions" disabled={busy !== null} data-testid="team-ask-cancel" onClick$={() => (open.value = false)}>
            Cancel
          </Button>
          <Button
            q:slot="actions"
            kind="primary"
            disabled={busy !== null}
            data-testid="team-ask-send"
            onClick$={async () => {
              await onAsk$(why.value);
              open.value = false;
            }}
          >
            {busy === `ask:${id}` ? "Asking…" : "Ask"}
          </Button>
        </Dialog>
      )}
    </>
  );
});

/** Pause or Resume, for whoever may; for everyone else the line says who can. */
export const PauseButton = component$<{
  id: string;
  paused: boolean;
  may: boolean;
  busy: string | null;
  onPause$: QRL<(resume: boolean) => void>;
}>(({ id, paused, may, busy, onPause$ }) =>
  may ? (
    <Button
      kind="secondary"
      disabled={busy !== null}
      data-testid={paused ? "team-resume" : "team-pause"}
      onClick$={() => onPause$(paused)}
    >
      {busy === `pause:${id}` ? "One moment…" : paused ? "Resume" : "Pause"}
    </Button>
  ) : null,
);

export const ToolRow = component$<{
  tool: Tool;
  line: string;
  who: string;
  busy: string | null;
  onPause$: QRL<(resume: boolean) => void>;
  canAsk?: boolean;
  onAsk$?: QRL<(why: string) => void>;
  /** Whether it takes the team's data off a device, in a line; `warn` where the rules ask for it and it can't. */
  removes?: string | null;
  warn?: boolean;
}>(({ tool, line, who, busy, onPause$, canAsk = false, onAsk$, removes = null, warn = false }) => (
  <div class="v-row relative flex flex-col" data-testid="team-tool">
    <Row wrap>
      <span q:slot="lead" class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-inset text-fg-2">
        <svg aria-hidden="true" width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
          <rect x="4" y="4" width="7" height="7" rx="1.5" />
          <rect x="13" y="4" width="7" height="7" rx="1.5" />
          <rect x="4" y="13" width="7" height="7" rx="1.5" />
          <path d="M16.500 13.500v6M13.500 16.500h6" />
        </svg>
      </span>
      <RowTitle>{toolName(tool.tool)}</RowTitle>
      <RowNote>
        In {tool.app}
        {line ? ` · ${line}` : ""}
      </RowNote>
      {removes && (
        <span class="text-[14.5px] text-fg-2" data-testid="team-tool-removes">
          {warn ? <StateMark mark="warn" class="!whitespace-normal !font-medium">{removes}</StateMark> : removes}
        </span>
      )}
      <div q:slot="end" class="flex items-center gap-2.5">
        {tool.paused_by && <StateMark mark="off">Paused</StateMark>}
        <PauseButton id={tool.tool} paused={tool.paused_by !== null} may={tool.i_can_pause} busy={busy} onPause$={onPause$} />
      </div>
    </Row>
    <div class="flex flex-col gap-3 px-3.5 pb-3.5 pl-[73px] max-[640px]:pl-3.5">
      <AskPause id={tool.tool} show={canAsk} busy={busy} onAsk$={onAsk$} />
      <div class="flex flex-col gap-2">
        {tool.parts.map((part) => (
          <details key={part.power} class="group" data-testid="team-tool-part">
            <summary class="v-focus flex cursor-pointer list-none flex-col gap-0.5 rounded-xl">
              <span class="text-[15px] text-fg">{part.says}</span>
              {part.held.map((held) => (
                <span key={held.role} class="text-[14px] text-fg-2">
                  {roleSays(held.role)}: {heldShort(held)}
                </span>
              ))}
            </summary>
            <div class="mt-2 flex flex-col gap-2 border-l-2 border-inset-line pl-3">
              {part.held.map((held) => (
                <div key={held.role} class="flex flex-col gap-1">
                  {heldSentences(held).map((sentence) => (
                    <span key={sentence} class="text-[13px] text-fg-2">
                      {sentence}
                    </span>
                  ))}
                  {held.limits !== null && (
                    <span class="text-[13px] text-fg-2">
                      Limits the app keeps to, as signed:{" "}
                      <span class="font-mono">
                        {JSON.stringify(held.limits)}
                      </span>
                    </span>
                  )}
                </div>
              ))}
              {who && (
                <span class="text-[13px] text-fg-2">
                  {who} can pause this tool, and so can anyone who can say yes
                  to an ask on it.
                </span>
              )}
            </div>
          </details>
        ))}
      </div>
    </div>
  </div>
));
