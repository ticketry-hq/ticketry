import {
  CHAT_RUN_HOST,
  isLiveAgentRunState,
  readAgentStatusHolding,
  selectRunState,
} from "../status";
import { compactWorktrackerId } from "../../../shared/api/generatedWorktracker";

/**
 * A live task-scoped chat run on the work item, as the status holding has it now, or
 * null. Read when a launch on the item was refused `chat_host_unavailable`
 * with no detail, to tell "the host is down" from "a live chat run cannot be
 * stopped" (S3).
 */
export function liveChatRunOn(issueId: string): string | null {
  const holding = readAgentStatusHolding();
  const task = compactWorktrackerId(issueId);
  const run = Object.values(holding.runs).find((candidate) =>
    candidate.scope === "task" &&
    candidate.task_id !== null &&
    compactWorktrackerId(candidate.task_id) === task &&
    candidate.host === CHAT_RUN_HOST &&
    isLiveAgentRunState(selectRunState(holding, candidate.agent_run_id)));
  return run?.agent_run_id ?? null;
}
