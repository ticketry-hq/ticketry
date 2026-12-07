import {
  bucketFor,
  useTerminalStore,
  type SessionMeta,
} from "../terminal/appNavigation";
import { TEMP_TASK_ID } from "../types";
import { useClientStore } from "../../../state/clientStore";

/** The selected Story's workspace bucket, when a Story is selected. */
function selectedBucket(): string | null {
  const workspace = useClientStore.getState();
  if (!workspace.selectedTaskId) return null;
  return workspace.selectedTaskId === TEMP_TASK_ID
    ? bucketFor(null, workspace.selectedModuleId)
    : bucketFor(workspace.selectedTaskId, workspace.selectedModuleId);
}

/** The bucket's selected terminal session; it stays selected under a chat tab. */
function selectedSessionIn(bucket: string): SessionMeta | null {
  const sessionId = useClientStore.getState().activeByTask[bucket];
  return (sessionId && useTerminalStore.getState().sessions[sessionId]) || null;
}

/**
 * The terminal session shown for the selected Story, when its terminal tab is
 * active. Terminal input and terminal focus use this, so a chat tab in front
 * of the run does not count.
 */
export function selectedRunSession(): SessionMeta | null {
  const bucket = selectedBucket();
  if (!bucket) return null;
  if (useClientStore.getState().workspaces[bucket]?.active !== "terminal") return null;
  return selectedSessionIn(bucket);
}

/**
 * The agent run in front of the user: its terminal tab or its chat tab is
 * shown. A chat tab names its own run, so a hosted chat (which has no
 * terminal) is never mistaken for the terminal Conversation shown before it.
 */
export function readSelectedAgentRunId(): string | null {
  const bucket = selectedBucket();
  if (!bucket) return null;
  const workspace = useClientStore.getState().workspaces[bucket];
  const active = workspace?.active;
  if (active === "chat" && workspace?.activeChatRunId) return workspace.activeChatRunId;
  if (active !== "terminal" && active !== "chat") return null;
  return selectedSessionIn(bucket)?.agentRunId ?? null;
}

export function subscribeSelectedAgentRun(listener: () => void): () => void {
  const stopWorkspace = useClientStore.subscribe(listener);
  const stopTerminal = useTerminalStore.subscribe(listener);
  return () => {
    stopWorkspace();
    stopTerminal();
  };
}
