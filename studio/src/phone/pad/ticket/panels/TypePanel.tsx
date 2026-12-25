import type { PhoneTicket } from "../../../data/phoneData";
import { usePhoneShell } from "../../../parts/phoneShellContext";
import { Sheet } from "../../../sheets/Sheet";
import { useSheetAction } from "../../../sheets/useSheetAction";
import { usePadData } from "../../data/padData";

export function TypePanel({ ticket }: { ticket: PhoneTicket }) {
  const data = usePadData().ticket;
  const { locked, closeSheet, say } = usePhoneShell();
  const { busy, problem, run } = useSheetAction();
  const choose = (typeId: string, name: string) => {
    if (typeId === ticket.typeId) {
      closeSheet();
      return;
    }
    void run(ticket.key, data.setType({ ticketId: ticket.id, typeId }), (_, stillOpen) => {
      if (stillOpen) closeSheet();
      say(`${ticket.key} is now a ${name}`);
    });
  };
  return (
    <Sheet label={`Type of ${ticket.key}`}>
      <h2 className="sheet-title">Type of {ticket.key}</h2>
      {problem && <p className="problem" role="alert">{problem}</p>}
      {data.useTicketTypes().map(({ id, name }) => (
        <button
          key={id}
          type="button"
          className="row"
          aria-current={id === ticket.typeId || undefined}
          disabled={busy || locked}
          onClick={() => choose(id, name)}
        >
          <span className="grow">{name}</span>
          {id === ticket.typeId && <small className="mut">Now</small>}
        </button>
      ))}
    </Sheet>
  );
}
