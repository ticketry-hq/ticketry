import { useRef, useState, type ReactNode } from "react";

import type { PhoneTicket } from "../../../data/phoneData";
import { CappedList } from "../../../parts/CappedList";
import { usePhoneShell } from "../../../parts/phoneShellContext";
import { TicketKey } from "../../../parts/TicketRow";
import { searchTickets } from "../../../parts/ticketSearch";
import { Sheet } from "../../../sheets/Sheet";

/** Finds one ticket of the board by its number or words, to do something with it. */
export function TicketPicker({
  title,
  id,
  busy,
  problem,
  whyNot,
  onPick,
  above,
}: {
  title: string;
  /** Tells this list from others: how far it was unfolded is remembered. */
  id: string;
  busy: boolean;
  problem: string | null;
  /** Why this one cannot be chosen, or null. */
  whyNot: (ticket: PhoneTicket) => string | null;
  onPick: (ticket: PhoneTicket) => void;
  /** Choices that are not tickets, given what is typed. */
  above?: (words: string) => ReactNode;
}) {
  const { board, locked } = usePhoneShell();
  const [query, setQuery] = useState("");
  const field = useRef<HTMLInputElement>(null);
  const { tickets, similarOnly } = searchTickets(board.tickets, query);
  return (
    <Sheet label={title} focusFirst={field} className="picker">
      <h2 className="sheet-title">{title}</h2>
      <input
        ref={field}
        type="text"
        aria-label="Find a ticket"
        placeholder="Find a ticket by number or words"
        autoComplete="off"
        autoCorrect="off"
        spellCheck={false}
        value={query}
        onChange={(event) => setQuery(event.target.value)}
      />
      {problem && <p className="problem" role="alert">{problem}</p>}
      <div className="picker-list">
        {above?.(query.trim().toLowerCase())}
        {!tickets.length && <p className="p mut">No ticket with these words.</p>}
        {similarOnly && <p className="p mut">Nothing holds these exact words. These are close.</p>}
        <CappedList
          key={query}
          id={`${id}:${query}`}
          items={tickets}
          row={(ticket) => {
            const reason = whyNot(ticket);
            return (
              <button
                type="button"
                className="row"
                disabled={busy || locked || reason !== null}
                onClick={() => onPick(ticket)}
              >
                <span className="grow">
                  {ticket.name}
                  <small>
                    <TicketKey ticket={ticket} /> · {board.stateById.get(ticket.stateId)?.name}
                    {reason && ` · ${reason}`}
                  </small>
                </span>
              </button>
            );
          }}
        />
      </div>
    </Sheet>
  );
}
