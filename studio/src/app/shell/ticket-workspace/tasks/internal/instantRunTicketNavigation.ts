import { useTerminalStore } from "../../../../../features/agents/terminal/appNavigation";
import {
  instantRunTicketFor,
  scratchBucketId,
} from "../../../../../features/agents/terminal";
import { CHAT_RUN_HOST } from "../../../../../features/agents/status";
import { isChatClosing } from "../../../../../features/agent-chat";
import { TEMP_TASK_ID, type TabKind } from "../../../../../features/agents/types";
import { useClientStore } from "../../../../../state/clientStore";
import { rememberStudioWorkspaceTarget } from "../../../../../features/workspace-state/studioWorkspaceTarget";

const INSTANT_ROW_PREFIX = "__instant_run__:";

/**
 * A run's terminal and chat tabs both present the run: a development chat tab
 * keeps the run's terminal session selected underneath it, so the row still
 * follows.
 */
function presentsRun(active: TabKind | undefined): boolean {
  return active === "terminal" || active === "chat";
}

/**
 * The Conversation a scratch workspace's selected chat presents: a hosted chat
 * (no terminal session at all, and listed as a chat row in the module's
 * Conversations) or a development chat on an Instant run's session. A run
 * with neither, such as an ended chat that fell out of the list, presents
 * nothing, so the workspace keeps its Details tab.
 */
function chatConversationRunId(
  active: TabKind | undefined,
  activeChatRunId: string | null | undefined,
  terminal: {
    sessions: Readonly<Record<string, { isInstant?: boolean } | undefined>>;
    sessionByRun: Readonly<Record<string, string>>;
  },
): string | null {
  if (active !== "chat" || !activeChatRunId) return null;
  const sessionId = terminal.sessionByRun[activeChatRunId];
  if (sessionId === undefined) {
    return instantRunTicketFor(activeChatRunId)?.host === CHAT_RUN_HOST ? activeChatRunId : null;
  }
  return terminal.sessions[sessionId]?.isInstant ? activeChatRunId : null;
}

/**
 * Shows a hosted chat row: its chat tab, with no terminal to attach. A
 * keyboard row move only previews it: the chat does not take the keyboard and
 * its outside-activity mark stays until it is opened. The chat tab body
 * acknowledges the mark once the chat is opened (`useOutsideActivityAcknowledgement`).
 */
function selectHostedChat(bucket: string, runId: string, preview: boolean): void {
  const ui = useClientStore.getState();
  ui.selectChatRun(bucket, runId, { preview });
  rememberStudioWorkspaceTarget(bucket, { kind: "chat", agentRunId: runId });
}

export function instantRunPlanningRowId(runId: string): string {
  return `${INSTANT_ROW_PREFIX}${runId}`;
}

/**
 * Selects a Stories row. A click on a Conversations row also drops focus into
 * its terminal; keyboard navigation passes `focusTerminal: false` so Up/Down
 * only select the row, exactly as they do for work items. Right then engages
 * the terminal and Cmd+Escape leaves it. A hosted chat row behaves the same:
 * a click opens its chat with the keyboard in it, a keyboard move only
 * previews it, and Right engages it. A chat whose close is in flight is
 * neither opened nor previewed.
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
  if (isChatClosing(runId)) return;
  ui.selectTask(TEMP_TASK_ID);
  const ticket = instantRunTicketFor(runId);
  if (ticket?.host === CHAT_RUN_HOST) {
    selectHostedChat(scratchBucketId(moduleId), runId, !focusTerminal);
    return;
  }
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
  const view = ui.workspaces[bucket];
  if (!presentsRun(view?.active)) return TEMP_TASK_ID;
  const chat = chatConversationRunId(
    view?.active, view?.activeChatRunId, useTerminalStore.getState(),
  );
  if (chat) return instantRunPlanningRowId(chat);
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
  const activeChatRunId = useClientStore((state) =>
    bucket ? state.workspaces[bucket]?.activeChatRunId ?? null : null
  );
  const activeInstantRunId = useTerminalStore((state) => {
    const chat = chatConversationRunId(activeKind, activeChatRunId, state);
    if (chat) return chat;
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
  const activeChatRunId = useClientStore((state) =>
    bucket ? state.workspaces[bucket]?.activeChatRunId ?? null : null
  );
  return useTerminalStore((state) => {
    if (selectedTaskId !== TEMP_TASK_ID || !presentsRun(activeKind)) return null;
    const chat = chatConversationRunId(activeKind, activeChatRunId, state);
    if (chat) return chat;
    if (!activeSessionId) {
      return null;
    }
    const session = state.sessions[activeSessionId];
    return session?.isInstant ? session.agentRunId ?? null : null;
  });
}
