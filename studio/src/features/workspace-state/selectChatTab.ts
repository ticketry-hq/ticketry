import { useClientStore } from "../../state/clientStore";
import { rememberStudioWorkspaceTarget } from "./studioWorkspaceTarget";
import type { ForegroundOwner } from "../agents/terminal";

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
  preserveOutsideActivity = false,
}: {
  bucket: string;
  owner: ForegroundOwner;
  runId: string;
  sessionId: string | null;
  preserveOutsideActivity?: boolean;
}): void {
  const workspace = useClientStore.getState();
  if (sessionId) workspace.tabSelected(bucket, sessionId);
  workspace.selectChatRun(bucket, runId, { preserveOutsideActivity });
  if (owner === "studio") {
    rememberStudioWorkspaceTarget(
      bucket,
      sessionId ? { kind: "terminal", agentRunId: runId } : {
        kind: "chat", agentRunId: runId,
        ...(preserveOutsideActivity ? { preserveOutsideActivity: true } : {}),
      },
    );
  }
}
