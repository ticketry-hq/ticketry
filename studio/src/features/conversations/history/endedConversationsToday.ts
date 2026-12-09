// The module's conversations that ended in the last day, for the Conversations
// heading's "N ended today" action.
//
// A completed conversation's process exits and its terminal session is
// terminated, so the module WorkItem restoration read — which keeps only runs
// with a live tmux session to reattach — drops it. It stays resumable through
// the provider, and the public resumable-session read is the authority for
// that. An ended chat has no terminal at all; its ticket row carries its end,
// and a closed chat's row is still read here so closing never lowers the count.
// All three reads are Apollo holdings; this only counts their union by run id.
import { useMemo } from "react";

import {
  useInstantRunTicketsIncludingClosed,
  useModuleScratchEndedRuns,
  useResumableTerminalSessions,
  type InstantRunTicket,
} from "../../agents/terminal";

const ENDED_CONVERSATION_WINDOW_MS = 24 * 60 * 60 * 1000;

interface EndedConversation {
  readonly agent_run_id: string;
  readonly scope?: string | null;
  readonly endedAt: string | null | undefined;
}

/** An ended chat's ticket row as an ended Conversation. */
export function endedChatConversations(
  tickets: readonly InstantRunTicket[],
): EndedConversation[] {
  return tickets.flatMap((ticket) =>
    ticket.host === "t3_thread" && ticket.endedAt
      ? [{ agent_run_id: ticket.agentRunId, scope: "instant", endedAt: ticket.endedAt }]
      : [],
  );
}

/** Distinct instant runs that ended at or after `since`. */
export function countEndedConversationsSince(
  conversations: readonly EndedConversation[],
  since: number,
): number {
  const ended = new Set<string>();
  for (const conversation of conversations) {
    if (conversation.scope !== "instant" || !conversation.endedAt) continue;
    if (Date.parse(conversation.endedAt) >= since) ended.add(conversation.agent_run_id);
  }
  return ended.size;
}

/** How many of the module's conversations ended within the last day. */
export function useEndedConversationsToday(
  projectId: string | null,
  moduleId: string | null,
): number {
  const reattachable = useModuleScratchEndedRuns(moduleId);
  const resumable = useResumableTerminalSessions(null, projectId, moduleId);
  const tickets = useInstantRunTicketsIncludingClosed(projectId, moduleId);
  return useMemo(() => countEndedConversationsSince(
    [
      ...reattachable.map((run) => ({ ...run, endedAt: run.updated_at })),
      ...resumable.map((session) => ({ ...session, endedAt: session.ended_at })),
      ...endedChatConversations(tickets),
    ],
    Date.now() - ENDED_CONVERSATION_WINDOW_MS,
  ), [reattachable, resumable, tickets]);
}
