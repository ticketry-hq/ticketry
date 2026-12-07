import { studioRuntime } from "../../runtime";
import { useTerminalStore } from "../agents/terminal";
import { useClientStore } from "../../state/clientStore";
import { dismissChatTab } from "./chatTabDismissals";

/**
 * Closes one run's chat tab: the strip's close button and Command-W (from
 * the page or from inside the chat view) all come here. The tab goes away for
 * this page and the native view is closed. When it was the selected tab, the
 * run's terminal tab becomes the selected tab with the keyboard in it;
 * closing a chat tab that is not selected leaves the selection where it is.
 */
export function closeChatTab(bucket: string, runId: string): void {
  dismissChatTab(runId);
  const sessionId = useTerminalStore.getState().sessionByRun[runId];
  const workspace = useClientStore.getState();
  const selected = sessionId !== undefined &&
    workspace.workspaces[bucket]?.active === "chat" &&
    workspace.activeByTask[bucket] === sessionId;
  if (selected) {
    workspace.setActive(bucket, "terminal");
    useTerminalStore.getState().focusSession(sessionId);
  }
  void studioRuntime().agentChat?.views?.close(runId).catch((error: unknown) => {
    console.warn("[agent-chat] close failed", error);
  });
}
