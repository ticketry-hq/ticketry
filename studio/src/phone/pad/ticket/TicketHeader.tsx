import type { PhoneTicket } from "../../data/phoneData";
import { FoldIcon, MoreIcon } from "../../parts/icons";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { readableColor } from "../../parts/readableColor";
import { usePadShell } from "../shell/padShellContext";
import { NextMoveButton } from "./NextMoveButton";
import { TicketTitle } from "./TicketTitle";

/** Where the ticket belongs, its name, its state with the moves it can make, and what else can be done with it. */
export function TicketHeader({ ticket }: { ticket: PhoneTicket }) {
  const { board, locked, showSheet } = usePhoneShell();
  const { openTicket } = usePadShell();
  const module = ticket.moduleId ? board.moduleById.get(ticket.moduleId) : undefined;
  const parent = ticket.parentId ? board.ticketById.get(ticket.parentId) : undefined;
  const state = board.stateById.get(ticket.stateId);
  return (
    <header className="work-head ticket-head">
      <div className="grow">
        <small className="crumbs">
          {module && <span>{module.name} › </span>}
          {parent && (
            <>
              <button type="button" className="crumb" onClick={() => openTicket(parent.id)}>
                {parent.name}
              </button>
              <span> › </span>
            </>
          )}
          <span className="mono">{ticket.key}</span>
        </small>
        <TicketTitle ticket={ticket} />
      </div>
      <div className="head-actions">
        <button
          type="button"
          className="tool state"
          disabled={locked}
          aria-haspopup="dialog"
          aria-label={`Move from ${state?.name ?? "its state"}`}
          onClick={() => showSheet({ kind: "move", ticketId: ticket.id })}
        >
          <i style={{ background: readableColor(state?.color ?? "") }} />
          {state?.name ?? "No state"}
          <span className="down"><FoldIcon /></span>
        </button>
        <NextMoveButton ticket={ticket} />
        <button
          type="button"
          className="tool icon"
          aria-haspopup="dialog"
          aria-label={`Actions for ${ticket.key}`}
          onClick={() =>
            showSheet({ kind: "panel", panel: { part: "ticket", name: "actions", ticketId: ticket.id } })}
        >
          <MoreIcon />
        </button>
      </div>
    </header>
  );
}
