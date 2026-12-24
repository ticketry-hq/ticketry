import { useState } from "react";

import { usePhoneData, type MoveOption, type PhoneTicket } from "../data/phoneData";
import { agentName } from "../parts/agentName";
import { newestRun } from "../parts/pendingStarts";
import { usePhoneShell } from "../parts/phoneShellContext";
import { readableColor } from "../parts/readableColor";
import { Sheet } from "./Sheet";
import { useSheetAction } from "./useSheetAction";

export function MoveSheet({ ticket }: { ticket: PhoneTicket }) {
  const data = usePhoneData();
  const { board, locked, closeSheet, start, say } = usePhoneShell();
  const { busy, problem, run } = useSheetAction();
  const [movingTo, setMovingTo] = useState<string | null>(null);

  const move = ({ state, current }: MoveOption) => {
    if (current) {
      closeSheet();
      return;
    }
    setMovingTo(state.id);
    const newestBefore = newestRun(board, ticket);
    const request = data.actions.move({ ticketId: ticket.id, stateId: state.id });
    void run(ticket.key, request, ({ arrival }, stillOpen) => {
      if (stillOpen) closeSheet();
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
    });
  };

  return (
    <Sheet label={`Move ${ticket.key}`}>
      <h2 className="sheet-title">Move {ticket.key}</h2>
      {problem && <p className="problem">{problem}</p>}
      {data.moveOptions(ticket.id).map((option) => (
        <button
          key={option.state.id}
          type="button"
          className="row"
          aria-current={option.current || undefined}
          disabled={busy || locked || option.blocked !== null}
          onClick={() => move(option)}
        >
          <span aria-hidden="true" style={{ color: readableColor(option.state.color) }}>
            ■
          </span>
          <span className="grow">
            {option.state.name}
            {option.blocked && <small>{option.blocked}</small>}
          </span>
          <small className="mut">{note(option, busy && movingTo === option.state.id)}</small>
        </button>
      ))}
    </Sheet>
  );
}

const ARRIVALS = {
  replace: "Replaces",
  continue: "Continues",
  stop: "Stops",
} as const;

function note({ current, arrival }: MoveOption, moving: boolean): string {
  if (moving) return "Moving…";
  if (current) return "Now";
  if (!arrival) return "";
  if (arrival.how === "new") return "Starts an agent";
  const which = arrival.otherMac ? `the agent on ${arrival.otherMac}` : "this agent";
  return `${ARRIVALS[arrival.how]} ${which}`;
}
