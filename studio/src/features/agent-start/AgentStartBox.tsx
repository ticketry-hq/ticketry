import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import type { WorkItem } from "../../shared/api/types";
import { IconChevronDown, IconPlay } from "../../shared/ui/icons";
import { KeyBadge } from "../../shared/ui/KeyChordHint";
import { registerNormalRunCommand } from "../work-items";
import { selectChatTab } from "../workspace-state/selectChatTab";
import { useActiveTaskRuns, type ActiveTaskRun } from "./activeTaskRuns";
import { ModelPicker } from "./ModelPicker";
import { RunningLine } from "./RunningLine";
import { EffortChoice, HostChoice, MacChoice, ScopeChoice } from "./StartChoices";
import { ProviderMark } from "./startIcons";
import { readStartOptions, refreshStaleStartOptions } from "./startOptions";
import { StartProblemNote, WaitingLaunchNote } from "./StartProblemNote";
import { CONTROL, FOCUS_RING, OUTLINED } from "./startStyles";
import { useAgentStart, type StageBinding } from "./useAgentStart";
import { useWaitingLaunch } from "./useWaitingLaunch";

/** Rust refuses a longer note. */
const NOTE_LIMIT = 8000;
const NOTE_MAX_HEIGHT = 120;

export interface AgentStartBoxProps {
  readonly task: WorkItem;
  readonly moduleId: string;
  readonly stageName: string;
  /** The stage's launch configuration; null offers a plain chat only. */
  readonly binding: StageBinding | null;
  /** The Run shortcut's keycap, where this box answers it. */
  readonly shortcut?: string | null;
  /** Answer the Run shortcut. One box per ticket does. */
  readonly answersShortcut?: boolean;
  readonly onOpenRun: (runId: string) => void;
}

/**
 * Starts an agent on a ticket: a note, the model and effort, the Mac, where
 * it runs and how long the choice lasts. While an agent works it is one line
 * that opens it. See docs/feature-map/agent-launch.md.
 */
export function AgentStartBox({
  task, moduleId, stageName, binding, shortcut, answersShortcut = false, onOpenRun,
}: AgentStartBoxProps) {
  const start = useAgentStart(task, moduleId, binding);
  const runs = useActiveTaskRuns(task.id);
  const { draft, plan, starting } = start;
  const waiting = useWaitingLaunch(task, runs.length);
  const [picking, setPicking] = useState(false);
  const note = useRef<HTMLTextAreaElement>(null);
  const model = useRef<HTMLButtonElement>(null);
  const machine = useRef<HTMLButtonElement>(null);
  const main = useRef<HTMLButtonElement>(null);
  // An agent starting on its own never hides a note being written.
  const open = runs.length === 0 || Boolean(draft.expanded || starting || draft.note);
  const focusNote = useRef(false);

  useLayoutEffect(() => {
    const field = note.current;
    if (!field) return;
    field.style.height = "auto";
    field.style.height = `${Math.min(field.scrollHeight, NOTE_MAX_HEIGHT)}px`;
    if (focusNote.current) {
      focusNote.current = false;
      field.focus();
    }
  }, [draft.note, open]);

  const openBox = () => {
    focusNote.current = true;
    start.expand();
  };
  const press = (justChat: boolean) => {
    if (plan.problem) (plan.problem.kind === "model" ? model : machine).current?.focus();
    else start.start(justChat);
  };
  const command = useRef(() => {});
  command.current = () => (open ? press(!binding) : openBox());
  useEffect(() => {
    if (!answersShortcut) return;
    return registerNormalRunCommand(task.id, () => command.current());
  }, [answersShortcut, task.id]);

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== "Enter" || !(event.metaKey || event.ctrlKey) || event.nativeEvent.isComposing) return;
    event.preventDefault();
    event.stopPropagation();
    press(!binding);
  };
  const openRun = (run: ActiveTaskRun) => {
    if (run.remote) selectChatTab({ bucket: task.id, owner: "studio", runId: run.runId, sessionId: null });
    else onOpenRun(run.runId);
  };
  const openPicker = () => {
    refreshStaleStartOptions();
    setPicking(true);
  };

  const missing = plan.problem?.kind === "model";
  const blocked = plan.problem !== null || Boolean(starting);
  const startingLabel = start.startingOn ? `Starting on ${start.startingOn}…` : "Starting…";
  const mainClass = `inline-flex h-7 flex-none items-center gap-1.5 bg-focus-accent px-3 text-sm font-bold text-pane-bg hover:brightness-110 active:brightness-95 disabled:cursor-not-allowed disabled:opacity-50 disabled:hover:brightness-100 ${FOCUS_RING} focus-visible:ring-text-primary`;

  return (
    <div
      role="group"
      aria-label="Start an agent"
      data-testid="agent-start-box"
      onKeyDown={onKeyDown}
      className="flex-none border-b border-pane-border px-4 py-2"
    >
      {runs.length > 0 ? (
        <RunningLine runs={runs} onOpen={openRun} onStartAnother={open ? null : openBox} />
      ) : null}
      {open ? (
        <div className={runs.length > 0 ? "mt-2" : ""}>
          <div className="border border-pane-border bg-pane-bg focus-within:border-focus-accent">
            <textarea
              ref={note}
              rows={1}
              aria-label="Note for the agent"
              placeholder="Anything extra for the agent? (optional)"
              value={draft.note}
              maxLength={NOTE_LIMIT}
              readOnly={Boolean(starting)}
              onChange={(event) => start.setNote(event.target.value)}
              className="block w-full resize-none bg-transparent px-3 pb-1 pt-2 text-sm text-text-primary outline-none placeholder:text-text-muted"
            />
            <div className="flex flex-wrap items-center gap-1 px-1.5 pb-1.5 pt-0.5">
              <button
                ref={model}
                type="button"
                aria-label={`Model: ${plan.title}${missing ? `, not on ${plan.mac.name}` : ""}`}
                aria-haspopup="dialog"
                aria-expanded={picking}
                disabled={Boolean(starting)}
                onClick={() => (picking ? setPicking(false) : openPicker())}
                className={`${CONTROL} ${missing ? "text-lifecycle-attention ring-1 ring-inset ring-lifecycle-attention" : "text-text-primary"}`}
              >
                {plan.wanted ? <ProviderMark provider={plan.wanted.provider} /> : null}
                <span className="truncate">{missing ? "! " : ""}{plan.title}</span>
                <IconChevronDown size={12} className="flex-none text-text-muted" />
              </button>
              <EffortChoice start={start} />
              <div className="ml-auto flex items-center gap-2">
                <button
                  type="button"
                  disabled={blocked}
                  title={binding ? `Start an agent on this ticket without the ${stageName} instructions` : "Start an agent on this ticket"}
                  onClick={() => press(true)}
                  className={binding ? OUTLINED : mainClass}
                  {...(binding ? {} : { ref: main })}
                >
                  {!binding && starting ? startingLabel : "Just chat"}
                  {!binding && shortcut && !starting ? <KeyBadge>{shortcut}</KeyBadge> : null}
                </button>
                {binding ? (
                  <button
                    ref={main}
                    type="button"
                    aria-label={starting ? startingLabel : `Run ${stageName}`}
                    aria-busy={Boolean(starting)}
                    disabled={blocked}
                    onClick={() => press(false)}
                    className={mainClass}
                  >
                    <IconPlay size={13} />
                    {starting ? startingLabel : `Run ${stageName}`}
                    {shortcut && !starting ? <KeyBadge>{shortcut}</KeyBadge> : null}
                  </button>
                ) : null}
              </div>
            </div>
          </div>
          <div className="mx-2 flex flex-wrap items-center gap-1 border border-t-0 border-pane-border bg-pane-title/40 px-1">
            <MacChoice
              start={start}
              triggerRef={machine}
              onOpen={() => {
                start.refreshFolders();
                refreshStaleStartOptions();
              }}
            />
            <HostChoice start={start} />
            <span className="flex-1" />
            <ScopeChoice start={start} stageName={stageName} runsStage={binding !== null} />
          </div>
          {starting ? null : (
            <StartProblemNote
              start={start}
              onChooseModel={openPicker}
              onRetry={() => {
                start.refreshFolders();
                void readStartOptions();
              }}
              onFixed={() => requestAnimationFrame(() => main.current?.focus())}
            />
          )}
        </div>
      ) : null}
      {waiting ? <WaitingLaunchNote message={waiting.message} /> : null}
      <span aria-live="polite" className="sr-only">{starting ? startingLabel : ""}</span>
      {picking && open ? (
        <ModelPicker
          mac={plan.mac}
          current={plan.found}
          favorites={start.favorites}
          triggerRef={model}
          onChoose={start.chooseModel}
          onToggleFavorite={start.toggleFavorite}
          onClose={() => setPicking(false)}
        />
      ) : null}
      {start.folderPrompt}
    </div>
  );
}
