import type { Arrival, MoveOption, PhoneBoard, PhoneTicket } from "../../data/phoneData";
import { agentName } from "../../parts/agentName";

/** The next state its workflow allows, or null at the end. Cancelling is never the next step. */
export function nextMove(
  board: PhoneBoard,
  ticket: PhoneTicket,
  options: readonly MoveOption[],
): MoveOption | null {
  const order = new Map(board.states.map(({ id }, at) => [id, at]));
  const from = order.get(ticket.stateId);
  if (from === undefined) return null;
  return options.find(({ state, current, blocked }) =>
    !current && blocked === null && state.group !== "cancelled"
    && (order.get(state.id) ?? -1) > from) ?? null;
}

/** What a move does to agents, in a few words. */
export function arrivalWords({ how, agent, otherMac }: Arrival): string {
  const name = agentName(agent);
  const there = otherMac ? ` on ${otherMac}` : "";
  switch (how) {
    case "new": return `Starts ${name}`;
    case "replace": return `Stops the agent${there}, starts ${name}`;
    case "continue": return `${name}${there} goes on`;
    case "stop": return `Stops ${name}${there}`;
  }
}
