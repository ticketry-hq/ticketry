import type { PhoneBoard } from "../../data/phoneData";

/** Everything reachable from `start`, `start` itself included. */
function reachable(start: string, next: (id: string) => readonly string[]): ReadonlySet<string> {
  const found = new Set([start]);
  for (const id of found) for (const other of next(id)) found.add(other);
  return found;
}

/** The ticket and everything below it: none of them can be its parent. */
export const withDescendants = (board: PhoneBoard, ticketId: string) =>
  reachable(ticketId, (id) => (board.childrenOf.get(id) ?? []).map((child) => child.id));

/** The ticket and all that wait for it, however far on: none of them can block it. */
export function withWaiters(board: PhoneBoard, ticketId: string): ReadonlySet<string> {
  const waiters = new Map<string, string[]>();
  for (const ticket of board.tickets) {
    for (const blocker of ticket.blockedBy) {
      const list = waiters.get(blocker);
      if (list) list.push(ticket.id);
      else waiters.set(blocker, [ticket.id]);
    }
  }
  return reachable(ticketId, (id) => waiters.get(id) ?? []);
}
