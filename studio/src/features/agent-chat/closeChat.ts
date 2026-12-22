import { studioRuntime } from "../../runtime";
import { apiErrorMessage } from "../../shared/api/errors";
import { toast, useClientStore } from "../../state/clientStore";
import { closeAgentRun } from "../agents/actions/agentRunActions";
import { CHAT_RUN_HOST } from "../agents/status";
import { isScratchBucket, useTerminalStore } from "../agents/terminal";
import { useChangesWorkspace } from "../agents/worktrees";
import { selectPlanWorkspaceActive, usePlanWorkspace } from "../sprints";
import { neighbourRunTab, renderedTabOrder } from "../workspace-tabs/renderedTabOrder";
import { requestWorkspaceSurfaceFocus } from "../workspace-tabs/surfaceFocusHandoff";
import type { WorkspaceTabIdentity } from "../workspace-tabs/types";
import { selectChatTab } from "../workspace-state/selectChatTab";
import { rememberStudioWorkspaceTarget } from "../workspace-state/studioWorkspaceTarget";
import { closeChatTab } from "./closeChatTab";
import { useClosingChats } from "./closingChats";
import { useEndChatFailures } from "./endChatFailures";

/**
 * Closes one run's chat tab. The strip's close button, page Command-W and
 * `q`, and Command-W inside the native chat view all come here.
 *
 * - A development chat (beside its run's terminal) only hides its tab, as
 *   before: the run keeps going and its terminal is selected.
 * - A hosted chat (Conversations or a ticket's Chat tab) sends
 *   `update_agent_run{close}`, which ends the run when it is live and puts
 *   it away. While the request is in flight the run is marked closing and a
 *   second close of it is ignored. When the tab was selected, the selection
 *   and the remembered target move at once, as after a terminal closes: the
 *   next run tab in the strip's order, else the previous, else Details. A
 *   Conversations chat is its workspace's only tab and lands on Details,
 *   with focus on the Conversations tree.
 *   A refused close shows a toast and leaves the tab, row and view.
 *
 * Nothing closes while Plan or Changes owns the window. Resolves true when
 * the chat closed (or its tab was hidden), false otherwise.
 */
export async function closeChat(bucket: string, runId: string): Promise<boolean> {
  if (selectPlanWorkspaceActive(usePlanWorkspace.getState())) return false;
  if (useChangesWorkspace.getState().active) return false;
  if (useTerminalStore.getState().sessionByRun[runId] !== undefined) {
    return closeChatTab(bucket, runId);
  }
  const closing = useClosingChats.getState();
  if (runId in closing.closing) return false;
  closing.markClosing(runId);
  try {
    if (chatSelected(bucket, runId)) moveSelectionOff(bucket, runId);
    try {
      await closeAgentRun(runId, CHAT_RUN_HOST);
    } catch (error) {
      console.warn("[agent-chat] chat was not closed", error);
      toast.error(`Chat could not be closed: ${apiErrorMessage(error)}`);
      return false;
    }
    useEndChatFailures.getState().clearFailure(runId);
    // Something may have selected the chat again while the close was in
    // flight (a restore, or a click before the tab left the strip).
    if (chatSelected(bucket, runId)) moveSelectionOff(bucket, runId);
    void studioRuntime().agentChat?.views?.close(runId).catch((error: unknown) => {
      console.warn("[agent-chat] close failed", error);
    });
    return true;
  } finally {
    useClosingChats.getState().clearClosing(runId);
  }
}

function chatSelected(bucket: string, runId: string): boolean {
  const view = useClientStore.getState().workspaces[bucket];
  return view?.active === "chat" && view.activeChatRunId === runId;
}

/**
 * Selects the tab that takes over from the closing chat, remembers it, and
 * moves focus with it: a terminal through its focuser, Details through the
 * workspace's surface-focus request. A chat takes focus itself once its view
 * shows the new selection.
 */
function moveSelectionOff(bucket: string, runId: string): void {
  const workspace = useClientStore.getState();
  workspace.invalidateWorkspaceIntent(bucket);
  const next = isScratchBucket(bucket)
    ? null
    : neighbourRunTab(tabsStillOpen(bucket, runId), { kind: "chat", id: runId });
  const terminal = useTerminalStore.getState();
  if (next?.kind === "chat") {
    selectChatTab({
      bucket,
      owner: "studio",
      runId: next.id,
      sessionId: terminal.sessionByRun[next.id] ?? null,
    });
    return;
  }
  if (next?.kind === "terminal") {
    workspace.tabSelected(bucket, next.id);
    workspace.setActive(bucket, "terminal");
    terminal.focusSession(next.id);
    const agentRunId = terminal.sessions[next.id]?.agentRunId;
    rememberStudioWorkspaceTarget(
      bucket,
      agentRunId ? { kind: "terminal", agentRunId } : { kind: "details" },
    );
    return;
  }
  workspace.setActive(bucket, "details");
  rememberStudioWorkspaceTarget(bucket, { kind: "details" });
  // A Conversations chat's workspace hides once Details is selected, so its
  // surface cannot take focus: the Conversations tree takes it instead.
  if (isScratchBucket(bucket)) focusConversationsTree();
  else requestWorkspaceSurfaceFocus(bucket, { kind: "details" });
}

function focusConversationsTree(): void {
  document
    .querySelector<HTMLElement>('[data-pane="tasks"] [role="tree"]')
    ?.focus({ preventScroll: true });
}

/**
 * The strip's order without the other chats whose close is still in flight,
 * so two quick closes never hand the selection to a chat that is going away.
 */
function tabsStillOpen(bucket: string, runId: string): readonly WorkspaceTabIdentity[] {
  const { closing } = useClosingChats.getState();
  return renderedTabOrder(bucket).filter(
    (tab) => !(tab.kind === "chat" && tab.id !== runId && tab.id in closing),
  );
}
