import type { PhoneBoard, PhoneTicket } from "../../data/phoneData";
import { stateGroups } from "../../parts/boardSelectors";
import type { OrderPlace } from "../data/ticket/ticketData";

export interface TicketOrder {
  /** Counted from one. */
  readonly at: number;
  readonly count: number;
  readonly top: OrderPlace | null;
  readonly up: OrderPlace | null;
  readonly down: OrderPlace | null;
}

/** The list the ticket stands in: its state's in the module, or its parent's sub-tickets. */
function rowsAround(board: PhoneBoard, ticket: PhoneTicket): readonly PhoneTicket[] {
  const group = ticket.moduleId
    ? stateGroups(board, ticket.moduleId).find(({ state }) => state.id === ticket.stateId)
    : undefined;
  if (group?.tickets.some(({ id }) => id === ticket.id)) return group.tickets;
  return (ticket.parentId ? board.childrenOf.get(ticket.parentId) : undefined) ?? [];
}

/** Where a ticket stands among its neighbours, and the places it can go. Null is nowhere to go. */
export function ticketOrder(board: PhoneBoard, ticket: PhoneTicket): TicketOrder {
  const ids = rowsAround(board, ticket).map(({ id }) => id);
  const at = ids.indexOf(ticket.id);
  const isFirst = at <= 0;
  const isLast = at < 0 || at === ids.length - 1;
  return {
    at: at + 1,
    count: ids.length,
    top: isFirst ? null : { beforeId: null, afterId: ids[0]! },
    up: isFirst ? null : { beforeId: ids[at - 2] ?? null, afterId: ids[at - 1]! },
    down: isLast ? null : { beforeId: ids[at + 1]!, afterId: ids[at + 2] ?? null },
  };
}
