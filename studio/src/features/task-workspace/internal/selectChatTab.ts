import { useClientStore } from "../../../state/clientStore";
import { rememberStudioWorkspaceTarget } from "../../workspace-state/studioWorkspaceTarget";
import type { ForegroundOwner } from "../../agents/terminal";

/**
 * Selects a run's chat tab. When the run also has a terminal tab here (a
 * development chat), that session stays the selected terminal so its tmux
 * attachment stays mounted (hidden) under the chat. A hosted chat has no
 * terminal. Either way the chat is the durable target, restored after restart.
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
    rememberStudioWorkspaceTarget(bucket, { kind: "chat", agentRunId: runId });
  }
}
