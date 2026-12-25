import type { Arrival, PhoneState, PhoneTicket } from "../data/phoneData";
import { agentName } from "./agentName";
import { newestRun } from "./pendingStarts";
import { usePhoneShell } from "./phoneShellContext";

/**
 * Tells the person what a move did, and shows the agent it starts. Call it
 * before the move is asked for: what it answers with is for when it is made.
 */
export function useMoveOutcome() {
  const { board, start, say } = usePhoneShell();
  return (ticket: PhoneTicket, state: PhoneState) => {
    const newestBefore = newestRun(board, ticket);
    return (arrival: Arrival | null) => {
      switch (arrival?.how) {
        case "new":
        case "replace":
          start({ ticket, agent: arrival.agent, how: "mac", newestBefore });
          return;
        case "continue":
          say(`Moved. ${agentName(arrival.agent)} takes the next step`);
          return;
        case "stop":
          say(`Moved to ${state.name}. ${agentName(arrival.agent)} is stopped`);
          return;
        default:
          say(`Moved to ${state.name}`);
      }
    };
  };
}
