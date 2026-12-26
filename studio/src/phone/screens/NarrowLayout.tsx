import type { PhoneBoard } from "../data/phoneData";
import { placeKey, type Place } from "../navigation/navigationStack";
import { usePhoneShell } from "../parts/phoneShellContext";
import { AddButton } from "./AddButton";
import { AgentScreen } from "./agent/AgentScreen";
import { HomeScreen } from "./HomeScreen";
import { SearchScreen } from "./SearchScreen";
import { TicketScreen } from "./TicketScreen";

/**
 * What one screen at a time can show of a place. A document, one of several
 * chats or a diff shows as its ticket, and is still there when the window
 * widens again.
 */
export function narrowPlace(board: PhoneBoard, place: Place): Place {
  switch (place.screen) {
    case "now":
      return { screen: "home", moduleId: null };
    case "ticket":
      return { screen: "ticket", ticketId: place.ticketId };
    case "agent": {
      const { ticketId, runId } = place;
      const isTheOneShown = !runId || board.runByTicket.get(ticketId)?.id === runId;
      return { screen: isTheOneShown ? "agent" : "ticket", ticketId };
    }
    case "changes":
      return place.ticketId
        ? { screen: "ticket", ticketId: place.ticketId }
        : { screen: "home", moduleId: place.moduleId };
    default:
      return place;
  }
}

/** The phone app: one screen at a time. */
export function NarrowLayout({ place }: { place: Place }) {
  const { board } = usePhoneShell();
  const shown = narrowPlace(board, place);
  return (
    <>
      <CurrentScreen place={shown} />
      {shown.screen === "home" && <AddButton />}
    </>
  );
}

/** Keyed by place, so each opens fresh; home keeps its tabs in place while modules change. */
function CurrentScreen({ place }: { place: Place }) {
  switch (place.screen) {
    case "home":
      return <HomeScreen moduleId={place.moduleId} />;
    case "search":
      return <SearchScreen />;
    case "ticket":
      return <TicketScreen key={placeKey(place)} ticketId={place.ticketId} />;
    case "agent":
    case "conversation":
      return <AgentScreen key={placeKey(place)} place={place} />;
    default:
      return null;
  }
}
