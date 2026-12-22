import { CHAT_RUN_HOST } from "../../agents/status";
import type { InstantRunTicket } from "../../agents/terminal";

export interface DormantChatEntry {
  runId: string;
  title: string;
  closedAt: string;
  closedBy: string | null;
}

/** The read orders the module's closed chats newest first. */
export function dormantConversationChats(tickets: readonly InstantRunTicket[]): DormantChatEntry[] {
  return tickets.flatMap((ticket) =>
    ticket.host === CHAT_RUN_HOST && ticket.closedAt && ticket.t3ThreadId
      ? [{
        runId: ticket.agentRunId,
        title: ticket.title,
        closedAt: ticket.closedAt,
        closedBy: ticket.closedBy,
      }]
      : []
  );
}
