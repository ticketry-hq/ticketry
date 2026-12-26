import { useMemo } from "react";

import { usePhoneData, type PhoneBoard } from "../../data/phoneData";

/**
 * Changes whenever an agent that shares this ticket's worktree starts, stops
 * or waits: whatever was read of the worktree before is then out of date.
 */
export function useAgentsInCheckout(board: PhoneBoard, ticketId: string): string {
  const owner = board.ticketById.get(ticketId)?.parentId ?? ticketId;
  const children = board.childrenOf.get(owner);
  const tickets = useMemo(() => [owner, ...(children ?? []).map(({ id }) => id)], [owner, children]);
  return usePhoneData().useTicketRuns(tickets).map((run) => `${run.id}:${run.label}`).join("|");
}
