import { useClientStore } from "../../../state/clientStore";
import { rememberStudioWorkspaceTarget } from "../../workspace-state/studioWorkspaceTarget";
import type { ForegroundOwner } from "../../agents/terminal";

/**
 * Selects a run's chat tab. When the run also has a terminal tab here (a
 * development chat), that session stays the selected terminal so its tmux
 * attachment stays mounted (hidden) under the chat, and the durable target
 * is that run's terminal: a reload lands on its own session. A hosted chat
 * has no terminal; its chat is the durable target.
 */
export function selectChatTab({
  bucket,
  owner,
  runId,
  sessionId,
}: {
  bucket: string;
  owner: ForegroundOwner;
  runId: string;
  sessionId: string | null;
}): void {
  const workspace = useClientStore.getState();
  if (sessionId) workspace.tabSelected(bucket, sessionId);
  workspace.selectChatRun(bucket, runId);
  if (owner === "studio") {
    rememberStudioWorkspaceTarget(
      bucket,
      sessionId ? { kind: "terminal", agentRunId: runId } : { kind: "chat", agentRunId: runId },
    );
  }
}
