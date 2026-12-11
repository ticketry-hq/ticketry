import { useMemo } from "react";
import { useAgentStatusSelection, type RunRecord } from "../agents/status";
import { useInstantRunTickets, type SessionTab } from "../agents/terminal";
import { threadForRun, useChatEndpoint } from "./chatEndpoint";
import { useDismissedChatTabs } from "./chatTabDismissals";
import { chatAvailable, devThreadsMapEnabled } from "./chatTabGate";
import { chatTabsFor, type ChatTabs } from "./chatTabModel";
import { sameTaskChatRuns, selectTaskChatRuns } from "./taskChatRuns";

export function useChatTabs({
  terminalTabs,
  projectId,
  moduleId,
  conversationRunId,
  taskId = null,
  ticketTitle = null,
  chatHistory,
}: {
  terminalTabs: readonly SessionTab[];
  projectId: string | null;
  moduleId: string | null;
  conversationRunId: string | null;
  /** The ticket a ticket workspace presents; its chat-hosted runs get Chat tabs. */
  taskId?: string | null;
  /** That ticket's title, for its Chat tab's name and close label. */
  ticketTitle?: string | null;
  chatHistory?: readonly RunRecord[];
}): ChatTabs {
  const available = chatAvailable();
  const devMap = devThreadsMapEnabled();
  const endpoint = useChatEndpoint();
  const dismissed = useDismissedChatTabs();
  // The same module list the Conversations section reads; Apollo shares it.
  const tickets = useInstantRunTickets(
    available && conversationRunId ? projectId : null,
    moduleId,
  );
  const taskChatRuns = useAgentStatusSelection(
    (holding) => (available ? selectTaskChatRuns(holding, taskId, chatHistory) : []),
    sameTaskChatRuns,
  );
  return useMemo(
    () => chatTabsFor({
      available,
      terminalTabs,
      hasDevThread: (runId) => devMap && threadForRun(endpoint, runId) !== null,
      dismissed,
      conversationRunId,
      tickets,
      taskChatRuns,
      ticketTitle,
    }),
    [
      available, conversationRunId, devMap, dismissed, endpoint, taskChatRuns, terminalTabs,
      ticketTitle, tickets,
    ],
  );
}
