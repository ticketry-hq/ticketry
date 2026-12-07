import { useMemo } from "react";
import type { SessionTab } from "../agents/terminal";
import { threadForRun, useChatEndpoint } from "./chatEndpoint";
import { useDismissedChatTabs } from "./chatTabDismissals";

/**
 * The runs among `terminalTabs` that get a chat tab beside their terminal tab:
 * the gate is open (folded into the endpoint), the chat host has a thread for
 * the run, and the user has not closed the chat tab in this page.
 */
export function chatTabRunIds(
  terminalTabs: readonly SessionTab[],
  hasThread: (runId: string) => boolean,
  dismissed: ReadonlySet<string>,
): ReadonlySet<string> {
  const runIds = new Set<string>();
  for (const tab of terminalTabs) {
    const runId = tab.meta.agentRunId;
    if (runId && hasThread(runId) && !dismissed.has(runId)) runIds.add(runId);
  }
  return runIds;
}

export function useChatTabs(terminalTabs: readonly SessionTab[]): ReadonlySet<string> {
  const endpoint = useChatEndpoint();
  const dismissed = useDismissedChatTabs();
  return useMemo(
    () => chatTabRunIds(
      terminalTabs,
      (runId) => threadForRun(endpoint, runId) !== null,
      dismissed,
    ),
    [dismissed, endpoint, terminalTabs],
  );
}
