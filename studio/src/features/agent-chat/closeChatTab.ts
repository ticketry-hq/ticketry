import { studioRuntime } from "../../runtime";
import { useTerminalStore } from "../agents/terminal";
import { useClientStore } from "../../state/clientStore";
import { dismissChatTab } from "./chatTabDismissals";

/**
 * Closes one run's development chat tab: the strip's close button and
 * Command-W (from the page or from inside the chat view) all come here. The
 * tab goes away for this page and the native view is closed. When it was the
 * selected tab, the run's terminal tab becomes the selected tab with the
 * keyboard in it; closing a chat tab that is not selected leaves the
 * selection where it is.
 *
 * A hosted chat has no terminal tab: it is its Conversation's only tab, so it
 * has no close control and this returns false without changing anything.
 */
export function closeChatTab(bucket: string, runId: string): boolean {
  const sessionId = useTerminalStore.getState().sessionByRun[runId];
  if (sessionId === undefined) return false;
  dismissChatTab(runId);
  const workspace = useClientStore.getState();
  const view = workspace.workspaces[bucket];
  const selected = view?.active === "chat" &&
    (view.activeChatRunId ? view.activeChatRunId === runId
      : workspace.activeByTask[bucket] === sessionId);
  if (selected) {
    workspace.tabSelected(bucket, sessionId);
    workspace.setActive(bucket, "terminal");
    useTerminalStore.getState().focusSession(sessionId);
  }
  void studioRuntime().agentChat?.views?.close(runId).catch((error: unknown) => {
    console.warn("[agent-chat] close failed", error);
  });
  return true;
}
