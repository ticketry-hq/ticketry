import type { TabKind } from "../../agents/types";
import type { TaskWorkspaceTabIdentity } from "./useTaskWorkspaceTabNavigation";

export interface ActiveWorkspaceTabInputs {
  /** The workspace's stored selection. */
  readonly storedActive: TabKind;
  /** A Conversation shows only its run's terminal (and chat) tabs. */
  readonly terminalOnly: boolean;
  readonly hasTerminals: boolean;
  readonly activeTerminalId: string | null;
  /** The agent run of the selected terminal, when it has one yet. */
  readonly activeTerminalRunId: string | null;
  /** Runs whose chat tab is shown. */
  readonly chatRunIds: ReadonlySet<string>;
  readonly activeDocumentId: string | null;
  readonly hasChangesTab: boolean;
}

/**
 * Which tab the workspace shows. A stored selection whose tab is no longer
 * offered falls back: chat to its run's terminal, a missing terminal,
 * document or Changes tab to Details. A selected chat tab survives the
 * Conversation's terminal-only presentation because it belongs to that run.
 */
export function resolveActiveWorkspaceTab(input: ActiveWorkspaceTabInputs): {
  activeKind: TabKind;
  activeTab: TaskWorkspaceTabIdentity;
} {
  const {
    storedActive,
    terminalOnly,
    hasTerminals,
    activeTerminalId,
    activeTerminalRunId,
    chatRunIds,
    activeDocumentId,
    hasChangesTab,
  } = input;
  if (
    storedActive === "chat" &&
    hasTerminals &&
    activeTerminalId &&
    activeTerminalRunId &&
    chatRunIds.has(activeTerminalRunId)
  ) {
    return {
      activeKind: "chat",
      activeTab: { kind: "chat", id: activeTerminalRunId },
    };
  }
  let activeKind: TabKind = terminalOnly && activeTerminalId
    ? "terminal"
    : storedActive;
  if (activeKind === "chat") activeKind = "terminal";
  if (activeKind === "terminal" && (!hasTerminals || !activeTerminalId)) {
    activeKind = "details";
  }
  if (activeKind === "doc" && !activeDocumentId) activeKind = "details";
  if (activeKind === "changes" && (!hasChangesTab || terminalOnly)) {
    activeKind = "details";
  }
  const activeTab: TaskWorkspaceTabIdentity =
    activeKind === "changes"
      ? { kind: "changes" }
      : activeKind === "doc" && activeDocumentId
        ? { kind: "doc", id: activeDocumentId }
        : activeKind === "terminal" && activeTerminalId
          ? { kind: "terminal", id: activeTerminalId }
          : { kind: "details" };
  return { activeKind, activeTab };
}

/** Places each shown chat tab directly after its run's terminal tab. */
export function withChatTabs(
  tabs: readonly TaskWorkspaceTabIdentity[],
  runIdForTerminal: (sessionId: string) => string | null,
  chatRunIds: ReadonlySet<string>,
): TaskWorkspaceTabIdentity[] {
  if (chatRunIds.size === 0) return [...tabs];
  return tabs.flatMap((identity): TaskWorkspaceTabIdentity[] => {
    if (identity.kind !== "terminal") return [identity];
    const runId = runIdForTerminal(identity.id);
    return runId && chatRunIds.has(runId)
      ? [identity, { kind: "chat" as const, id: runId }]
      : [identity];
  });
}
