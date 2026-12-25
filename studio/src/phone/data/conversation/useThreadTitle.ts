import { useEffect } from "react";

import { useAgentStatusSelection } from "../../../features/agents/status/hooks";
import { InstantRunTicketTitleDocument } from "../../../features/agents/terminal/generated/instantRunTicketTitle.documents";
import { writeAcceptedConversationTitle } from "../../../shared/apollo/acceptedConversationTitle";
import { studioApolloClient } from "../../../shared/apollo/client";
import { isConversationHere } from "../board/moduleConversations";

/**
 * T3 names a Codex conversation while its first turn runs, and the Mac only
 * learns that name when it is asked. So it is asked while a live Codex
 * conversation is open, and again whenever that run moves on. A name the
 * person gave always wins.
 */
export function useThreadTitle(runId: string | null, live: boolean): void {
  const runState = useAgentStatusSelection((holding) => {
    const run = runId ? holding.runs[runId] : undefined;
    return run?.agent === "codex" && isConversationHere(run) ? run.state : null;
  });
  useEffect(() => {
    if (!runId || !live || !runState) return;
    let wanted = true;
    const client = studioApolloClient();
    client.query({
      query: InstantRunTicketTitleDocument,
      variables: { agentRunId: runId },
      fetchPolicy: "no-cache",
    }).then(({ data }) => {
      if (wanted) writeAcceptedConversationTitle(client.cache, runId, data?.title);
    }).catch(() => {
      // It keeps the name it has.
    });
    return () => {
      wanted = false;
    };
  }, [runId, live, runState]);
}
