import { compactWorktrackerId } from "../../shared/api/generatedWorktracker";
import {
  isChatHostedRun,
  selectRunState,
  useAgentStatusSelection,
  type AgentStatusData,
  type RunPresentationState,
} from "../agents/status";
import { modelDisplayName, providerDisplayName } from "./modelNames";

export interface ActiveTaskRun {
  readonly runId: string;
  readonly state: RunPresentationState;
  /** "Opus 5.5", else its provider. */
  readonly name: string;
  readonly macName: string | null;
  readonly remote: boolean;
  readonly chat: boolean;
}

/** An agent at work or waiting on the person; an idle or ended one is neither. */
const ACTIVE: ReadonlySet<RunPresentationState> = new Set([
  "starting", "working", "needs_input", "permission_required", "reconnecting", "stalled",
]);

export function selectActiveTaskRuns(holding: AgentStatusData, taskId: string): ActiveTaskRun[] {
  const task = compactWorktrackerId(taskId);
  return Object.values(holding.runs).flatMap((run) => {
    if (run.scope !== "task" || run.closed_at || !run.task_id || compactWorktrackerId(run.task_id) !== task) return [];
    const state = selectRunState(holding, run.agent_run_id);
    if (!state || !ACTIVE.has(state)) return [];
    return [{
      runId: run.agent_run_id,
      state,
      name: run.launch_model ? modelDisplayName(run.launch_model) : providerDisplayName(run.agent ?? "agent"),
      macName: run.board_location?.mac_name ?? null,
      remote: run.board_location?.remote ?? false,
      chat: isChatHostedRun(run),
    }];
  });
}

const sameRuns = (left: ActiveTaskRun[], right: ActiveTaskRun[]) =>
  left.length === right.length && left.every((run, index) => {
    const other = right[index]!;
    return run.runId === other.runId && run.state === other.state && run.name === other.name
      && run.macName === other.macName && run.chat === other.chat;
  });

export function useActiveTaskRuns(taskId: string): ActiveTaskRun[] {
  return useAgentStatusSelection((holding) => selectActiveTaskRuns(holding, taskId), sameRuns);
}

const DOING: Partial<Record<RunPresentationState, string>> = {
  starting: "is starting",
  needs_input: "is waiting for your answer",
  permission_required: "is asking for permission",
  reconnecting: "is reconnecting",
  stalled: "has gone quiet",
};

const WAITING_ON_YOU: ReadonlySet<RunPresentationState> = new Set(["needs_input", "permission_required"]);

/** The run the line names and opens: one waiting on the person first. */
export function leadingRun(runs: readonly ActiveTaskRun[]): ActiveTaskRun | undefined {
  return runs.find((run) => WAITING_ON_YOU.has(run.state)) ?? runs[0];
}

export function runningText(runs: readonly ActiveTaskRun[]): { readonly text: string; readonly attention: boolean } {
  const lead = leadingRun(runs);
  if (!lead) return { text: "", attention: false };
  const attention = WAITING_ON_YOU.has(lead.state);
  const others = runs.length - 1;
  const text = `${lead.name} ${DOING[lead.state] ?? "is working on this"}`;
  return { text: others > 0 ? `${text} · ${others} more` : text, attention };
}
