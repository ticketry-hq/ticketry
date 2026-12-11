import { useLayoutEffect } from "react";
import { compactWorktrackerId } from "../../../shared/api/generatedWorktracker";
import { useClientStore } from "../../../state/clientStore";
import type { ChatTabs } from "../../agent-chat";
import type { ForegroundOwner } from "../../agents/terminal";
import { readMoveFeedback, useChatMoveFeedback, writeMoveFeedback } from "../../board-sharing/chatMoveFeedback";
import { selectChatTab } from "../../workspace-state/selectChatTab";

export function useMovedChatTabs(
  chatTabs: ChatTabs,
  bucket: string | null,
  owner: ForegroundOwner,
  workspaceActive = true,
) {
  const feedback = useChatMoveFeedback();

  useLayoutEffect(() => {
    if (!bucket) return;
    for (const [sourceId, move] of Object.entries(feedback)) {
      if (move?.kind !== "moved" || move.presented) continue;
      const current = readMoveFeedback(sourceId);
      if (current?.kind !== "moved" || current.presented ||
          current.attempt.request.operationId !== move.attempt.request.operationId) continue;
      const { destinationMacId, destinationRunId } = move.outcome;
      if (destinationMacId !== move.attempt.request.destinationMacId) continue;
      const destinationId = compactWorktrackerId(destinationRunId);
      const destination = [...chatTabs.values()].find((tab) => {
        if (!tab.ticketChatName || tab.runId === sourceId) return false;
        if (!tab.location) {
          return move.attempt.destinationHere && compactWorktrackerId(tab.runId) === destinationId;
        }
        return tab.location.mac_id === destinationMacId &&
          Boolean(tab.location.t3_environment_id && tab.location.t3_thread_id) &&
          compactWorktrackerId(tab.location.source_run_id) === destinationId;
      });
      if (!destination) continue;
      writeMoveFeedback(sourceId, { ...move, presented: true });
      const workspace = useClientStore.getState().workspaces[bucket];
      if (workspaceActive && workspace?.active === "chat" && workspace.activeChatRunId === sourceId) {
        selectChatTab({ bucket, owner, runId: destination.runId, sessionId: null });
      }
    }
  }, [bucket, chatTabs, feedback, owner, workspaceActive]);

  return chatTabs;
}
