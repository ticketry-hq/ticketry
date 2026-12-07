import { useTerminalStore } from "../../../../../features/agents/terminal/appNavigation";
import { scratchBucketId } from "../../../../../features/agents/terminal";
import { TEMP_TASK_ID, type TabKind } from "../../../../../features/agents/types";
import { useClientStore } from "../../../../../state/clientStore";
import { rememberStudioWorkspaceTarget } from "../../../../../features/workspace-state/studioWorkspaceTarget";

const INSTANT_ROW_PREFIX = "__instant_run__:";

/**
 * A run's terminal and chat tabs both present the run: the chat tab keeps the
 * run's terminal session selected underneath it, so the row still follows.
 */
function presentsRun(active: TabKind | undefined): boolean {
  return active === "terminal" || active === "chat";
}

export function instantRunPlanningRowId(runId: string): string {
  return `${INSTANT_ROW_PREFIX}${runId}`;
}

/**
 * Selects a Stories row. A click on a Conversations row also drops focus into
 * its terminal; keyboard navigation passes `focusTerminal: false` so Up/Down
 * only select the row, exactly as they do for work items. Right then engages
 * the terminal and Cmd+Escape leaves it.
 */
export function selectPlanningRowId(
  rowId: string,
  { focusTerminal = true }: { focusTerminal?: boolean } = {},
): void {
  const ui = useClientStore.getState();
  const moduleId = ui.selectedModuleId;
  const runId = rowId.startsWith(INSTANT_ROW_PREFIX)
    ? rowId.slice(INSTANT_ROW_PREFIX.length)
    : null;

  if (!runId) {
    ui.selectTask(rowId);
    if (rowId === TEMP_TASK_ID && moduleId) {
      ui.setActive(scratchBucketId(moduleId), "details");
    }
    return;
  }

  if (!moduleId) return;
  ui.selectTask(TEMP_TASK_ID);
  const terminal = useTerminalStore.getState();
  let sessionId = terminal.sessionByRun[runId] ?? null;
  if (!sessionId) {
    try {
      sessionId = terminal.attachRun(runId);
    } catch {
      ui.setActive(scratchBucketId(moduleId), "details");
      return;
    }
  }
  const bucket = scratchBucketId(moduleId);
  ui.tabSelected(bucket, sessionId);
  ui.setActive(bucket, "terminal");
  if (focusTerminal) terminal.focusSession(sessionId);
  // Remember the surface for returning within this session. Launch bootstrap
  // deliberately replaces the restored workspace's target with Details.
  rememberStudioWorkspaceTarget(bucket, { kind: "terminal", agentRunId: runId });
}

/** The visible row represented by the selected scratch workspace surface. */
export function currentPlanningRowId(): string | null {
  const ui = useClientStore.getState();
  const selectedTaskId = ui.selectedTaskId;
  const moduleId = ui.selectedModuleId;
  if (selectedTaskId !== TEMP_TASK_ID || !moduleId) return selectedTaskId;

  const bucket = scratchBucketId(moduleId);
  if (!presentsRun(ui.workspaces[bucket]?.active)) return TEMP_TASK_ID;
  const sessionId = ui.activeByTask[bucket];
  const session = sessionId
    ? useTerminalStore.getState().sessions[sessionId]
    : null;
  return session?.isInstant && session.agentRunId
    ? instantRunPlanningRowId(session.agentRunId)
    : TEMP_TASK_ID;
}

export function useSelectedPlanningRowId(): string | null {
  const selectedTaskId = useClientStore((state) => state.selectedTaskId);
  const moduleId = useClientStore((state) => state.selectedModuleId);
  const bucket = moduleId ? scratchBucketId(moduleId) : null;
  const activeKind = useClientStore((state) =>
    bucket ? state.workspaces[bucket]?.active ?? "details" : "details"
  );
  const activeSessionId = useClientStore((state) =>
    bucket ? state.activeByTask[bucket] ?? null : null
  );
  const activeInstantRunId = useTerminalStore((state) => {
    const session = activeSessionId
      ? state.sessions[activeSessionId]
      : null;
    return session?.isInstant ? session.agentRunId ?? null : null;
  });

  if (
    selectedTaskId === TEMP_TASK_ID &&
    presentsRun(activeKind) &&
    activeInstantRunId
  ) {
    return instantRunPlanningRowId(activeInstantRunId);
  }
  return selectedTaskId;
}

/** The Instant run represented by the selected Conversations row, if any. */
export function useSelectedInstantRunId(): string | null {
  const selectedTaskId = useClientStore((state) => state.selectedTaskId);
  const moduleId = useClientStore((state) => state.selectedModuleId);
  const bucket = moduleId ? scratchBucketId(moduleId) : null;
  const activeKind = useClientStore((state) =>
    bucket ? state.workspaces[bucket]?.active ?? "details" : "details"
  );
  const activeSessionId = useClientStore((state) =>
    bucket ? state.activeByTask[bucket] ?? null : null
  );
  return useTerminalStore((state) => {
    if (
      selectedTaskId !== TEMP_TASK_ID ||
      !presentsRun(activeKind) ||
      !activeSessionId
    ) {
      return null;
    }
    const session = state.sessions[activeSessionId];
    return session?.isInstant ? session.agentRunId ?? null : null;
  });
}
