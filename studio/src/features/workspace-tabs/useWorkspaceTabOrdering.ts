import { useCallback, useMemo } from "react";
import type {
  DesignDoc,
  ResumableTerminalSession,
} from "../agents/types";
import type { SessionTab } from "../agents/terminal";
import { useWorkspaceTabReorderDrag } from "./internal/useWorkspaceTabReorderDrag";
import { workspaceTabIdentityKey } from "./ordering";
import type { WorkspaceTabOrderQuery } from "./queries";
import type { WorkspaceTabIdentity } from "./types";
import { useWorkspaceTabLifecycleOrder } from "./useWorkspaceTabLifecycleOrder";

export function useWorkspaceTabOrdering({
  workItemId,
  savedOrder,
  documents,
  openDocuments,
  terminalTabs,
  resumableSessions,
  visibleOrder,
  hostedChatRunIds,
  hasChangesTab,
}: {
  workItemId: string | null;
  savedOrder: WorkspaceTabOrderQuery;
  documents: readonly DesignDoc[];
  openDocuments: readonly DesignDoc[];
  terminalTabs: readonly SessionTab[];
  resumableSessions: readonly ResumableTerminalSession[];
  visibleOrder: readonly WorkspaceTabIdentity[];
  /** The ticket's chat tabs, saved in the order as `chat:<runId>`. */
  hostedChatRunIds: ReadonlySet<string>;
  hasChangesTab: boolean;
}) {
  const toPersistentIdentity = useCallback(
    (identity: WorkspaceTabIdentity): WorkspaceTabIdentity => {
      if (identity.kind !== "terminal") return identity;
      const terminal = terminalTabs.find((tab) => tab.id === identity.id);
      return {
        kind: "terminal",
        id: terminal?.meta.agentRunId ?? identity.id,
      };
    },
    [terminalTabs],
  );
  const knownIdentities = useMemo(() => {
    const identities: WorkspaceTabIdentity[] = [
      { kind: "details" },
      ...(hasChangesTab ? [{ kind: "changes" as const }] : []),
      ...savedOrder.order,
      ...documents.map((document) => ({
        kind: "doc" as const,
        id: document.id,
      })),
      ...resumableSessions.map((session) => ({
        kind: "terminal" as const,
        id: session.agent_run_id,
      })),
      ...terminalTabs.map((tab) => ({
        kind: "terminal" as const,
        id: tab.meta.agentRunId ?? tab.id,
      })),
      ...[...hostedChatRunIds].map((id) => ({ kind: "chat" as const, id })),
    ];
    return [...new Map(
      identities.map((identity) => [workspaceTabIdentityKey(identity), identity]),
    ).values()];
  }, [documents, hasChangesTab, hostedChatRunIds, resumableSessions, savedOrder.order, terminalTabs]);

  const reorderDrag = useWorkspaceTabReorderDrag({
    workItemId,
    visibleOrder,
    savedOrder,
    knownIdentities,
    toPersistentIdentity,
  });
  useWorkspaceTabLifecycleOrder({
    workItemId,
    savedOrder: savedOrder.order,
    orderReady: savedOrder.isReady,
    visibleIdentities: [
      { kind: "details" },
      ...(hasChangesTab ? [{ kind: "changes" as const }] : []),
      ...openDocuments.map((document) => ({
        kind: "doc" as const,
        id: document.id,
      })),
      ...terminalTabs.flatMap((tab) =>
        tab.meta.agentRunId
          ? [{ kind: "terminal" as const, id: tab.meta.agentRunId }]
          : [],
      ),
      ...[...hostedChatRunIds].map((id) => ({ kind: "chat" as const, id })),
    ],
  });

  return reorderDrag;
}
