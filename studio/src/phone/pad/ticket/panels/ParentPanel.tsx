import { useMemo } from "react";

import type { PhoneTicket } from "../../../data/phoneData";
import { usePhoneShell } from "../../../parts/phoneShellContext";
import { useSheetAction } from "../../../sheets/useSheetAction";
import { usePadData } from "../../data/padData";
import { withDescendants } from "../ticketRelations";
import { TicketPicker } from "./TicketPicker";

/** Puts a ticket under another one, or at the top of a module. */
export function ParentPanel({ ticket }: { ticket: PhoneTicket }) {
  const data = usePadData().ticket;
  const { board, locked, closeSheet, say } = usePhoneShell();
  const { busy, problem, run } = useSheetAction();
  const below = useMemo(() => withDescendants(board, ticket.id), [board, ticket.id]);

  const put = (parentId: string, where: string) =>
    void run(ticket.key, data.setParent({ ticketId: ticket.id, parentId }), (_, stillOpen) => {
      if (stillOpen) closeSheet();
      say(`${ticket.key} is now ${where}`);
    });
  const whyNot = ({ id }: PhoneTicket) => {
    if (id === ticket.id) return "This is the ticket itself";
    if (id === ticket.parentId) return "It is there now";
    return below.has(id) ? "It is below this ticket" : null;
  };

  return (
    <TicketPicker
      title={`Parent of ${ticket.key}`}
      id="parent"
      busy={busy}
      problem={problem}
      whyNot={whyNot}
      onPick={(parent) => put(parent.id, `under ${parent.key}`)}
      above={(words) =>
        board.allModules.filter(({ name }) => name.toLowerCase().includes(words)).map(({ id, name }) => {
          const isNow = !ticket.parentId && ticket.moduleId === id;
          return (
            <button
              key={id}
              type="button"
              className="row"
              disabled={busy || locked || isNow}
              onClick={() => put(id, `at the top of ${name}`)}
            >
              <span className="grow">
                {name}
                <small>{isNow ? "It is there now" : "No parent, at the top of this module"}</small>
              </span>
            </button>
          );
        })}
    />
  );
}
