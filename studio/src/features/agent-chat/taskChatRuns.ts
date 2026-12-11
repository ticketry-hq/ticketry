import {
  CHAT_RUN_HOST,
  isLiveAgentRunState,
  selectRunState,
  type AgentStatusData,
  type BoardRunLocation,
  type RunRecord,
  type RunPresentationState,
} from "../agents/status";
import { compactWorktrackerId } from "../../shared/api/generatedWorktracker";

/** One of a ticket's chat runs with its stable name within the workspace. */
export interface TaskChatRun {
  readonly runId: string;
  readonly name: string;
  readonly workflowChat: boolean;
  readonly needsAttention: boolean;
  readonly ended: boolean;
  readonly endKind: string | null;
  readonly outsideActivityAt: string | null;
  readonly location?: BoardRunLocation | null;
}

// A failed T3 turn reports error while its chat remains open. Outcomes from
// the durable run projection arrive as exited or lost.
function isLiveChat(state: RunPresentationState | null): boolean {
  return state === "error" || isLiveAgentRunState(state);
}

export function hasLiveTaskChat(holding: AgentStatusData, taskId: string): boolean {
  const task = compactWorktrackerId(taskId);
  return Object.values(holding.runs).some((run) =>
    run.scope === "task" && run.host === CHAT_RUN_HOST &&
    run.task_id !== null && compactWorktrackerId(run.task_id) === task &&
    !run.closed_at && isLiveChat(selectRunState(holding, run.agent_run_id)));
}

/**
 * Keep each chat through End or a ticket close. A chat whose tab was closed
 * stays out of the strip. Restored ended chats supply history after resync.
 */
export function selectTaskChatRuns(
  holding: AgentStatusData,
  taskId: string | null,
  history: readonly RunRecord[] = [],
): TaskChatRun[] {
  if (!taskId) return [];
  const task = compactWorktrackerId(taskId);
  const runs = [...history.filter((run) => !holding.runs[run.agent_run_id]), ...Object.values(holding.runs)]
    .filter((run) =>
      run.scope === "task" &&
      run.host === CHAT_RUN_HOST &&
      run.task_id !== null &&
      compactWorktrackerId(run.task_id) === task)
    .sort((a, b) =>
      (a.started_at ?? a.updated_at).localeCompare(b.started_at ?? b.updated_at) ||
      a.agent_run_id.localeCompare(b.agent_run_id));
  return runs.flatMap((run): TaskChatRun[] => {
    if (run.closed_at) return [];
    const state = selectRunState(holding, run.agent_run_id) ?? run.state;
    const ended = !isLiveChat(state);
    return [{
      runId: run.agent_run_id,
      name: `Chat ${run.agent_run_id.slice(-8)}`,
      workflowChat: run.workflow_chat ?? false,
      needsAttention: state === "needs_input" || state === "permission_required" || state === "error",
      ended,
      endKind: ended ? state : null,
      outsideActivityAt: run.outside_activity_at ?? null,
      location: run.board_location ?? null,
    }];
  });
}

export function taskChatName(run: Pick<TaskChatRun, "name" | "workflowChat">): string {
  return run.workflowChat ? `${run.name} · Workflow` : run.name;
}

export function sameTaskChatRuns(left: readonly TaskChatRun[], right: readonly TaskChatRun[]): boolean {
  return left.length === right.length && left.every((run, index) => {
    const other = right[index]!;
    return run.runId === other.runId && run.name === other.name &&
      run.workflowChat === other.workflowChat && run.needsAttention === other.needsAttention &&
      run.ended === other.ended && run.endKind === other.endKind &&
      run.outsideActivityAt === other.outsideActivityAt &&
      run.location?.mac_id === other.location?.mac_id &&
      run.location?.mac_name === other.location?.mac_name &&
      run.location?.person_id === other.location?.person_id &&
      run.location?.person_name === other.location?.person_name &&
      run.location?.source_run_id === other.location?.source_run_id &&
      run.location?.t3_environment_id === other.location?.t3_environment_id &&
      run.location?.t3_thread_id === other.location?.t3_thread_id &&
      run.location?.last_known === other.location?.last_known &&
      run.location?.remote === other.location?.remote;
  });
}
