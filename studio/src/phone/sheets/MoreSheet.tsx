import type { PhoneRun, PhoneTicket } from "../data/phoneData";
import { usePhoneShell } from "../parts/phoneShellContext";
import { TicketKey } from "../parts/TicketRow";
import { Sheet } from "./Sheet";

export function MoreSheet({ run, ticket }: { run: PhoneRun; ticket: PhoneTicket }) {
  const { locked, open, showSheet } = usePhoneShell();
  return (
    <Sheet label={`${ticket.key} actions`}>
      <h2 className="sheet-title">
        <TicketKey ticket={ticket} /> {ticket.name}
      </h2>
      <button
        type="button"
        className="row"
        onClick={() => open({ screen: "ticket", ticketId: ticket.id })}
      >
        View ticket
      </button>
      <button
        type="button"
        className="row danger"
        disabled={locked}
        onClick={() => showSheet({ kind: "stop", run })}
      >
        {run.label === "failed" ? "Clear failed agent…" : "Stop agent…"}
      </button>
    </Sheet>
  );
}
