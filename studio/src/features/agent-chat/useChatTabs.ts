import { useMemo } from "react";
import { useInstantRunTickets, type SessionTab } from "../agents/terminal";
import { threadForRun, useChatEndpoint } from "./chatEndpoint";
import { useDismissedChatTabs } from "./chatTabDismissals";
import { chatAvailable, devThreadsMapEnabled } from "./chatTabGate";
import { chatTabsFor, type ChatTabs } from "./chatTabModel";

export function useChatTabs({
  terminalTabs,
  projectId,
  moduleId,
  conversationRunId,
}: {
  terminalTabs: readonly SessionTab[];
  projectId: string | null;
  moduleId: string | null;
  conversationRunId: string | null;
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
  return useMemo(
    () => chatTabsFor({
      available,
      terminalTabs,
      hasDevThread: (runId) => devMap && threadForRun(endpoint, runId) !== null,
      dismissed,
      conversationRunId,
      tickets,
    }),
    [available, conversationRunId, devMap, dismissed, endpoint, terminalTabs, tickets],
  );
}
