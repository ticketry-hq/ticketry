import type { ReactNode } from "react";

import type { PhoneTicket } from "../../data/phoneData";
import { samePlace, type Place } from "../../navigation/navigationStack";
import { isWaiting } from "../../parts/boardSelectors";
import { useTicketDocuments } from "../documents/useTicketDocuments";
import { usePadShell } from "../shell/padShellContext";
import { runAt, useTicketChats } from "./ticketChats";
import type { TicketPlace } from "./TicketWork";

/** Details, then the documents, then the chats. Choosing one is a view of the ticket, not a step away. */
export function TicketTabs({ ticket, place }: { ticket: PhoneTicket; place: TicketPlace }) {
  const documents = useTicketDocuments(ticket.id);
  const chats = useTicketChats(ticket);
  const details: Place = { screen: "ticket", ticketId: ticket.id };
  const chatOpen = place.screen === "agent" ? runAt(chats, place.runId ?? null) : null;
  return (
    <nav className="work-tabs" aria-label={`Parts of ${ticket.key}`}>
      <Tab to={details} current={samePlace(details, place)}>Details</Tab>
      {documents.map(({ id, label }) => {
        const to: Place = { ...details, documentId: id };
        return <Tab key={id} to={to} current={samePlace(to, place)}>{label}</Tab>;
      })}
      {chats.tabs.map(({ run, name, place: to }) => (
        <Tab key={run.id} to={to} current={run.id === chatOpen?.id}>
          {name}
          {isWaiting(run) && <span className="count" aria-label="Waiting for you">?</span>}
        </Tab>
      ))}
      {place.screen === "agent" && !chatOpen && (
        <Tab to={place} current>{chats.tabs.length ? "Ended chat" : "Chat"}</Tab>
      )}
    </nav>
  );
}

function Tab({ to, current, children }: { to: Place; current: boolean; children: ReactNode }) {
  const { showTab } = usePadShell();
  return (
    <button type="button" aria-current={current} onClick={() => showTab(to)}>
      {children}
    </button>
  );
}
