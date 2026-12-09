import {
  CHAT_RUN_HOST,
  isLiveAgentRunState,
  selectRunState,
  type AgentStatusData,
} from "../agents/status";
import { compactWorktrackerId } from "../../shared/api/generatedWorktracker";

/** One of a ticket's chat-hosted runs, as its Chat tab presents it. */
export interface TaskChatRun {
  readonly runId: string;
  readonly ended: boolean;
  readonly endKind: string | null;
  readonly outsideActivityAt: string | null;
}

/**
 * A ticket's task-scoped chat-hosted runs that get a Chat tab (D-22, AC-12): each live
 * one, or, when none is live, the latest, so its transcript stays readable
 * after it ends. A replaced run gives way to its replacement. A closed run
 * never gets a tab and is never the ended fallback, so when every ended run
 * is closed there is no Chat tab. Task ids match in either form.
 */
export function selectTaskChatRuns(
  holding: AgentStatusData,
  taskId: string | null,
): TaskChatRun[] {
  if (!taskId) return [];
  const task = compactWorktrackerId(taskId);
  const runs = Object.values(holding.runs)
    .filter((run) =>
      run.scope === "task" &&
      run.host === CHAT_RUN_HOST &&
      run.task_id !== null &&
      compactWorktrackerId(run.task_id) === task &&
      !run.closed_at)
    .sort((a, b) => (a.started_at ?? a.updated_at).localeCompare(b.started_at ?? b.updated_at))
    .map((run): TaskChatRun => {
      const state = selectRunState(holding, run.agent_run_id);
      const ended = !isLiveAgentRunState(state);
      return {
        runId: run.agent_run_id,
        ended,
        endKind: ended ? state : null,
        outsideActivityAt: run.outside_activity_at ?? null,
      };
    });
  const live = runs.filter((run) => !run.ended);
  return live.length > 0 ? live : runs.slice(-1);
}

/** Equal when the same runs present the same way: the selection stays stable. */
export function sameTaskChatRuns(left: readonly TaskChatRun[], right: readonly TaskChatRun[]): boolean {
  return left.length === right.length && left.every((run, index) => {
    const other = right[index]!;
    return run.runId === other.runId && run.ended === other.ended &&
      run.endKind === other.endKind && run.outsideActivityAt === other.outsideActivityAt;
  });
}
