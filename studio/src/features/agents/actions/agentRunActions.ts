import { useStudioStore, setModuleTabHidden } from "../../projects";
import { getEffectiveModuleTabsSnapshot, getModulePresentationsSnapshot, hiddenModuleIds } from "../../module-tabs";
import { prepareExplicitStoryReveal, getStorySprintFilterGeneration } from "../../work-items";
import { isChatHostedRun, readAgentRun } from "../status";
import { closeChatConversation, endChatConversation, scratchBucketId } from "../terminal";
import {
  bucketFor,
  foregroundKey,
  useTerminalForegroundStore,
  useTerminalStore,
} from "../terminal/appNavigation";
import { TEMP_TASK_ID } from "../types";
import { studioRuntime } from "../../../runtime";
import { editionHas } from "../../../shared/config/edition";
import { useClientStore } from "../../../state/clientStore";
import { revealRunStory } from "./revealRunStory";
import { selectedRunSession } from "./selectedAgentRun";
import { rememberStudioWorkspaceTarget } from "../../workspace-state/studioWorkspaceTarget";
import {
  AGENT_RUN_ACTIONS,
  type AgentRunActionId,
} from "../../../app/navigation/actionIds";

function runIdFrom(payload: unknown): string | null {
  if (typeof payload === "string" && payload.length > 0) return payload;
  if (!payload || typeof payload !== "object") return null;
  const runId = (payload as { runId?: unknown }).runId;
  return typeof runId === "string" && runId.length > 0 ? runId : null;
}

async function focusAgentRun(payload?: unknown): Promise<boolean> {
  const runId = runIdFrom(payload);
  if (!runId) return false;

  const run = readAgentRun(runId);
  if (!run || run.board_location?.remote) return false;
  const selectedProjectId = useStudioStore.getState().selectedProjectId;
  if (!selectedProjectId) return false;
  if (run.project_id && run.project_id !== selectedProjectId) return false;

  const taskId = run.scope === "task" ? run.task_id : null;
  if (run.scope === "task" && !taskId) return false;
  prepareExplicitStoryReveal(selectedProjectId, run.module_id, taskId);
  useClientStore.getState().setStorySearchQuery("");
  const generation = getStorySprintFilterGeneration(selectedProjectId);
  // Sprint intent is hidden and unchangeable without sprint planning, so it
  // cannot invalidate an explicit reveal there.
  const isCurrent = () => useStudioStore.getState().selectedProjectId === selectedProjectId
    && (!editionHas("sprintPlanning") || getStorySprintFilterGeneration(selectedProjectId) === generation);
  if (!getEffectiveModuleTabsSnapshot(selectedProjectId).restricted
    && hiddenModuleIds(getModulePresentationsSnapshot(selectedProjectId)).has(run.module_id)) {
    try { await setModuleTabHidden(selectedProjectId, run.module_id, false); }
    catch { return false; }
    if (!isCurrent()) return false;
  }

  let workspace = useClientStore.getState();
  if (workspace.selectedModuleId !== run.module_id) {
    await workspace.selectModule(run.module_id, { isCurrent });
    workspace = useClientStore.getState();
    if (workspace.selectedModuleId !== run.module_id || !isCurrent()) return false;
  }

  if (isChatHostedRun(run)) return focusChatRun(runId, run.module_id);

  const terminal = useTerminalStore.getState();
  let sessionId = terminal.sessionByRun[runId] ?? null;
  if (!sessionId || !terminal.sessions[sessionId]) {
    try {
      sessionId = terminal.attachRun(runId);
    } catch {
      return false;
    }
  }

  const session = useTerminalStore.getState().sessions[sessionId];
  if (!session) return false;
  const bucket = bucketFor(session.taskId, session.moduleId);
  workspace = useClientStore.getState();
  // Commit the explicit destination before selecting the Story mounts its
  // workspace and restores the previously remembered surface.
  workspace.invalidateWorkspaceIntent(bucket);
  rememberStudioWorkspaceTarget(bucket, { kind: "terminal", agentRunId: runId });
  workspace.setActive(bucket, "terminal");
  workspace.selectTask(taskId ?? TEMP_TASK_ID);
  if (taskId) revealRunStory(selectedProjectId, run.module_id, taskId);
  workspace.setEditViewZone("active-tab-body");
  workspace.setEditViewBodyEngaged(true);
  useTerminalForegroundStore
    .getState()
    .acquire(foregroundKey(session), "studio");
  useTerminalStore.getState().focusSession(sessionId);
  return true;
}

/**
 * A chat run is a Conversation with no terminal: focusing it opens its chat
 * tab in the module's Conversations workspace.
 */
function focusChatRun(runId: string, moduleId: string): boolean {
  const bucket = scratchBucketId(moduleId);
  const workspace = useClientStore.getState();
  workspace.invalidateWorkspaceIntent(bucket);
  rememberStudioWorkspaceTarget(bucket, { kind: "chat", agentRunId: runId });
  workspace.selectChatRun(bucket, runId);
  workspace.selectTask(TEMP_TASK_ID);
  workspace.setEditViewZone("active-tab-body");
  workspace.setEditViewBodyEngaged(true);
  return true;
}

/**
 * Ends a run by its host. A chat run ends through `update_agent_run{end}`
 * (its turn stops, the chat stays readable) and the lists are read again. A
 * terminal run is ended by closing its terminal, so this declines it. The
 * caller may name the host when the run is not in the status holding.
 */
export async function endAgentRun(
  runId: string,
  host: string | undefined = readAgentRun(runId)?.host,
): Promise<boolean> {
  if (!isChatHostedRun({ host }) || readAgentRun(runId)?.board_location?.remote) return false;
  await endChatConversation(runId);
  return true;
}

/**
 * Closes a chat run: `update_agent_run{close}` ends it when live and puts it
 * away. A terminal run closes through its terminal session, so this declines
 * it. Throws when the close is refused.
 */
export async function closeAgentRun(
  runId: string,
  host: string | undefined = readAgentRun(runId)?.host,
): Promise<boolean> {
  if (!isChatHostedRun({ host }) || readAgentRun(runId)?.board_location?.remote) return false;
  await closeChatConversation(runId);
  return true;
}

async function toggleVoiceTranscription(): Promise<boolean> {
  await studioRuntime().launchkey.toggleHandyTranscription();
  return true;
}

function selectedRunViewerHandle(): string | null {
  const session = selectedRunSession();
  if (
    !session?.agentRunId ||
    session.status !== "ready" ||
    session.transport !== "ready"
  ) {
    return null;
  }
  return session.sessionId;
}

async function submitSelectedRunTerminal(): Promise<boolean> {
  const viewerHandle = selectedRunViewerHandle();
  if (!viewerHandle) return false;
  await studioRuntime().launchkey.submitTerminal(viewerHandle);
  return true;
}

export { AGENT_RUN_ACTIONS };
export { selectedRunSession };

export {
  readSelectedAgentRunId,
  subscribeSelectedAgentRun,
} from "./selectedAgentRun";

export function dispatchAgentRunAction(
  actionId: AgentRunActionId,
  payload?: unknown,
): Promise<boolean> {
  switch (actionId) {
    case AGENT_RUN_ACTIONS.focusAgentRun:
      return focusAgentRun(payload);
    case AGENT_RUN_ACTIONS.toggleVoiceTranscription:
      return toggleVoiceTranscription();
    case AGENT_RUN_ACTIONS.submitSelectedRunTerminal:
      return submitSelectedRunTerminal();
  }
}
