import { closeChat } from "../../features/agent-chat";
import { bucketFor, useTerminalStore } from "../../features/agents/terminal/appNavigation";
import { TEMP_TASK_ID } from "../../features/agents/types";
import { useChangesWorkspace } from "../../features/agents/worktrees";
import { selectPlanWorkspaceActive, usePlanWorkspace } from "../../features/sprints";
import { useClientStore } from "../../state/clientStore";
import { rendersTab } from "../../features/workspace-tabs/renderedTabOrder";

/**
 * The selected workspace and the run whose chat tab it shows, if any. The
 * stored selection alone is not enough: once a selected chat's run leaves the
 * strip (it ended, or a development chat lost its terminal) the strip shows
 * the fallback tab instead, so a chat tab the strip does not render does not
 * count. With no strip mounted the stored selection stands.
 */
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
  const sessionId = ui.activeByTask[bucket];
  const runId = workspace.activeChatRunId ?? (sessionId
    ? useTerminalStore.getState().sessions[sessionId]?.agentRunId
    : null);
  if (!runId || rendersTab(bucket, { kind: "chat", id: runId }) === false) return null;
  return { bucket, runId };
}

/**
 * Closes the selected chat tab: Command-W or `q` from the page, or Command-W
 * from inside the chat view when `expectedRunId` names the chat that
 * reported it. A development chat hides its tab; a hosted chat is closed
 * (ended when live) through the one chat-close action, which also moves the
 * selection. Returns true when a chat was targeted, so the key is consumed
 * even while that chat's close is still in flight.
 */
export function closeActiveWorkspaceChat(expectedRunId?: string): boolean {
  const chat = activeWorkspaceChat();
  if (!chat || (expectedRunId && chat.runId !== expectedRunId)) return false;
  void closeChat(chat.bucket, chat.runId);
  return true;
}
