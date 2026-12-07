import { closeChatTab } from "../../features/agent-chat";
import { bucketFor, useTerminalStore } from "../../features/agents/terminal/appNavigation";
import { TEMP_TASK_ID } from "../../features/agents/types";
import { useChangesWorkspace } from "../../features/agents/worktrees";
import { selectPlanWorkspaceActive, usePlanWorkspace } from "../../features/sprints";
import { useClientStore } from "../../state/clientStore";

/** The selected workspace and the run whose chat tab it shows, if any. */
export function activeWorkspaceChat(): { bucket: string; runId: string } | null {
  if (selectPlanWorkspaceActive(usePlanWorkspace.getState())) return null;
  if (useChangesWorkspace.getState().active) return null;
  const ui = useClientStore.getState();
  const taskId = ui.selectedTaskId;
  if (!taskId) return null;
  const bucket = bucketFor(
    taskId === TEMP_TASK_ID ? null : taskId,
    ui.selectedModuleId,
  );
  const workspace = ui.workspaces[bucket];
  if (workspace?.active !== "chat") return null;
  if (workspace.activeChatRunId) return { bucket, runId: workspace.activeChatRunId };
  const sessionId = ui.activeByTask[bucket];
  const runId = sessionId
    ? useTerminalStore.getState().sessions[sessionId]?.agentRunId
    : null;
  return runId ? { bucket, runId } : null;
}

/**
 * Closes the selected chat tab: Command-W from the page, or from inside the
 * chat view when `expectedRunId` names the chat that reported it. A hosted
 * chat is its Conversation's only tab and does not close.
 */
export function closeActiveWorkspaceChat(expectedRunId?: string): boolean {
  const chat = activeWorkspaceChat();
  if (!chat || (expectedRunId && chat.runId !== expectedRunId)) return false;
  return closeChatTab(chat.bucket, chat.runId);
}
