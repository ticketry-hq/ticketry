import type {
  DesignDoc,
  ResumableTerminalSession,
} from "../../agents/types";
import {
  presentDormantTerminalChips,
  type SessionTab,
} from "../../agents/terminal";
import { useAgentStatusRuns } from "../../agents/status";
import type { RunRecord } from "../../agents/status";
import {
  DEFAULT_WORKSPACE,
  useClientStore as useTicketWorkspaceStore,
} from "../../../state/clientStore";
import { useVisibleTerminalHistory } from "../terminals/useWorkspaceTerminalSessions";
import type { TaskWorkspaceTabIdentity } from "./useTaskWorkspaceTabNavigation";
import { orderVisibleWorkspaceTabs } from "../../workspace-tabs/ordering";
import { resolveActiveWorkspaceTab, withChatTabs } from "./resolveActiveWorkspaceTab";

const NO_CHAT_TABS: ReadonlySet<string> = new Set();

export function useWorkspaceTabPresentation({
  bucket,
  projectId,
  moduleId,
  documents,
  terminalTabs,
  activeTerminalId,
  resumableSessions,
  endedRuns,
  savedTabOrder,
  hasChangesTab,
  terminalOnly = false,
  chatRunIds = NO_CHAT_TABS,
  hostedChatRunIds = NO_CHAT_TABS,
}: {
  bucket: string | null;
  projectId: string | null;
  moduleId: string | null;
  documents: readonly DesignDoc[];
  terminalTabs: readonly SessionTab[];
  activeTerminalId: string | null;
  resumableSessions: readonly ResumableTerminalSession[];
  /** Ended runs the WorkItem read restored; the stream no longer pushes them. */
  endedRuns: readonly RunRecord[];
  savedTabOrder: readonly TaskWorkspaceTabIdentity[];
  hasChangesTab: boolean;
  terminalOnly?: boolean;
  /** Runs with a chat tab: hosted chats and development chats alike. */
  chatRunIds?: ReadonlySet<string>;
  /**
   * The hosted chats among `chatRunIds` (a ticket's chat-hosted runs, or a
   * Conversation's chat). They stand alone, so they take a place in the saved
   * order like terminals; a development chat follows its terminal tab instead.
   */
  hostedChatRunIds?: ReadonlySet<string>;
}) {
  const workspaces = useTicketWorkspaceStore((state) => state.workspaces);
  const workspace = bucket
    ? workspaces[bucket] ?? DEFAULT_WORKSPACE
    : DEFAULT_WORKSPACE;
  const terminalIds = terminalTabs.map((tab) => tab.id);
  const closedDocumentIds = new Set(workspace.closedDocIds);
  const openDocuments = terminalOnly ? [] : documents.filter(
    (document) => !closedDocumentIds.has(document.id),
  );
  const closedDocuments = terminalOnly
    ? []
    : documents.filter((document) => closedDocumentIds.has(document.id));
  // The API already caps this history, but retain the presentation bound at
  // the UI seam so a malformed response cannot grow the dormant chip row.
  const resumable = terminalOnly ? [] : resumableSessions.slice(0, 10);
  const resumableRunIds = new Set(
    resumable.map((session) => session.agent_run_id),
  );
  const visibleHistory = useVisibleTerminalHistory({
    bucket,
    projectId,
    moduleId,
    excludedRunIds: resumableRunIds,
    restoredRuns: endedRuns,
  });
  // Dormant chips are the same runs the strip labels, so they are presented by
  // the same rule from the same durable records (#695). The run store supplies
  // liveness and, for a run still inside the status window, a second copy of
  // the launch snapshot the listing already carries.
  const runs = useAgentStatusRuns();
  const dormantChips = presentDormantTerminalChips({
    resumableSessions: resumable,
    history: terminalOnly ? [] : visibleHistory,
    runs,
  });
  const activeDocument =
    openDocuments.find((document) => document.id === workspace.activeDocId) ??
    openDocuments[0] ??
    null;

  const runIdForTerminal = (sessionId: string) =>
    terminalTabs.find((tab) => tab.id === sessionId)?.meta.agentRunId ?? null;
  const { activeKind, activeTab } = resolveActiveWorkspaceTab({
    storedActive: workspace.active,
    terminalOnly,
    hasTerminals: terminalIds.length > 0,
    activeTerminalId,
    activeTerminalRunId: activeTerminalId ? runIdForTerminal(activeTerminalId) : null,
    activeChatRunId: workspace.activeChatRunId ?? null,
    chatRunIds,
    activeDocumentId: activeDocument?.id ?? null,
    hasChangesTab,
  });

  const persistentDefaultTabs: TaskWorkspaceTabIdentity[] = [
    ...(terminalOnly
      ? []
      : [
          { kind: "details" as const },
          ...(hasChangesTab ? [{ kind: "changes" as const }] : []),
        ]),
    ...openDocuments.map((document) => ({ kind: "doc" as const, id: document.id })),
    ...terminalTabs.map((tab) => ({
      kind: "terminal" as const,
      id: tab.meta.agentRunId ?? tab.id,
    })),
    ...[...hostedChatRunIds]
      .filter((runId) => chatRunIds.has(runId))
      .map((runId) => ({ kind: "chat" as const, id: runId })),
  ];
  const orderedPersistentTabs = orderVisibleWorkspaceTabs(
    persistentDefaultTabs,
    savedTabOrder,
  );
  const navigableTabs: TaskWorkspaceTabIdentity[] = [];
  const developmentChatRunIds = new Set(
    [...chatRunIds].filter((runId) => !hostedChatRunIds.has(runId)),
  );
  for (const identity of orderedPersistentTabs) {
    if (identity.kind !== "terminal") {
      navigableTabs.push(identity);
      continue;
    }
    const tab = terminalTabs.find(
      (candidate) =>
        (candidate.meta.agentRunId ?? candidate.id) === identity.id,
    );
    if (tab) navigableTabs.push({ kind: "terminal", id: tab.id });
  }
  return {
    terminalIds,
    openDocuments,
    closedDocuments,
    resumable,
    dormantChips,
    activeDocument,
    activeKind,
    navigableTabs: withChatTabs(navigableTabs, runIdForTerminal, developmentChatRunIds),
    activeTab,
  };
}
