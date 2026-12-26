import { useMemo } from "react";

import type { PhoneTicket } from "../../../data/phoneData";
import { usePhoneShell } from "../../../parts/phoneShellContext";
import { useSheetAction } from "../../../sheets/useSheetAction";
import { usePadData } from "../../data/padData";
import { withWaiters } from "../ticketRelations";
import { TicketPicker } from "./TicketPicker";

/** Chooses a ticket that has to finish before this one. */
export function BlockerPanel({ ticket }: { ticket: PhoneTicket }) {
  const data = usePadData().ticket;
  const { board, closeSheet, say } = usePhoneShell();
  const { busy, problem, run } = useSheetAction();
  const waiters = useMemo(() => withWaiters(board, ticket.id), [board, ticket.id]);

  const add = (blocker: PhoneTicket) =>
    void run(ticket.key, data.addBlocker({ ticketId: ticket.id, blockerId: blocker.id }), (_, stillOpen) => {
      if (stillOpen) closeSheet();
      say(`${ticket.key} waits for ${blocker.key}`);
    });
  const whyNot = ({ id }: PhoneTicket) => {
    if (id === ticket.id) return "This is the ticket itself";
    if (ticket.blockedBy.includes(id)) return "It waits for this one already";
    return waiters.has(id) ? `Waits for ${ticket.key} itself` : null;
  };

  return (
    <TicketPicker
      title={`What does ${ticket.key} wait for?`}
      id="blocker"
      busy={busy}
      problem={problem}
      whyNot={whyNot}
      onPick={add}
    />
  );
}
