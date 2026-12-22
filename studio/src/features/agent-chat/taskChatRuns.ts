import {
  CHAT_RUN_HOST,
  isLiveAgentRunState,
  selectRunState,
  type AgentStatusData,
  type RunRecord,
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
 * Every live chat and every open chat that was reopened gets a tab. When
 * none is live, the latest ordinary ended chat stays readable, unless the
 * latest chat was closed. Its predecessors do not take its place.
 */
export function selectTaskChatRuns(
  holding: AgentStatusData,
  taskId: string | null,
  history: readonly RunRecord[] = [],
): TaskChatRun[] {
  if (!taskId) return [];
  const task = compactWorktrackerId(taskId);
  const byId = new Map(history.map((run) => [run.agent_run_id, run]));
  for (const run of Object.values(holding.runs)) byId.set(run.agent_run_id, run);
  const runs = [...byId.values()]
    .filter((run) =>
      run.scope === "task" &&
      run.host === CHAT_RUN_HOST &&
      run.task_id !== null &&
      compactWorktrackerId(run.task_id) === task)
    .sort((a, b) => (a.started_at ?? a.updated_at).localeCompare(b.started_at ?? b.updated_at))
    .map((run): TaskChatRun & { closed: boolean; reopened: boolean } => {
      const state = holding.runs[run.agent_run_id] ? selectRunState(holding, run.agent_run_id) : run.state;
      const ended = !isLiveAgentRunState(state);
      return {
        runId: run.agent_run_id,
        ended,
        endKind: ended ? state : null,
        outsideActivityAt: run.outside_activity_at ?? null,
        closed: Boolean(run.closed_at),
        reopened: Boolean(run.reopened_at),
      };
    });
  const latest = runs.at(-1);
  const hasLive = runs.some((run) => !run.closed && !run.ended);
  return runs.flatMap(({ closed, reopened, ...run }) => (
    !closed && (!run.ended || reopened || (!hasLive && latest?.runId === run.runId))
      ? [run] : []
  ));
}

/** Equal when the same runs present the same way: the selection stays stable. */
export function sameTaskChatRuns(left: readonly TaskChatRun[], right: readonly TaskChatRun[]): boolean {
  return left.length === right.length && left.every((run, index) => {
    const other = right[index]!;
    return run.runId === other.runId && run.ended === other.ended &&
      run.endKind === other.endKind && run.outsideActivityAt === other.outsideActivityAt;
  });
}
