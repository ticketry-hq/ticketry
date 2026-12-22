import { studioRuntime } from "../../runtime";
import { useTerminalStore } from "../agents/terminal";
import { useClientStore } from "../../state/clientStore";
import { dismissChatTab } from "./chatTabDismissals";

/**
 * `closeChat`'s development-chat branch, and only reachable through it: the
 * strip's close button, Command-W, `q` and the chat-view chord all call
 * `closeChat`, which hands a run with a terminal here. The tab goes away for
 * this page and the native view is closed. When it was the selected tab, the
 * run's terminal tab becomes the selected tab with the keyboard in it;
 * closing a chat tab that is not selected leaves the selection where it is.
 *
 * A hosted chat (a run with no terminal) never comes here: `closeChat`
 * closes it on the server. Called for such a run anyway, this returns false
 * and changes nothing.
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
