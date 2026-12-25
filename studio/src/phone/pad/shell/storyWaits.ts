import type { PhoneBoard, PhoneTicket } from "../../data/phoneData";
import { isWaiting } from "../../parts/boardSelectors";

/** How many agents wait on this ticket and on what is below it. */
export function waitingUnder(board: PhoneBoard, ticket: PhoneTicket): number {
  const run = board.runByTicket.get(ticket.id);
  const own = run && isWaiting(run) ? 1 : 0;
  const children = board.childrenOf.get(ticket.id) ?? [];
  return children.reduce((sum, child) => sum + waitingUnder(board, child), own);
}
