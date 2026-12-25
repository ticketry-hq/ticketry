import { useState } from "react";

import type { PhoneTicket } from "../../../data/phoneData";
import { isFinished } from "../../../parts/boardSelectors";
import { CloseIcon } from "../../../parts/icons";
import { usePhoneShell } from "../../../parts/phoneShellContext";
import { TicketColumnRow } from "../../shell/ColumnRow";
import { usePadData } from "../../data/padData";

/** The tickets that have to finish before this one. */
export function BlockersSection({ ticket }: { ticket: PhoneTicket }) {
  const data = usePadData().ticket;
  const { board, locked, showSheet, say, sayProblem } = usePhoneShell();
  const [removing, setRemoving] = useState<string | null>(null);
  // One that is archived holds nothing up any more.
  const blockers = ticket.blockedBy.flatMap((id) => board.ticketById.get(id) ?? []);

  const remove = async (blocker: PhoneTicket) => {
    setRemoving(blocker.id);
    const result = await data.removeBlocker({ ticketId: ticket.id, blockerId: blocker.id });
    setRemoving(null);
    if (result.ok) say(`${ticket.key} no longer waits for ${blocker.key}`);
    else sayProblem(`${ticket.key}: ${result.message}`, () => void remove(blocker));
  };

  return (
    <section aria-label="Waits for">
      <div className="section-head">
        <h2 className="h">Waits for</h2>
        <button
          type="button"
          className="inline"
          aria-label="Add a ticket to wait for"
          disabled={locked}
          onClick={() =>
            showSheet({ kind: "panel", panel: { part: "ticket", name: "blocker", ticketId: ticket.id } })}
        >
          Add…
        </button>
      </div>
      {!blockers.length && <p className="p mut">Nothing. It can start any time.</p>}
      {blockers.map((blocker) => (
        <div key={blocker.id} className="linked-row">
          <TicketColumnRow ticket={blocker} isLink />
          <span className="mut linked-state">
            {isFinished(board, blocker) ? "✓ " : ""}{board.stateById.get(blocker.stateId)?.name}
          </span>
          <button
            type="button"
            className="tool icon"
            aria-label={`Stop waiting for ${blocker.key}`}
            disabled={locked || removing !== null}
            onClick={() => void remove(blocker)}
          >
            <CloseIcon />
          </button>
        </div>
      ))}
    </section>
  );
}
