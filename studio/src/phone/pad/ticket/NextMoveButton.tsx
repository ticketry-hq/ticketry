import { useState } from "react";

import { usePhoneData, type MoveOption, type PhoneTicket } from "../../data/phoneData";
import { useMoveOutcome } from "../../parts/moveOutcome";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { arrivalWords, nextMove } from "./nextMove";

/** One tap to the next state, which says first what that does to agents. */
export function NextMoveButton({ ticket }: { ticket: PhoneTicket }) {
  const { actions, moveOptions } = usePhoneData();
  const { board, locked, sayProblem } = usePhoneShell();
  const outcomeOf = useMoveOutcome();
  const [busy, setBusy] = useState(false);
  const next = nextMove(board, ticket, moveOptions(ticket.id));
  if (!next) return null;

  const move = async ({ state }: MoveOption) => {
    setBusy(true);
    const tellOutcome = outcomeOf(ticket, state);
    const result = await actions.move({ ticketId: ticket.id, stateId: state.id });
    setBusy(false);
    if (result.ok) tellOutcome(result.value.arrival);
    else sayProblem(`${ticket.key}: ${result.message}`, () => void move({ ...next, state }));
  };

  return (
    <button
      type="button"
      className="tool primary next-move"
      disabled={locked || busy}
      onClick={() => void move(next)}
    >
      <span>
        {busy ? "Moving…" : `Move to ${next.state.name}`}
        {next.arrival && <small>{arrivalWords(next.arrival)}</small>}
      </span>
    </button>
  );
}
