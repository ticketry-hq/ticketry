import { lazy, Suspense } from "react";

import { usePhoneShell } from "../../parts/phoneShellContext";
import type { Place } from "../../navigation/navigationStack";
import { AgentMessage } from "../../screens/agent/AgentBody";
import { TicketChat } from "./TicketChat";
import { TicketDetails } from "./TicketDetails";
import { TicketHeader } from "./TicketHeader";
import { TicketTabs } from "./TicketTabs";

// Documents and their editor load when one is first opened.
const DocumentView = lazy(() => import("../documents/DocumentView"));

export type TicketPlace = Extract<Place, { screen: "ticket" | "agent" }>;

/** One ticket: its details, its documents and its chats, one of them at a time. */
export function TicketWork({ place }: { place: TicketPlace }) {
  const { board } = usePhoneShell();
  const ticket = board.ticketById.get(place.ticketId);
  if (!ticket) return <AgentMessage text="This ticket is no longer on the board." />;
  return (
    <>
      <TicketHeader key={`head:${ticket.id}`} ticket={ticket} />
      <TicketTabs ticket={ticket} place={place} />
      {place.screen === "agent" ? (
        <TicketChat key={`${ticket.id}:${place.runId ?? "shown"}`} ticket={ticket} runId={place.runId ?? null} />
      ) : place.documentId ? (
        <Suspense fallback={null}>
          <DocumentView ticket={ticket} documentId={place.documentId} />
        </Suspense>
      ) : (
        <TicketDetails key={ticket.id} ticket={ticket} />
      )}
    </>
  );
}
