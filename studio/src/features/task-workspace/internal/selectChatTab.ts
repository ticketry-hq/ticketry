import { useClientStore } from "../../../state/clientStore";
import { rememberStudioWorkspaceTarget } from "../../workspace-state/studioWorkspaceTarget";
import type { ForegroundOwner } from "../../agents/terminal";

/**
 * Selects a run's chat tab. The run's terminal session stays the workspace's
 * selected terminal, so its tmux attachment stays mounted (hidden) under the
 * chat and the Stories row still follows the run. The durable target is the
 * run's terminal: the chat tab is never restored on its own.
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
  sessionId: string;
}): void {
  const workspace = useClientStore.getState();
  workspace.tabSelected(bucket, sessionId);
  workspace.setActive(bucket, "chat");
  if (owner === "studio") {
    rememberStudioWorkspaceTarget(bucket, { kind: "chat", agentRunId: runId });
  }
}
